//! Session snapshots and a single writer. The UI polls completion; the worker owns
//! the directory lock and keeps the draft/manifest transaction off the event loop.
use crate::{
    session::Session,
    session_store::{Restored, SessionStore, TabState},
    Wake,
};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
};

#[derive(Default)]
pub(crate) struct Snapshot {
    tabs: Vec<TabState>,
    active: usize,
}
impl Snapshot {
    pub fn capture(current: &Session, tabs: &[Option<Session>], active: usize) -> Self {
        let mut saved = Self::default();
        for (index, tab) in tabs.iter().enumerate() {
            let tab = if index == active {
                current
            } else {
                tab.as_ref().expect("inactive tab owns its session")
            };
            let snapshot = &tab.buffer.client.latest().snapshot;
            let documents = &tab.files.documents;
            let unsaved = documents.dirty(snapshot);
            if documents.path.is_none()
                && !unsaved
                && tab.page.settings() == Default::default()
                && snapshot.paragraphs.is_empty()
            {
                continue;
            }
            if index == active {
                saved.active = saved.tabs.len();
            }
            let (line, column) = snapshot.offset_to_line_col(snapshot.cursor_offset);
            saved.tabs.push(TabState {
                path: documents.path.clone(),
                draft: (unsaved || documents.path.is_none()).then(|| snapshot.content.clone()),
                encoding: documents.encoding,
                bom: documents.bom,
                ending: documents.ending,
                line,
                column,
                disk: documents.disk(),
                publication: tab.page.settings(),
                paragraphs: snapshot.paragraphs.as_ref().clone(),
                handwriting: Some((snapshot.content.clone(), snapshot.character_ids.clone())),
            });
        }
        saved
    }
}

pub(crate) struct SessionPersistence {
    requests: Option<SyncSender<Snapshot>>,
    results: Receiver<Result<(), String>>,
    worker: Option<thread::JoinHandle<()>>,
    saving: bool,
}
impl SessionPersistence {
    pub fn open(dir: PathBuf, wake: Wake) -> Result<(Self, Restored), String> {
        let store = SessionStore::open(dir).map_err(|e| format!("Session not kept ({e})"))?;
        // Do not replace a session that could not be read.
        let restored = store
            .load()
            .map_err(|e| format!("The last session could not be read ({e})"))?;
        let writer = Self::spawn(store, wake, |store, snapshot| {
            store.save(&snapshot.tabs, snapshot.active)
        })?;
        Ok((writer, restored))
    }
    fn spawn(
        store: SessionStore,
        wake: Wake,
        mut save: impl FnMut(&SessionStore, Snapshot) -> Result<(), String> + Send + 'static,
    ) -> Result<Self, String> {
        let (requests, incoming) = mpsc::sync_channel(1);
        let (done, results) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("session-writer".into())
            .spawn(move || {
                while let Ok(snapshot) = incoming.recv() {
                    let result = save(&store, snapshot);
                    if done.send(result).is_err() {
                        break;
                    }
                    wake();
                }
            })
            .map_err(|e| format!("Could not start the session writer ({e})"))?;
        Ok(Self {
            requests: Some(requests),
            results,
            worker: Some(worker),
            saving: false,
        })
    }
    pub fn saving(&self) -> bool {
        self.saving
    }
    pub fn save(&mut self, snapshot: Snapshot) -> Result<(), String> {
        if self.saving {
            return Err("A session save is already in progress".into());
        }
        self.requests
            .as_ref()
            .expect("writer exists until drop")
            .try_send(snapshot)
            .map_err(|_| "The session writer is unavailable".to_string())?;
        self.saving = true;
        Ok(())
    }
    pub fn poll(&mut self) -> Option<Result<(), String>> {
        if !self.saving {
            return None;
        }
        let result = match self.results.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                Err("The session writer stopped before completing the save".into())
            }
        };
        self.saving = false;
        Some(result)
    }
}
impl Drop for SessionPersistence {
    fn drop(&mut self) {
        // Normal exit waits for poll's completion. Unexpected teardown still lets an
        // accepted transaction finish before releasing the session directory lock.
        self.requests.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, time::Duration};
    #[test]
    fn an_empty_document_with_publication_settings_is_kept_as_an_empty_draft() {
        let wake: Wake = Arc::new(|| {});
        let mut session = Session::new(wake.clone(), 1, crate::dialog_ui::channel(wake).0);
        assert!(Snapshot::capture(&session, &[None], 0).tabs.is_empty());
        let settings = crate::publication::Settings {
            margin_mm: 30,
            ..Default::default()
        };
        session.page.restore(settings);
        let captured = Snapshot::capture(&session, &[None], 0);
        assert_eq!(captured.tabs.len(), 1);
        assert_eq!(captured.tabs[0].publication, settings);
        assert!(captured.tabs[0].draft.as_ref().unwrap().len_chars() == 0);
        assert!(captured.tabs[0].path.is_none());
    }
    #[test]
    fn a_paused_save_keeps_polling_nonblocking_and_holds_the_session_lock() {
        let dir =
            std::env::temp_dir().join(format!("texted-paused-session-{}", std::process::id()));
        let store = SessionStore::open(dir.clone()).unwrap();
        let (entered, started) = mpsc::channel();
        let (release, proceed) = mpsc::channel();
        let (wake, woke) = mpsc::channel();
        let mut writer = SessionPersistence::spawn(
            store,
            Arc::new(move || {
                let _ = wake.send(());
            }),
            move |store, snapshot| {
                entered.send(()).unwrap();
                proceed.recv_timeout(Duration::from_secs(5)).unwrap();
                store.save(&snapshot.tabs, snapshot.active)
            },
        )
        .unwrap();
        writer.save(Snapshot::default()).unwrap();
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        for _ in 0..100 {
            assert!(writer.poll().is_none());
        }
        assert!(writer.saving());
        assert!(writer.save(Snapshot::default()).is_err());
        assert!(SessionStore::open(dir.clone()).is_err());
        release.send(()).unwrap();
        woke.recv_timeout(Duration::from_secs(5)).unwrap();
        writer.poll().unwrap().unwrap();
        assert!(!writer.saving());
        drop(writer);
        let restored = SessionStore::open(dir.clone()).unwrap().load().unwrap();
        assert!(restored.tabs.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
