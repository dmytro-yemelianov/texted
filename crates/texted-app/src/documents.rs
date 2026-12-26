//! Single-document file lifecycle. Native sheets are polled on main; file I/O runs on snapshots.
use crate::surface::Host;
use ropey::Rope;
use std::{path::PathBuf, sync::mpsc, thread};
use texted_app::buffer_service::{BufferClient, Command};
use texted_buffer::BufferSnapshot;
use texted_io::{DiskStamp, IoManager, LineEnding, LoadedDocument, TextEncoding};
/// A user-requested file operation must not wait on a hidden or minimized sheet.
pub(crate) fn reveal_for_dialog(window: &Host) {
    window.set_visible(true);
    window.set_minimized(false);
    window.focus_window();
}
#[derive(Debug, Clone)]
pub enum Action {
    OpenDialog,
    AutoSave,
    OpenDirectory(PathBuf),
    OpenPath(PathBuf),
    New,
    Save {
        save_as: bool,
    },
    ReportError(String),
    Close,
    /// Rereads the current file in another encoding, asking first if it has changes.
    Reopen(TextEncoding),
    /// Brings back a tab from the last session, with its unsaved text if it had any.
    Restore(crate::session_store::RestoredTab),
}
/// Where the caret goes once a document is installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caret {
    Start,
    /// The same file reread after another program changed it.
    Keep,
    At(usize, usize),
}
pub enum Effect {
    None,
    Install {
        document: LoadedDocument,
        handwriting: Option<texted_buffer::character_ids::SavedCharacterIds>,
        caret: Caret,
        /// Unsaved text restored from the last session.
        draft: bool,
    },
    /// A message for the status line that needs no answer.
    Notice(String),
    Close,
}
struct Saved {
    path: PathBuf,
    text: Rope,
    format: (TextEncoding, bool),
    disk: Option<DiskStamp>,
    metadata_error: Option<String>,
}
enum SaveFailure {
    Error(String),
    /// Another program replaced the file since it was opened or saved.
    ChangedOnDisk {
        snapshot: BufferSnapshot,
        path: PathBuf,
    },
}
/// Save formats offered in Document details; UTF-16 always carries its byte-order mark.
const SAVE_FORMATS: [(TextEncoding, bool); 6] = [
    (TextEncoding::Utf8, false),
    (TextEncoding::Utf8, true),
    (TextEncoding::Utf16Le, true),
    (TextEncoding::Utf16Be, true),
    (TextEncoding::Windows1251, false),
    (TextEncoding::Koi8U, false),
];
enum Job {
    Save(mpsc::Receiver<Result<Saved, SaveFailure>>),
    AutoSave(mpsc::Receiver<Result<Saved, SaveFailure>>),
    Load {
        receive: mpsc::Receiver<
            Result<
                (
                    LoadedDocument,
                    Option<texted_buffer::character_ids::SavedCharacterIds>,
                ),
                String,
            >,
        >,
        caret: Caret,
        draft: bool,
    },
    Check(mpsc::Receiver<std::io::Result<DiskStamp>>),
    Conflict {
        ticket: crate::dialog_ui::Ticket,
        snapshot: BufferSnapshot,
        path: PathBuf,
    },
    ChooseSave {
        ticket: crate::dialog_ui::Ticket,
        snapshot: BufferSnapshot,
    },
    ChooseOpen(crate::dialog_ui::Ticket),
    Confirm {
        ticket: crate::dialog_ui::Ticket,
        action: Action,
    },
    Error(crate::dialog_ui::Ticket),
}
pub struct Documents {
    pub path: Option<PathBuf>,
    pub bom: bool,
    pub ending: LineEnding,
    pub encoding: TextEncoding,
    saved_text: Rope,
    saved_format: (TextEncoding, bool),
    /// The file version last read or written; `None` when there is no file yet.
    disk: Option<DiskStamp>,
    /// The external version already reported, so a focus change does not repeat it.
    warned: Option<Option<DiskStamp>>,
    save_problem: Option<crate::diary_ui::SaveState>,
    wake: crate::Wake,
    dialogs: crate::dialog_ui::Client,
    job: Option<Job>,
    next: Option<Action>,
}
impl Documents {
    pub fn new(
        text: Rope,
        path: Option<PathBuf>,
        bom: bool,
        ending: LineEnding,
        wake: crate::Wake,
        dialogs: crate::dialog_ui::Client,
    ) -> Self {
        Self {
            path,
            bom,
            ending,
            encoding: TextEncoding::Utf8,
            saved_text: text,
            saved_format: (TextEncoding::Utf8, bom),
            disk: None,
            warned: None,
            save_problem: None,
            wake,
            dialogs,
            job: None,
            next: None,
        }
    }
    pub fn dirty(&self, snapshot: &BufferSnapshot) -> bool {
        !snapshot.content.is_instance(&self.saved_text)
            || (self.encoding, self.bom) != self.saved_format
    }
    pub fn format_name(&self) -> String {
        match (self.encoding, self.bom) {
            (TextEncoding::Utf8, true) => "UTF-8 with BOM".into(),
            (encoding, _) => encoding.name().into(),
        }
    }
    /// Cycles the encoding the next save writes; it counts as a change until saved.
    pub fn next_save_format(&mut self) {
        let next = SAVE_FORMATS
            .iter()
            .position(|&format| format == (self.encoding, self.bom))
            .map_or(0, |i| (i + 1) % SAVE_FORMATS.len());
        (self.encoding, self.bom) = SAVE_FORMATS[next];
    }
    /// The encoding Document details offers for rereading: the next after the current one.
    pub fn reread_target(&self) -> TextEncoding {
        const ORDER: [TextEncoding; 5] = [
            TextEncoding::Utf8,
            TextEncoding::Windows1251,
            TextEncoding::Koi8U,
            TextEncoding::Utf16Le,
            TextEncoding::Utf16Be,
        ];
        let next = ORDER
            .iter()
            .position(|&e| e == self.encoding)
            .map_or(0, |i| (i + 1) % ORDER.len());
        ORDER[next]
    }
    /// Looks for a newer version of the file on disk without blocking the caller.
    pub fn check_disk(&mut self) {
        let (Some(path), Some(_)) = (self.path.clone(), self.disk) else {
            return;
        };
        if !self.is_idle() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.job = Some(Job::Check(rx));
        let wake = self.wake.clone();
        thread::spawn(move || {
            let _ = tx.send(DiskStamp::of(&path));
            wake();
        });
    }
    fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Без назви".into())
    }
    /// Accept external lifecycle actions only after a dialog, worker and its continuation finish.
    pub fn is_idle(&self) -> bool {
        self.job.is_none() && self.next.is_none()
    }
    pub fn locked(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| !matches!(j, Job::Save(_) | Job::AutoSave(_) | Job::Check(_)))
            || self.next.is_some()
    }
    pub fn title(&self, snapshot: &BufferSnapshot) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Без назви".into());
        format!(
            "{name}{}{} - Suviy",
            if self.dirty(snapshot) { " *" } else { "" },
            match self.job {
                Some(Job::Load { .. }) => " (Opening...)",
                Some(Job::Save(_) | Job::AutoSave(_)) => " (Saving...)",
                _ => "",
            }
        )
    }
    pub fn save_state(&self, snapshot: &BufferSnapshot) -> crate::diary_ui::SaveState {
        use crate::diary_ui::SaveState as S;
        match &self.job {
            Some(Job::Save(_) | Job::AutoSave(_)) => S::Saving,
            Some(Job::Load { .. }) => S::Loading,
            Some(Job::Conflict { .. }) => S::Conflict,
            _ if self.dirty(snapshot) => self.save_problem.unwrap_or(if self.warned.is_some() {
                S::Conflict
            } else {
                S::Unsaved
            }),
            _ => S::Saved,
        }
    }
    pub fn disk(&self) -> Option<DiskStamp> {
        self.disk
    }
    /// A draft restored from the last session differs from its file until it is saved.
    pub fn mark_unsaved(&mut self) {
        self.saved_text = Rope::new();
    }
    pub fn installed(&mut self, document: &LoadedDocument) {
        self.path = document.path.clone();
        self.bom = document.has_bom;
        self.ending = document.line_ending;
        self.encoding = document.encoding;
        self.saved_text = document.content.clone();
        self.saved_format = (document.encoding, document.has_bom);
        self.disk = document.disk;
        self.warned = None;
        self.save_problem = None;
    }
    fn error(&mut self, message: &str) {
        self.next = None;
        self.job = self
            .dialogs
            .request(crate::dialog_ui::Kind::Error {
                message: message.into(),
            })
            .ok()
            .map(Job::Error);
    }
    pub fn handle(
        &mut self,
        action: Action,
        snapshot: &BufferSnapshot,
        client: &BufferClient,
    ) -> Effect {
        if self.job.is_some() {
            if self.next.is_none() {
                self.next = Some(action);
            }
            return Effect::None;
        }
        if matches!(action, Action::AutoSave) {
            if let Some(path) = self.path.clone().filter(|_| self.dirty(snapshot)) {
                if client.submit(Command::BreakUndoGroup).is_err() {
                    return Effect::Notice(
                        "Автозбереження відкладено: буфер зайнятий; повторіть через «Зберегти»"
                            .into(),
                    );
                }
                self.write_job(snapshot.clone(), path, true, true);
            }
            return Effect::None;
        }
        if let Action::Save { save_as } = action {
            self.save(snapshot, save_as, client);
            return Effect::None;
        }
        if let Action::ReportError(message) = action {
            self.error(&message);
            return Effect::None;
        }
        if self.dirty(snapshot) {
            let name = self.display_name();
            match self
                .dialogs
                .request(crate::dialog_ui::Kind::ConfirmSave { name })
            {
                Ok(ticket) => self.job = Some(Job::Confirm { ticket, action }),
                Err(error) => self.error(&error),
            }
            return Effect::None;
        }
        self.proceed(action)
    }
    fn proceed(&mut self, action: Action) -> Effect {
        match action {
            Action::Close => Effect::Close,
            Action::New => Effect::Install {
                document: LoadedDocument {
                    content: Rope::new(),
                    path: None,
                    has_bom: false,
                    line_ending: LineEnding::Lf,
                    encoding: TextEncoding::Utf8,
                    byte_size: 0,
                    disk: None,
                },
                caret: Caret::Start,
                draft: false,
                handwriting: None,
            },
            Action::OpenDirectory(directory) => {
                match self
                    .dialogs
                    .request(crate::dialog_ui::Kind::Open { directory })
                {
                    Ok(ticket) => self.job = Some(Job::ChooseOpen(ticket)),
                    Err(error) => self.error(&error),
                }
                Effect::None
            }
            Action::OpenDialog => {
                let directory = self
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(std::path::Path::to_owned)
                    .unwrap_or_else(|| {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    });
                match self
                    .dialogs
                    .request(crate::dialog_ui::Kind::Open { directory })
                {
                    Ok(ticket) => self.job = Some(Job::ChooseOpen(ticket)),
                    Err(error) => self.error(&error),
                }
                Effect::None
            }
            Action::OpenPath(path) => {
                self.open(path, None, Caret::Start);
                Effect::None
            }
            Action::Reopen(encoding) => {
                match self.path.clone() {
                    Some(path) => self.open(path, Some(encoding), Caret::Start),
                    None => self.error("Збережіть документ перед читанням в іншому кодуванні"),
                }
                Effect::None
            }
            Action::Restore(tab) => {
                let caret = Caret::At(tab.line, tab.column);
                match (tab.draft.clone(), tab.path.clone()) {
                    (Some(draft), _) => self.load(caret, true, move || {
                        // Drafts hold the editor's own text, so they are read without any conversion.
                        let content = std::fs::File::open(&draft)
                            .and_then(|f| Rope::from_reader(std::io::BufReader::new(f)))
                            .map_err(|e| {
                                format!(
                                    "Не вдалося відновити незбережений текст із {}: {e}",
                                    draft.display()
                                )
                            })?;
                        Ok(LoadedDocument {
                            byte_size: content.len_bytes(),
                            content,
                            path: tab.path,
                            line_ending: tab.ending,
                            has_bom: tab.bom,
                            encoding: tab.encoding,
                            disk: tab.disk,
                        })
                    }),
                    (None, Some(path)) => self.open(path, None, caret),
                    (None, None) => {}
                }
                Effect::None
            }
            Action::Save { .. } | Action::ReportError(_) | Action::AutoSave => unreachable!(),
        }
    }
    fn open(&mut self, path: PathBuf, encoding: Option<TextEncoding>, caret: Caret) {
        self.load(caret, false, move || {
            IoManager::open_file_as(&path, encoding)
                .map_err(|e| format!("Не вдалося відкрити {}: {e}", path.display()))
        });
    }
    fn load(
        &mut self,
        caret: Caret,
        draft: bool,
        work: impl FnOnce() -> Result<LoadedDocument, String> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(Job::Load {
            receive: rx,
            caret,
            draft,
        });
        let wake = self.wake.clone();
        thread::spawn(move || {
            let result = work().map(|document| {
                let handwriting = if draft {
                    None
                } else {
                    document
                        .path
                        .as_deref()
                        .and_then(crate::handwriting_store::load)
                };
                (document, handwriting)
            });
            let _ = tx.send(result);
            wake();
        });
    }
    fn save(&mut self, snapshot: &BufferSnapshot, save_as: bool, client: &BufferClient) {
        if client.submit(Command::BreakUndoGroup).is_err() {
            self.error("Буфер зайнятий; збереження не прийнято. Спробуйте ще раз.");
            return;
        }
        if save_as || self.path.is_none() {
            let path = self.path.clone().unwrap_or_else(|| {
                std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join("Untitled.txt")
            });
            match self.dialogs.request(crate::dialog_ui::Kind::Save { path }) {
                Ok(ticket) => {
                    self.job = Some(Job::ChooseSave {
                        ticket,
                        snapshot: snapshot.clone(),
                    })
                }
                Err(error) => self.error(&error),
            }
        } else {
            self.write(snapshot.clone(), self.path.clone().unwrap(), true);
        }
    }
    /// With `guard`, a save over the open file first checks that no other program replaced it.
    fn write(&mut self, snapshot: BufferSnapshot, path: PathBuf, guard: bool) {
        self.write_job(snapshot, path, guard, false);
    }
    fn write_job(&mut self, snapshot: BufferSnapshot, path: PathBuf, guard: bool, automatic: bool) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(if automatic {
            Job::AutoSave(rx)
        } else {
            Job::Save(rx)
        });
        let expected = self
            .disk
            .filter(|_| guard && self.path.as_ref() == Some(&path));
        let bom = self.bom;
        let ending = self.ending;
        let encoding = self.encoding;
        let wake = self.wake.clone();
        thread::spawn(move || {
            let content = snapshot.content.clone();
            // Held until the new stamp is read, so an MCP append is either seen by the check
            // below or lands after this save and shows up as a later change on disk.
            // Volumes without file locks still save.
            let _lock = crate::journal::lock_entry(&path).ok().flatten();
            let now = DiskStamp::of(&path);
            // A manual save recreates a file that is gone; only a different file is a conflict.
            let missing = matches!(&now, Err(e) if e.kind() == std::io::ErrorKind::NotFound);
            let replaced = expected.is_some_and(|stamp| match now {
                Ok(now) => now != stamp,
                Err(_) => automatic,
            });
            let result = if automatic && expected.is_none() {
                Err(SaveFailure::Error(
                    "Не вдалося перевірити версію файлу; скористайтеся «Зберегти»".into(),
                ))
            } else if replaced {
                Err(SaveFailure::ChangedOnDisk { snapshot, path })
            } else {
                let saved = if let Some(expected) = expected {
                    IoManager::save_rope_as_if_unchanged(
                        &path,
                        &content,
                        bom,
                        ending,
                        encoding,
                        (!missing).then_some(expected),
                    )
                } else {
                    IoManager::save_rope_as(&path, &content, bom, ending, encoding).map(|()| true)
                };
                if matches!(saved, Ok(false)) {
                    let _ = tx.send(Err(SaveFailure::ChangedOnDisk { snapshot, path }));
                    wake();
                    return;
                }
                saved
                    .map_err(|e| {
                        let hint = if e.kind() == std::io::ErrorKind::InvalidData {
                            ". Виберіть інше кодування у відомостях про документ (Cmd+Shift+I)"
                        } else {
                            ""
                        };
                        SaveFailure::Error(format!(
                            "Не вдалося зберегти {}: {e}{hint}",
                            path.display()
                        ))
                    })
                    .map(|_| {
                        // Capture the text version before hashing auxiliary data.
                        let disk = DiskStamp::of(&path).ok();
                        let metadata_error = crate::handwriting_store::save(
                            &path,
                            &content,
                            &snapshot.character_ids,
                        )
                        .err()
                        .map(|e| {
                            format!(
                                "Текст збережено, але не вдалося зберегти варіанти почерку: {e}"
                            )
                        });
                        Saved {
                            disk,
                            metadata_error,
                            path,
                            text: content,
                            format: (encoding, bom),
                        }
                    })
            };
            let _ = tx.send(result);
            wake();
        });
    }
    /// Reports a newer or missing file once; an unchanged document simply rereads it.
    /// The file as it would be saved now, for a shell whose system does the writing. A text
    /// its old encoding cannot hold becomes UTF-8, for no letter may be lost; true tells so.
    pub fn encoded(&mut self, content: &Rope) -> Result<(Vec<u8>, bool), String> {
        let bytes = IoManager::encode_rope(content, self.bom, self.ending, self.encoding);
        match bytes {
            Ok(bytes) => Ok((bytes, false)),
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                (self.encoding, self.bom) = (TextEncoding::Utf8, false);
                IoManager::encode_rope(content, false, self.ending, self.encoding)
                    .map(|bytes| (bytes, true))
                    .map_err(|e| e.to_string())
            }
            Err(e) => Err(e.to_string()),
        }
    }
    /// The shell's system has written `snapshot` to `path`.
    pub fn written(&mut self, path: PathBuf, snapshot: BufferSnapshot) {
        self.disk = DiskStamp::of(&path).ok();
        self.saved_text = snapshot.content.clone();
        self.saved_format = (self.encoding, self.bom);
        self.path = Some(path.clone());
        // Only letter shapes, so a failure costs nothing the next save does not mend.
        thread::spawn(move || {
            crate::handwriting_store::save(&path, &snapshot.content, &snapshot.character_ids)
        });
    }
    /// Reads the file again after the shell's system replaced it.
    pub fn reread(&mut self, path: PathBuf) {
        self.path = Some(path.clone());
        self.open(path, None, Caret::Keep);
    }
    fn disk_checked(&mut self, now: Option<DiskStamp>, snapshot: &BufferSnapshot) -> Effect {
        if now == self.disk || self.warned == Some(now) {
            return Effect::None;
        }
        if let (Some(_), Some(path), false) = (now, self.path.clone(), self.dirty(snapshot)) {
            self.open(path, Some(self.encoding), Caret::Keep);
            return Effect::None;
        }
        self.warned = Some(now);
        let name = self.display_name();
        Effect::Notice(if now.is_some() {
            format!("{name} changed on disk; saving will ask before replacing it")
        } else {
            format!("{name} is no longer on disk; saving will recreate it")
        })
    }
    pub fn poll(&mut self, snapshot: &BufferSnapshot, client: &BufferClient) -> Effect {
        use crate::dialog_ui::Answer;
        if let Some(job) = self.job.take() {
            let automatic = matches!(job, Job::AutoSave(_));
            match job {
                Job::Save(receive) | Job::AutoSave(receive) => match receive.try_recv() {
                    Ok(Ok(saved)) => {
                        self.path = Some(saved.path);
                        self.saved_text = saved.text;
                        self.saved_format = saved.format;
                        self.disk = saved.disk;
                        self.warned = None;
                        self.save_problem = None;
                        if let Some(error) = saved.metadata_error {
                            return Effect::Notice(error);
                        }
                    }
                    Ok(Err(SaveFailure::Error(error))) => {
                        self.save_problem = Some(crate::diary_ui::SaveState::Error);
                        if automatic {
                            return Effect::Notice(format!(
                                "Помилка автозбереження: {error}; текст лишається у вкладці"
                            ));
                        }
                        self.error(&error);
                        return Effect::None;
                    }
                    Ok(Err(SaveFailure::ChangedOnDisk { snapshot, path })) => {
                        self.save_problem = Some(crate::diary_ui::SaveState::Conflict);
                        let name = self.display_name();
                        if automatic {
                            return Effect::Notice(format!("{name} changed outside Suviy; autosave skipped it. Use Save to resolve the conflict"));
                        }
                        match self
                            .dialogs
                            .request(crate::dialog_ui::Kind::ConfirmOverwrite { name })
                        {
                            Ok(ticket) => {
                                self.job = Some(Job::Conflict {
                                    ticket,
                                    snapshot,
                                    path,
                                })
                            }
                            Err(error) => self.error(&error),
                        }
                        return Effect::None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        self.job = Some(if automatic {
                            Job::AutoSave(receive)
                        } else {
                            Job::Save(receive)
                        });
                        return Effect::None;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.save_problem = Some(crate::diary_ui::SaveState::Error);
                        if automatic {
                            return Effect::Notice(
                                "Автозбереження перервано; текст лишається у вкладці".into(),
                            );
                        }
                        self.error("Збереження перервано");
                        return Effect::None;
                    }
                },
                Job::Load {
                    receive,
                    caret,
                    draft,
                } => match receive.try_recv() {
                    Ok(Ok((document, handwriting))) => {
                        return Effect::Install {
                            document,
                            handwriting,
                            caret,
                            draft,
                        }
                    }
                    Ok(Err(error)) => {
                        self.error(&error);
                        return Effect::None;
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        self.job = Some(Job::Load {
                            receive,
                            caret,
                            draft,
                        });
                        return Effect::None;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.error("Завантаження файлу перервано");
                        return Effect::None;
                    }
                },
                Job::ChooseSave {
                    ticket,
                    snapshot: written,
                } => match ticket.poll() {
                    Some(Answer::Path(path)) => {
                        self.write(written, path, true);
                        return Effect::None;
                    }
                    Some(_) => self.next = None,
                    None => {
                        self.job = Some(Job::ChooseSave {
                            ticket,
                            snapshot: written,
                        });
                        return Effect::None;
                    }
                },
                Job::ChooseOpen(ticket) => match ticket.poll() {
                    Some(Answer::Path(path)) => {
                        self.open(path, None, Caret::Start);
                        return Effect::None;
                    }
                    Some(_) => {}
                    None => {
                        self.job = Some(Job::ChooseOpen(ticket));
                        return Effect::None;
                    }
                },
                Job::Confirm { ticket, action } => match ticket.poll() {
                    Some(Answer::Save) => {
                        self.next = Some(action);
                        self.save(snapshot, false, client);
                        return Effect::None;
                    }
                    Some(Answer::Discard) => return self.proceed(action),
                    Some(_) => self.next = None,
                    None => {
                        self.job = Some(Job::Confirm { ticket, action });
                        return Effect::None;
                    }
                },
                Job::Error(ticket) => {
                    if ticket.poll().is_none() {
                        self.job = Some(Job::Error(ticket));
                        return Effect::None;
                    }
                }
                Job::Check(receive) => match receive.try_recv() {
                    Ok(now) => {
                        let effect = self.disk_checked(now.ok(), snapshot);
                        if !matches!(effect, Effect::None) || self.job.is_some() {
                            return effect;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        self.job = Some(Job::Check(receive));
                        return Effect::None;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {}
                },
                Job::Conflict {
                    ticket,
                    snapshot,
                    path,
                } => match ticket.poll() {
                    Some(Answer::Save) => {
                        self.write(snapshot, path, false);
                        return Effect::None;
                    }
                    Some(Answer::Discard) => {
                        self.open(path, Some(self.encoding), Caret::Keep);
                        return Effect::None;
                    }
                    Some(_) => self.next = None,
                    None => {
                        self.job = Some(Job::Conflict {
                            ticket,
                            snapshot,
                            path,
                        });
                        return Effect::None;
                    }
                },
            }
        }
        if let Some(action) = self.next.take() {
            return self.handle(action, snapshot, client);
        }
        Effect::None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use texted_buffer::TextBuffer;
    fn dialogs() -> crate::dialog_ui::Client {
        let (client, _) = crate::dialog_ui::channel(Arc::new(|| {}));
        client
    }
    #[test]
    fn saving_and_reopening_passes_the_matching_handwriting_through_io_workers() {
        let path = scratch_file("handwriting-worker", "мама");
        let (mut doc, loaded) = opened(&path);
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let mut buffer = TextBuffer::from_rope(loaded.content);
        buffer.insert(0, "Щ\n");
        let snapshot = buffer.create_snapshot();
        doc.write(snapshot.clone(), path.clone(), true);
        let effects = effects_until_idle(&mut doc, &snapshot, &service.client);
        assert!(effects.is_empty());
        doc.open(path.clone(), None, Caret::Start);
        let effects = effects_until_idle(&mut doc, &snapshot, &service.client);
        let [Effect::Install {
            document,
            handwriting: Some(saved),
            ..
        }] = &effects[..]
        else {
            panic!("opening must return saved handwriting");
        };
        assert_eq!(
            saved
                .restore(&document.content)
                .unwrap()
                .archive(&document.content),
            snapshot.character_ids.archive(&snapshot.content)
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test]
    fn actions_wait_for_file_work_and_its_continuation() {
        let mut doc = Documents::new(
            Rope::new(),
            None,
            false,
            LineEnding::Lf,
            Arc::new(|| {}),
            dialogs(),
        );
        assert!(doc.is_idle());
        let (_tx, rx) = mpsc::channel();
        doc.job = Some(Job::Save(rx));
        assert!(!doc.is_idle());
        doc.next = Some(Action::Close);
        doc.job = None;
        assert!(!doc.is_idle());
        doc.next = None;
        assert!(doc.is_idle());
    }
    #[test]
    fn undo_to_saved_root_is_clean_and_cursor_changes_are_not_edits() {
        let mut b = TextBuffer::from_string("original".into());
        let doc = Documents::new(
            b.create_snapshot().content,
            None,
            false,
            LineEnding::Lf,
            Arc::new(|| {}),
            dialogs(),
        );
        b.set_cursor_offset(3);
        assert!(!doc.dirty(&b.create_snapshot()));
        b.insert(3, "ї");
        assert!(doc.dirty(&b.create_snapshot()));
        assert!(b.undo());
        assert!(!doc.dirty(&b.create_snapshot()));
    }
    #[test]
    fn changing_the_save_encoding_counts_as_a_change_until_cycled_back() {
        let b = TextBuffer::from_string("їжак".into());
        let snap = b.create_snapshot();
        let mut doc = Documents::new(
            snap.content.clone(),
            Some("doc.txt".into()),
            false,
            LineEnding::Lf,
            Arc::new(|| {}),
            dialogs(),
        );
        assert_eq!(doc.format_name(), "UTF-8");
        assert!(!doc.dirty(&snap));
        let mut seen = vec![];
        for _ in 0..6 {
            doc.next_save_format();
            seen.push(doc.format_name());
            assert_eq!(doc.dirty(&snap), doc.format_name() != "UTF-8");
        }
        assert_eq!(
            seen,
            [
                "UTF-8 with BOM",
                "UTF-16 LE",
                "UTF-16 BE",
                "Windows-1251",
                "KOI8-U",
                "UTF-8"
            ]
        );
    }
    #[test]
    fn reopen_rereads_the_same_file_in_the_chosen_encoding() {
        let dir = std::env::temp_dir().join(format!("texted-reopen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("legacy.txt");
        std::fs::write(&path, [191, 230, 224, 234, 10]).unwrap(); // "їжак\n" in Windows-1251
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let snap = service.client.latest().snapshot.clone();
        let mut doc = Documents::new(
            snap.content.clone(),
            Some(path),
            false,
            LineEnding::Lf,
            Arc::new(|| {}),
            dialogs(),
        );
        assert!(matches!(
            doc.handle(Action::Reopen(TextEncoding::Koi8U), &snap, &service.client),
            Effect::None
        ));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let document = loop {
            if let Effect::Install { document, .. } = doc.poll(&snap, &service.client) {
                break document;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "reopen never finished"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!(document.encoding, TextEncoding::Koi8U);
        assert_eq!(document.content.to_string(), "©ФЮЙ\n");
        std::fs::remove_dir_all(dir).unwrap();
    }
    fn scratch_file(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("texted-disk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.txt");
        std::fs::write(&path, text).unwrap();
        path
    }
    fn snapshot_of(content: Rope) -> BufferSnapshot {
        BufferSnapshot {
            paragraphs: Default::default(),
            next_paragraph_id: 1,
            character_ids: texted_buffer::character_ids::CharacterIds::new(content.len_chars()),
            total_bytes: content.len_bytes(),
            total_lines: content.len_lines(),
            content,
            cursor_offset: 0,
            revision: 0,
        }
    }
    fn opened(path: &std::path::Path) -> (Documents, LoadedDocument) {
        let loaded = IoManager::open_file(path).unwrap();
        let mut doc = Documents::new(
            Rope::new(),
            None,
            false,
            LineEnding::Lf,
            Arc::new(|| {}),
            dialogs(),
        );
        doc.installed(&loaded);
        (doc, loaded)
    }
    /// Another program rewrites the file; the pause keeps modification times apart.
    fn rewrite(path: &std::path::Path, text: &str) {
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(path, text).unwrap();
    }
    fn effects_until_idle(
        doc: &mut Documents,
        snap: &BufferSnapshot,
        client: &BufferClient,
    ) -> Vec<Effect> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut effects = vec![];
        loop {
            match doc.poll(snap, client) {
                Effect::None if doc.is_idle() => return effects,
                Effect::None => {}
                effect => effects.push(effect),
            }
            assert!(
                std::time::Instant::now() < deadline,
                "file work never finished"
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    #[cfg(unix)]
    #[test]
    fn a_diary_save_waits_for_an_append_and_then_reports_the_conflict() {
        let dir = std::env::temp_dir().join(format!("suviy-diary-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = crate::journal::prepare(&dir, "2026-11-14").unwrap();
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let (mut doc, loaded) = opened(&path);
        let mut buffer = TextBuffer::from_rope(loaded.content);
        buffer.insert(0, "з редактора ");
        let snap = buffer.create_snapshot();
        let lock = crate::journal::lock_entry(&path).unwrap();
        let effect = doc.handle(Action::AutoSave, &snap, &service.client);
        assert!(matches!(effect, Effect::None));
        rewrite(&path, "2026-11-14\n\nз MCP\n");
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!doc.is_idle(), "the save must wait for the lock");
        drop(lock);
        let effects = effects_until_idle(&mut doc, &snap, &service.client);
        assert!(matches!(&effects[..], [Effect::Notice(_)]));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "2026-11-14\n\nз MCP\n"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_manual_save_recreates_a_file_deleted_by_another_program() {
        let path = scratch_file("recreate", "original");
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let (mut doc, loaded) = opened(&path);
        let mut buffer = TextBuffer::from_rope(loaded.content);
        buffer.insert(0, "Їжак ");
        let snap = buffer.create_snapshot();
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(
            doc.handle(Action::Save { save_as: false }, &snap, &service.client),
            Effect::None
        ));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while matches!(doc.job, Some(Job::Save(_))) {
            assert!(std::time::Instant::now() < deadline, "save never finished");
            let _ = doc.poll(&snap, &service.client);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(doc.is_idle(), "saving must not ask about a conflict");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Їжак original");
        assert!(!doc.dirty(&snap));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test]
    fn a_clean_document_changed_on_disk_is_reloaded() {
        let path = scratch_file("clean", "one\ntwo\n");
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let (mut doc, loaded) = opened(&path);
        let snap = snapshot_of(loaded.content);
        rewrite(&path, "one\ntwo\nthree\n");
        doc.check_disk();
        let effects = effects_until_idle(&mut doc, &snap, &service.client);
        assert!(
            matches!(
                &effects[..],
                [Effect::Install { document, caret: Caret::Keep, draft: false, .. }]
                    if document.content == "one\ntwo\nthree\n"
            ),
            "{} effects",
            effects.len()
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test]
    fn a_changed_document_is_kept_and_warned_about_once() {
        let path = scratch_file("dirty", "one\n");
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let (mut doc, _) = opened(&path);
        let snap = snapshot_of(Rope::from_str("one\nmine\n"));
        rewrite(&path, "one\ntheirs\n");
        doc.check_disk();
        let effects = effects_until_idle(&mut doc, &snap, &service.client);
        assert!(
            matches!(&effects[..], [Effect::Notice(m)] if m.contains("notes.txt")),
            "{} effects",
            effects.len()
        );
        doc.check_disk();
        assert!(effects_until_idle(&mut doc, &snap, &service.client).is_empty());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test]
    fn saving_over_a_change_on_disk_asks_before_overwriting() {
        use crate::keys::{Key, ModifiersState, NamedKey};
        let path = scratch_file("conflict", "one\n");
        let service = texted_app::buffer_service::BufferService::new(|| {});
        let (client, mut ui) = crate::dialog_ui::channel(Arc::new(|| {}));
        let loaded = IoManager::open_file(&path).unwrap();
        let mut doc = Documents::new(
            Rope::new(),
            None,
            false,
            LineEnding::Lf,
            Arc::new(|| {}),
            client,
        );
        doc.installed(&loaded);
        let snap = snapshot_of(Rope::from_str("one\nmine\n"));
        rewrite(&path, "one\ntheirs\n");
        doc.handle(Action::Save { save_as: false }, &snap, &service.client);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !ui.open() {
            doc.poll(&snap, &service.client);
            ui.poll();
            assert!(
                std::time::Instant::now() < deadline,
                "saved without asking: {:?}",
                std::fs::read_to_string(&path)
            );
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(ui.title(), "Файл змінено на диску");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntheirs\n");
        // The first button overwrites with the editor's version.
        ui.key(&crate::input::KeyInput {
            physical: crate::keys::PhysicalKey::Unidentified,
            logical: &Key::Named(NamedKey::Enter),
            text: None,
            modifiers: ModifiersState::empty(),
        });
        effects_until_idle(&mut doc, &snap, &service.client);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\nmine\n");
        assert!(!doc.dirty(&snap));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test]
    fn saving_old_snapshot_does_not_clean_newer_edits() {
        let mut b = TextBuffer::new();
        b.insert(0, "first");
        let written = b.create_snapshot().content;
        b.insert(5, "second");
        let doc = Documents::new(
            written,
            Some("file.txt".into()),
            false,
            LineEnding::Lf,
            Arc::new(|| {}),
            dialogs(),
        );
        assert!(doc.dirty(&b.create_snapshot()));
    }
}
