//! Per-tab ownership: workers, undo, selection, file lifecycle and viewport travel together.
use crate::{file_flow::FileFlow, search_ui::SearchUi, transfers::Transfers, viewport::Viewport};
use texted_app::buffer_service::BufferService;
pub(crate) struct Session {
    pub id: u64,
    pub buffer: BufferService,
    pub search: SearchUi,
    pub transfers: Transfers,
    pub files: FileFlow,
    pub viewport: Viewport,
    pub page: crate::page_preview::PagePreview,
    pub message: Option<String>,
    pub snap_after: Option<u64>,
    diary_revision: u64,
    diary_changed: Option<std::time::Instant>,
}
impl Session {
    pub fn new(wake: crate::Wake, id: u64, dialogs: crate::dialog_ui::Client) -> Self {
        let w = wake.clone();
        let buffer = BufferService::new(move || w());
        let w = wake.clone();
        let search = SearchUi::new(move || w());
        let w = wake.clone();
        let transfers = Transfers::new(move || w());
        let w = wake.clone();
        let viewport = Viewport::new(move || w());
        let files = FileFlow::new(
            buffer.client.latest().snapshot.content.clone(),
            wake.clone(),
            dialogs,
        );
        Self {
            id,
            buffer,
            search,
            transfers,
            files,
            viewport,
            page: crate::page_preview::PagePreview::new(wake),
            message: None,
            snap_after: None,
            diary_revision: 0,
            diary_changed: None,
        }
    }
    pub fn autosave_diary(&mut self, flush: bool) {
        let managed = self
            .files
            .documents
            .path
            .as_deref()
            .is_some_and(texted_app::journal::managed);
        self.autosave_diary_checked(managed, flush);
    }
    fn autosave_diary_checked(&mut self, managed: bool, flush: bool) {
        let p = self.buffer.client.latest();
        if p.snapshot.revision != self.diary_revision {
            self.diary_revision = p.snapshot.revision;
            self.diary_changed = Some(std::time::Instant::now());
        }
        if managed
            && self.files.documents.dirty(&p.snapshot)
            && self.settled()
            && self
                .diary_changed
                .is_some_and(|at| flush || at.elapsed() >= std::time::Duration::from_secs(2))
        {
            match self.files.enqueue(crate::documents::Action::AutoSave) {
                Ok(()) => self.diary_changed = None,
                Err(error) => self.message = Some(error),
            }
        }
    }
    pub fn settled(&self) -> bool {
        let p = self.buffer.client.latest();
        self.files.idle()
            && !self.transfers.busy()
            && p.busy.is_none()
            && p.completed_through >= self.buffer.client.barrier()
    }
    pub fn label(&self) -> String {
        let name = self
            .files
            .documents
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Без назви".into());
        format!(
            "{}{}",
            name,
            if self
                .files
                .documents
                .dirty(&self.buffer.client.latest().snapshot)
            {
                " *"
            } else {
                ""
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diary_idle_autosave_uses_normal_file_flow_and_preserves_external_changes() {
        use texted_app::{
            buffer_service::Command,
            commands::{EditorCommand, Motion},
        };
        let root = std::env::temp_dir().join(format!("suviy-autosave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let path = texted_app::journal::prepare(&root, "2026-11-14").unwrap();
        let (dialogs, _ui) = crate::dialog_ui::channel(std::sync::Arc::new(|| {}));
        let mut session = Session::new(std::sync::Arc::new(|| {}), 1, dialogs);
        session
            .files
            .enqueue(crate::documents::Action::OpenPath(path.clone()))
            .unwrap();
        let pump = |session: &mut Session| {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
            loop {
                session.buffer.client.drain();
                session.files.poll(&session.buffer.client, false).unwrap();
                if session.settled() {
                    break;
                }
                assert!(std::time::Instant::now() < until);
                std::thread::yield_now();
            }
        };
        pump(&mut session);
        crate::transfers::submit(
            &session.buffer.client,
            Command::Edit(EditorCommand::Move {
                motion: Motion::DocumentEnd,
                extend: false,
                block: false,
            }),
        )
        .unwrap();
        crate::transfers::submit(
            &session.buffer.client,
            Command::Edit(EditorCommand::Insert("Мій запис.\n".into())),
        )
        .unwrap();
        pump(&mut session);
        assert_eq!(
            session
                .files
                .documents
                .save_state(&session.buffer.client.latest().snapshot),
            crate::diary_ui::SaveState::Unsaved
        );
        session.autosave_diary_checked(true, false);
        assert!(session.files.idle());
        session.diary_changed = Some(std::time::Instant::now() - std::time::Duration::from_secs(3));
        session.autosave_diary_checked(true, false);
        assert!(!session.files.idle());
        pump(&mut session);
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("Мій запис."));
        assert!(!session
            .files
            .documents
            .dirty(&session.buffer.client.latest().snapshot));
        assert_eq!(
            session
                .files
                .documents
                .save_state(&session.buffer.client.latest().snapshot),
            crate::diary_ui::SaveState::Saved
        );
        crate::transfers::submit(
            &session.buffer.client,
            Command::Edit(EditorCommand::Insert("Наступний запис.\n".into())),
        )
        .unwrap();
        pump(&mut session);
        let external = root.join("external.txt");
        std::fs::write(&external, "Зовнішня версія").unwrap();
        std::fs::rename(&external, &path).unwrap();
        session.autosave_diary_checked(true, true);
        pump(&mut session);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Зовнішня версія");
        assert_eq!(
            session
                .files
                .documents
                .save_state(&session.buffer.client.latest().snapshot),
            crate::diary_ui::SaveState::Conflict
        );
        assert!(session
            .files
            .documents
            .dirty(&session.buffer.client.latest().snapshot));
        std::fs::remove_file(&path).unwrap();
        session.diary_changed = Some(std::time::Instant::now());
        session.autosave_diary_checked(true, true);
        pump(&mut session);
        assert!(
            !path.exists(),
            "autosave must not silently recreate an externally deleted entry"
        );
        assert!(session
            .files
            .documents
            .dirty(&session.buffer.client.latest().snapshot));
        drop(session);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn workers_shut_down_without_dispatching_native_ui_events() {
        use std::{
            sync::{mpsc, Arc},
            time::{Duration, SystemTime, UNIX_EPOCH},
        };
        use texted_app::{
            appearance::{Appearance, Theme},
            buffer_service::Command,
            commands::EditorCommand,
            document_stats::DocumentStats,
            preferences::{self, Preferences},
        };
        let directory = std::env::temp_dir().join(format!(
            "texted-exit-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = directory.join("appearance.json");
        let written = path.clone();
        let (events, event_queue) = mpsc::channel();
        let wake: crate::Wake = Arc::new(move || {
            let _ = events.send(());
        });
        let (finished, completion) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let session = Session::new(wake.clone(), 1, crate::dialog_ui::channel(wake.clone()).0);
            session
                .buffer
                .client
                .submit(Command::Edit(EditorCommand::Insert("Їжак".into())))
                .unwrap_or_else(|_| panic!("edit rejected"));
            let signal = wake.clone();
            let mut stats = DocumentStats::new(move || signal());
            stats.update(1, &session.buffer.client.latest().snapshot);
            let signal = wake.clone();
            let mut preferences = Preferences::new(written, move || signal());
            preferences
                .save(Appearance {
                    theme: Theme::Amber,
                    ..Default::default()
                })
                .unwrap();
            drop(session);
            drop(stats);
            drop(preferences);
            let _ = finished.send(());
        });
        // The native UI is deliberately not dispatching anything during worker teardown.
        completion
            .recv_timeout(Duration::from_secs(5))
            .expect("worker shutdown waited for UI dispatch");
        worker.join().unwrap();
        assert!(event_queue.try_iter().count() > 0);
        assert_eq!(preferences::load(&path).unwrap().theme, Theme::Amber);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
