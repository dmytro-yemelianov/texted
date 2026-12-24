//! Single background PDF/print job; file dialogs use the shared path completer.
use crate::{
    dialog_ui::{Answer, Client, Kind, Ticket},
    publication::Settings,
    publication_pdf::{self, Report},
    Wake,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};
use texted_buffer::BufferSnapshot;

pub(crate) enum Done {
    Saved(Report),
    Print(crate::publication_print::Prepared),
    Cancelled,
}
pub(crate) struct Controller {
    client: Client,
    wake: Wake,
    dialog: Option<(BufferSnapshot, Settings, Ticket)>,
    worker: Option<mpsc::Receiver<Result<Done, String>>>,
    cancel: Arc<AtomicBool>,
}
impl Controller {
    pub fn new(client: Client, wake: Wake) -> Self {
        Self {
            client,
            wake,
            dialog: None,
            worker: None,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
    pub fn busy(&self) -> bool {
        self.dialog.is_some() || self.worker.is_some()
    }
    pub fn start(
        &mut self,
        snapshot: BufferSnapshot,
        settings: Settings,
        print: bool,
    ) -> Result<(), String> {
        if self.busy() {
            return Err("An export or print job is already running".into());
        }
        if snapshot.content.len_bytes() > publication_pdf::MAX_TEXT {
            return Err("PDF export is limited to 8 MiB of UTF-8 text".into());
        }
        let settings = settings.validated()?;
        if print {
            self.spawn(snapshot, settings, None)
        } else {
            let path = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join("publication.pdf");
            let ticket = self.client.request(Kind::PdfSave { path })?;
            self.dialog = Some((snapshot, settings, ticket));
            Ok(())
        }
    }
    fn spawn(
        &mut self,
        snapshot: BufferSnapshot,
        settings: Settings,
        path: Option<PathBuf>,
    ) -> Result<(), String> {
        let (send, receive) = mpsc::sync_channel(1);
        let wake = self.wake.clone();
        let cancel = self.cancel.clone();
        std::thread::Builder::new()
            .name("publication-output".into())
            .spawn(move || {
                let result = {
                    let cancelled = || cancel.load(Ordering::Relaxed);
                    if let Some(path) = path {
                        publication_pdf::export_snapshot(&path, &snapshot, settings, &cancelled)
                            .map(Done::Saved)
                    } else {
                        crate::publication_print::prepare(&snapshot, settings, &cancelled)
                            .map(Done::Print)
                    }
                };
                let _ = send.send(result);
                wake();
            })
            .map_err(|e| format!("Could not start PDF export: {e}"))?;
        self.worker = Some(receive);
        Ok(())
    }
    pub fn poll(&mut self) -> Option<Result<Done, String>> {
        if let Some(answer) = self
            .dialog
            .as_ref()
            .and_then(|(_, _, ticket)| ticket.poll())
        {
            let (snapshot, settings, _) = self.dialog.take()?;
            if let Answer::Path(path) = answer {
                if let Err(error) = self.spawn(snapshot, settings, Some(path)) {
                    return Some(Err(error));
                }
            } else {
                return Some(Ok(Done::Cancelled));
            }
        }
        match self.worker.as_ref()?.try_recv() {
            Ok(result) => {
                self.worker = None;
                Some(result)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.worker = None;
                Some(Err("PDF export worker stopped".into()))
            }
        }
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_uses_the_shared_path_dialog_and_cancellation_creates_no_job() {
        let wake: Wake = Arc::new(|| {});
        let (client, mut dialogs) = crate::dialog_ui::channel(wake.clone());
        let mut output = Controller::new(client, wake);
        let snapshot = texted_buffer::TextBuffer::from_string("Їжак".into()).create_snapshot();
        output
            .start(snapshot.clone(), Settings::default(), false)
            .unwrap();
        assert!(output.busy());
        assert!(output.start(snapshot, Settings::default(), false).is_err());
        assert!(dialogs.poll());
        assert_eq!(dialogs.title(), "Експортувати PDF");
        dialogs.cancel();
        assert!(matches!(output.poll(), Some(Ok(Done::Cancelled))));
        assert!(!output.busy());
    }
    #[test]
    fn temporary_print_input_is_released_and_invalid_jobs_do_not_prompt() {
        let snapshot = texted_buffer::TextBuffer::from_string("Їжак".into()).create_snapshot();
        let prepared =
            crate::publication_print::prepare(&snapshot, Settings::default(), &|| false).unwrap();
        let path = prepared.path.clone();
        let directory = path.parent().unwrap().to_path_buf();
        assert!(path.is_file());
        drop(prepared);
        assert!(!directory.exists());
        let wake: Wake = Arc::new(|| {});
        let (client, mut dialogs) = crate::dialog_ui::channel(wake.clone());
        let mut output = Controller::new(client, wake);
        assert!(output
            .start(
                snapshot,
                Settings {
                    version: 99,
                    ..Default::default()
                },
                false
            )
            .is_err());
        assert!(!output.busy() && !dialogs.poll());
    }
}
