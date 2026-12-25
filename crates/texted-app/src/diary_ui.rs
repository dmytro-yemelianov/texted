//! Diary browser/controller: bounded async discovery, shared hit geometry and no document edits.
mod view;
mod worker;
use crate::{
    appearance::Palette,
    appearance_ui::Rect,
    graphics::{draw_box, draw_rect, DrawList, FontEngine},
    input::KeyInput,
    journal::{self, Direction, Entry, SearchHit},
};
use crate::{
    buffer_service::EditContext,
    clipboard::{Clipboard, ClipboardAction, ClipboardPayload, SystemClipboard},
    commands::EditorCommand,
    editing::EditorModel,
    input::{Intent, SearchContext},
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
};
use view::Layout;
pub(crate) use view::{bar_action, bar_height, paint_bar, SaveState};
use winit::keyboard::{Key, NamedKey};
use worker::Worker;
#[derive(Clone, Debug)]
pub(crate) enum Action {
    None,
    Redraw,
    Replace,
    Today,
    Open {
        entry: Entry,
        hit: Option<Box<SearchHit>>,
    },
    Previous,
    Next,
    Browse,
    Save,
    SaveAs,
    Reload,
    Notice(String),
}
#[derive(Clone, Debug)]
struct Row {
    entry: Entry,
    hit: Option<SearchHit>,
}
pub(crate) struct Target {
    pub id: u64,
    pub query: Option<String>,
}
impl From<u64> for Target {
    fn from(id: u64) -> Self {
        Self { id, query: None }
    }
}
enum Work {
    List {
        query: String,
        before: Option<String>,
        append: bool,
    },
    Adjacent {
        day: String,
        direction: Direction,
    },
}
struct Request {
    id: u64,
    root: PathBuf,
    work: Work,
}
enum ResultSet {
    Rows {
        rows: Vec<Row>,
        next: Option<String>,
        append: bool,
        skipped: usize,
    },
    Adjacent(Option<Entry>),
}
struct Reply {
    id: u64,
    result: Result<ResultSet, String>,
}
pub(crate) struct Browser {
    pub open: bool,
    worker: Worker,
    rows: Vec<Row>,
    query: String,
    field: EditorModel,
    clipboard: Clipboard,
    serial: u64,
    selected: usize,
    focus: usize,
    scroll: usize,
    /// Wheel movement not yet worth a whole row.
    wheel: f64,
    next: Option<String>,
    busy: bool,
    error: String,
    current: Option<String>,
    root: PathBuf,
    conflict: bool,
}
impl Browser {
    pub fn new(wake: crate::Wake) -> Self {
        let signal = wake.clone();
        Self {
            open: false,
            field: EditorModel::new(ropey::Rope::new()),
            clipboard: Clipboard::new(Arc::new(SystemClipboard), move || signal()),
            serial: 0,
            worker: Worker::new(wake),
            rows: Vec::new(),
            query: String::new(),
            selected: 0,
            focus: 0,
            scroll: 0,
            wheel: 0.0,
            next: None,
            busy: false,
            error: String::new(),
            current: None,
            root: PathBuf::new(),
            conflict: false,
        }
    }
    pub fn close(&mut self) {
        self.open = false;
        self.conflict = false;
        self.busy = false;
        self.worker.cancel();
        self.clipboard.cancel();
    }
    pub fn show(&mut self, current: Option<String>) {
        self.open = true;
        self.conflict = false;
        self.current = current;
        self.query.clear();
        self.field = EditorModel::new(ropey::Rope::new());
        self.serial = self.serial.wrapping_add(1);
        self.rows.clear();
        self.scroll = 0;
        self.wheel = 0.0;
        self.selected = 0;
        self.focus = 0;
        match journal::directory() {
            Ok(root) => self.root = root,
            Err(error) => {
                self.error = error;
                return;
            }
        }
        self.refresh(false);
    }
    pub fn show_conflict(&mut self) {
        self.close();
        self.open = true;
        self.conflict = true;
        self.focus = 0;
    }
    fn refresh(&mut self, append: bool) {
        if self.root.as_os_str().is_empty() {
            self.error = "Тека щоденника недоступна".into();
            return;
        }
        self.error.clear();
        self.busy = true;
        if !append {
            self.selected = 0;
            self.scroll = 0;
            self.rows.clear();
            self.next = None;
        }
        self.worker.request(
            self.root.clone(),
            Work::List {
                query: self.query.clone(),
                before: if append { self.next.clone() } else { None },
                append,
            },
        );
    }
    pub fn neighbor(&mut self, day: String, direction: Direction) {
        match journal::directory() {
            Ok(root) => {
                self.busy = true;
                self.worker.request(root, Work::Adjacent { day, direction });
            }
            Err(error) => self.error = error,
        }
    }
    pub fn poll(&mut self) -> Action {
        let mut action = Action::None;
        if let Some(done) = self.clipboard.poll() {
            let (ClipboardAction::Paste { context, .. } | ClipboardAction::Copy { context, .. }) =
                done.action;
            if self.open && context == self.field_context() {
                match done.result {
                    Ok(ClipboardPayload::Pasted(text)) => {
                        self.edit_query(EditorCommand::Insert(text))
                    }
                    Ok(ClipboardPayload::Copied { cut: true }) => {
                        self.edit_query(EditorCommand::Delete {
                            backward: true,
                            unit: crate::commands::DeleteUnit::Character,
                        })
                    }
                    Err(error) => self.error = error,
                    _ => {}
                }
                action = Action::Redraw;
            }
        }

        while let Ok(reply) = self.worker.receive.try_recv() {
            if reply.id != self.worker.id.load(Ordering::Relaxed) {
                continue;
            }
            self.busy = false;
            action = Action::Redraw;
            match reply.result {
                Ok(ResultSet::Rows {
                    rows,
                    next,
                    append,
                    skipped,
                }) => {
                    if append {
                        self.rows.extend(rows);
                    } else {
                        self.rows = rows;
                        self.selected = self
                            .current
                            .as_ref()
                            .and_then(|d| self.rows.iter().position(|r| &r.entry.day == d))
                            .unwrap_or(0);
                    }
                    self.next = next;
                    self.error = if skipped > 0 {
                        format!("Пропущено недоступних або завеликих записів: {skipped}")
                    } else {
                        String::new()
                    };
                }
                Ok(ResultSet::Adjacent(Some(entry))) => action = Action::Open { entry, hit: None },
                Ok(ResultSet::Adjacent(None)) => {
                    action = Action::Notice("У цьому напрямку записів немає".into())
                }
                Err(error) => {
                    if self.open {
                        self.error = error;
                    } else {
                        action = Action::Notice(error);
                    }
                }
            }
        }
        action
    }
    fn choose(&mut self) -> Action {
        if let Some(row) = self.rows.get(self.selected).cloned() {
            self.close();
            Action::Open {
                entry: row.entry,
                hit: row.hit.map(Box::new),
            }
        } else {
            Action::None
        }
    }
    /// Scrolls by a possibly fractional number of rows; returns whether the selection moved.
    pub fn wheel(&mut self, rows: f64) -> bool {
        if rows == 0.0 || !rows.is_finite() {
            return false;
        }
        if self.wheel * rows < 0.0 {
            self.wheel = 0.0;
        }
        self.wheel += rows;
        let whole = self.wheel.trunc();
        self.wheel -= whole;
        if whole != 0.0 {
            self.navigate(whole as isize);
        }
        whole != 0.0
    }
    pub fn navigate(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        if delta > 0 && self.selected + 1 >= self.rows.len() && self.next.is_some() && !self.busy {
            self.refresh(true);
            return;
        }
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.rows.len() - 1);
    }
    pub fn key(&mut self, input: &KeyInput<'_>) -> Action {
        if *input.logical == Key::Named(NamedKey::Tab) {
            self.focus = if input.modifiers.shift_key() {
                self.focus + if self.conflict { 2 } else { 3 }
            } else {
                self.focus + 1
            } % if self.conflict { 3 } else { 4 };
            return Action::Redraw;
        }
        if self.conflict {
            return match input.logical {
                Key::Named(NamedKey::Escape) => {
                    self.close();
                    Action::Redraw
                }
                Key::Named(NamedKey::ArrowLeft) => {
                    self.focus = (self.focus + 2) % 3;
                    Action::Redraw
                }
                Key::Named(NamedKey::ArrowRight) => {
                    self.focus = (self.focus + 1) % 3;
                    Action::Redraw
                }
                Key::Named(NamedKey::Enter) => {
                    let action = match self.focus {
                        0 => Action::SaveAs,
                        1 => Action::Replace,
                        _ => Action::Reload,
                    };
                    self.close();
                    action
                }
                _ => Action::None,
            };
        }
        match input.logical {
            Key::Named(NamedKey::Escape) => {
                self.close();
            }
            Key::Named(NamedKey::Enter) => match self.focus {
                0 => return self.choose(),
                1 => return Action::Today,
                2 => self.refresh(false),
                _ => {
                    if self.next.is_some() && !self.busy {
                        self.refresh(true);
                    }
                }
            },
            Key::Named(NamedKey::F5) => self.refresh(false),
            Key::Named(NamedKey::ArrowUp) => {
                self.focus = 0;
                self.navigate(-1);
            }
            Key::Named(NamedKey::ArrowDown) => {
                self.focus = 0;
                self.navigate(1);
            }
            Key::Named(NamedKey::PageUp) => self.navigate(-8),
            Key::Named(NamedKey::PageDown) => self.navigate(8),
            Key::Named(NamedKey::F12) if !input.modifiers.shift_key() => return Action::Today,
            Key::Named(NamedKey::F12) => self.close(),
            _ => {
                if let Some(intent) = crate::input::decode(input, SearchContext::default()) {
                    self.focus = 0;
                    self.field_intent(intent);
                }
            }
        }
        Action::Redraw
    }
    fn field_context(&self) -> EditContext {
        let snap = self.field.buffer.create_snapshot();
        EditContext {
            document: self.serial,
            revision: snap.revision,
            cursor: snap.cursor_offset,
            selection: self.field.selection,
        }
    }
    fn edit_query(&mut self, command: EditorCommand) {
        let command = if let EditorCommand::Insert(text) = command {
            if text.chars().any(char::is_control) {
                self.error = "Пошук приймає один рядок".into();
                return;
            }
            let snap = self.field.buffer.create_snapshot();
            let (a, b) = self.field.selection.offsets(&snap);
            let selected = snap.content.byte_to_char(b) - snap.content.byte_to_char(a);
            let room = 256usize.saturating_sub(snap.content.len_chars() - selected);
            EditorCommand::Insert(text.chars().take(room).collect())
        } else {
            command
        };
        if let Err(error) = self.field.apply(command) {
            self.error = error;
            return;
        }
        let query = self.field.buffer.create_snapshot().content.to_string();
        if query != self.query {
            self.query = query;
            self.refresh(false);
        }
    }
    pub fn field_intent(&mut self, intent: Intent) {
        match intent {
            Intent::Copy { cut } => {
                let action = ClipboardAction::Copy {
                    context: self.field_context(),
                    cut,
                };
                if let Err(error) = self
                    .clipboard
                    .start(action, self.field.buffer.create_snapshot())
                {
                    self.error = error;
                }
            }
            Intent::Paste => {
                let action = ClipboardAction::Paste {
                    context: self.field_context(),
                    field: None,
                };
                if let Err(error) = self
                    .clipboard
                    .start(action, self.field.buffer.create_snapshot())
                {
                    self.error = error;
                }
            }
            Intent::Edit(command) => self.edit_query(command),
            _ => {}
        }
    }
    pub fn insert(&mut self, text: String) {
        self.edit_query(EditorCommand::Insert(text));
    }
    pub fn click(&mut self, size: (usize, usize), compact: bool, x: f32, y: f32) -> Action {
        let l = Layout::new(size, compact);
        if l.close.contains(x, y) {
            self.close();
            return Action::None;
        }
        for (i, r) in l.buttons.iter().enumerate() {
            if r.contains(x, y) {
                return if self.conflict {
                    self.close();
                    match i {
                        0 => Action::SaveAs,
                        1 => Action::Replace,
                        2 => Action::Reload,
                        _ => Action::None,
                    }
                } else {
                    match i {
                        0 => Action::Today,
                        1 => {
                            self.refresh(false);
                            Action::None
                        }
                        2 => {
                            if self.next.is_some() && !self.busy {
                                self.refresh(true);
                            }
                            Action::None
                        }
                        _ => Action::None,
                    }
                };
            }
        }
        if !self.conflict && l.query.contains(x, y) {
            let snap = self.field.buffer.create_snapshot();
            let col = snap.content.byte_to_char(snap.cursor_offset);
            let chars = (l.query.w.saturating_sub(12) / 8).max(1);
            let first = col.saturating_sub(chars - 1);
            let next = (first + ((x - l.query.x as f32 - 6.).max(0.) / 8.).round() as usize)
                .min(snap.content.len_chars());
            self.focus = 0;
            self.edit_query(EditorCommand::Pointer {
                line: 0,
                col: next,
                kind: crate::commands::PointerKind::Character,
                extend: false,
                block: false,
            });
            return Action::Redraw;
        }
        if !self.conflict && l.list.contains(x, y) {
            let index = self.scroll + (y as usize - l.list.y) / l.row;
            if index < self.rows.len() {
                self.selected = index;
                return self.choose();
            }
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latest_query_wins_and_open_retains_the_literal_query() {
        let root = std::env::temp_dir().join(format!("suviy-browser-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for day in ["2026-11-14", "2026-11-12"] {
            std::fs::write(root.join(format!("{day}.txt")), "Їжак і Обрій").unwrap();
        }
        let mut browser = Browser::new(Arc::new(|| {}));
        browser.open = true;
        browser.root = root.clone();
        browser.refresh(false);
        for text in ["none", "Їжак", "обрій"] {
            browser.field = EditorModel::new(ropey::Rope::new());
            browser.query.clear();
            browser.insert(text.into());
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while browser.busy {
            browser.poll();
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(browser.rows.len(), 2);
        assert!(browser
            .rows
            .iter()
            .all(|r| r.hit.as_ref().unwrap().query == "обрій"));
        assert_eq!(browser.rows[0].entry.day, "2026-11-14");
        let snapshot = browser.field.buffer.create_snapshot();
        assert_eq!(snapshot.content.to_string(), "обрій");
        browser.field_intent(Intent::Edit(EditorCommand::SelectAll));
        browser.insert("Їжак".into());
        assert_eq!(browser.query, "Їжак");
        while browser.busy {
            browser.poll();
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        match browser.choose() {
            Action::Open {
                entry,
                hit: Some(hit),
            } => {
                assert_eq!(entry.day, "2026-11-14");
                assert_eq!(hit.query, "Їжак");
            }
            _ => panic!("Expected a source-bound search result"),
        }
        assert!(!browser.open);
        browser.show_conflict();
        let enter = Key::Named(NamedKey::Enter);
        let action = browser.key(&KeyInput {
            logical: &enter,
            physical: winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Enter),
            text: None,
            modifiers: Default::default(),
        });
        assert!(matches!(action, Action::SaveAs));
        assert!(!browser.open);
        drop(browser);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn small_wheel_deltas_add_up_to_rows() {
        let root = std::env::temp_dir().join(format!("suviy-wheel-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for day in 10..20 {
            std::fs::write(root.join(format!("2026-11-{day}.txt")), "запис").unwrap();
        }
        let mut browser = Browser::new(Arc::new(|| {}));
        browser.open = true;
        browser.root = root.clone();
        browser.refresh(false);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while browser.busy {
            browser.poll();
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(browser.rows.len(), 10);
        let moved = (0..10).filter(|_| browser.wheel(0.25)).count();
        assert_eq!((browser.selected, moved), (2, 2));
        // Turning back starts afresh instead of paying off the leftover.
        assert!(browser.wheel(-1.0));
        assert_eq!(browser.selected, 1);
        assert!(browser.wheel(3.0));
        assert_eq!(browser.selected, 4);
        std::fs::remove_dir_all(root).unwrap();
    }
}
