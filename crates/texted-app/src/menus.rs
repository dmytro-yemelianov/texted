//! Native menu adapter. All document actions return through the same typed intent path as keys.
use texted_app::{
    commands::{DeleteUnit, EditorCommand},
    input::{FileIntent, Intent},
};
/// What takes the styles away.
pub(crate) const CLEAR: &str = "Очистити форматування";
/// What the styles of `suviy_hand::signs::Style::ALL` are called, in the same order. The
/// editor does not lift words above the line, so the last has no command.
pub(crate) const SIGNS: [&str; 10] = [
    "Підкреслити",
    "Підкреслити двічі",
    "Підкреслити хвилею",
    "Закреслити",
    "Вичоркати",
    "Забити хрестами",
    "Обвести",
    "Узяти в рамку",
    "Написати з натиском",
    "Вписати над рядком",
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    New,
    Typewriter,
    EditorRender,
    DiaryToday,
    DiaryBrowse,
    DiaryPrevious,
    DiaryNext,
    Open,
    Save,
    SaveAs,
    Close,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Block,
    DuplicateLines,
    MoveLineUp,
    MoveLineDown,
    TrimTrailingSpaces,
    /// A style by its place in [`SIGNS`].
    Sign(usize),
    ClearSigns,
    GoToLine,
    Find,
    Replace,
    Next,
    Previous,
    Style,
    DocumentInfo,
    PagePreview,
    OpenPublicationProject,
    SavePublicationProjectAs,
    ExportPdf,
    ExportHandwriting,
    Print,
    ZoomIn,
    ZoomOut,
    ResetSize,
    Wrap,
    Lines,
    Diagnostics,
    Commands,
    PreviousTab,
    NextTab,
}
impl MenuCommand {
    pub fn intent(self) -> Intent {
        use MenuCommand::*;
        match self {
            New => Intent::File(FileIntent::New),
            Typewriter => Intent::ToggleTypewriter,
            EditorRender => Intent::ToggleEditorRender,
            DiaryToday | DiaryBrowse => Intent::Diary {
                browse: self == DiaryBrowse,
            },
            DiaryPrevious | DiaryNext => Intent::DiaryStep {
                forward: self == DiaryNext,
            },
            Open => Intent::File(FileIntent::Open),
            Save | SaveAs => Intent::File(FileIntent::Save {
                as_new: self == SaveAs,
            }),
            Close => Intent::File(FileIntent::Close),
            Quit => Intent::File(FileIntent::Quit),
            Undo => Intent::Edit(EditorCommand::Undo),
            Redo => Intent::Edit(EditorCommand::Redo),
            Cut | Copy => Intent::Copy { cut: self == Cut },
            Paste => Intent::Paste,
            Delete => Intent::Edit(EditorCommand::Delete {
                backward: false,
                unit: DeleteUnit::Character,
            }),
            SelectAll => Intent::Edit(EditorCommand::SelectAll),
            Block => Intent::Edit(EditorCommand::ToggleBlock),
            DuplicateLines => Intent::Edit(EditorCommand::DuplicateLines),
            MoveLineUp | MoveLineDown => Intent::Edit(EditorCommand::MoveLines {
                up: self == MoveLineUp,
            }),
            TrimTrailingSpaces => Intent::Edit(EditorCommand::TrimTrailingWhitespace),
            ClearSigns => Intent::Edit(EditorCommand::ClearSigns),
            Sign(style) => Intent::Edit(EditorCommand::Sign(style)),
            GoToLine => Intent::GoToLine,
            Find => Intent::Find,
            Replace => Intent::Replace,
            Next | Previous => Intent::NextMatch {
                forward: self == Next,
            },
            Style => Intent::ToggleAppearance,
            DocumentInfo => Intent::DocumentInfo,
            PagePreview => Intent::TogglePagePreview,
            OpenPublicationProject => Intent::PublicationProject { save_as: false },
            SavePublicationProjectAs => Intent::PublicationProject { save_as: true },
            ExportPdf => Intent::ExportPdf,
            ExportHandwriting => Intent::ExportHandwriting,
            Print => Intent::Print,
            ZoomIn | ZoomOut => Intent::Zoom(if self == ZoomIn { 1 } else { -1 }),
            ResetSize => Intent::ResetFontSize,
            Wrap => Intent::ToggleWrap,
            Lines => Intent::ToggleLineNumbers,
            Diagnostics => Intent::ToggleDiagnostics,
            Commands => Intent::ToggleCommands,
            PreviousTab | NextTab => Intent::NextTab {
                forward: self == NextTab,
            },
        }
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MenuState {
    pub editor_vector: bool,
    pub editable: bool,
    pub typewriter: bool,
    pub style_available: bool,
    pub page_available: bool,
    pub page_preview: bool,
    pub publication_busy: bool,
    pub clipboard_available: bool,
    pub selected: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub has_query: bool,
    pub wrap: bool,
    pub lines: bool,
    pub diagnostics: bool,
    pub block: bool,
    pub commands: bool,
    /// The styles at the caret, a bit for each, and whether there is one to clear.
    pub styles: (u16, bool),
}
impl MenuState {
    pub fn enabled(self, command: MenuCommand) -> bool {
        use MenuCommand::*;
        match command {
            New | Open | Save | SaveAs | Close | Quit | DocumentInfo | DiaryToday | DiaryBrowse
            | DiaryPrevious | DiaryNext | Typewriter => true, // FileFlow owns lifecycle barriers.
            OpenPublicationProject => self.page_available,
            SavePublicationProjectAs => self.page_available && self.editable,
            ExportPdf | ExportHandwriting => {
                self.page_available
                    && !self.publication_busy
                    && (self.editable || self.page_preview)
            }
            Print => {
                self.page_available
                    && !self.publication_busy
                    && (self.editable || self.page_preview)
                    && cfg!(target_os = "macos")
            }
            Style | ZoomIn | ZoomOut | ResetSize | EditorRender => self.style_available,
            PagePreview => self.page_available,
            Undo => self.editable && self.can_undo,
            Redo => self.editable && self.can_redo,
            Cut | Copy => self.editable && self.clipboard_available && self.selected,
            Delete => self.editable && self.selected,
            ClearSigns => self.editable && self.styles.1,
            Paste => self.editable && self.clipboard_available,
            Next | Previous => self.editable && self.has_query,
            _ => self.editable,
        }
    }
    fn checked(self, command: MenuCommand) -> Option<bool> {
        match command {
            MenuCommand::EditorRender => Some(self.editor_vector),
            MenuCommand::Typewriter => Some(self.typewriter),
            MenuCommand::PagePreview => Some(self.page_preview),
            MenuCommand::Wrap => Some(self.wrap),
            MenuCommand::Lines => Some(self.lines),
            MenuCommand::Diagnostics => Some(self.diagnostics),
            MenuCommand::Block => Some(self.block),
            MenuCommand::Commands => Some(self.commands),
            MenuCommand::Sign(style) => Some(self.styles.0 & 1 << style != 0),
            _ => None,
        }
    }
}
#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::AppEvent;
    use muda::{
        accelerator::{Accelerator, Code, Modifiers},
        AboutMetadata, CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, MenuItemKind,
        PredefinedMenuItem, Submenu,
    };
    use winit::event_loop::EventLoopProxy;
    pub(crate) struct NativeMenus {
        _bar: Menu,
        items: Vec<(MenuCommand, MenuItemKind)>,
        state: Option<MenuState>,
    }
    fn native(item: &MenuItemKind) -> &dyn IsMenuItem {
        match item {
            MenuItemKind::MenuItem(item) => item,
            MenuItemKind::Check(item) => item,
            _ => unreachable!("only editor actions are stored"),
        }
    }
    impl NativeMenus {
        pub fn new(proxy: EventLoopProxy<AppEvent>) -> Result<Self, String> {
            let bar = Menu::new();
            let mut items = Vec::new();
            let app = Submenu::new("Suviy", true);
            let file = Submenu::new("Файл", true);
            let edit = Submenu::new("Змінити", true);
            let hand = Submenu::new("Від руки", true);
            let search = Submenu::new("Пошук", true);
            let view = Submenu::new("Вигляд", true);
            let window = Submenu::new("Вікно", true);
            let sep = PredefinedMenuItem::separator;
            app.append(&PredefinedMenuItem::about(
                Some("Про Сувій"),
                Some(AboutMetadata {
                    name: Some("Suviy".into()),
                    version: Some(env!("CARGO_PKG_VERSION").into()),
                    ..Default::default()
                }),
            ))
            .map_err(|e| e.to_string())?;
            // IDs and shortcuts are registered once; shared items synchronize both menu surfaces.
            let mut add = |menu: &Submenu,
                           command,
                           label,
                           shortcut: Option<(Modifiers, Code)>|
             -> Result<MenuItemKind, String> {
                let accelerator = shortcut.map(|(mods, code)| Accelerator::new(Some(mods), code));
                let item = if MenuState::default().checked(command).is_some() {
                    CheckMenuItem::new(label, false, false, accelerator).kind()
                } else {
                    MenuItem::new(label, false, accelerator).kind()
                };
                menu.append(native(&item)).map_err(|e| e.to_string())?;
                items.push((command, item.clone()));
                Ok(item)
            };
            use MenuCommand::*;
            let cmd = Modifiers::SUPER;
            let shift = cmd | Modifiers::SHIFT;
            let style = add(&app, Style, "Оформлення…", Some((cmd, Code::Comma)))?;
            app.append_items(&[
                &sep(),
                &PredefinedMenuItem::services(Some("Служби")),
                &sep(),
                &PredefinedMenuItem::hide(Some("Сховати Сувій")),
                &PredefinedMenuItem::hide_others(Some("Сховати інші")),
                &PredefinedMenuItem::show_all(Some("Показати всі")),
                &sep(),
            ])
            .map_err(|e| e.to_string())?;
            add(&app, Quit, "Вийти зі Сувою", Some((cmd, Code::KeyQ)))?;
            add(&file, New, "Новий", Some((cmd, Code::KeyN)))?;
            add(&file, Open, "Відкрити…", Some((cmd, Code::KeyO)))?;
            add(
                &file,
                DiaryToday,
                "Сьогоднішній запис",
                Some((Modifiers::empty(), Code::F12)),
            )?;
            add(
                &file,
                DiaryBrowse,
                "Переглянути щоденник…",
                Some((Modifiers::SHIFT, Code::F12)),
            )?;
            add(
                &file,
                DiaryPrevious,
                "Попередній запис",
                Some((Modifiers::CONTROL | Modifiers::SHIFT, Code::F7)),
            )?;
            add(
                &file,
                DiaryNext,
                "Наступний запис",
                Some((Modifiers::CONTROL | Modifiers::SHIFT, Code::F8)),
            )?;
            file.append(&sep()).map_err(|e| e.to_string())?;
            add(&file, Save, "Зберегти", Some((cmd, Code::KeyS)))?;
            add(&file, SaveAs, "Зберегти як…", Some((shift, Code::KeyS)))?;
            add(
                &file,
                OpenPublicationProject,
                "Відкрити проєкт видання…",
                None,
            )?;
            add(
                &file,
                SavePublicationProjectAs,
                "Зберегти проєкт видання як…",
                None,
            )?;
            add(&file, ExportPdf, "Експортувати PDF…", None)?;
            add(&file, ExportHandwriting, "Зберегти рукопис як PDF…", None)?;
            add(&file, Print, "Друкувати…", Some((cmd, Code::KeyP)))?;
            file.append(&sep()).map_err(|e| e.to_string())?;
            add(&file, Close, "Закрити", Some((cmd, Code::KeyW)))?;
            add(&edit, Undo, "Скасувати", Some((cmd, Code::KeyZ)))?;
            add(&edit, Redo, "Повторити", Some((shift, Code::KeyZ)))?;
            edit.append(&sep()).map_err(|e| e.to_string())?;
            for (command, label, code) in [
                (Cut, "Вирізати", Code::KeyX),
                (Copy, "Копіювати", Code::KeyC),
                (Paste, "Вставити", Code::KeyV),
            ] {
                add(&edit, command, label, Some((cmd, code)))?;
            }
            add(&edit, Delete, "Видалити виділене", None)?;
            edit.append(&sep()).map_err(|e| e.to_string())?;
            add(&edit, SelectAll, "Виділити все", Some((cmd, Code::KeyA)))?;
            add(
                &edit,
                Block,
                "Прямокутне виділення",
                Some((cmd, Code::KeyB)),
            )?;
            edit.append(&sep()).map_err(|e| e.to_string())?;
            add(
                &edit,
                DuplicateLines,
                "Дублювати рядок",
                Some((shift, Code::KeyD)),
            )?;
            let option = cmd | Modifiers::ALT;
            add(
                &edit,
                MoveLineUp,
                "Перемістити рядок угору",
                Some((option, Code::ArrowUp)),
            )?;
            add(
                &edit,
                MoveLineDown,
                "Перемістити рядок униз",
                Some((option, Code::ArrowDown)),
            )?;
            add(&edit, TrimTrailingSpaces, "Прибрати кінцеві пробіли", None)?;
            edit.append(&sep()).map_err(|e| e.to_string())?;
            edit.append(&hand).map_err(|e| e.to_string())?;
            for (style, label) in SIGNS.into_iter().enumerate() {
                let shortcut = match style {
                    0 => Some((cmd, Code::KeyU)),
                    3 => Some((shift, Code::KeyX)),
                    _ => None,
                };
                add(&hand, Sign(style), label, shortcut)?;
            }
            hand.append(&sep()).map_err(|e| e.to_string())?;
            add(&hand, ClearSigns, CLEAR, Some((cmd, Code::Backslash)))?;
            add(&search, Find, "Знайти…", Some((cmd, Code::KeyF)))?;
            add(&search, Replace, "Замінити…", Some((cmd, Code::KeyR)))?;
            add(
                &search,
                GoToLine,
                "Перейти до рядка…",
                Some((cmd, Code::KeyJ)),
            )?;
            search.append(&sep()).map_err(|e| e.to_string())?;
            add(&search, Next, "Знайти наступне", Some((cmd, Code::KeyG)))?;
            add(
                &search,
                Previous,
                "Знайти попереднє",
                Some((shift, Code::KeyG)),
            )?;
            // Style also appears in View and at the end of the editor context menu.
            view.append(native(&style)).map_err(|e| e.to_string())?;
            add(
                &view,
                EditorRender,
                "Піксельний / векторний текст",
                Some((Modifiers::SHIFT, Code::F7)),
            )?;
            add(
                &view,
                Typewriter,
                "Друкарська машинка",
                Some((Modifiers::SHIFT, Code::F6)),
            )?;
            add(
                &view,
                PagePreview,
                "Перегляд друку A4",
                Some((Modifiers::empty(), Code::F8)),
            )?;
            add(
                &view,
                DocumentInfo,
                "Відомості про документ…",
                Some((shift, Code::KeyI)),
            )?;
            add(&view, ZoomIn, "Збільшити шрифт", Some((cmd, Code::Equal)))?;
            add(&view, ZoomOut, "Зменшити шрифт", Some((cmd, Code::Minus)))?;
            add(
                &view,
                ResetSize,
                "Скинути розмір шрифту",
                Some((cmd, Code::Digit0)),
            )?;
            view.append(&sep()).map_err(|e| e.to_string())?;
            add(
                &view,
                Wrap,
                "Перенесення рядків",
                Some((Modifiers::ALT, Code::KeyZ)),
            )?;
            add(&view, Lines, "Номери рядків", Some((cmd, Code::KeyL)))?;
            add(&view, Diagnostics, "Діагностика", None)?;
            add(
                &view,
                Commands,
                "Панель команд",
                Some((Modifiers::empty(), Code::F1)),
            )?;
            add(
                &window,
                PreviousTab,
                "Попередня вкладка",
                Some((shift, Code::BracketLeft)),
            )?;
            add(
                &window,
                NextTab,
                "Наступна вкладка",
                Some((shift, Code::BracketRight)),
            )?;
            window
                .append_items(&[
                    &PredefinedMenuItem::minimize(Some("Згорнути")),
                    &PredefinedMenuItem::maximize(Some("Масштаб")),
                    &PredefinedMenuItem::fullscreen(Some("На весь екран")),
                    &sep(),
                    &PredefinedMenuItem::bring_all_to_front(Some("Усі вікна наперед")),
                ])
                .map_err(|e| e.to_string())?;
            bar.append_items(&[&app, &file, &edit, &search, &view, &window])
                .map_err(|e| e.to_string())?;
            let commands: Vec<_> = items
                .iter()
                .map(|(command, item)| (item.id().clone(), *command))
                .collect();
            let proxy = std::sync::Mutex::new(proxy);
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                if let Some((_, command)) = commands.iter().find(|(id, _)| *id == event.id) {
                    let _ = proxy
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .send_event(AppEvent::Menu(*command));
                }
            }));
            bar.init_for_nsapp();
            window.set_as_windows_menu_for_nsapp();
            Ok(Self {
                _bar: bar,
                items,
                state: None,
            })
        }
        pub fn update(&mut self, state: MenuState) {
            if self.state == Some(state) {
                return;
            }
            for (command, item) in &self.items {
                let enabled = state.enabled(*command);
                match item {
                    MenuItemKind::MenuItem(item) => item.set_enabled(enabled),
                    MenuItemKind::Check(item) => {
                        item.set_enabled(enabled);
                        item.set_checked(state.checked(*command).unwrap_or(false));
                    }
                    _ => unreachable!("only editor actions are stored"),
                }
            }
            self.state = Some(state);
        }
        pub fn invalidate(&mut self) {
            // Native check items toggle before the queued intent is validated.
            self.state = None;
        }
    }
}
#[cfg(target_os = "macos")]
pub(crate) use mac::NativeMenus;
#[cfg(not(target_os = "macos"))]
pub(crate) struct NativeMenus;
#[cfg(not(target_os = "macos"))]
impl NativeMenus {
    pub fn update(&mut self, _: MenuState) {}
    pub fn invalidate(&mut self) {}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publication_actions_work_in_preview_and_disable_during_export() {
        let mut state = MenuState {
            page_available: true,
            page_preview: true,
            ..Default::default()
        };
        assert!(state.enabled(MenuCommand::ExportPdf));
        assert_eq!(state.enabled(MenuCommand::Print), cfg!(target_os = "macos"));
        state.publication_busy = true;
        assert!(!state.enabled(MenuCommand::ExportPdf));
        assert!(!state.enabled(MenuCommand::Print));
    }
    #[test]
    fn unavailable_actions_cannot_mutate_documents_but_lifecycle_keeps_its_barriers() {
        let locked = MenuState::default();
        for command in [
            MenuCommand::Undo,
            MenuCommand::Cut,
            MenuCommand::Paste,
            MenuCommand::Style,
        ] {
            assert!(!locked.enabled(command));
        }
        assert!(locked.enabled(MenuCommand::Save));
        let mut state = MenuState {
            editable: true,
            clipboard_available: true,
            ..locked
        };
        assert!(state.enabled(MenuCommand::Paste));
        assert!(!state.enabled(MenuCommand::Copy));
        assert!(!state.enabled(MenuCommand::Undo));
        state.selected = true;
        state.can_undo = true;
        assert!(state.enabled(MenuCommand::Copy));
        assert!(state.enabled(MenuCommand::Undo));
        state.clipboard_available = false;
        assert!(!state.enabled(MenuCommand::Cut));
        assert!(!state.enabled(MenuCommand::Paste));
    }
    #[test]
    fn every_style_has_its_name() {
        use suviy_hand::signs::Style;
        let named = |name| Style::ALL.iter().position(|s| s.1 == name).unwrap();
        assert_eq!(SIGNS.len(), Style::ALL.len());
        assert_eq!(SIGNS[named("insert")], "Вписати над рядком");
        assert_eq!(SIGNS[named("underline")], "Підкреслити");
        assert_eq!(SIGNS[named("strike")], "Закреслити");
        assert_eq!(SIGNS[named("scribble")], "Вичоркати");
        assert_eq!(SIGNS[named("press")], "Написати з натиском");
    }
}
