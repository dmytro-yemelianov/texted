//! File actions wait for accepted edits and clipboard continuations before dirty checks.
use crate::{
    documents::{Action, Caret, Documents, Effect},
    transfers::submit,
};
use std::collections::VecDeque;
use texted_app::buffer_service::{BufferClient, Command, Published};
use texted_io::LineEnding;
pub(crate) struct FileFlow {
    pub documents: Documents,
    queue: VecDeque<Action>,
    install: Option<u64>,
    restore: Option<crate::session_store::RestoredTab>,
    pub reset: bool,
    /// A status-line message from file work, taken by the app.
    pub notice: Option<String>,
}
impl FileFlow {
    pub fn new(content: ropey::Rope, wake: crate::Wake, dialogs: crate::dialog_ui::Client) -> Self {
        Self {
            documents: Documents::new(content, None, false, LineEnding::Lf, wake, dialogs),
            queue: VecDeque::new(),
            install: None,
            restore: None,
            reset: false,
            notice: None,
        }
    }
    pub fn idle(&self) -> bool {
        self.install.is_none() && self.queue.is_empty() && self.documents.is_idle()
    }
    pub fn locked(&self) -> bool {
        self.install.is_some() || !self.queue.is_empty() || self.documents.locked()
    }
    /// Checks the file on disk unless other file work is queued.
    pub fn check_disk(&mut self) {
        if self.install.is_none() && self.queue.is_empty() {
            self.documents.check_disk();
        }
    }
    pub fn enqueue(&mut self, action: Action) -> Result<(), String> {
        if self.queue.len() >= 16 {
            return Err("Черга дій із файлами заповнена; запит не прийнято".into());
        }
        self.queue.push_back(action);
        Ok(())
    }
    fn next_ready(&mut self, p: &Published, accepted: u64, transferring: bool) -> Option<Action> {
        if self.documents.is_idle() && ready(p, accepted, transferring) {
            self.queue.pop_front()
        } else {
            None
        }
    }
    pub fn poll(&mut self, client: &BufferClient, transferring: bool) -> Result<bool, String> {
        let p = client.latest();
        if let Some(sequence) = self.install {
            if p.completed_through < sequence {
                return Ok(false);
            }
            self.install = None;
            self.reset = true;
        }
        if !ready(&p, client.barrier(), transferring) {
            return Ok(false);
        }
        let mut effect = self.documents.poll(&p.snapshot, client);
        if matches!(effect, Effect::None) {
            if let Some(action) = self.next_ready(&p, client.barrier(), transferring) {
                self.restore = if let Action::Restore(tab) = &action {
                    Some(tab.clone())
                } else {
                    None
                };
                effect = self.documents.handle(action, &p.snapshot, client);
            }
        }
        match effect {
            Effect::None => {}
            Effect::Close => return Ok(true),
            Effect::Install {
                document,
                mut handwriting,
                caret,
                draft,
            } => {
                let place = match caret {
                    Caret::Start => None,
                    Caret::Keep => Some(p.snapshot.offset_to_line_col(p.snapshot.cursor_offset)),
                    Caret::At(line, col) => Some((line, col)),
                };
                let mut paragraphs = Vec::new();
                if let Some(tab) = self.restore.take() {
                    handwriting = tab.handwriting.map(|saved| *saved).or(handwriting);
                    if tab.draft.is_some() || tab.disk == document.disk {
                        paragraphs = tab.paragraphs;
                    } else if !tab.paragraphs.is_empty() {
                        self.notice = Some(
                            "Файл змінено поза Сувоєм; збережені ролі абзаців пропущено".into(),
                        );
                    }
                } else if document.path.is_some() && document.path == self.documents.path {
                    // The same file reread: roles live only in this tab, so bring them along.
                    let previous = &p.snapshot;
                    paragraphs = texted_buffer::paragraphs::carry(
                        &previous.paragraphs,
                        &previous.content,
                        &document.content,
                    );
                    let lost = previous.paragraphs.len() - paragraphs.len();
                    if lost > 0 {
                        self.notice = Some(format!(
                            "Файл змінено поза Сувоєм; втрачено ролі абзаців: {lost}"
                        ));
                    }
                }
                let mut sequence = submit(
                    client,
                    Command::LoadAnnotated {
                        content: document.content.clone(),
                        paragraphs,
                        handwriting: handwriting.map(Box::new),
                    },
                )?;
                if let Some((line, col)) = place {
                    let line = line.min(document.content.len_lines().saturating_sub(1));
                    let caret = texted_app::selection::SelectionState::caret(line, col);
                    sequence = submit(
                        client,
                        Command::Edit(texted_app::commands::EditorCommand::SetSelection(caret)),
                    )?;
                }
                self.documents.installed(&document);
                if draft {
                    self.documents.mark_unsaved();
                }
                self.install = Some(sequence);
            }
            Effect::Notice(message) => self.notice = Some(message),
        }
        Ok(false)
    }
}

fn ready(p: &texted_app::buffer_service::Published, accepted: u64, transferring: bool) -> bool {
    !transferring && p.completed_through >= accepted && p.busy.is_none()
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn keyboard_save_waits_for_clipboard_capture_and_its_accepted_paste() {
        use texted_app::commands::EditorCommand;
        let (wake, events) = std::sync::mpsc::sync_channel(1);
        let service = texted_app::buffer_service::BufferService::new(move || {
            let _ = wake.try_send(());
        });
        let client = &service.client;
        let mut flow = FileFlow::new(
            client.latest().snapshot.content.clone(),
            Arc::new(|| {}),
            crate::dialog_ui::channel(Arc::new(|| {})).0,
        );
        client
            .submit(Command::Edit(EditorCommand::Insert("prior".into())))
            .unwrap_or_else(|_| panic!("rejected"));
        flow.enqueue(Action::Save { save_as: false }).unwrap();
        flow.enqueue(Action::Close).unwrap();
        assert!(flow.locked());
        assert!(flow
            .next_ready(&client.latest(), client.barrier(), true)
            .is_none());
        while client.latest().completed_through < client.barrier() {
            events
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
        }
        let context = client.latest().context();
        client
            .submit(Command::PasteContext {
                context,
                text: "+clipboard".into(),
            })
            .unwrap_or_else(|_| panic!("rejected"));
        while client.latest().completed_through < client.barrier() {
            events
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
        }
        let p = client.latest();
        assert_eq!(p.snapshot.content.to_string(), "prior+clipboard");
        assert!(matches!(
            flow.next_ready(&p, client.barrier(), false),
            Some(Action::Save { save_as: false })
        ));
        assert!(matches!(
            flow.next_ready(&p, client.barrier(), false),
            Some(Action::Close)
        ));
    }
    #[test]
    fn file_barrier_waits_for_worker_failure_and_clipboard_continuations() {
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let mut p = (*service.client.latest()).clone();
        assert!(ready(&p, 0, false));
        p.busy = Some(1);
        assert!(!ready(&p, 1, false));
        p.completed_through = 2;
        assert!(!ready(&p, 2, false));
        p.busy = None;
        assert!(ready(&p, 2, false));
        assert!(!ready(&p, 3, false));
        assert!(!ready(&p, 2, true));
    }
    #[test]
    fn initial_saved_root_is_the_actual_published_root() {
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let p = service.client.latest();
        let flow = FileFlow::new(
            p.snapshot.content.clone(),
            Arc::new(|| {}),
            crate::dialog_ui::channel(Arc::new(|| {})).0,
        );
        assert!(!flow.documents.dirty(&p.snapshot));
    }
    #[test]
    fn rereading_a_file_keeps_paragraph_roles_and_reports_lost_ones() {
        use texted_buffer::paragraphs::{ParagraphRole, ParagraphStyle};
        let dir = std::env::temp_dir().join(format!("suviy-roles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("chapter.txt");
        std::fs::write(&path, "Вступ\n\nРозділ\n\nКінець\n").unwrap();
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let client = &service.client;
        let mut flow = FileFlow::new(
            client.latest().snapshot.content.clone(),
            Arc::new(|| {}),
            crate::dialog_ui::channel(Arc::new(|| {})).0,
        );
        let settle = |flow: &mut FileFlow| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                flow.poll(client, false).unwrap();
                if flow.idle() && client.latest().completed_through >= client.barrier() {
                    return;
                }
                assert!(std::time::Instant::now() < deadline, "never settled");
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        flow.enqueue(Action::OpenPath(path.clone())).unwrap();
        settle(&mut flow);
        client
            .submit(Command::ParagraphStyle {
                context: client.latest().context(),
                at: 7,
                style: Some(ParagraphStyle {
                    role: ParagraphRole::Section,
                    new_page: true,
                    seed: None,
                }),
            })
            .unwrap_or_else(|_| panic!("rejected"));
        settle(&mut flow);
        assert_eq!(client.latest().snapshot.paragraphs.len(), 1);
        for (text, start) in [
            ("Вступ\n\nРозділ\n\nКінець\n", Some(7)),
            ("Довший вступ\n\nРозділ\n\nКінець\n", Some(14)),
            ("Довший вступ\n\nКінець\n", None),
        ] {
            std::thread::sleep(std::time::Duration::from_millis(20));
            std::fs::write(&path, text).unwrap();
            flow.notice = None;
            flow.check_disk();
            settle(&mut flow);
            let snapshot = client.latest().snapshot.clone();
            assert_eq!(snapshot.content.to_string(), text);
            let starts: Vec<_> = snapshot.paragraphs.iter().map(|m| m.range.start).collect();
            assert_eq!(starts, Vec::from_iter(start));
            assert_eq!(flow.notice.is_some(), start.is_none());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
