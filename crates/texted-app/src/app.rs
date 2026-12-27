//! Native shell: routes events to controllers and paints immutable published state.
mod touch;
use crate::{
    appearance_ui::AppearanceUi,
    context_menu::{self, ContextRequest, ContextStep},
    documents::Action,
    editor_view::{self, ViewModel},
    events::{ElementState, Event, KeyEvent, WheelDelta, WindowEvent},
    gpu,
    graphics::{DrawList, FontEngine},
    keys::ModifiersState,
    menus::{MenuCommand, MenuState, NativeMenus},
    mouse::Mouse,
    search_ui::{self, BarHit},
    surface::{Host, Renderer as RenderBackend},
    transfers::submit,
    AppEvent,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use texted_app::{
    appearance::{Appearance, FontFamily, Typography},
    buffer_service::Command,
    commands::EditorCommand,
    framebuffer::ScreenMapping,
    input::{self, Intent, KeyInput, SearchContext},
    lace::{
        layer,
        service::{DocumentKey, FaceId, FaceKey, LaceService},
        vectorize::FaceMetrics,
    },
    preferences::{self, Preferences},
    search::SearchBarMode,
};
pub(crate) struct Shell {
    pub host: Arc<Host>,
    pub renderer: RenderBackend,
    pub menus: Option<NativeMenus>,
    pub wake: crate::Wake,
    pub preferences: Option<std::path::PathBuf>,
}
pub struct App {
    session: crate::session::Session,
    wake: crate::Wake,
    dialogs: crate::dialog_ui::DialogUi,
    dialog_client: crate::dialog_ui::Client,
    project: crate::publication_project::Controller,
    output: crate::publication_output::Controller,
    styles: crate::publication_style_ui::Controller,
    diary: Option<std::sync::mpsc::Receiver<Result<(std::path::PathBuf, bool), String>>>,
    diary_seek_end: Option<crate::diary_ui::Target>,
    diary_browser: crate::diary_ui::Browser,
    diary_retry: Option<Box<crate::diary_ui::Action>>,
    // The active slot is None because its complete state is owned by `session`.
    tabs: Vec<Option<crate::session::Session>>,
    active: usize,
    next_tab_id: u64,
    tab_first: usize,
    commands: bool,
    /// The system draws the controls and the text is only read; see `embedded.rs`.
    reading: bool,
    /// Whether the signs of styles show around the caret. A page only read hides them all.
    editing: bool,
    /// The text whose bytes the shell is writing to the file.
    writing: Option<texted_buffer::BufferSnapshot>,
    pending_open: std::collections::VecDeque<Action>,
    closing: bool,
    quitting: bool,
    /// Keeps tabs and unsaved text between runs; `None` means quitting asks to save.
    store: Option<crate::session_persistence::SessionPersistence>,
    /// Quit is waiting for file work to settle before keeping the session.
    hot_exit: bool,
    /// The restored session's active tab, selected once every tab has loaded.
    restore_active: Option<usize>,
    renderer: RenderBackend,
    failed: bool,
    render_failure: Option<String>,
    font: FontEngine,
    ui_font: FontEngine,
    /// The handwriting faces last seen, each with its reading.
    hands: Vec<(crate::appearance::VectorFontFamily, u64)>,
    /// What became of a saved face, and until when to show it over the text.
    hand_note: Option<(String, Instant)>,
    appearance: AppearanceUi,
    preferences: Option<Preferences>,
    draws: DrawList,
    mouse: Mouse,
    modifiers: ModifiersState,
    hud: bool,
    menus: Option<NativeMenus>,
    context: Option<ContextRequest>,
    popup: Option<context_menu::Popup>,
    display: ScreenMapping,
    pointer_physical: (f32, f32),
    panel_help: crate::status_ui::PanelHelp,
    stats: texted_app::document_stats::DocumentStats,
    lace: LaceService,
    vector_lace: crate::vector_lace::Layer,
    ornaments: crate::lace::ornaments::Ornaments,
    /// The editor face lace was last measured on, and what the measurement said.
    lace_face: Option<(FaceId, Result<FaceMetrics, String>)>,
    pointer_inside: bool,
    focused: bool,
    command_hover: Option<usize>,
    key_function: Option<usize>,
    mouse_function: Option<usize>,
    command_flash: Option<(usize, Instant)>,
    /// The effect time last drawn, which holds while unfocused, and when the next frame is due.
    effect_time: f32,
    next_effect_frame: Option<Instant>,
    /// The lace motion clock's start; flicker, growth and caret sparks run on it.
    lace_clock: Instant,
    /// When drawn lace next changes by itself, on the lace clock.
    lace_motion: Option<f64>,
    sparks: crate::lace::sparks::Sparks,
    spark_feedback: crate::typing_effects::Feedback,
    typing_pen: crate::typing_pen::Pen,
    row_ink: crate::row_ink::Service,
    typing_pace: crate::typing_pace::Pace,
    // Destroy the main-thread window last, after the renderer and document state.
    // Worker callbacks must notify `wake`, never capture this native window.
    window: Arc<Host>,
}
impl App {
    pub(crate) fn new(
        window: Arc<Host>,
        renderer: gpu::Renderer,
        initial: Vec<std::path::PathBuf>,
        menus: Option<NativeMenus>,
        wake: crate::Wake,
    ) -> Self {
        let mut app = Self::from_shell(
            Shell {
                host: window,
                renderer: RenderBackend::Native(Box::new(renderer)),
                menus,
                wake,
                preferences: preferences::default_path(),
            },
            initial,
        );
        // The session sits beside the preferences, so TEXTED_SETTINGS_PATH isolates both.
        if let Some(dir) =
            preferences::default_path().and_then(|p| p.parent().map(|d| d.join("session")))
        {
            app.keep_session(dir);
        }
        app
    }
    pub(crate) fn from_shell(shell: Shell, initial: Vec<std::path::PathBuf>) -> Self {
        let Shell {
            host: window,
            renderer,
            menus,
            wake,
            preferences: path,
        } = shell;
        let (dialog_client, dialogs) = crate::dialog_ui::channel(wake.clone());
        let mut session = crate::session::Session::new(wake.clone(), 1, dialog_client.clone());
        let mut initial = initial.into_iter();
        if let Some(path) = initial.next() {
            let _ = session.files.enqueue(Action::OpenPath(path));
        }
        let pending_open = initial.map(Action::OpenPath).collect();
        let (mut settings, warning) = match path.as_deref().map(preferences::load) {
            Some(Ok(settings)) => (settings, None),
            Some(Err(error)) => (
                Appearance::default(),
                Some(format!(
                    "Не вдалося завантажити оформлення: {error}. Зміни діятимуть у цьому сеансі."
                )),
            ),
            None => (Appearance::default(), None),
        };
        if window.is_cells() {
            settings.framebuffer = texted_app::framebuffer::Framebuffer::Native;
            settings.editor_render = crate::appearance::EditorRender::Pixel;
            settings.typography = Typography::default();
            settings.pixel_typography = Typography::default();
        }
        let mut appearance = AppearanceUi::new(settings);
        appearance.set_cell_backend(window.is_cells());
        appearance.set_terminal_graphics(window.is_terminal() && !window.is_cells());
        let w = wake.clone();
        let preferences = if warning.is_none() {
            path.map(|path| Preferences::new(path, move || w()))
        } else {
            appearance.save_status = "Лише цей сеанс: налаштування не завантажено".into();
            None
        };
        let font = if window.is_cells() {
            FontEngine::for_cells()
        } else {
            FontEngine::with_editor_settings(&appearance.settings)
        };
        let ui_font = if window.is_cells() {
            FontEngine::for_cells()
        } else {
            Self::chrome_font(appearance.settings.resolution().is_some())
        };
        let size = window.inner_size();
        let display =
            ScreenMapping::new((size.width, size.height), appearance.settings.resolution());
        let w = wake.clone();
        let stats = texted_app::document_stats::DocumentStats::new(move || w());
        let w = wake.clone();
        let lace = LaceService::new(move || w());
        let w = wake.clone();
        let ornaments = crate::lace::ornaments::Ornaments::new(move || w());
        let project =
            crate::publication_project::Controller::new(dialog_client.clone(), wake.clone());
        session.message = warning;
        let output =
            crate::publication_output::Controller::new(dialog_client.clone(), wake.clone());
        let mut styles =
            crate::publication_style_ui::Controller::new(dialog_client.clone(), wake.clone());
        if let Err(error) = styles.refresh() {
            session.message = Some(error);
        }
        let mut app = Self {
            session,
            wake: wake.clone(),
            dialogs,
            dialog_client,
            project,
            output,
            styles,
            diary: None,
            diary_seek_end: None,
            diary_browser: crate::diary_ui::Browser::new(wake.clone()),
            diary_retry: None,
            tabs: vec![None],
            active: 0,
            next_tab_id: 2,
            tab_first: 0,
            commands: true,
            reading: false,
            editing: true,
            writing: None,
            pending_open,
            closing: false,
            quitting: false,
            store: None,
            hot_exit: false,
            restore_active: None,
            window,
            renderer,
            failed: false,
            render_failure: None,
            font,
            ui_font,
            hands: Vec::new(),
            hand_note: None,
            appearance,
            preferences,
            draws: DrawList::default(),
            mouse: Mouse::new(),
            modifiers: ModifiersState::empty(),
            hud: false,
            menus,
            context: None,
            popup: None,
            display,
            pointer_physical: (0.0, 0.0),
            panel_help: crate::status_ui::PanelHelp::new(),
            stats,
            lace,
            vector_lace: Default::default(),
            ornaments,
            lace_face: None,
            pointer_inside: false,
            focused: false,
            command_hover: None,
            key_function: None,
            mouse_function: None,
            command_flash: None,
            effect_time: 0.0,
            next_effect_frame: None,
            lace_clock: Instant::now(),
            lace_motion: None,
            sparks: Default::default(),
            spark_feedback: Default::default(),
            typing_pen: Default::default(),
            row_ink: crate::row_ink::Service::new(wake.clone()),
            typing_pace: Default::default(),
        };
        app.refresh_lace_face();
        app
    }
    /// Measures the editor face for lace when it changed, and tells the Visuals page
    /// whether the face can carry it. Cell terminals draw no lace.
    fn refresh_lace_face(&mut self) {
        if self.window.is_cells() || self.font.is_vector() {
            self.lace_face = None;
            self.appearance.set_lace_unavailable(None);
            return;
        }
        let id = self.font.face_id();
        if self.lace_face.as_ref().is_none_or(|(at, _)| *at != id) {
            let face = self.font.face();
            let rows = |c| face.glyph(c).map(<[u8]>::to_vec);
            self.lace_face = Some((id, FaceMetrics::measure(rows, face.width, face.height)));
        }
        let reason = self.lace_face.as_ref().and_then(|(_, m)| m.clone().err());
        self.appearance.set_lace_unavailable(reason);
    }
    /// Screen effects belong to the window backend; terminals draw the flat picture.
    fn with_effects(&mut self, mapping: ScreenMapping) -> ScreenMapping {
        if self.window.is_terminal() {
            return mapping;
        }
        let visuals = self.appearance.settings.visuals();
        if !visuals.animated() {
            self.effect_time = visuals.effect_time(0.0);
        } else if self.focused {
            self.effect_time =
                visuals.effect_time(texted_app::visuals::local_seconds_since_midnight());
        }
        let pixel = self.font.pixel_px() * mapping.scale().0;
        let phosphor = texted_app::visuals::Phosphor::for_theme(self.appearance.settings.theme);
        mapping
            .with_effects(visuals.effects, self.effect_time, pixel)
            .with_glass(phosphor, self.appearance.palette.bg)
    }
    fn resolution(&self) -> Option<(u32, u32)> {
        if self.window.is_cells() {
            None
        } else {
            self.appearance.settings.resolution()
        }
    }
    /// Restores the last session, and from now on keeps open tabs and unsaved text at
    /// quit instead of asking to save.
    pub(crate) fn keep_session(&mut self, dir: std::path::PathBuf) {
        let (store, restored) =
            match crate::session_persistence::SessionPersistence::open(dir, self.wake.clone()) {
                Ok(result) => result,
                Err(error) => {
                    self.session.message =
                        Some(format!("{error}; при виході буде запит збереження"));
                    return;
                }
            };
        let opening_files = !self.pending_open.is_empty() || !self.session.files.idle();
        let mut active = None;
        let tabs: Vec<_> = restored
            .tabs
            .into_iter()
            .enumerate()
            .filter(|(_, tab)| tab.draft.is_some() || tab.path.as_ref().is_some_and(|p| p.exists()))
            .enumerate()
            .map(|(kept, (index, tab))| {
                if index == restored.active {
                    active = Some(kept);
                }
                Action::Restore(tab)
            })
            .collect();
        for action in tabs.into_iter().rev() {
            self.pending_open.push_front(action);
        }
        if !opening_files {
            self.restore_active = active;
        }
        self.store = Some(store);
    }
    /// Writes every tab, with unsaved text as drafts, for the next start.
    fn keep_tabs(&mut self) -> Result<(), String> {
        let snapshot =
            crate::session_persistence::Snapshot::capture(&self.session, &self.tabs, self.active);
        self.store
            .as_mut()
            .expect("session persistence is available")
            .save(snapshot)
    }
    fn saving_session(&self) -> bool {
        self.store.as_ref().is_some_and(|store| store.saving())
    }
    fn session_save_failed(&mut self, error: String) {
        self.hot_exit = false;
        self.closing = false;
        self.abort_quit();
        self.report(Err(format!(
            "Не вдалося зберегти сеанс ({error}); застосунок відкритий. Спробуйте закрити ще раз."
        )));
    }

    /// Whether open tabs and unsaved text are kept for the next start.
    pub(crate) fn keeps_tabs(&self) -> bool {
        self.store.is_some()
    }
    pub(crate) fn render_failure(&self) -> Option<&str> {
        self.render_failure.as_deref()
    }
    pub(crate) fn rendered_grid(&self) -> Option<&texted_app::cell_grid::CellGrid> {
        self.renderer.frame()
    }
    pub(crate) fn settled(&self) -> bool {
        self.pending_open.is_empty() && self.session.settled() && !self.saving_session()
    }
    pub(crate) fn resize_graphics(&mut self, size: crate::kitty::Size) -> Result<(), String> {
        self.window.resize_graphics(size)?;
        self.renderer.resize_graphics(size);
        self.resized();
        Ok(())
    }
    pub(crate) fn suspend_graphics(&mut self) -> Result<(), String> {
        self.renderer.suspend()
    }
    pub(crate) fn notice(&mut self, message: &str) {
        self.report(Err(message.into()));
    }
    /// Another program may have changed the file while Suviy was in the background.
    pub(crate) fn focus_gained(&mut self) {
        // A shell's system watches the file by itself.
        if !self.reading {
            self.session.files.check_disk();
        }
        self.window.request_redraw();
    }
    pub(crate) fn resized(&mut self) {
        self.renderer.invalidate();
        self.context = None;
        self.session.viewport.input(true);
        self.window.request_redraw();
    }
    pub(crate) fn set_modifiers(&mut self, modifiers: ModifiersState) {
        self.modifiers = modifiers;
        self.panel_help.clear_hover();
        self.hover_commands();
        self.window.request_redraw();
    }
    pub(crate) fn key_release(&mut self, key: &crate::keys::Key) {
        if self.key_function.is_some() && input::function_key_index(key) == self.key_function {
            self.key_function = None;
            self.window.request_redraw();
        }
    }
    pub(crate) fn paste_text(&mut self, text: String) {
        if self.diary_browser.open {
            self.diary_browser.insert(text);
            self.window.request_redraw();
            return;
        }
        if self.session.page.open && !self.dialogs.open() {
            return;
        }
        if self.dialogs.open() {
            self.dialogs.insert(&text);
        } else if self.locked() {
            self.report(Err(
                "Файл або буфер обміну обробляється; вставлення не прийнято".into(),
            ));
            return;
        } else if self.session.search.state.mode != SearchBarMode::Closed {
            if text.contains(['\n', '\r']) {
                self.report(Err("Поле пошуку приймає один рядок".into()));
                return;
            }
            let intent = Intent::SearchText(text);
            let snap = self.session.buffer.client.latest().snapshot.clone();
            if let Some(result) = self.session.search.handle(&intent, snap) {
                self.report(result);
            }
        } else {
            self.edit(EditorCommand::Insert(text), true);
        }
        self.window.request_redraw();
    }
    fn poll_dialogs(&mut self) {
        let open = self.dialogs.open();
        if self.dialogs.poll() {
            if !open && self.dialogs.open() {
                crate::documents::reveal_for_dialog(&self.window);
            }
            self.window.request_redraw();
        }
    }
    fn appearance_height(&self) -> usize {
        self.geometry().above_commands()
    }
    fn panel_context(&self) -> crate::chrome::Context {
        let p = self.session.buffer.client.latest();
        crate::chrome::Context {
            search: SearchContext {
                open: self.session.search.state.mode != SearchBarMode::Closed,
                replace: self.session.search.state.mode == SearchBarMode::Replace,
                replacement_field: self.session.search.state.active_field == 1,
                ignore_case: self.session.search.state.options.ignore_case,
                whole_word: self.session.search.state.options.whole_word,
            },
            appearance: self.appearance.open,
            dialog: self.dialogs.open(),
            dialog_accept: self.dialogs.command_label(),
            multiple_tabs: self.tabs.len() > 1,
            selected: context_menu::has_selection(&p),
            can_undo: p.can_undo,
            can_redo: p.can_redo,
            editable: !self.failed
                && !self.session.files.locked()
                && !self.session.transfers.capturing(),
            has_query: !self.session.search.state.find_query.is_empty(),
            scalable: !self.window.is_cells(),
            zoom_percent: self.appearance.settings.text_scale(),
            statistics: crate::status_ui::selection_label(&p.snapshot, &p.selection)
                .unwrap_or_else(|| {
                    self.stats
                        .result(
                            (u128::from(self.session.id) << 64) | u128::from(p.document),
                            p.snapshot.revision,
                        )
                        .map_or_else(|| "Підрахунок слів…".into(), |n| format!("Слів: {n}"))
                }),
            statistics_short: match p.selection.mode {
                texted_app::selection::SelectionMode::Stream => {
                    let (a, b) = p.selection.offsets(&p.snapshot);
                    format!(
                        "{}s",
                        p.snapshot.content.byte_to_char(b) - p.snapshot.content.byte_to_char(a)
                    )
                }
                texted_app::selection::SelectionMode::Block => {
                    let (a, b, c, d) = p.selection.block();
                    format!("{}x{}", b - a + 1, d - c)
                }
                texted_app::selection::SelectionMode::None => self
                    .stats
                    .result(
                        (u128::from(self.session.id) << 64) | u128::from(p.document),
                        p.snapshot.revision,
                    )
                    .map_or_else(|| "...".into(), |n| format!("{n}w")),
            },
            cursor: {
                let (line, col) = p.snapshot.offset_to_line_col(p.snapshot.cursor_offset);
                (line + 1, col + 1)
            },
            wrap: self.session.viewport.wrap,
        }
    }
    fn panel_commands(&self) -> crate::chrome::Commands {
        crate::chrome::Commands::new(&self.panel_context(), self.modifiers)
    }
    fn function_command(&self, index: usize) -> Option<Intent> {
        crate::chrome::command(index, &self.panel_context(), self.modifiers)
    }
    fn invoke_function(&mut self, index: usize) {
        if let Some(intent) = self.function_command(index) {
            self.command_flash = Some((index, Instant::now()));
            self.intent(intent);
        }
    }
    fn hover_commands(&mut self) {
        let g = self.geometry();
        let (x, y) = self.display.to_source_clamped(self.pointer_physical);
        let commands = self.panel_commands();
        let key = if self.pointer_inside {
            g.command_slot(x, y)
                .and_then(|slot| commands.key_at(g, slot))
        } else {
            None
        };
        if key != self.command_hover {
            self.command_hover = key;
            self.window.request_redraw();
        }
        let tip = if self.pointer_inside {
            commands.tip_at(g, x, y)
        } else {
            None
        };
        if self.panel_help.hover(g, x, y, tip) {
            self.window.request_redraw();
        }
    }
    fn diary_day(&self) -> Option<String> {
        self.session
            .files
            .documents
            .path
            .as_deref()
            .filter(|p| texted_app::journal::managed(p))?
            .file_stem()?
            .to_str()
            .map(str::to_owned)
    }
    fn diary_action(&mut self, action: crate::diary_ui::Action) {
        use crate::diary_ui::Action as A;
        match action {
            A::None => return,
            A::Redraw => {}
            A::Replace => {
                self.diary_browser.close();
                self.file_action(Action::Save { save_as: false });
            }
            A::Notice(message) => self.session.message = Some(message),
            A::Browse => {
                if self.dialogs.open() {
                    return;
                }
                let before = self.appearance.settings.clone();
                self.appearance.set_open(false);
                self.appearance_changed(before);
                self.session.page.close();
                self.diary_browser.show(self.diary_day());
            }
            A::Today => {
                self.diary_browser.close();
                self.intent(Intent::Diary { browse: false });
            }
            A::Previous | A::Next => {
                if let Some(day) = self.diary_day() {
                    self.diary_browser.neighbor(
                        day,
                        if matches!(action, A::Previous) {
                            texted_app::journal::Direction::Previous
                        } else {
                            texted_app::journal::Direction::Next
                        },
                    );
                }
            }
            A::Open { entry, hit } => {
                if !self.session.settled() {
                    self.diary_retry = Some(Box::new(A::Open { entry, hit }));
                    self.diary_browser.close();
                    self.window.request_redraw();
                    return;
                }
                let existing = self.tab_for_path(&entry.path).map(|index| {
                    if index == self.active {
                        self.session.id
                    } else {
                        self.tabs[index].as_ref().unwrap().id
                    }
                });
                self.diary_browser.close();
                self.open_tab(Action::OpenPath(entry.path));
                if let Some(hit) = hit {
                    self.diary_seek_end = Some(crate::diary_ui::Target {
                        id: existing.unwrap_or(self.session.id),
                        query: Some(hit.query),
                    });
                }
            }
            A::Save => {
                if matches!(
                    self.session
                        .files
                        .documents
                        .save_state(&self.session.buffer.client.latest().snapshot),
                    crate::diary_ui::SaveState::Conflict | crate::diary_ui::SaveState::Error
                ) && !self.diary_browser.open
                {
                    self.diary_browser.show_conflict();
                } else {
                    self.diary_browser.close();
                    self.file_action(Action::Save { save_as: false });
                }
            }
            A::SaveAs => {
                self.diary_browser.close();
                self.file_action(Action::Save { save_as: true });
            }
            A::Reload => {
                self.diary_browser.close();
                let encoding = self.session.files.documents.encoding;
                let result = self.session.files.enqueue(Action::Reopen(encoding));
                self.report(result);
            }
        }
        self.window.request_redraw();
    }
    fn geometry(&self) -> crate::chrome::Geometry {
        crate::chrome::Geometry::new(
            self.display.source.0 as usize,
            self.display.source.1 as usize,
            self.display.pixelated,
            self.commands,
        )
        .bare(self.reading)
        .with_inset(self.chrome_insets().1)
        .with_diary(self.diary_day().is_some())
    }
    /// ShaderWallpaper's panel inset around the document text, in scene pixels; terminals have none.
    fn chrome_insets(&self) -> (f32, usize) {
        if self.window.is_terminal() {
            return (0.0, 0);
        }
        let visuals = self.appearance.settings.visuals();
        let pixel = self.font.pixel_px();
        (
            f32::from(visuals.inset_x) * pixel,
            (f32::from(visuals.inset_y) * pixel).round() as usize,
        )
    }
    fn document_size(&self) -> (u32, u32) {
        (
            self.display.source.0,
            self.geometry().document_height() as u32,
        )
    }
    fn reset_transient(&mut self) {
        self.diary_retry = None;
        self.diary_browser.close();
        self.context = None;
        self.popup = None;
        self.mouse = Mouse::new();
        self.panel_help.dismiss();
        self.session.viewport.current = None;
        self.session.viewport.input(false);
        self.geometry()
            .reveal(&mut self.tab_first, self.active, self.tabs.len());
        self.window.request_redraw();
    }
    fn switch_tab(&mut self, index: usize) -> bool {
        if index == self.active {
            return true;
        }
        if index >= self.tabs.len()
            || self.closing
            || self.quitting
            || self.appearance.open
            || !self.session.settled()
        {
            return false;
        }
        let next = self.tabs[index]
            .take()
            .expect("inactive tab owns its session");
        let old = std::mem::replace(&mut self.session, next);
        self.tabs[self.active] = Some(old);
        self.active = index;
        self.reset_transient();
        self.session.files.check_disk();
        true
    }
    fn file_action(&mut self, action: Action) {
        if self.saving_session() {
            return;
        }
        self.context = None;
        if matches!(
            action,
            Action::New | Action::OpenDialog | Action::OpenPath(_)
        ) {
            if self.pending_open.len() >= 128 {
                self.report(Err("Забагато запитів до файлів".into()));
                return;
            }
            self.pending_open.push_back(action);
            self.window.request_redraw();
        } else {
            let result = self.session.files.enqueue(action);
            self.report(result);
        }
    }
    fn tab_for_path(&self, path: &std::path::Path) -> Option<usize> {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        (0..self.tabs.len()).find(|&index| {
            let tab = if index == self.active {
                &self.session
            } else {
                self.tabs[index].as_ref().expect("inactive tab")
            };
            tab.files
                .documents
                .path
                .as_ref()
                .is_some_and(|p| p.canonicalize().unwrap_or_else(|_| p.clone()) == canonical)
        })
    }
    /// The asynchronous diary command owns a destination tab, independent of later navigation.
    fn finish_diary_open(&mut self) {
        let Some(id) = self.diary_seek_end.as_ref().map(|target| target.id) else {
            return;
        };
        let target = if self.session.id == id {
            Some(&mut self.session)
        } else {
            self.tabs.iter_mut().flatten().find(|tab| tab.id == id)
        };
        let Some(target) = target else {
            self.diary_seek_end = None;
            return;
        };
        if !target.settled() {
            return;
        }
        target.search.state.cancel_navigation();
        let command = match self
            .diary_seek_end
            .as_ref()
            .and_then(|target| target.query.clone())
        {
            Some(query) => {
                target.search.state.close();
                EditorCommand::SelectLiteral { query }
            }
            None => EditorCommand::Move {
                motion: texted_app::commands::Motion::DocumentEnd,
                extend: false,
                block: false,
            },
        };
        let result = submit(&target.buffer.client, Command::Edit(command));
        match result {
            Ok(sequence) => {
                target.snap_after = Some(sequence);
                target.viewport.input(true);
            }
            Err(error) => target.message = Some(error),
        }
        self.diary_seek_end = None;
    }
    fn open_tab(&mut self, action: Action) {
        let before = self.appearance.settings.clone();
        self.appearance.set_open(false);
        self.appearance_changed(before);
        if let Action::OpenPath(ref path) = action {
            if let Some(index) = self.tab_for_path(path) {
                self.switch_tab(index);
                return;
            }
        }
        // Reuse only a pristine, unnamed, empty tab. Dirty documents are never replaced by Open/New.
        let reuse = self.session.files.documents.path.is_none()
            && self.session.page.settings() == Default::default()
            && !self
                .session
                .files
                .documents
                .dirty(&self.session.buffer.client.latest().snapshot)
            && self
                .session
                .buffer
                .client
                .latest()
                .snapshot
                .content
                .len_bytes()
                == 0
            && !matches!(action, Action::New);
        if !reuse {
            let next = crate::session::Session::new(
                self.wake.clone(),
                self.next_tab_id,
                self.dialog_client.clone(),
            );
            self.next_tab_id += 1;
            let old = std::mem::replace(&mut self.session, next);
            self.tabs[self.active] = Some(old);
            self.active += 1;
            self.tabs.insert(self.active, None);
        }
        let diary_defaults = match &action {
            Action::OpenPath(path) => texted_app::journal::managed(path),
            Action::OpenDirectory(path) => {
                texted_app::journal::directory().is_ok_and(|root| root == *path)
            }
            _ => false,
        };
        if let Action::Restore(tab) = &action {
            self.session.page.restore(tab.publication);
        } else if diary_defaults {
            self.session
                .page
                .restore(texted_app::journal::publication_settings());
        } else if reuse {
            self.session.page.restore(Default::default());
        }
        if !matches!(action, Action::New) {
            let result = self.session.files.enqueue(action);
            self.report(result);
        }
        self.reset_transient();
    }
    fn begin_close(&mut self) {
        if self.saving_session() {
            return;
        }
        self.popup = None;
        self.context = None;
        if self.closing {
            return;
        }
        self.pending_open.clear();
        let before = self.appearance.settings.clone();
        self.appearance.set_open(false);
        self.appearance_changed(before);
        match self.session.files.enqueue(Action::Close) {
            Ok(()) => self.closing = true,
            Err(error) => {
                self.report(Err(error));
                self.abort_quit();
            }
        }
    }
    fn abort_quit(&mut self) {
        self.quitting = false;
        crate::native_macos::cancel_terminate();
    }
    fn begin_quit(&mut self) {
        self.diary_retry = None;
        if self.saving_session() {
            return;
        }
        if self.session.files.locked() {
            crate::documents::reveal_for_dialog(&self.window);
        }
        if self.store.is_some() {
            // Unsaved tabs are kept for the next start instead of asking now.
            self.hot_exit = true;
            // Queued restores still own unsaved drafts. Finish loading them before
            // replacing the session manifest and pruning its old draft files.
            self.pending_open
                .retain(|action| matches!(action, Action::Restore(_)));
            return;
        }
        self.quitting = true;
        self.begin_close();
    }
    fn remove_active(&mut self) {
        self.tabs.remove(self.active);
        self.active = self.active.min(self.tabs.len() - 1);
        self.session = self.tabs[self.active].take().expect("remaining tab");
        self.closing = false;
        self.reset_transient();
    }
    fn chrome_font(pixelated: bool) -> FontEngine {
        if pixelated {
            FontEngine::with_typography(Typography {
                family: FontFamily::Bios,
                size_px: 8,
                line_spacing: 100,
                zoom_percent: 100,
            })
        } else {
            FontEngine::new(16.0)
        }
    }
    fn report(&mut self, result: Result<(), String>) {
        if let Err(message) = result {
            if !self.window.is_terminal() {
                eprintln!("{message}");
            }
            self.session.message = Some(message);
        }
        self.window.request_redraw();
    }
    fn locked(&self) -> bool {
        self.failed
            || self.hot_exit
            || self.saving_session()
            || self.session.files.locked()
            || self.session.transfers.capturing()
            || self.appearance.open
            || self.diary_browser.open
            || self.dialogs.open()
            || self.session.page.open
    }
    /// Gives the whole window to the text and leaves the controls to the system.
    pub fn read_only(&mut self) {
        self.reading = true;
        self.editing = false;
        self.session.viewport.reading = true;
    }
    /// Moves the page up by `dy` pixels; false when it is already at that end.
    pub fn read_on(&mut self, dy: f64) -> bool {
        let latest = self.session.buffer.client.latest();
        let moved = self
            .session
            .viewport
            .read_on(dy, &latest.snapshot, &self.font);
        if moved {
            self.window.request_redraw();
        }
        moved
    }
    pub fn progress(&self) -> f32 {
        let latest = self.session.buffer.client.latest();
        self.session.viewport.progress(&latest.snapshot)
    }
    /// Changes the look while the same text stays at the top of the page.
    pub fn restyle(&mut self, change: impl FnOnce(&mut Appearance)) {
        let before = self.appearance.settings.clone();
        change(&mut self.appearance.settings);
        self.appearance.settings.vector_typography.normalize();
        if let Ok(palette) = self.appearance.settings.palette() {
            self.appearance.palette = palette;
        }
        self.session.viewport.hold();
        self.appearance_changed(before);
    }
    #[cfg(test)]
    pub fn at_rest(&self) -> bool {
        self.session.settled() || self.dialogs.open()
    }
    #[cfg(test)]
    pub fn page_shift(&self) -> f32 {
        self.session.viewport.shift()
    }
    /// The top row's line and its characters.
    #[cfg(test)]
    pub fn top_row(&self) -> (usize, usize, usize) {
        let frame = self.session.viewport.current.as_ref().unwrap();
        let row = &frame.layout.visible_lines[0];
        (row.line_index, row.start_col, row.end_col)
    }
    #[cfg(test)]
    pub fn last_row_bottom(&self) -> f32 {
        let frame = self.session.viewport.current.as_ref().unwrap();
        let row = frame.layout.visible_lines.last().unwrap();
        row.y_px + frame.config.line_height_px - self.session.viewport.shift()
    }
    pub fn settings(&self) -> &Appearance {
        &self.appearance.settings
    }
    /// The window has another size; the same text stays at the top.
    pub fn reflow(&mut self) {
        self.session.viewport.hold();
        self.resized();
    }
    /// An error that would otherwise wait in a drawn dialog, which is closed.
    pub fn take_error(&mut self) -> Option<String> {
        if self.failed {
            return self.render_failure.take();
        }
        let error = self.dialogs.error()?;
        self.dialogs.cancel();
        Some(error)
    }
    /// When the system should call again even if nothing happens.
    pub fn next_call(&self) -> Instant {
        let effect_frame = self.next_effect_frame;
        effect_frame
            .map_or(Instant::now() + Duration::from_secs(1), |at| at)
            .min(
                Instant::now()
                    + Duration::from_millis(
                        if self.command_flash.is_some()
                            || self.panel_help.pending_tip()
                            || self.session.buffer.client.latest().busy.is_some()
                            || self.session.search.state.pending
                            || self.session.transfers.busy()
                            || self.dialogs.completion_pending()
                            || self.diary.is_some()
                        {
                            16
                        } else {
                            500
                        },
                    ),
            )
    }
    /// Returns true once the last tab has closed and the app should end.
    pub(crate) fn event(&mut self, event: Event) -> bool {
        match event {
            Event::App(AppEvent::Menu(command)) => self.menu_command(command),
            Event::App(AppEvent::Document(action)) => self.file_action(action),
            Event::App(AppEvent::Quit) => self.begin_quit(),
            Event::App(AppEvent::Wake) => self.window.request_redraw(),
            Event::Window(event) => self.window_event(event),
            Event::Idle => return self.tick(),
        }
        false
    }
    // Native event routing stays small; each branch delegates editing, geometry or file work.
    fn window_event(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.begin_quit(),
            WindowEvent::DroppedFile(path) => self.file_action(Action::OpenPath(path)),
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.context = None;
                    self.modifiers = ModifiersState::empty();
                    self.key_function = None;
                    self.mouse_function = None;
                    self.command_hover = None;
                }
                self.focused = focused;
                if focused {
                    self.focus_gained();
                }
                self.update_cursor();
                self.window.request_redraw();
            }
            WindowEvent::CursorEntered => {
                self.pointer_inside = true;
                self.update_cursor();
            }
            WindowEvent::CursorLeft => {
                self.pointer_inside = false;
                self.command_hover = None;
                self.mouse_function = None;
                self.update_cursor();
                self.panel_help.clear_hover();
                self.window.request_redraw();
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods;
                self.panel_help.clear_hover();
                self.hover_commands();
                self.window.request_redraw();
            }
            WindowEvent::Resized => {
                self.context = None;
                self.session.viewport.input(true);
                self.window.request_redraw();
            }
            WindowEvent::Key(event) if event.state == ElementState::Released => {
                if self.key_function.is_some()
                    && input::function_key_index(&event.logical) == self.key_function
                {
                    self.key_function = None;
                    self.window.request_redraw();
                }
            }
            WindowEvent::Key(event) => self.keyboard(event),

            WindowEvent::Wheel(delta) if self.diary_browser.open => {
                let rows = match delta {
                    WheelDelta::Lines(_, y) => -f64::from(y),
                    WheelDelta::Pixels(_, y) => {
                        -y / f64::from(self.display.scale().1)
                            / if self.display.pixelated { 14.0 } else { 26.0 }
                    }
                };
                if self.diary_browser.wheel(rows) {
                    self.window.request_redraw();
                }
            }
            WindowEvent::Wheel(delta) if self.session.page.open && !self.dialogs.open() => {
                let delta = match delta {
                    WheelDelta::Lines(_, y) => -y * 60.0,
                    WheelDelta::Pixels(_, y) => -y as f32 / self.display.scale().1,
                };
                self.session.page.wheel(delta);
                self.window.request_redraw();
            }
            WindowEvent::Wheel(delta) if self.appearance.open => {
                let rows = match delta {
                    WheelDelta::Lines(_, y) => -f64::from(y),
                    WheelDelta::Pixels(_, y) => {
                        -y / f64::from(self.display.scale().1)
                            / if self.display.pixelated { 14.0 } else { 26.0 }
                    }
                };
                if self.appearance.wheel(
                    rows,
                    self.display.source.0 as usize,
                    self.appearance_height(),
                    self.display.pixelated,
                ) {
                    self.window.request_redraw();
                }
            }
            WindowEvent::Wheel(delta) if !self.session.files.locked() && !self.appearance.open => {
                self.context = None;
                if !self
                    .geometry()
                    .in_document(self.display.to_source_clamped(self.pointer_physical).1)
                {
                    return;
                }
                let (dx, dy) = match delta {
                    WheelDelta::Lines(x, y) => (
                        f64::from(x) * f64::from(self.font.char_width_px) * 3.0,
                        f64::from(y) * f64::from(self.font.line_height_px) * 2.5,
                    ),
                    WheelDelta::Pixels(x, y) => {
                        let (sx, sy) = self.display.scale();
                        (x / f64::from(sx), y / f64::from(sy))
                    }
                };
                self.session.viewport.wheel(
                    dx,
                    dy,
                    self.modifiers.shift_key(),
                    &self.session.buffer.client.latest().snapshot,
                    &self.font,
                );
                self.window.request_redraw();
            }
            WindowEvent::CursorMoved { x, y } => self.pointer_move(x, y),
            WindowEvent::Button(state) => self.pointer_button(state),
            WindowEvent::ContextClick => self.context_click(),
            WindowEvent::Wheel(_) => {}
            WindowEvent::RedrawRequested => self.redraw(),
        }
    }
    fn keyboard(&mut self, event: KeyEvent) {
        let input = KeyInput {
            physical: event.physical,
            logical: &event.logical,
            text: event.text.as_deref(),
            modifiers: self.modifiers,
        };
        self.key(&input);
    }
    pub(crate) fn key(&mut self, input: &KeyInput<'_>) {
        self.context = None;
        self.panel_help.clear_hover();
        if self.diary_browser.open && !self.dialogs.open() {
            let action = self.diary_browser.key(input);
            self.diary_action(action);
            self.window.request_redraw();
            return;
        }
        let state = &self.session.search.state;
        let context = SearchContext {
            open: state.mode != SearchBarMode::Closed,
            replace: state.mode == SearchBarMode::Replace,
            replacement_field: state.active_field == 1,
            ignore_case: state.options.ignore_case,
            whole_word: state.options.whole_word,
        };
        if self.popup.is_some() {
            let state = self.menu_state();
            let mut popup = self.popup.take().unwrap();
            use crate::keys::{Key, NamedKey};
            match input.logical {
                Key::Named(NamedKey::Escape) => {}
                Key::Named(NamedKey::Enter) => {
                    if let Some(command) = popup.selected(state) {
                        self.menu_command(command);
                    }
                }
                Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::Tab) => {
                    popup.navigate(
                        *input.logical != Key::Named(NamedKey::ArrowUp)
                            && !input.modifiers.shift_key(),
                        state,
                    );
                    self.popup = Some(popup);
                }
                _ => self.popup = Some(popup),
            }
            self.window.request_redraw();
            return;
        }
        if self.session.page.open && !self.dialogs.open() {
            if let Some(
                intent @ (Intent::TogglePagePreview
                | Intent::ToggleTypewriter
                | Intent::ToggleEditorRender
                | Intent::Diary { .. }
                | Intent::File(_)),
            ) = input::decode(input, context)
            {
                self.intent(intent);
            } else {
                let action = self.session.page.key(input);
                self.page_action(action);
            }
            self.window.request_redraw();
            return;
        }
        if let Some(index) = input::function_key_index(input.logical) {
            self.key_function = Some(index);
            self.invoke_function(index);
            return;
        }
        if self.dialogs.open() {
            self.dialogs.key(input);
            self.window.request_redraw();
            return;
        }
        let intent = input::decode(input, context);
        if self.panel_help.details && !matches!(intent, Some(Intent::DocumentInfo)) {
            self.panel_help.dismiss();
            self.window.request_redraw();
            if matches!(
                *input.logical,
                crate::keys::Key::Named(crate::keys::NamedKey::Escape)
            ) {
                return;
            }
        }

        if self.appearance.open
            && !matches!(
                intent,
                Some(
                    Intent::ToggleAppearance
                        | Intent::DocumentInfo
                        | Intent::File(_)
                        | Intent::ToggleEditorRender
                        | Intent::Zoom(_)
                        | Intent::ResetFontSize
                )
            )
        {
            let before = self.appearance.settings.clone();
            self.appearance.key(
                input,
                self.display.source.0 as usize,
                self.appearance_height(),
                self.display.pixelated,
            );
            self.appearance_changed(before);
            return;
        }
        if let Some(intent) = intent {
            self.intent(intent);
        }
    }
    /// Writes the text anew when the face it is written with was saved.
    fn poll_hands(&mut self) {
        use crate::{appearance::VectorFontFamily, hands::library};
        let current = |family| match family {
            VectorFontFamily::Own(id) => library::reading(id),
            _ => 0,
        };
        let faces: Vec<_> = VectorFontFamily::available()
            .into_iter()
            .map(|f| (f, current(f)))
            .collect();
        if faces != self.hands {
            let family = self.appearance.settings.vector_typography.family;
            let old = self.hands.iter().find(|(f, _)| *f == family);
            let changed = old.map_or(0, |(_, reading)| *reading) != current(family);
            self.hands = faces;
            self.appearance.forget_hands();
            if changed && !self.window.is_cells() {
                self.font = FontEngine::with_editor_settings(&self.appearance.settings);
                self.refresh_lace_face();
            }
            self.window.request_redraw();
        }
        if self
            .hand_note
            .as_ref()
            .is_some_and(|(_, until)| *until <= Instant::now())
        {
            self.hand_note = None;
            self.window.request_redraw();
        }
        for news in library::news() {
            // The window's title is easy to miss, and a full screen has none.
            let (note, seconds) = match news {
                library::News::Updated(name) => (format!("Шрифт «{name}» оновлено"), 3),
                library::News::Broken(why) => (format!("Шрифт не прочитано: {why}"), 15),
            };
            self.hand_note = Some((note, Instant::now() + Duration::from_secs(seconds)));
            self.window.request_redraw();
        }
    }
    fn appearance_changed(&mut self, before: Appearance) {
        let accepted = self.appearance.take_accepted();
        let changed = before != self.appearance.settings;
        if changed {
            if before.typewriter != self.appearance.settings.typewriter {
                if self.appearance.settings.typewriter {
                    self.session.viewport.wrap = true;
                }
                self.session.viewport.input(true);
            }
            let previous = before.editor_typography();
            let typography = self.appearance.settings.editor_typography();
            let resolution_changed = before.resolution() != self.appearance.settings.resolution();
            if before.resolution().is_some() != self.appearance.settings.resolution().is_some() {
                self.ui_font = Self::chrome_font(self.appearance.settings.resolution().is_some());
            }
            if resolution_changed {
                self.context = None;
                self.mouse.dragging = false;
                self.session.viewport.horizontal.end_drag();
            }
            let outline_changed = before.editor_render != self.appearance.settings.editor_render
                || before.vector_typography != self.appearance.settings.vector_typography
                || before.paper != self.appearance.settings.paper
                || before.writing.screen != self.appearance.settings.writing.screen;
            if (previous != typography || resolution_changed || outline_changed)
                && !self.window.is_cells()
            {
                self.font = FontEngine::with_editor_settings(&self.appearance.settings);
                self.session.viewport.horizontal.reset();
                self.session.viewport.bar = None;
                self.session.viewport.top_wrap_row = 0;
                self.session.viewport.input(true);
            }
        }
        self.font.paper = self.appearance.settings.paper;
        if (changed && !self.appearance.previewing()) || accepted {
            if let Some(preferences) = &mut self.preferences {
                match preferences.save(self.appearance.settings.clone()) {
                    Ok(()) => self.appearance.save_status = "Збережено".into(),
                    Err(error) => {
                        self.appearance.save_status = "Не вдалося зберегти налаштування".into();
                        self.session.message = Some(error);
                    }
                }
            }
        }
        // A reset clears the Visuals page's verdict, and a new font may change it.
        self.refresh_lace_face();
        self.update_cursor();
        self.window.request_redraw();
    }
    fn pointer_shape(&self) -> crate::cursor_ui::Shape {
        use crate::cursor_ui::Shape;
        let (width, height) = self.document_size();
        let (x, y) = self.mouse.position;
        let compact = self.display.pixelated;
        if self.popup.is_some() {
            return Shape::Pointer;
        }
        let scene = self.display.to_source_clamped(self.pointer_physical);
        if self.diary_browser.open
            || crate::diary_ui::bar_action(self.geometry(), scene.0, scene.1).is_some()
        {
            return Shape::Pointer;
        }
        if self
            .geometry()
            .hit(scene.0, scene.1, self.tab_first, self.tabs.len())
            .is_some_and(|h| matches!(h, crate::chrome::Hit::Command(_)))
        {
            return if self
                .geometry()
                .command_slot(scene.0, scene.1)
                .and_then(|slot| self.panel_commands().key_at(self.geometry(), slot))
                .is_some()
            {
                Shape::Pointer
            } else {
                Shape::Arrow
            };
        }
        if self.dialogs.open() {
            return self.dialogs.cursor(
                (self.display.source.0 as usize, self.appearance_height()),
                compact,
                scene.0,
                scene.1,
            );
        }
        if self.session.page.open {
            return Shape::Arrow;
        }
        if let Some(shape) = self.panel_help.cursor(self.geometry(), scene.0, scene.1) {
            return shape;
        }
        if self.appearance.open {
            let width = self.display.source.0;
            let height = self.appearance_height() as u32;
            let (x, y) = self.display.to_source_clamped(self.pointer_physical);
            return self
                .appearance
                .cursor(width as usize, height as usize, compact, x, y);
        }
        let scene = self.display.to_source_clamped(self.pointer_physical);
        if self
            .geometry()
            .hit(scene.0, scene.1, self.tab_first, self.tabs.len())
            .is_some()
        {
            return Shape::Pointer;
        }
        if let Some(hit) =
            search_ui::hit(self.session.search.state.mode, width as f32, x, y, compact)
        {
            return if matches!(hit, BarHit::Focus(_)) {
                Shape::Text
            } else {
                Shape::Pointer
            };
        }
        if x < self.session.viewport.current.as_ref().map_or(0.0, |f| {
            if f.config.show_line_numbers {
                f.config.line_number_gutter_width_px
            } else {
                0.0
            }
        }) || y >= height as f32
        {
            Shape::Arrow
        } else {
            Shape::Text
        }
    }
    fn custom_cursor(&self) -> bool {
        if self.session.page.open {
            return false;
        }
        !self.window.is_terminal()
            && self.focused
            && self.pointer_inside
            && !self.failed
            && !self.session.files.locked()
            && self.appearance.settings.mouse_cursor != texted_app::appearance::MouseCursor::System
    }
    fn update_cursor(&self) {
        self.window.set_cursor_visible(
            !(self.custom_cursor() && self.display.to_source(self.pointer_physical).is_some()),
        );
        self.window.set_cursor_shape(self.pointer_shape());
    }
    fn edit(&mut self, command: EditorCommand, snap: bool) {
        let command = match command {
            EditorCommand::Move {
                motion:
                    motion @ (texted_app::commands::Motion::Up
                    | texted_app::commands::Motion::Down
                    | texted_app::commands::Motion::Rows(_)
                    | texted_app::commands::Motion::LineStart
                    | texted_app::commands::Motion::LineEnd),
                extend,
                block: false,
            } if self.font.is_vector() || self.appearance.settings.editor_initials => {
                self.session.viewport.current.as_ref().map_or(
                    EditorCommand::Move {
                        motion,
                        extend,
                        block: false,
                    },
                    |frame| EditorCommand::MoveVisual {
                        motion,
                        extend,
                        config: frame.config,
                        typography: self
                            .font
                            .is_vector()
                            .then_some(self.appearance.settings.vector_typography),
                    },
                )
            }
            command => command,
        };
        let bursts = if self.appearance.settings.visuals().lace.styles.caret_sparks
            && !self.window.is_cells()
        {
            crate::typing_effects::Feedback::bursts(&command)
        } else {
            0
        };
        let inserted = matches!(
            command,
            EditorCommand::Insert(_) | EditorCommand::Write { .. }
        );
        let before = self.session.buffer.client.latest().context();
        self.session.search.state.cancel_navigation();
        let result = submit(&self.session.buffer.client, Command::Edit(command));
        match result {
            Ok(sequence) => {
                self.spark_feedback
                    .queue(sequence, self.session.id, before, bursts, inserted);
                if snap {
                    self.session.snap_after = Some(sequence);
                }
                self.session.viewport.input(false);
                self.session.message = None;
            }
            Err(error) => self.session.message = Some(error),
        }
        self.window.request_redraw();
    }
    fn page_action(&mut self, action: crate::page_preview::Action) {
        match action {
            crate::page_preview::Action::None => {}
            crate::page_preview::Action::Close => self.session.page.close(),
            crate::page_preview::Action::History { redo } => self.edit(
                if redo {
                    EditorCommand::Redo
                } else {
                    EditorCommand::Undo
                },
                true,
            ),
            crate::page_preview::Action::SetParagraphStyle {
                document,
                revision,
                scalar,
                style,
            } => {
                let p = self.session.buffer.client.latest();
                if p.document == document && p.snapshot.revision == revision {
                    if let Err(error) = submit(
                        &self.session.buffer.client,
                        Command::ParagraphStyle {
                            context: p.context(),
                            at: scalar,
                            style,
                        },
                    ) {
                        self.session.message = Some(error);
                    }
                } else {
                    self.session.message =
                        Some("Роль абзацу не застосовано: документ змінився".into());
                }
            }
            crate::page_preview::Action::SaveComposition { mut settings, name } => {
                settings
                    .font
                    .get_or_insert(crate::publication::DEFAULT_FONT);
                if let Err(error) = self.styles.save(settings, name) {
                    self.session.page.style_status(error.clone());
                    self.session.message = Some(error);
                }
            }
            crate::page_preview::Action::Jump {
                document,
                revision,
                scalar,
            } => {
                let p = self.session.buffer.client.latest();
                if p.document == document && p.snapshot.revision == revision {
                    let byte = p
                        .snapshot
                        .content
                        .char_to_byte(scalar.min(p.snapshot.content.len_chars()));
                    let (line, col) = p.snapshot.offset_to_line_col(byte);
                    self.session.page.close();
                    self.edit(
                        EditorCommand::Pointer {
                            line,
                            col,
                            kind: texted_app::commands::PointerKind::Character,
                            extend: false,
                            block: false,
                        },
                        true,
                    );
                }
            }
        }
        self.window.request_redraw();
    }
    fn intent(&mut self, intent: Intent) {
        if self.diary_browser.open
            && matches!(
                intent,
                Intent::Copy { .. } | Intent::Paste | Intent::Edit(_)
            )
        {
            self.diary_browser.field_intent(intent);
            self.window.request_redraw();
            return;
        }
        if self.diary_browser.open
            && matches!(
                intent,
                Intent::File(_) | Intent::ToggleAppearance | Intent::TogglePagePreview
            )
        {
            self.diary_browser.close();
        }
        if matches!(intent, Intent::ToggleEditorRender) {
            self.session.page.close();
            if self.window.is_cells() {
                return;
            }
            let before = self.appearance.settings.clone();
            self.appearance.settings.editor_render = before.editor_render.toggle();
            self.appearance_changed(before);
            return;
        }
        if matches!(intent, Intent::ToggleTypewriter) {
            self.session.page.close();
            let before = self.appearance.settings.clone();
            self.appearance.settings.typewriter = !before.typewriter;
            if self.appearance.settings.typewriter {
                self.session.viewport.wrap = true;
            }
            self.session.viewport.input(true);
            self.appearance_changed(before);
            self.window.request_redraw();
            return;
        }
        if let Intent::DiaryStep { forward } = intent {
            self.diary_action(if forward {
                crate::diary_ui::Action::Next
            } else {
                crate::diary_ui::Action::Previous
            });
            return;
        }
        if let Intent::Diary { browse } = intent {
            if browse {
                self.diary_action(crate::diary_ui::Action::Browse);
                return;
            }
            if self.diary.is_some() {
                return;
            }
            let (send, receive) = std::sync::mpsc::channel();
            let wake = self.wake.clone();
            std::thread::spawn(move || {
                let result = (|| {
                    let root = texted_app::journal::directory()?;
                    let path = if browse {
                        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
                        root
                    } else {
                        texted_app::journal::prepare(&root, &texted_app::journal::today()?)?
                    };
                    Ok((path, browse))
                })();
                let _ = send.send(result);
                wake();
            });
            self.diary = Some(receive);
            self.window.request_redraw();
            return;
        }
        if matches!(
            intent,
            Intent::ExportPdf | Intent::ExportHandwriting | Intent::Print
        ) {
            if self.failed
                || self.window.is_cells()
                || !self.session.settled()
                || self.dialogs.open()
            {
                self.session.message = Some(
                    "Завершіть редагування й закрийте діалоги перед експортом або друком".into(),
                );
            } else {
                let mut settings = self.session.page.settings();
                if settings.font.is_none() {
                    settings.font = Some(crate::publication::DEFAULT_FONT);
                }
                let snapshot = self.session.buffer.client.latest().snapshot.clone();
                use crate::publication_output::Job;
                let job = match intent {
                    Intent::Print => Ok(Job::Print(settings)),
                    Intent::ExportPdf => Ok(Job::Pdf(settings)),
                    _ => crate::handwritten_pdf::Letter::new(&self.appearance.settings)
                        .map(Job::Handwriting)
                        .ok_or("Спершу вибери рукописний шрифт у «Вигляд» (F9)".to_owned()),
                };
                match job.and_then(|job| self.output.start(snapshot, job)) {
                    Ok(()) => self.session.message = Some("Підготовка видання…".into()),
                    Err(error) => self.session.message = Some(error),
                }
            }
            self.window.request_redraw();
            return;
        }

        if let Intent::PublicationProject { save_as } = &intent {
            if self.window.is_cells() || self.project.busy() {
                self.session.message =
                    Some("Проєкти видань доступні в графічному застосунку".into());
            } else if *save_as {
                if !self.session.settled() {
                    self.session.message =
                        Some("Дочекайтеся завершення змін перед збереженням проєкту".into());
                } else {
                    let snapshot = self.session.buffer.client.latest().snapshot.clone();
                    let result = self.project.save(&snapshot, self.session.page.settings());
                    if let Err(error) = result {
                        self.session.message = Some(error);
                    }
                }
            } else if let Err(error) = self.project.open() {
                self.session.message = Some(error);
            }
            self.window.request_redraw();
            return;
        }
        if matches!(intent, Intent::TogglePagePreview) {
            if !self.failed
                && !self.session.files.locked()
                && !self.window.is_cells()
                && !self.dialogs.open()
            {
                let before = self.appearance.settings.clone();
                self.appearance.set_open(false);
                self.appearance_changed(before);
                self.panel_help.dismiss();
                self.popup = None;
                self.context = None;
                self.mouse.dragging = false;
                self.session.viewport.horizontal.end_drag();
                self.session.page.toggle();
                if self.session.page.open {
                    if let Err(error) = self.styles.refresh() {
                        self.session.message = Some(error);
                    }
                }
                self.window.request_redraw();
            }
            return;
        }
        if self.session.page.open
            && matches!(
                intent,
                Intent::ToggleAppearance
                    | Intent::DocumentInfo
                    | Intent::NextTab { .. }
                    | Intent::File(_)
            )
        {
            self.session.page.close();
        }
        if matches!(
            intent,
            Intent::AcceptDialog | Intent::CancelDialog | Intent::NavigateDialog { .. }
        ) {
            match intent {
                Intent::AcceptDialog => self.dialogs.accept(),
                Intent::CancelDialog => self.dialogs.cancel(),
                Intent::NavigateDialog { forward } => self.dialogs.navigate(forward),
                _ => {}
            }
            self.window.request_redraw();
            return;
        }

        if matches!(
            intent,
            Intent::AcceptAppearance | Intent::ResetAppearance | Intent::BrowseAppearance { .. }
        ) {
            if self.appearance.open {
                let before = self.appearance.settings.clone();
                match intent {
                    Intent::AcceptAppearance => self.appearance.accept_and_close(),
                    Intent::ResetAppearance => self.appearance.reset(),
                    Intent::BrowseAppearance { forward } => self.appearance.browse(
                        forward,
                        self.display.source.0 as usize,
                        self.appearance_height(),
                        self.display.pixelated,
                    ),
                    _ => {}
                }
                self.appearance_changed(before);
            }
            return;
        }
        if matches!(intent, Intent::ToggleWrap) && !self.failed && !self.session.files.locked() {
            self.session.viewport.wrap = !self.session.viewport.wrap;
            self.session.viewport.input(true);
            self.window.request_redraw();
            return;
        }
        if matches!(intent, Intent::ToggleCommands) {
            self.commands = !self.commands;
            self.command_hover = None;
            self.panel_help.clear_hover();
            self.session.viewport.input(false);
            self.window.request_redraw();
            return;
        }
        if let Intent::NextTab { forward } = intent {
            let next = if forward {
                (self.active + 1) % self.tabs.len()
            } else {
                (self.active + self.tabs.len() - 1) % self.tabs.len()
            };
            self.switch_tab(next);
            return;
        }
        if let Intent::File(file) = intent {
            use texted_app::input::FileIntent as F;
            match file {
                F::New => self.file_action(Action::New),
                F::Open => self.file_action(Action::OpenDialog),
                F::Quit => self.begin_quit(),
                F::Close => self.begin_close(),
                F::Save { as_new } => {
                    let result = self.session.files.enqueue(Action::Save { save_as: as_new });
                    self.report(result);
                }
            }
            return;
        }
        if matches!(intent, Intent::DocumentInfo) {
            self.panel_help.clear_hover();
            let before = self.appearance.settings.clone();
            self.appearance.set_open(false);
            self.appearance_changed(before);
            self.panel_help.details = !self.panel_help.details;
            self.mouse.dragging = false;
            self.window.request_redraw();
            return;
        }
        if matches!(intent, Intent::ContextMenu) {
            self.panel_help.dismiss();
            self.context_keyboard();
            return;
        }
        if matches!(
            intent,
            Intent::ToggleAppearance | Intent::Zoom(_) | Intent::ResetFontSize
        ) {
            if self.failed || self.session.files.locked() {
                return;
            }
            let before = self.appearance.settings.clone();
            match intent {
                Intent::ToggleAppearance => {
                    self.panel_help.dismiss();
                    self.appearance.set_open(!self.appearance.open);
                    self.mouse.dragging = false;
                    self.session.viewport.horizontal.end_drag();
                }
                Intent::Zoom(delta) if !self.window.is_cells() => self.appearance.zoom(delta),
                Intent::ResetFontSize if !self.window.is_cells() => self.appearance.reset_size(),
                _ => {}
            }
            self.appearance_changed(before);
            return;
        }
        if matches!(intent, Intent::Cancel | Intent::SearchClose) {
            self.session.buffer.client.cancel();
            self.session.transfers.cancel();
        }
        if self.locked() {
            if matches!(intent, Intent::Cancel | Intent::SearchClose) {
                self.window.request_redraw();
            } else {
                self.report(Err(
                    "Файл або буфер обміну обробляється; введення не прийнято".into(),
                ));
            }
            return;
        }
        self.session.message = None;
        let snap = self.session.buffer.client.latest().snapshot.clone();
        if let Some(result) = self.session.search.handle(&intent, snap) {
            self.report(result);
            if let Some((line, col)) = self.session.search.jump.take() {
                let caret = texted_app::selection::SelectionState::caret(line, col);
                self.edit(EditorCommand::SetSelection(caret), true);
            }
            return;
        }
        match intent {
            Intent::Edit(EditorCommand::Insert(text))
                if self.appearance.settings.handwriting() && text.chars().count() == 1 =>
            {
                let now = self.lace_clock.elapsed().as_secs_f64();
                let pace = self.typing_pace.strike(now);
                self.edit(EditorCommand::Write { text, pace }, true)
            }
            Intent::Edit(command) => self.edit(command, true),
            Intent::Copy { cut } => {
                let result = self
                    .session
                    .transfers
                    .copy(&self.session.buffer.client, cut);
                self.report(result);
            }
            Intent::Paste => {
                let result = self
                    .session
                    .transfers
                    .paste(&self.session.buffer.client, self.session.search.stamp());
                self.report(result);
            }
            Intent::ReplaceMatch { all } => {
                if !self.session.search.state.find_query.is_empty() {
                    self.session.search.state.cancel_navigation();
                    let result = submit(
                        &self.session.buffer.client,
                        Command::Replace {
                            query: self.session.search.state.find_query.clone(),
                            replacement: self.session.search.state.replace_query.clone(),
                            options: self.session.search.state.options,
                            all,
                        },
                    );
                    match result {
                        Ok(sequence) => self.session.snap_after = Some(sequence),
                        Err(error) => self.session.message = Some(error),
                    }
                }
            }
            Intent::ToggleLineNumbers => {
                self.session.viewport.line_numbers = !self.session.viewport.line_numbers;
                self.session.viewport.input(true);
            }
            Intent::ToggleDiagnostics => self.hud = !self.hud,
            Intent::Cancel => self.edit(EditorCommand::ClearSelection, false),
            _ => {}
        }
        self.window.request_redraw();
    }
    fn menu_state(&self) -> MenuState {
        if self.dialogs.open() {
            return self.dialogs.menu_state();
        }
        let p = self.session.buffer.client.latest();
        MenuState {
            editor_vector: self.font.is_vector(),
            typewriter: self.appearance.settings.typewriter,
            editable: !self.locked(),
            style_available: !self.failed
                && !self.session.files.locked()
                && !self.session.page.open,
            page_available: !self.failed && !self.session.files.locked() && !self.window.is_cells(),
            page_preview: self.session.page.open,
            publication_busy: self.output.busy(),
            clipboard_available: !self.session.transfers.busy(),
            selected: context_menu::has_selection(&p),
            can_undo: p.can_undo,
            can_redo: p.can_redo,
            has_query: !self.session.search.state.find_query.is_empty(),
            wrap: self.session.viewport.wrap,
            lines: self.session.viewport.line_numbers,
            diagnostics: self.hud,
            block: p.selection.mode == texted_app::selection::SelectionMode::Block,
            commands: self.commands,
            styles: texted_app::styles::at(&p.snapshot, &p.selection),
        }
    }
    fn menu_command(&mut self, command: MenuCommand) {
        self.popup = None;
        if self.dialogs.open() {
            self.dialogs.intent(command.intent());
            self.window.request_redraw();
            return;
        }
        self.context = None;
        if let Some(menus) = &mut self.menus {
            menus.invalidate();
        }
        // Validate again at delivery: a native menu may have tracked while workers completed.
        if self.menu_state().enabled(command) {
            self.intent(command.intent());
        }
    }
    fn context_keyboard(&mut self) {
        if self.locked() || self.session.transfers.busy() {
            return;
        }
        let Some(frame) = &self.session.viewport.current else {
            return;
        };
        let rect = frame.layout.caret_rect;
        let x = rect.x.max(frame.config.text_x());
        let y = (rect.y + rect.height + 2.0).clamp(0.0, frame.text_height.saturating_sub(1) as f32);
        let p = self.session.buffer.client.latest();
        let _ = self
            .session
            .search
            .handle(&Intent::SearchClose, p.snapshot.clone());
        self.context = Some(ContextRequest {
            position: self.display.to_window((x, y + self.geometry().top as f32)),
            point: (0, 0),
            document: p.document,
            after: self.session.buffer.client.barrier(),
            positioned: true,
        });
        self.window.request_redraw();
    }
    pub(crate) fn context_click(&mut self) {
        if self.diary_browser.open {
            return;
        }
        self.context = None;
        let (x, y) = self.mouse.position;
        if self.locked()
            || self.session.transfers.busy()
            || self.display.to_source(self.pointer_physical).is_none()
            || self
                .session
                .viewport
                .current
                .as_ref()
                .is_none_or(|f| x < f.config.text_x() || y < 0.0 || y >= f.text_height as f32)
            || self
                .session
                .viewport
                .bar
                .is_some_and(|bar| bar.contains(x, y))
            || search_ui::hit(
                self.session.search.state.mode,
                self.display.source.0 as f32,
                x,
                y,
                self.display.pixelated,
            )
            .is_some()
        {
            return;
        }
        self.mouse.dragging = false;
        self.session.viewport.horizontal.end_drag();
        // A document popup targets the document, including Paste when the search bar was open.
        let _ = self.session.search.handle(
            &Intent::SearchClose,
            self.session.buffer.client.latest().snapshot.clone(),
        );
        self.context = Some(ContextRequest {
            position: self.pointer_physical,
            point: self.session.viewport.point(x, y),
            document: self.session.buffer.client.latest().document,
            after: self.session.buffer.client.barrier(),
            positioned: false,
        });
        self.window.request_redraw();
    }
    fn poll_context(&mut self) {
        let Some(mut request) = self.context else {
            return;
        };
        self.context = None;
        if self.locked() || self.session.transfers.busy() {
            return;
        }
        match request.advance(&self.session.buffer.client) {
            Ok(ContextStep::Wait) => self.context = Some(request),
            Ok(ContextStep::Cancel) => {}
            Ok(ContextStep::Show) => {
                self.session.viewport.input(false);
                let state = self.menu_state();
                self.popup = Some(context_menu::Popup::new(
                    self.display.to_source_clamped(request.position),
                    state,
                ));
                self.window.request_redraw();
            }
            Err(error) => self.report(Err(error)),
        }
    }
    pub(crate) fn wheel_lines(&mut self, x: f32, y: f32) {
        if self.diary_browser.open {
            self.diary_browser.navigate(if y < 0. { 1 } else { -1 });
            self.window.request_redraw();
            return;
        }
        if self.session.page.open && !self.dialogs.open() {
            self.session.page.wheel(y * 60.0);
            self.window.request_redraw();
            return;
        }
        let state = self.menu_state();
        if let Some(popup) = &mut self.popup {
            popup.navigate(y < 0., state);
            self.window.request_redraw();
            return;
        }
        if self.dialogs.open() {
            self.dialogs.navigate(y < 0.0);
        } else if self.appearance.open {
            self.appearance.wheel(
                -f64::from(y),
                self.display.source.0 as usize,
                self.appearance_height(),
                self.display.pixelated,
            );
        } else if !self.session.files.locked() {
            self.session.viewport.wheel(
                f64::from(x * self.font.char_width_px * 3.0),
                f64::from(y * self.font.line_height_px * 2.5),
                self.modifiers.shift_key(),
                &self.session.buffer.client.latest().snapshot,
                &self.font,
            );
        }
        self.window.request_redraw();
    }
    pub(crate) fn pointer_move(&mut self, x: f32, y: f32) {
        self.pointer_inside = true;
        if self.custom_cursor() {
            self.window.request_redraw();
        }
        self.pointer_physical = (x, y);
        self.mouse.position = self
            .geometry()
            .document_point(self.display.to_source_clamped((x, y)));
        let (x, y) = self.mouse.position;
        self.update_cursor();
        if self.diary_browser.open {
            return;
        }
        if self.session.page.open && !self.dialogs.open() {
            return;
        }
        self.hover_commands();
        let state = self.menu_state();
        let size = (self.display.source.0 as usize, self.appearance_height());
        if let Some(popup) = &mut self.popup {
            let scene = self.display.to_source_clamped(self.pointer_physical);
            popup.hover(size, self.display.pixelated, scene.0, scene.1, state);
            self.window.request_redraw();
            return;
        }
        if self.dialogs.open() {
            let scene = self.display.to_source_clamped(self.pointer_physical);
            if self.dialogs.hover(
                (self.display.source.0 as usize, self.appearance_height()),
                self.display.pixelated,
                scene.0,
                scene.1,
            ) {
                self.window.request_redraw();
            }
            return;
        }
        if self.appearance.open {
            let (scene_x, scene_y) = self.display.to_source_clamped(self.pointer_physical);
            // A held slider follows the pointer anywhere and applies each value it passes.
            if self.appearance.sliding() {
                let before = self.appearance.settings.clone();
                self.appearance.hover(
                    self.display.source.0 as usize,
                    self.appearance_height(),
                    scene_x,
                    scene_y,
                    self.display.pixelated,
                );
                if self.appearance.settings != before {
                    self.appearance_changed(before);
                } else {
                    self.window.request_redraw();
                }
                return;
            }
            if self.display.to_source(self.pointer_physical).is_some()
                && self.appearance.hover(
                    self.display.source.0 as usize,
                    self.appearance_height(),
                    scene_x,
                    scene_y,
                    self.display.pixelated,
                )
            {
                self.window.request_redraw();
            }
            return;
        }
        if self.locked()
            || (!self.mouse.dragging
                && !self
                    .geometry()
                    .in_document(self.display.to_source_clamped(self.pointer_physical).1))
        {
            return;
        }
        if self.session.viewport.scroll_drag(x) {
            self.window.request_redraw();
            return;
        }
        if self.mouse.dragging {
            let (line, col) = self.session.viewport.point(x, y);
            self.edit(EditorCommand::Drag { line, col }, false);
        }
    }
    pub(crate) fn pointer_button(&mut self, state: ElementState) {
        self.context = None;
        if state == ElementState::Released {
            self.mouse_function = None;
            self.dialogs.release();
            self.appearance.end_drag();
            self.update_cursor();
            self.mouse.dragging = false;
            self.session.viewport.horizontal.end_drag();
            return;
        }
        if self.diary_browser.open && !self.dialogs.open() {
            let scene = self.display.to_source_clamped(self.pointer_physical);
            let action = self.diary_browser.click(
                (self.display.source.0 as usize, self.appearance_height()),
                self.display.pixelated,
                scene.0,
                scene.1,
            );
            self.diary_action(action);
            self.window.request_redraw();
            return;
        }
        if self.session.page.open && !self.dialogs.open() {
            if let Some((x, y)) = self.display.to_source(self.pointer_physical) {
                let action = self.session.page.click_select(
                    (
                        self.display.source.0 as usize,
                        self.display.source.1 as usize,
                    ),
                    x,
                    y,
                    self.modifiers.alt_key(),
                );
                self.page_action(action);
            }
            return;
        }
        if let Some(mut popup) = self.popup.take() {
            let scene = self.display.to_source_clamped(self.pointer_physical);
            if let Some(command) = popup.click(
                (self.display.source.0 as usize, self.appearance_height()),
                self.display.pixelated,
                scene.0,
                scene.1,
                self.menu_state(),
            ) {
                self.menu_command(command);
            }
            self.window.request_redraw();
            return;
        }
        let (x, y) = self.mouse.position;
        if self.display.to_source(self.pointer_physical).is_none() {
            let before = self.appearance.settings.clone();
            if self.appearance.dismiss_dropdown() {
                self.appearance_changed(before);
            }
            return;
        }
        let scene = self.display.to_source_clamped(self.pointer_physical);
        if !self.appearance.open && !self.dialogs.open() {
            if let Some(action) = crate::diary_ui::bar_action(self.geometry(), scene.0, scene.1) {
                self.diary_action(action);
                return;
            }
        }
        if let Some(hit) = self
            .geometry()
            .hit(scene.0, scene.1, self.tab_first, self.tabs.len())
            .filter(|hit| !self.appearance.open || matches!(hit, crate::chrome::Hit::Command(_)))
        {
            use crate::chrome::Hit;
            match hit {
                Hit::Tab(index) => {
                    self.switch_tab(index);
                }
                Hit::Close(index) => {
                    if self.switch_tab(index) {
                        self.begin_close();
                    }
                }
                Hit::New => self.file_action(Action::New),
                Hit::Previous => self.tab_first = self.tab_first.saturating_sub(1),
                Hit::Next => {
                    self.tab_first = (self.tab_first + 1).min(
                        self.tabs
                            .len()
                            .saturating_sub(self.geometry().tab_capacity()),
                    )
                }
                Hit::Command(slot) => {
                    if let Some(index) = self.panel_commands().key_at(self.geometry(), slot) {
                        self.mouse_function = Some(index);
                        self.invoke_function(index);
                    }
                }
                Hit::Consumed => {}
            }
            self.window.request_redraw();
            return;
        }
        if self.dialogs.open() {
            self.dialogs.click(
                (self.display.source.0 as usize, self.appearance_height()),
                self.display.pixelated,
                scene.0,
                scene.1,
            );
            self.window.request_redraw();
            return;
        }
        if self.appearance.open {
            let before = self.appearance.settings.clone();
            let (scene_x, scene_y) = self.display.to_source_clamped(self.pointer_physical);
            self.appearance.click(
                self.display.source.0 as usize,
                self.appearance_height(),
                scene_x,
                scene_y,
                self.display.pixelated,
            );
            self.appearance_changed(before);
            return;
        }
        if let Some(action) = self.panel_help.click(self.geometry(), scene.0, scene.1) {
            use crate::status_ui::Action;
            self.panel_help.clear_hover();
            match action {
                Action::Close => self.panel_help.dismiss(),
                Action::Wrap => self.intent(Intent::ToggleWrap),
                Action::Encoding => self.session.files.documents.next_save_format(),
                Action::Reread => {
                    let documents = &self.session.files.documents;
                    if documents.path.is_some() {
                        let reopen = crate::documents::Action::Reopen(documents.reread_target());
                        let result = self.session.files.enqueue(reopen);
                        self.report(result);
                    }
                }
                Action::Consumed => {}
            }
            self.window.request_redraw();
            return;
        }
        if self.locked() {
            return;
        }
        if let Some(hit) = search_ui::hit(
            self.session.search.state.mode,
            self.display.source.0 as f32,
            x,
            y,
            self.display.pixelated,
        ) {
            match hit {
                BarHit::Focus(field) => self.session.search.focus(field),
                BarHit::Previous => self.intent(Intent::NextMatch { forward: false }),
                BarHit::Next => self.intent(Intent::NextMatch { forward: true }),
                BarHit::Replace(all) => self.intent(Intent::ReplaceMatch { all }),
                BarHit::Close => self.intent(Intent::SearchClose),
            }
            self.window.request_redraw();
            return;
        }
        if self.session.viewport.scroll_press(x, y) {
            self.mouse.dragging = false;
            self.window.request_redraw();
            return;
        }
        if self
            .session
            .viewport
            .current
            .as_ref()
            .is_none_or(|f| y >= f.text_height as f32)
        {
            return;
        }
        let gutter = self
            .session
            .viewport
            .current
            .as_ref()
            .is_some_and(|f| x < f.config.text_x());
        let kind = self.mouse.press(gutter);
        let (line, col) = self.session.viewport.point(x, y);
        self.session.snap_after = None;
        self.session.viewport.pause_follow();
        self.edit(
            EditorCommand::Pointer {
                line,
                col,
                kind,
                extend: self.modifiers.shift_key(),
                block: self.modifiers.alt_key(),
            },
            false,
        );
    }
    pub(crate) fn tick(&mut self) -> bool {
        if self.saving_session() {
            match self.store.as_mut().and_then(|store| store.poll()) {
                Some(Ok(())) => return true,
                Some(Err(error)) => self.session_save_failed(error),
                None => {}
            }
            return false;
        }
        if self
            .next_effect_frame
            .is_some_and(|at| at <= Instant::now())
        {
            self.next_effect_frame = None;
            self.window.request_redraw();
        }
        if self.failed && self.store.is_some() {
            // Nobody can answer an invisible dialog; a failed session write is retried.
            if self.dialogs.open() {
                self.dialogs.cancel();
            }
            if !self.hot_exit {
                self.begin_quit();
            }
        }
        self.poll_hands();
        self.poll_dialogs();
        let action = self.diary_browser.poll();
        self.diary_action(action);
        // A busy tab cannot be switched away from, so leave the result until it settles.
        let diary_done = self
            .diary
            .as_ref()
            .filter(|_| self.session.settled())
            .and_then(|receive| match receive.try_recv() {
                Ok(result) => Some(result),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Обробку щоденника зупинено".into()))
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
            });
        if let Some(result) = diary_done {
            self.diary = None;
            match result {
                Ok((path, true)) => self.open_tab(Action::OpenDirectory(path)),
                Ok((path, false)) => {
                    let existing = self.tab_for_path(&path);
                    let destination = existing.map(|index| {
                        if index == self.active {
                            self.session.id
                        } else {
                            self.tabs[index].as_ref().expect("inactive tab").id
                        }
                    });
                    self.open_tab(Action::OpenPath(path));
                    self.diary_seek_end = Some(destination.unwrap_or(self.session.id).into());
                    let before = self.appearance.settings.clone();
                    self.appearance.settings.typewriter = true;
                    self.appearance_changed(before);
                }
                Err(error) => self.session.message = Some(error),
            }
            self.window.request_redraw();
        }
        self.finish_diary_open();
        if self.session.settled() {
            if let Some(action) = self.diary_retry.take() {
                self.diary_action(*action);
            }
        }
        self.session.autosave_diary(self.hot_exit || self.quitting);
        for tab in self.tabs.iter_mut().flatten() {
            if !tab
                .files
                .documents
                .path
                .as_deref()
                .is_some_and(texted_app::journal::managed)
            {
                continue;
            }
            for done in tab.buffer.client.drain() {
                if let Err(error) = done.result {
                    tab.message = Some(error);
                }
            }
            tab.autosave_diary(self.hot_exit || self.quitting);
            if let Err(error) = tab.files.poll(&tab.buffer.client, tab.transfers.busy()) {
                tab.message = Some(error);
            }
            if let Some(notice) = tab.files.notice.take() {
                tab.message = Some(notice);
            }
        }
        if let Some(result) = self.styles.poll() {
            match result {
                Ok(done) => {
                    self.session.page.set_styles(&done.catalog.styles);
                    for session in self.tabs.iter_mut().flatten() {
                        session.page.set_styles(&done.catalog.styles);
                    }
                    if let Some(name) = done.saved {
                        let message = format!("Композицію збережено: {name}");
                        self.session.page.style_status(message.clone());
                        self.session.message = Some(message);
                    }
                    if !done.catalog.warnings.is_empty() {
                        let message = format!(
                            "Бібліотека композицій: недоступних файлів — {}",
                            done.catalog.warnings.len()
                        );
                        self.session.page.style_status(message.clone());
                        self.session.message = Some(message);
                    }
                }
                Err(error) => {
                    let message = format!("Бібліотека композицій: {error}");
                    self.session.page.style_status(message.clone());
                    self.session.message = Some(message);
                }
            }
            self.window.request_redraw();
        }
        if let Some(result) = self.output.poll() {
            self.session.message = Some(match result {
                Ok(crate::publication_output::Done::Saved(report)) => {
                    format!("PDF експортовано: {} стор.", report.pages)
                }
                Ok(crate::publication_output::Done::Cancelled) => "Експорт PDF скасовано".into(),
                Ok(crate::publication_output::Done::Print(output)) => {
                    match crate::publication_print::launch_prepared(output) {
                        Ok(request) => {
                            format!("Діалог друку: {} стор.", request.report.pages)
                        }
                        Err(error) => error,
                    }
                }
                Err(error) => format!("Видання: {error}"),
            });
            self.window.request_redraw();
        }
        // Opening a project switches tabs, which a busy tab does not allow.
        let project_done = if self.session.settled() {
            self.project.poll()
        } else {
            None
        };
        if let Some(result) = project_done {
            match result {
                Ok(crate::publication_project::Done::Saved) => {
                    self.session.message = Some("Проєкт видання збережено".into())
                }
                Ok(crate::publication_project::Done::Open(project)) => {
                    self.open_tab(Action::New);
                    self.session.page.restore(project.settings);
                    if let Err(error) = submit(
                        &self.session.buffer.client,
                        Command::LoadAnnotated {
                            content: ropey::Rope::from_str(&project.text),
                            paragraphs: project.paragraphs,
                            handwriting: project.handwriting.map(Box::new),
                        },
                    ) {
                        self.session.message = Some(error);
                    } else {
                        self.session.message = Some("Проєкт видання відкрито".into());
                    }
                }
                Err(error) => self.session.message = Some(format!("Проєкт видання: {error}")),
            }
            self.window.request_redraw();
        }
        if let Some(result) = self.preferences.as_mut().and_then(Preferences::poll) {
            match result {
                Ok(()) => self.appearance.save_status = "Збережено".into(),
                Err(error) => {
                    self.appearance.save_status = "Не вдалося зберегти налаштування".into();
                    self.session.message =
                        Some(format!("Налаштування оформлення не збережено: {error}"));
                }
            }
            self.window.request_redraw();
        }
        for done in self.session.buffer.client.drain() {
            if let Err(error) = done.result {
                self.session.message = Some(error);
            }
        }
        let result = self
            .session
            .transfers
            .poll(&self.session.buffer.client, &mut self.session.search);
        self.report_if_error(result);
        match self
            .session
            .files
            .poll(&self.session.buffer.client, self.session.transfers.busy())
        {
            Ok(true) => {
                if self.tabs.len() == 1 {
                    // The last tab was closed on purpose, so the next start begins empty.
                    if let Some(store) = &mut self.store {
                        if let Err(error) = store.save(Default::default()) {
                            self.session_save_failed(error);
                        }
                        return false;
                    }
                    return true;
                }
                self.remove_active();
                if self.quitting {
                    self.begin_close();
                }
                return false;
            }
            Err(error) => self.session.message = Some(error),
            _ => {}
        }
        if let Some(notice) = self.session.files.notice.take() {
            self.session.message = Some(notice);
        }
        if self.closing && self.session.files.idle() {
            self.closing = false;
            self.abort_quit(); // A cancelled sheet/save aborts the quit sequence.
        }
        if self.hot_exit
            && self.session.settled()
            && self.tabs.iter().flatten().all(|tab| {
                !tab.files
                    .documents
                    .path
                    .as_deref()
                    .is_some_and(texted_app::journal::managed)
                    || tab.settled()
            })
        {
            if let Some(action) = self.pending_open.pop_front() {
                self.open_tab(action);
            } else {
                self.hot_exit = false;
                if let Some(index) = self.restore_active.take() {
                    self.switch_tab(index);
                }
                match self.keep_tabs() {
                    Ok(()) => self.window.set_title("Збереження вкладок — Сувій"),
                    Err(error) => self.session_save_failed(error),
                }
                return false;
            }
        }
        if !self.closing && !self.quitting && !self.hot_exit && self.session.settled() {
            if let Some(action) = self.pending_open.pop_front() {
                self.open_tab(action);
            } else if let Some(index) = self.restore_active.take() {
                self.switch_tab(index);
            }
        }
        if self.session.files.reset {
            self.session.files.reset = false;
            self.context = None;
            self.session.viewport.reset();
            self.session.search.reset();
            self.mouse = Mouse::new();
            self.session.snap_after = None;
            self.session.message = None;
        }
        let published = self.session.buffer.client.latest();
        if self
            .session
            .snap_after
            .is_some_and(|s| published.completed_through >= s)
        {
            self.session.snap_after = None;
            self.session.viewport.input(true);
        }
        if !self.session.files.locked()
            && published.busy.is_none()
            && published.completed_through >= self.session.buffer.client.barrier()
        {
            if self.session.search.state.mode != SearchBarMode::Closed {
                self.session.search.state.submit(published.snapshot.clone());
            }
            if let Some((revision, (start, end))) = self.session.search.state.poll() {
                match submit(
                    &self.session.buffer.client,
                    Command::Edit(EditorCommand::SelectOffsets {
                        revision,
                        start,
                        end,
                    }),
                ) {
                    Ok(sequence) => self.session.snap_after = Some(sequence),
                    Err(error) => self.session.message = Some(error),
                }
            }
        }
        if let Some(error) = self.session.search.state.error.take() {
            self.session.message = Some(error);
        }
        let title = if let Some(message) = &self.session.message {
            format!(
                "{message} — {}",
                self.session.files.documents.title(&published.snapshot)
            )
        } else {
            format!(
                "{}{}",
                self.session.files.documents.title(&published.snapshot),
                if self.session.transfers.busy() {
                    " (Буфер обміну…)"
                } else if published.busy.is_some() {
                    " (Обробка… Esc — скасувати)"
                } else {
                    ""
                }
            )
        };
        self.window.set_title(&title);
        let state = self.menu_state();
        if let Some(menus) = &mut self.menus {
            menus.update(state);
        }
        self.poll_context();
        if self
            .command_flash
            .is_some_and(|(_, at)| at.elapsed() >= Duration::from_millis(160))
        {
            self.command_flash = None;
            self.window.request_redraw();
        }
        if self.panel_help.tick() {
            self.window.request_redraw();
        }
        // A failed window no longer paints, so asking it to would only spin.
        if self.failed {
            return false;
        }
        if (!self.session.page.open
            && !self.reading
            && self.session.viewport.blink.elapsed() >= Duration::from_millis(500))
            // An editor's caret draws a newly opened text; a page without one asks itself.
            || (self.reading && self.session.viewport.current.is_none())
            || self.session.search.state.pending
            || published.busy.is_some()
        {
            self.window.request_redraw();
        }
        false
    }
    fn report_if_error(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            self.session.message = Some(error);
            self.window.request_redraw();
        }
    }
    pub(crate) fn redraw(&mut self) {
        self.poll_dialogs();
        if self.failed {
            return;
        }
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if self.session.page.open {
            let display = ScreenMapping::new((size.width, size.height), None);
            let p = self.session.buffer.client.latest();
            self.session.page.paint(
                &mut self.draws,
                (size.width as usize, size.height as usize),
                p.document,
                &p.snapshot,
                crate::publication::DEFAULT_FONT,
            );
            self.dialogs.paint(
                &mut self.draws,
                &mut self.ui_font,
                (size.width as usize, size.height as usize),
                false,
                &self.appearance.palette,
            );
            self.next_effect_frame = None;
            self.lace_motion = None;
            match self
                .renderer
                .render(&self.draws, size.width, size.height, display)
            {
                Ok(true) => {
                    self.display = display;
                    self.update_cursor();
                }
                Ok(false) => self.window.request_redraw(),
                Err(error) => {
                    self.session.page.close();
                    self.report(Err(format!("Помилка перегляду сторінки: {error}")));
                }
            }
            return;
        }
        let mut display = self.with_effects(ScreenMapping::new(
            (size.width, size.height),
            self.resolution(),
        ));
        let (width, scene_height) = display.source;
        let (text_inset, document_inset) = self.chrome_insets();
        let geometry = crate::chrome::Geometry::new(
            width as usize,
            scene_height as usize,
            display.pixelated,
            self.commands,
        )
        .bare(self.reading)
        .with_inset(document_inset)
        .with_diary(self.diary_day().is_some());
        if !self.window.is_terminal()
            && !self.dialogs.open()
            && self.popup.is_none()
            && !self.diary_browser.open
        {
            display.backdrop = self.appearance.settings.visuals().background;
            display.backdrop_rect = [
                0.,
                geometry.document_top() as f32 / scene_height as f32,
                1.,
                geometry.document_height() as f32 / scene_height as f32,
            ];
            let r = self.appearance.background_exclusion(
                width as usize,
                geometry.above_commands(),
                display.pixelated,
            );
            display.backdrop_exclusion = [
                r[0] / width as f32,
                r[1] / scene_height as f32,
                r[2] / width as f32,
                r[3] / scene_height as f32,
            ];
        }
        self.session.viewport.reading = self.reading;
        self.session.viewport.text_inset = text_inset;
        self.session.viewport.typewriter = self.appearance.settings.typewriter;
        self.session.viewport.writing_columns = self.appearance.settings.writing_columns;
        let p = self.session.buffer.client.latest();
        self.font.bind_snapshot(&p.snapshot, self.editing);
        let initials = self.appearance.settings.editor_initial_style;
        self.session.viewport.initials = initials.layout(
            self.appearance.settings.editor_initials && !self.window.is_terminal(),
            if self.font.is_vector() {
                self.appearance.settings.vector_typography.pixels()
            } else {
                self.font.line_height_px
            },
        );
        self.font.initial_art = initials.art;
        let height = geometry.document_height() as u32;
        let start = Instant::now();
        let words = self.stats.update(
            (u128::from(self.session.id) << 64) | u128::from(p.document),
            &p.snapshot,
        );
        let frame =
            self.session
                .viewport
                .prepare(&p.snapshot, &self.font, width as usize, height as usize);
        self.session
            .search
            .state
            .set_view(&p.snapshot, &frame.layout);
        let visuals = self.appearance.settings.visuals();
        let unmarked = Default::default();
        let emissions = self.spark_feedback.take(self.session.id, &p);
        let pen_selected = visuals.lace.styles.caret_sparks
            && visuals
                .lace
                .styles
                .typing_particles
                .motion
                .contains(crate::lace::sparks::Motion::Pen)
            && !self.window.is_cells();
        self.typing_pen
            .show_guide(visuals.lace.styles.typing_particles.guide);
        self.typing_pen.begin_frame(
            (u128::from(self.session.id) << 64) | u128::from(p.document),
            p.snapshot.revision,
            p.snapshot.content.len_bytes(),
            p.snapshot.cursor_offset,
            self.lace_clock.elapsed().as_secs_f64(),
            pen_selected,
        );
        self.font.initials.begin_frame(
            (u128::from(self.session.id) << 64) | u128::from(p.document),
            self.lace_clock.elapsed().as_secs_f64(),
            initials.pen && !pen_selected && !self.window.is_terminal(),
        );
        for &offset in &emissions {
            let scalar = p.snapshot.content.byte_to_char(offset);
            if scalar == 0 {
                continue;
            }
            let byte = p.snapshot.content.char_to_byte(scalar - 1);
            let (line, col) = p.snapshot.offset_to_line_col(byte);
            if let Some(cap) = frame
                .layout
                .visible_lines
                .iter()
                .filter(|row| row.line_index == line)
                .find_map(|row| row.initial)
                .filter(|cap| cap.col == col)
            {
                self.font.initials.start(line, col, cap.ch);
            }
        }
        let window = !self.window.is_terminal();
        self.draws.shadow = (visuals.shadow && window).then_some(crate::graphics::TextShadow {
            x: visuals.shadow_x,
            y: visuals.shadow_y,
            color: self.appearance.palette.shadow,
        });
        // Tiles use the interface font's pixel, as the wallpaper draws them from its font.
        self.draws.frame = match visuals.border {
            texted_app::visuals::Border::Lines => None,
            border => window.then_some(crate::graphics::Frame {
                double: border == texted_app::visuals::Border::Double,
                pixel: self.ui_font.pixel_px(),
                corner_inset: visuals.corner_inset,
            }),
        };
        // Lace only when it is on and the face can carry it; never on cell terminals.
        let lace = visuals.lace;
        if self.font.is_vector() && lace.enabled {
            let lines = &frame.layout.visible_lines;
            let edges = crate::viewport::edge_rows_with(
                &p.snapshot,
                &frame.config,
                lines,
                crate::viewport::LACE_MARGIN,
                self.font.measurer(),
            );
            let extended: Vec<_> = edges[0]
                .iter()
                .chain(lines)
                .chain(&edges[1])
                .cloned()
                .collect();
            let rows: Vec<_> = extended
                .iter()
                .map(|l| layer::Row {
                    line: l.line_index,
                    start_col: l.start_col,
                    text: &l.text,
                })
                .collect();
            let document = DocumentKey {
                id: (u128::from(self.session.id) << 64) | u128::from(p.document),
                revision: p.snapshot.revision,
            };
            let anchors = if lace.styles.dividers || lace.styles.flourishes {
                self.ornaments.update(document, &p.snapshot, &rows)
            } else {
                self.ornaments.clear();
                Vec::new()
            };
            self.vector_lace.prepare(
                document,
                &extended,
                &frame.config,
                self.font.vector_font().unwrap(),
                &anchors,
                lace,
                self.appearance.palette,
                self.lace_clock.elapsed().as_secs_f64(),
            );
        } else {
            self.vector_lace.clear();
            if self.font.is_vector() {
                self.ornaments.clear();
            }
        }
        let lace_layer = match &self.lace_face {
            Some((id, Ok(metrics))) if lace.enabled && *id == self.font.face_id() => {
                let key = FaceKey {
                    id: *id,
                    cell: [
                        metrics.width,
                        (self.font.line_height_px / self.font.pixel_px()).round() as u16,
                    ],
                    serifs: lace.serifs,
                };
                // The rows `paint_text` draws (a prefix of the visible lines) and hidden rows
                // beyond each edge, so connections across the edges do not depend on what
                // is on screen.
                let lines = &frame.layout.visible_lines;
                let drawn =
                    editor_view::drawn_rows(lines, self.font.line_height_px, frame.text_height);
                let edges = crate::viewport::edge_rows(
                    &p.snapshot,
                    &frame.config,
                    &lines[..drawn],
                    crate::viewport::LACE_MARGIN,
                );
                let rows = crate::viewport::lace_rows(&edges, &lines[..drawn]);
                let settings = layer::Settings {
                    density: lace.density,
                    spacing: lace.spacing,
                    seed: lace.seed,
                };
                let palette = &self.appearance.palette;
                let colours = texted_app::visuals::LaceStyle::ALL
                    .map(|s| lace.styles.get(s).colour.resolve(palette));
                let document = DocumentKey {
                    id: (u128::from(self.session.id) << 64) | u128::from(p.document),
                    revision: p.snapshot.revision,
                };
                let anchors = if lace.styles.dividers || lace.styles.flourishes {
                    self.ornaments.update(document, &p.snapshot, &rows)
                } else {
                    self.ornaments.clear();
                    Vec::new()
                };
                let spots = crate::lace::ornaments::project(
                    &anchors,
                    &rows,
                    frame.config.word_wrap.then(|| frame.config.columns()),
                    lace.styles.dividers,
                    lace.styles.flourishes,
                );
                let shown = self.lace.place(
                    key,
                    self.font.face(),
                    *metrics,
                    document,
                    &rows,
                    &spots,
                    settings,
                    &lace.styles,
                    self.lace_clock.elapsed().as_secs_f64(),
                );
                Some(editor_view::LaceLayer {
                    placed: shown.placed,
                    looks: shown.looks,
                    extras: shown.extras,
                    colours,
                    first_row: -(edges[0].len() as isize),
                    strength: lace.strength,
                })
            }
            _ => {
                if !self.font.is_vector() {
                    self.ornaments.clear();
                }
                None
            }
        };
        let lace_drawn = lace_layer.is_some();
        let text_draws = editor_view::paint_with_ornaments(
            &mut self.draws,
            &mut self.font,
            &mut self.ui_font,
            &ViewModel {
                compact: display.pixelated,
                palette: &self.appearance.palette,
                snap: &p.snapshot,
                layout: &frame.layout,
                config: &frame.config,
                // The system marks the selection of a page it handles.
                selection: if self.reading {
                    &unmarked
                } else {
                    &p.selection
                },
                search_state: &self.session.search.state,
                width: width as usize,
                height: height as usize,
                text_height: frame.text_height,
                line_digits: frame.line_digits,
                caret_visible: self.session.viewport.caret
                    && !self.reading
                    && !self.dialogs.open()
                    && !self.appearance.open
                    && !self.diary_browser.open
                    && self.popup.is_none(),
                current_scrollbar: self.session.viewport.bar,
                show_perf_hud: self.hud,
                gpu_name: self.renderer.description(),
                frame_start: start,
                layout_time: frame.layout_time,
                lace: lace_layer,
            },
            &self.vector_lace.items,
        );
        self.session.viewport.lifted = self.font.lifted();
        if visuals.lace.styles.caret_sparks && !self.window.is_cells() {
            let colour =
                crate::typing_effects::colour(visuals.lace.styles, &self.appearance.palette);
            let clock = self.lace_clock.elapsed().as_secs_f64();
            for offset in emissions {
                let (line, col) = p.snapshot.offset_to_line_col(offset);
                let Some(row) = frame.layout.visible_lines.iter().find(|r| {
                    r.line_index == line
                        && col >= r.start_col
                        && col <= r.end_col
                        && (!frame.config.word_wrap || col < r.end_col || !r.continues)
                }) else {
                    continue;
                };
                let at = if offset == p.snapshot.cursor_offset {
                    [frame.layout.caret_rect.x, frame.layout.caret_rect.y]
                } else {
                    [row.x_for_col(&frame.config, col), row.y_px]
                };
                if at[0] < 0. || at[1] < 0. {
                    continue;
                }
                let bounds = crate::typing_effects::letter_bounds(
                    &p.snapshot,
                    &frame.layout,
                    &frame.config,
                    offset,
                );
                let roof = bounds
                    .map(|bounds| {
                        crate::typing_effects::ink_roof(
                            &self.draws.draws[text_draws.clone()],
                            bounds,
                            self.appearance.palette.bg,
                        )
                    })
                    .unwrap_or_else(|| crate::lace::sparks::Roof {
                        left: at[0],
                        step: 1.,
                        heights: Vec::new(),
                    });
                self.sparks.spawn_on(
                    [at[0], at[1] + 2. + self.font.line_height_px * 0.4],
                    &roof,
                    colour,
                    clock,
                    self.font.pixel_px(),
                    visuals.lace.styles.typing_particles,
                );
                // Particles take turns; the pen writes every letter, or those in between
                // would appear ready-made.
                // A finger only moves the caret, so nothing is written anew there.
                if pen_selected && (self.spark_feedback.wrote() || !self.reading) {
                    if let Some(bounds) = bounds {
                        self.typing_pen.start_letter(
                            &self.draws.draws[text_draws.clone()],
                            bounds,
                            clock,
                            visuals.lace.styles.typing_particles.lifetime,
                            colour,
                            self.appearance.palette.bg,
                            p.snapshot
                                .content
                                .byte_to_char(offset)
                                .checked_sub(1)
                                .map(|i| p.snapshot.content.char(i)),
                        );
                    }
                }
            }
        }
        let tips = self.typing_pen.apply(
            &mut self.draws.draws[text_draws],
            self.lace_clock.elapsed().as_secs_f64(),
        );
        let caret = self
            .editing
            .then(|| p.snapshot.offset_to_line_col(p.snapshot.cursor_offset));
        self.row_ink.paint(
            &mut self.draws.draws,
            self.font.kept(),
            self.appearance.settings.writing,
            caret,
        );
        crate::typing_pen::paint_tips(
            &mut self.draws,
            tips,
            [
                frame.config.text_x(),
                0.,
                frame.config.width_px - 8.,
                frame.text_height as f32,
            ],
        );
        self.lace_motion = if lace_drawn {
            self.lace.motion_until()
        } else {
            self.vector_lace.next_motion
        };
        if !self.appearance.settings.visuals().lace.styles.caret_sparks {
            self.sparks.clear();
        }
        if !self.sparks.is_empty() {
            let clock = self.lace_clock.elapsed().as_secs_f64();
            crate::typing_effects::paint(
                &mut self.draws,
                (width as usize, height as usize),
                crate::appearance_ui::Rect {
                    x: 0,
                    y: 0,
                    w: width as usize,
                    h: height as usize,
                },
                self.sparks.live(clock),
                self.appearance.palette.bg,
            );
        }
        let shift = self.session.viewport.shift();
        self.draws
            .translate(0.0, geometry.document_top() as f32 - shift);
        let labels: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                if index == self.active {
                    self.session.label()
                } else {
                    tab.as_ref().expect("inactive tab").label()
                }
            })
            .collect();
        if !self.reading {
            let commands = self.panel_commands();
            crate::chrome::paint(
                &mut self.draws,
                &mut self.ui_font,
                geometry,
                &self.appearance.palette,
                &labels,
                self.active,
                self.tab_first,
                &commands,
                crate::chrome::Feedback {
                    hover: self.command_hover,
                    pressed: self
                        .key_function
                        .or(self.mouse_function)
                        .or(self.command_flash.map(|(key, _)| key)),
                },
            );
        }
        self.panel_help.paint(
            &mut self.draws,
            &mut self.ui_font,
            &crate::status_ui::Model {
                geometry,
                palette: &self.appearance.palette,
                snap: &p.snapshot,
                selection: &p.selection,
                words,
                cur_line: frame.cur_line,
                cur_col: frame.cur_col,
                word_wrap: self.session.viewport.wrap,
                format: self.session.files.documents.format_name(),
                reread: self
                    .session
                    .files
                    .documents
                    .path
                    .as_ref()
                    .map(|_| self.session.files.documents.reread_target().name()),
                ending: self.session.files.documents.ending,
            },
        );
        if let Some(day) = self.diary_day() {
            crate::diary_ui::paint_bar(
                &mut self.draws,
                &mut self.ui_font,
                geometry,
                &self.appearance.palette,
                &day,
                self.session.files.documents.save_state(&p.snapshot),
            );
        }
        self.diary_browser.paint(
            &mut self.draws,
            &mut self.ui_font,
            (width as usize, geometry.above_commands()),
            display.pixelated,
            &self.appearance.palette,
        );
        self.appearance.paint(
            &mut self.draws,
            &mut self.ui_font,
            width as usize,
            geometry.above_commands(),
            display.pixelated,
        );
        if let Some((note, _)) = &self.hand_note {
            crate::status_ui::paint_note(
                &mut self.draws,
                &mut self.ui_font,
                geometry,
                &self.appearance.palette,
                note,
            );
        }
        let state = self.menu_state();
        if let Some(popup) = &mut self.popup {
            popup.paint(
                &mut self.draws,
                &mut self.ui_font,
                (width as usize, geometry.above_commands()),
                display.pixelated,
                state,
                self.appearance.palette,
            );
        }
        self.dialogs.paint(
            &mut self.draws,
            &mut self.ui_font,
            (width as usize, geometry.above_commands()),
            display.pixelated,
            &self.appearance.palette,
        );
        if self.custom_cursor() {
            if let Some((x, y)) = display.to_source(self.pointer_physical) {
                let shape = self.pointer_shape();
                crate::cursor_ui::paint(
                    &mut self.draws,
                    [width as f32, scene_height as f32],
                    [x, y],
                    self.appearance.settings.mouse_cursor,
                    shape,
                    display.pixelated,
                );
            }
        }
        match self
            .renderer
            .render(&self.draws, size.width, size.height, display)
        {
            Ok(true) => {
                self.session.viewport.current = Some(frame);
                self.display = display;
                self.mouse.position = self
                    .geometry()
                    .document_point(self.display.to_source_clamped(self.pointer_physical));
                self.update_cursor();
                // Moving effects advance at the Visuals frame rate while the window is in use.
                let visuals = self.appearance.settings.visuals();
                let effects = (visuals.animated() && self.focused && !self.window.is_terminal())
                    .then(|| {
                        Instant::now() + Duration::from_secs_f64(1.0 / f64::from(visuals.fps))
                    });
                // Lace flicker and growth while the window is in use; sparks until they go out.
                let lace = self
                    .lace_motion
                    .filter(|_| self.focused)
                    .map(|at| self.lace_clock + Duration::from_secs_f64(at.max(0.0)));
                let sparks =
                    (!self.sparks.is_empty()).then(|| Instant::now() + Duration::from_millis(16));
                let preview = (self.focused && self.appearance.motion_preview_active())
                    .then(|| Instant::now() + Duration::from_millis(33));
                let pen = (self.focused
                    && (self.font.initials.active() || self.typing_pen.active()))
                // The shell's screen shows every stroke's growth smoothly.
                .then(|| {
                    Instant::now() + Duration::from_millis(if self.reading { 16 } else { 33 })
                });
                self.next_effect_frame = [effects, lace, sparks, preview, pen]
                    .into_iter()
                    .flatten()
                    .min();
            }
            Ok(false) => self.window.request_redraw(),
            Err(error) => {
                self.failed = true;
                self.render_failure = Some(error.clone());
                self.next_effect_frame = None;
                if self.store.is_some() {
                    // The window can no longer show a question, so keep every tab with its
                    // unsaved text for the next start and leave. runtime.rs reports why.
                    self.begin_quit();
                    return;
                }
                let _=self.session.files.enqueue(Action::ReportError(format!("Помилка відображення: {error}. Сувій закриється; перед закриттям можна зберегти зміни.")));
                let _ = self.session.files.enqueue(Action::Close);
            }
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.window.set_cursor_visible(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_store::{SessionStore, TabState};
    use texted_io::{LineEnding, TextEncoding};

    #[test]
    fn diary_command_opens_once_appends_at_caret_and_saves_without_resetting_style() {
        use crate::keys::{Key, KeyCode, NamedKey, PhysicalKey};
        // Child process isolates the diary directory from both the user's files
        // and other parallel tests; no process-global environment is mutated.
        if std::env::var_os("SUVIY_DIARY_TEST_CHILD").is_none() {
            let root = std::env::temp_dir().join(format!("suviy-diary-ui-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let status=std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact","app::tests::diary_command_opens_once_appends_at_caret_and_saves_without_resetting_style","--nocapture"]).env("SUVIY_DIARY_TEST_CHILD","1").env("SUVIY_DIARY_DIR",&root).status().unwrap();
            let _ = std::fs::remove_dir_all(root);
            assert!(status.success());
            return;
        }
        let mut app = App::from_shell(
            Shell {
                host: Host::cells(100, 30, Default::default()),
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        let pump = |app: &mut App| {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                app.tick();
                if app.diary.is_none() && app.diary_seek_end.is_none() && app.session.settled() {
                    break;
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let diary = Key::Named(NamedKey::F12);
        app.key(&KeyInput {
            physical: PhysicalKey::Code(KeyCode::F12),
            logical: &diary,
            text: None,
            modifiers: ModifiersState::empty(),
        });
        pump(&mut app);
        assert!(app.appearance.settings.typewriter);
        assert_eq!(app.tabs.len(), 1);
        let path = app.session.files.documents.path.clone().unwrap();
        assert!(texted_app::journal::managed(&path));
        let diary_path = path.clone();
        let p = app.session.buffer.client.latest();
        assert_eq!(p.snapshot.cursor_offset, p.snapshot.total_bytes);
        app.edit(EditorCommand::Insert("Запис із редактора.\n".into()), true);
        pump(&mut app);
        app.session.autosave_diary(true);
        pump(&mut app);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.ends_with("Запис із редактора.\n"));
        let mut settings = app.session.page.settings();
        settings.font_points = 18;
        app.session.page.restore(settings);
        app.intent(Intent::Diary { browse: false });
        pump(&mut app);
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.session.page.settings(), settings);
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
        // F12 while another tab is busy waits for it and still reaches the open entry.
        app.open_tab(Action::New);
        pump(&mut app);
        assert_ne!(app.session.files.documents.path.as_ref(), Some(&diary_path));
        app.intent(Intent::Diary { browse: false });
        let (hold, receive) = std::sync::mpsc::channel();
        app.diary = Some(receive);
        hold.send(Ok((diary_path.clone(), false))).unwrap();
        // The buffer has a thread of its own and may finish before this one looks again.
        let busy = (0..50).any(|_| {
            app.edit(EditorCommand::Insert("ї".repeat(200_000)), true);
            app.edit(EditorCommand::Insert("є".into()), true);
            !app.session.settled()
        });
        assert!(busy);
        pump(&mut app);
        assert_eq!(app.session.files.documents.path.as_ref(), Some(&diary_path));
        assert_eq!(app.tabs.len(), 2);
        app.edit(
            EditorCommand::Insert("Запис перед іншою вкладкою.\n".into()),
            true,
        );
        pump(&mut app);
        app.open_tab(Action::New);
        for tab in app.tabs.iter_mut().flatten() {
            tab.autosave_diary(true);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.tabs.iter().flatten().any(|tab| !tab.settled()) {
            app.tick();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        let path = texted_app::journal::entry_path(
            &texted_app::journal::directory().unwrap(),
            &texted_app::journal::today().unwrap(),
        )
        .unwrap();
        assert!(std::fs::read_to_string(path)
            .unwrap()
            .ends_with("Запис перед іншою вкладкою.\n"));
        let typewriter = Key::Named(NamedKey::F6);
        app.set_modifiers(ModifiersState::SHIFT);
        app.key(&KeyInput {
            physical: PhysicalKey::Code(KeyCode::F6),
            logical: &typewriter,
            text: None,
            modifiers: ModifiersState::SHIFT,
        });
        app.set_modifiers(ModifiersState::empty());
        assert!(!app.appearance.settings.typewriter);
        app.open_tab(Action::OpenDirectory(
            texted_app::journal::directory().unwrap(),
        ));
        assert_eq!(
            app.session.page.settings(),
            texted_app::journal::publication_settings(),
            "Diary history must get the same initial recipe as today's entry"
        );
    }
    #[test]
    fn delayed_diary_end_belongs_to_its_tab_after_navigation() {
        let mut app = App::from_shell(
            Shell {
                host: Host::cells(100, 30, Default::default()),
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        let pump = |app: &mut App| {
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                app.tick();
                if app.session.settled() {
                    break;
                }
                assert!(Instant::now() < until);
                std::thread::yield_now();
            }
        };
        app.edit(
            EditorCommand::Insert("Щоденник, довгий запис.".into()),
            true,
        );
        pump(&mut app);
        app.edit(
            EditorCommand::Move {
                motion: texted_app::commands::Motion::DocumentStart,
                extend: false,
                block: false,
            },
            true,
        );
        pump(&mut app);
        let diary_id = app.session.id;
        app.open_tab(Action::New);
        app.edit(EditorCommand::Insert("Інша вкладка".into()), true);
        pump(&mut app);
        app.edit(
            EditorCommand::Move {
                motion: texted_app::commands::Motion::DocumentStart,
                extend: false,
                block: false,
            },
            true,
        );
        pump(&mut app);
        let active_id = app.session.id;
        app.diary_seek_end = Some(diary_id.into());
        app.finish_diary_open();
        assert_eq!(app.session.id, active_id);
        assert_eq!(app.session.buffer.client.latest().snapshot.cursor_offset, 0);
        assert!(app.diary_seek_end.is_none());
        let diary = app.tabs[0].as_ref().unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while !diary.settled() {
            assert!(Instant::now() < until);
            std::thread::yield_now();
        }
        let snap = diary.buffer.client.latest();
        assert_eq!(snap.snapshot.cursor_offset, snap.snapshot.total_bytes);
        app.diary_seek_end = Some(u64::MAX.into());
        app.finish_diary_open();
        assert!(app.diary_seek_end.is_none());
        assert_eq!(app.session.buffer.client.latest().snapshot.cursor_offset, 0);
    }
    #[test]
    fn page_and_editor_initial_settings_do_not_change_each_other() {
        use crate::publication::{InitialArt, InitialPattern, Opening, Settings};
        let host = Host::graphics(
            crate::kitty::Size {
                columns: 120,
                rows: 40,
                cell_width: 8,
                cell_height: 16,
            },
            Default::default(),
        )
        .unwrap();
        let mut app = App::from_shell(
            Shell {
                host,
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        app.appearance.settings.editor_initials = true;
        app.appearance.settings.editor_initial_style.art = InitialArt {
            pattern: InitialPattern::Embroidered,
            seed: 31,
            ..Default::default()
        };
        let editor = app.appearance.settings.clone();
        let mut page = Settings {
            initial_lines: 4,
            initial_every_paragraph: false,
            opening: Opening::Rubric,
            initial_art: InitialArt {
                pattern: InitialPattern::Botanical,
                seed: 99,
                ..Default::default()
            },
            ..Default::default()
        };
        app.session.page.restore(page);
        app.redraw();
        assert_eq!(app.font.initial_art, editor.editor_initial_style.art);
        assert!(app.session.viewport.initials.every_paragraph);
        assert!(app.session.viewport.initials.opening_line.is_none());
        page.initial_lines = 0;
        page.initial_art.seed = 101;
        page.initial_art.pattern = InitialPattern::Geometric;
        app.session.page.restore(page);
        app.redraw();
        assert_eq!(app.appearance.settings, editor);
        assert_eq!(app.font.initial_art, editor.editor_initial_style.art);
        assert!(app.session.viewport.initials.every_paragraph);
        let editor_layout = editor.editor_initial_style.layout(true, 32.);
        assert_eq!(
            editor_layout.lines, 3,
            "disabling page initials does not disable editor initials"
        );
        let snap = texted_buffer::TextBuffer::from_string("Перша частина\n\nДруга частина".into())
            .create_snapshot();
        let config = texted_layout::ViewportConfig {
            width_px: 1000.,
            height_px: 800.,
            line_height_px: 48.,
            char_width_px: 16.,
            word_wrap: true,
            initials: editor_layout,
            ..Default::default()
        };
        let view = texted_layout::LayoutEngine::compute_layout(&snap, &config, None);
        assert_eq!(
            view.visible_lines
                .iter()
                .filter(|l| l.initial.is_some() && !l.is_continuation)
                .count(),
            2
        );
        app.appearance.settings.editor_initial_style.lines = 2;
        app.appearance.settings.editor_initial_style.art.seed = 7;
        app.appearance.settings.editor_initial_style.every_paragraph = false;
        app.appearance.settings.typography.family = crate::appearance::FontFamily::Spleen;
        app.redraw();
        assert_eq!(app.font.initial_art.seed, 7);
        assert!(!app.session.viewport.initials.every_paragraph);
        assert_eq!(
            app.session.page.settings(),
            page,
            "editor settings never rewrite the page recipe"
        );
    }

    #[test]
    fn a_saved_face_changes_the_text_on_screen() {
        use crate::{appearance::VectorFontFamily, hands::library};
        let host = Host::graphics(
            crate::kitty::Size {
                columns: 100,
                rows: 40,
                cell_width: 8,
                cell_height: 16,
            },
            Default::default(),
        )
        .unwrap();
        let mut app = App::from_shell(
            Shell {
                host,
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        let root = library::tests::folder("window");
        let id = "window-test";
        library::tests::save(&root, id, id, &library::tests::letters(1.));
        let mut publish = library::tests::publish_face(&root);
        let family: VectorFontFamily = format!("hand:{id}").try_into().unwrap();
        assert_eq!(family.name(), id, "a missing face is known by its id");
        let before = app.appearance.settings.clone();
        app.appearance.settings.editor_render = crate::appearance::EditorRender::Vector;
        app.appearance.settings.vector_typography.family = family;
        app.appearance_changed(before);
        let width = |app: &App| {
            let shape = app.font.vector_font().unwrap().shape("а");
            shape.metrics.carets[1]
        };
        let fallback = width(&app);
        publish();
        app.tick();
        assert_eq!(family.name(), "Моя рука");
        let narrow = width(&app);
        assert_ne!(narrow, fallback);
        library::tests::save(&root, id, id, &library::tests::letters(1.5));
        publish();
        assert_eq!(width(&app), narrow, "the window follows on its next tick");
        app.tick();
        assert!((width(&app) / narrow - 1.5).abs() < 0.01);
        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn typed_letters_keep_the_pace_of_typing_and_pasted_text_stays_calm() {
        let host = Host::graphics(
            crate::kitty::Size {
                columns: 100,
                rows: 40,
                cell_width: 8,
                cell_height: 16,
            },
            Default::default(),
        )
        .unwrap();
        let mut app = App::from_shell(
            Shell {
                host,
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        app.appearance.settings.editor_render = crate::appearance::EditorRender::Vector;
        app.appearance.settings.vector_typography.family =
            crate::appearance::VectorFontFamily::Cursive;
        app.paste_text("вставка".into());
        for _ in 0..12 {
            app.intent(Intent::Edit(EditorCommand::Insert("ї".into())));
            std::thread::sleep(Duration::from_millis(60));
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while !app.session.settled() {
            app.tick();
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let snap = app.session.buffer.client.latest().snapshot.clone();
        assert_eq!(snap.content.len_chars(), 19);
        let pace = |at| snap.character_ids.written(at).unwrap().1;
        assert!(
            (0..8).all(|at| pace(at) == 0),
            "pasted text and the first letter"
        );
        assert!(pace(18) > 0, "a run of quick letters hurries the hand");
    }
    #[test]
    fn the_pen_writes_every_letter_in_order_even_beside_other_typing_effects() {
        let host = Host::graphics(
            crate::kitty::Size {
                columns: 200,
                rows: 60,
                cell_width: 8,
                cell_height: 16,
            },
            Default::default(),
        )
        .unwrap();
        let mut app = App::from_shell(
            Shell {
                host,
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        let settings = &mut app.appearance.settings;
        settings.editor_render = crate::appearance::EditorRender::Vector;
        settings.vector_typography.family = crate::appearance::VectorFontFamily::Chancery;
        let mut visuals = settings.visuals();
        visuals.lace.styles.caret_sparks = true;
        let motion = &mut visuals.lace.styles.typing_particles.motion;
        *motion = crate::lace::sparks::Motion::Generative.into();
        motion.toggle(crate::lace::sparks::Motion::Pen);
        settings.visuals = Some(visuals);
        let settings = app.appearance.settings.clone();
        app.font = FontEngine::with_editor_settings(&settings);
        app.redraw();
        for ch in "Людина пише".chars() {
            app.edit(EditorCommand::Insert(ch.to_string()), true);
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                app.tick();
                if app.session.settled() && app.session.snap_after.is_none() {
                    break;
                }
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            app.redraw();
            let queue = app.typing_pen.queue();
            assert!(
                ch == ' ' || queue.iter().any(|(c, ..)| *c == Some(ch)),
                "«{ch}» appeared without the pen"
            );
            for pair in queue.windows(2) {
                assert!(pair[1].1 >= pair[0].1 + pair[0].2 - 1e-9, "letters overlap");
            }
        }
    }
    #[test]
    fn editing_and_caret_navigation_emit_at_the_updated_caret_but_noops_do_not() {
        use crate::commands::{DeleteUnit, Motion, PointerKind};
        let host = Host::graphics(
            crate::kitty::Size {
                columns: 100,
                rows: 40,
                cell_width: 8,
                cell_height: 16,
            },
            Default::default(),
        )
        .unwrap();
        let mut app = App::from_shell(
            Shell {
                host,
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        let mut visuals = app.appearance.settings.visuals();
        visuals.lace.styles.caret_sparks = true;
        visuals.lace.styles.typing_particles.trails = false;
        visuals.lace.styles.typing_particles.count = 3;
        visuals.lace.styles.typing_particles.motion = crate::lace::sparks::Motion::Fountain.into();
        app.appearance.settings.visuals = Some(visuals);
        let settle = |app: &mut App| {
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                app.tick();
                if app.session.settled() && app.session.snap_after.is_none() {
                    break;
                }
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            app.redraw();
        };
        app.edit(EditorCommand::Insert("абв\nгде".into()), true);
        settle(&mut app);
        let batch = app.sparks.live(app.lace_clock.elapsed().as_secs_f64());
        assert_eq!(batch.len(), 7 * 3);
        assert!(
            batch.iter().any(|p| (p.at[0] - batch[0].at[0]).abs() > 2.),
            "a multi-character commit emits at individual letter positions"
        );
        for command in [
            EditorCommand::Insert("є".into()),
            EditorCommand::Move {
                motion: Motion::Left,
                extend: false,
                block: false,
            },
            EditorCommand::Move {
                motion: Motion::Up,
                extend: false,
                block: false,
            },
            EditorCommand::Pointer {
                line: 1,
                col: 1,
                kind: PointerKind::Character,
                extend: false,
                block: false,
            },
            EditorCommand::Drag { line: 1, col: 2 },
            EditorCommand::Delete {
                backward: true,
                unit: DeleteUnit::Character,
            },
            EditorCommand::Delete {
                backward: false,
                unit: DeleteUnit::Character,
            },
            EditorCommand::Move {
                motion: Motion::DocumentStart,
                extend: false,
                block: false,
            },
        ] {
            app.sparks.clear();
            app.edit(command, true);
            assert!(app.sparks.is_empty(), "wait for the new caret geometry");
            settle(&mut app);
            let caret = app
                .session
                .viewport
                .current
                .as_ref()
                .unwrap()
                .layout
                .caret_rect;
            let particles = app.sparks.live(app.lace_clock.elapsed().as_secs_f64());
            assert_eq!(particles.len(), 3);
            assert!(particles.iter().all(|p| (p.at[0] - caret.x).abs() < 2.));
        }
        for command in [
            EditorCommand::Move {
                motion: Motion::DocumentStart,
                extend: false,
                block: false,
            },
            EditorCommand::Delete {
                backward: true,
                unit: DeleteUnit::Character,
            },
        ] {
            app.sparks.clear();
            app.edit(command, true);
            settle(&mut app);
            assert!(app.sparks.is_empty(), "no effect for a boundary no-op");
        }
        app.pointer_move(300., 200.);
        app.redraw();
        assert!(app.sparks.is_empty(), "hover does not move the text caret");
        app.appearance
            .settings
            .visuals
            .as_mut()
            .unwrap()
            .lace
            .styles
            .caret_sparks = false;
        app.edit(EditorCommand::Insert("X".into()), true);
        settle(&mut app);
        assert!(app.sparks.is_empty());
    }

    #[test]
    fn vector_mode_keeps_the_existing_ornament_switch_enabled_and_renders_it() {
        let host = Host::graphics(
            crate::kitty::Size {
                columns: 100,
                rows: 40,
                cell_width: 8,
                cell_height: 16,
            },
            Default::default(),
        )
        .unwrap();
        let mut app = App::from_shell(
            Shell {
                host,
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        let before = app.appearance.settings.clone();
        app.appearance.settings.editor_render = crate::appearance::EditorRender::Vector;
        let mut visuals = app.appearance.settings.visuals();
        visuals.lace.enabled = true;
        visuals.lace.density = 1.;
        visuals.lace.styles.dividers = true;
        visuals.lace.styles.flourishes = true;
        app.appearance.settings.visuals = Some(visuals);
        app.appearance_changed(before);
        let text="Обрій і лоза. Гармонія слова та лінії. Україна office affinity fluent.\n\nСад навесні росте повільно.";
        app.edit(EditorCommand::Insert(text.into()), true);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            app.tick();
            if app.settled() && app.session.snap_after.is_none() {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        app.redraw();
        assert!(app.font.is_vector() && app.lace_face.is_none());
        assert!(
            !app.vector_lace.items.is_empty(),
            "Vector must not silently turn the ornament layer off"
        );
        let before = app.session.buffer.client.latest();
        app.intent(Intent::ToggleEditorRender);
        app.redraw();
        assert!(!app.font.is_vector() && app.appearance.settings.visuals().lace.enabled);
        app.intent(Intent::ToggleEditorRender);
        app.redraw();
        assert!(app.font.is_vector() && !app.vector_lace.items.is_empty());
        let after = app.session.buffer.client.latest();
        assert_eq!(before.snapshot.content, after.snapshot.content);
        assert_eq!(before.snapshot.cursor_offset, after.snapshot.cursor_offset);
        assert_eq!(app.appearance.settings.visuals().lace, visuals.lace);
    }
    #[test]
    fn typewriter_pointer_gestures_keep_the_paper_still_in_pixel_and_vector_modes() {
        for vector in [false, true] {
            let host = Host::graphics(
                crate::kitty::Size {
                    columns: 100,
                    rows: 40,
                    cell_width: 8,
                    cell_height: 16,
                },
                Default::default(),
            )
            .unwrap();
            let mut app = App::from_shell(
                Shell {
                    host,
                    renderer: RenderBackend::cells(None),
                    menus: None,
                    wake: Arc::new(|| {}),
                    preferences: None,
                },
                vec![],
            );
            let before = app.appearance.settings.clone();
            app.appearance.settings.typewriter = true;
            if vector {
                app.appearance.settings.editor_render = crate::appearance::EditorRender::Vector;
            }
            app.appearance_changed(before);
            let content = (0..20)
                .map(|i| format!("Row {i} ABCDEF\n"))
                .collect::<String>();
            app.edit(EditorCommand::Insert(content.clone()), true);
            let wait = |app: &mut App| {
                let deadline = Instant::now() + Duration::from_secs(3);
                loop {
                    app.tick();
                    if app.settled() && app.session.snap_after.is_none() {
                        break;
                    }
                    assert!(Instant::now() < deadline);
                    std::thread::yield_now();
                }
            };
            wait(&mut app);
            app.redraw();
            let frame = app.session.viewport.current.as_ref().unwrap();
            let caret_row = frame
                .layout
                .visible_lines
                .iter()
                .position(|r| r.line_index == frame.cur_line)
                .unwrap();
            let row = frame.layout.visible_lines[caret_row - 2].clone();
            let x = row.x_for_col(&frame.config, 2);
            let y = row.y_px + frame.config.line_height_px * 0.5;
            let top = app.geometry().top as f32;
            app.pointer_move(x, y + top);
            app.pointer_button(ElementState::Pressed);
            wait(&mut app);
            app.redraw();
            let frame = app.session.viewport.current.as_ref().unwrap();
            assert_eq!(
                frame.layout.caret_rect.y, row.y_px,
                "click must not move the paper before mouse-up"
            );
            let x4 = frame
                .layout
                .visible_lines
                .iter()
                .find(|r| r.line_index == row.line_index)
                .unwrap()
                .x_for_col(&frame.config, 4);
            app.pointer_move(x4, y + top);
            app.pointer_button(ElementState::Released);
            wait(&mut app);
            app.redraw();
            let p = app.session.buffer.client.latest();
            assert_eq!(
                (
                    p.selection.anchor_line,
                    p.selection.anchor_col,
                    p.selection.active_line,
                    p.selection.active_col
                ),
                (row.line_index, 2, row.line_index, 4)
            );
            assert_eq!(
                app.session
                    .viewport
                    .current
                    .as_ref()
                    .unwrap()
                    .layout
                    .caret_rect
                    .y,
                row.y_px
            );
            app.edit(EditorCommand::Insert("X".into()), true);
            wait(&mut app);
            app.redraw();
            let frame = app.session.viewport.current.as_ref().unwrap();
            let center =
                (frame.text_height as f32 / frame.config.line_height_px).floor() as usize / 2;
            assert_eq!(
                frame.layout.caret_rect.y,
                center as f32 * frame.config.line_height_px
            );
            let before = app.session.buffer.client.latest();
            let typography = app.appearance.settings.typography;
            app.intent(Intent::ToggleEditorRender);
            app.redraw();
            let after = app.session.buffer.client.latest();
            assert_eq!(before.snapshot.content, after.snapshot.content);
            assert_eq!(before.snapshot.cursor_offset, after.snapshot.cursor_offset);
            assert_eq!(before.selection, after.selection);
            assert_eq!(app.appearance.settings.typography, typography);
        }
    }
    #[test]
    fn page_preview_blocks_edits_rejects_stale_hits_and_returns_to_unicode_source() {
        use crate::keys::{Key, KeyCode, NamedKey, PhysicalKey};
        use std::sync::atomic::AtomicBool;
        let host = Host::graphics(
            crate::kitty::Size {
                columns: 100,
                rows: 40,
                cell_width: 8,
                cell_height: 16,
            },
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        let mut app = App::from_shell(
            Shell {
                host,
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            Vec::new(),
        );
        let content = "Початок\n\n«Їжак у саду»";
        app.edit(EditorCommand::Insert(content.into()), true);
        let wait = |app: &mut App| {
            let until = Instant::now() + Duration::from_secs(3);
            while !app.settled() {
                assert!(Instant::now() < until);
                app.tick();
                std::thread::yield_now();
            }
        };
        wait(&mut app);
        let before = app.session.buffer.client.latest();
        let appearance = app.appearance.settings.clone();
        app.intent(Intent::TogglePagePreview);
        assert!(app.session.page.open && app.locked());
        assert!(!app.menu_state().enabled(MenuCommand::Paste));
        let letter = Key::Character("x".into());
        app.key(&KeyInput {
            physical: PhysicalKey::Code(KeyCode::KeyX),
            logical: &letter,
            text: Some("x"),
            modifiers: ModifiersState::empty(),
        });
        app.paste_text("unchanged".into());
        assert_eq!(
            app.session.buffer.client.latest().snapshot.revision,
            before.snapshot.revision
        );
        app.page_action(crate::page_preview::Action::Jump {
            document: before.document,
            revision: before.snapshot.revision + 1,
            scalar: 10,
        });
        assert!(app.session.page.open, "stale layout cannot move the caret");
        app.page_action(crate::page_preview::Action::Jump {
            document: before.document,
            revision: before.snapshot.revision,
            scalar: 10,
        });
        wait(&mut app);
        assert!(!app.session.page.open);
        let after = app.session.buffer.client.latest();
        assert_eq!(after.snapshot.content.to_string(), content);
        assert_eq!(
            after
                .snapshot
                .offset_to_line_col(after.snapshot.cursor_offset),
            (2, 1)
        );
        assert_eq!(app.appearance.settings, appearance);
        app.intent(Intent::TogglePagePreview);
        let escape = Key::Named(NamedKey::Escape);
        app.key(&KeyInput {
            physical: PhysicalKey::Code(KeyCode::Escape),
            logical: &escape,
            text: None,
            modifiers: ModifiersState::empty(),
        });
        assert!(!app.session.page.open);
        // A character-only terminal cannot open a graphical page preview.
        let mut cells = App::from_shell(
            Shell {
                host: Host::cells(80, 24, Arc::new(AtomicBool::new(false))),
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            Vec::new(),
        );
        cells.intent(Intent::TogglePagePreview);
        assert!(!cells.session.page.open);
    }

    #[test]
    fn a_render_failure_keeps_unsaved_tabs_and_leaves_instead_of_freezing() {
        struct Broken;
        impl std::io::Write for Broken {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("no display"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let dir = std::env::temp_dir().join(format!("suviy-render-failure-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::from_shell(
            Shell {
                host: Host::cells(80, 24, Default::default()),
                renderer: RenderBackend::cells(Some(Box::new(Broken))),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        app.keep_session(dir.clone());
        let settle = |app: &mut App| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !app.settled() {
                assert!(!app.tick() && Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        settle(&mut app);
        app.edit(EditorCommand::Insert("перша".into()), true);
        settle(&mut app);
        app.open_tab(Action::New);
        settle(&mut app);
        app.edit(EditorCommand::Insert("друга".into()), true);
        settle(&mut app);
        // Even a question already on screen must not hold the exit up.
        app.session.files.enqueue(Action::Close).unwrap();
        for _ in 0..20 {
            app.tick();
        }
        app.poll_dialogs();
        assert!(app.dialogs.open());
        app.redraw();
        assert!(app.render_failure().is_some());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !app.tick() {
            assert!(
                Instant::now() < deadline,
                "a failed window must close by itself"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        drop(app);
        let restored = SessionStore::open(dir.clone()).unwrap().load().unwrap();
        let drafts: Vec<_> = restored
            .tabs
            .iter()
            .map(|tab| std::fs::read_to_string(tab.draft.as_ref().unwrap()).unwrap())
            .collect();
        assert_eq!(drafts, ["перша", "друга"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn quitting_before_or_during_restore_keeps_every_unsaved_tab() {
        for start_first in [false, true] {
            let dir = std::env::temp_dir().join(format!(
                "texted-quit-restore-{}-{start_first}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            let tab = |text: &str| TabState {
                handwriting: None,
                paragraphs: {
                    let mut buffer = texted_buffer::TextBuffer::from_string(text.into());
                    buffer
                        .set_paragraph_style(
                            0,
                            Some(texted_buffer::paragraphs::ParagraphStyle {
                                role: texted_buffer::paragraphs::ParagraphRole::Section,
                                new_page: true,
                                seed: Some(71),
                            }),
                        )
                        .unwrap();
                    buffer.create_snapshot().paragraphs.as_ref().clone()
                },
                path: None,
                draft: Some(ropey::Rope::from_str(text)),
                encoding: TextEncoding::Utf8,
                bom: false,
                ending: LineEnding::Lf,
                line: 0,
                column: 0,
                disk: None,
                publication: crate::publication::Settings {
                    margin_mm: if text == "FIRST UNSAVED DRAFT" {
                        30
                    } else {
                        18
                    },
                    ..Default::default()
                },
            };
            {
                let store = SessionStore::open(dir.clone()).unwrap();
                store
                    .save(
                        &[tab("FIRST UNSAVED DRAFT"), tab("SECOND UNSAVED DRAFT")],
                        0,
                    )
                    .unwrap();
            }
            let mut app = App::from_shell(
                Shell {
                    host: Host::cells(80, 24, Default::default()),
                    renderer: RenderBackend::cells(None),
                    menus: None,
                    wake: Arc::new(|| {}),
                    preferences: None,
                },
                vec![],
            );
            app.keep_session(dir.clone());
            assert_eq!(app.pending_open.len(), 2);
            if start_first {
                assert!(!app.tick());
                assert_eq!(app.pending_open.len(), 1);
            }
            app.pending_open
                .push_back(Action::OpenPath(dir.join("not-opened.txt")));
            app.begin_quit();
            assert!(app
                .pending_open
                .iter()
                .all(|a| matches!(a, Action::Restore(_))));
            let deadline = Instant::now() + Duration::from_secs(5);
            while !app.tick() {
                assert!(Instant::now() < deadline, "quit did not finish restoring");
                std::thread::sleep(Duration::from_millis(2));
            }
            drop(app);
            let store = SessionStore::open(dir.clone()).unwrap();
            let restored = store.load().unwrap();
            assert_eq!(restored.active, 0);
            assert_eq!(restored.tabs[0].publication.margin_mm, 30);
            assert_eq!(restored.tabs[1].publication.margin_mm, 18);
            for tab in &restored.tabs {
                assert_eq!(tab.paragraphs.len(), 1);
                assert_eq!(tab.paragraphs[0].style.seed, Some(71));
            }
            let drafts: Vec<_> = restored
                .tabs
                .iter()
                .map(|tab| std::fs::read_to_string(tab.draft.as_ref().unwrap()).unwrap())
                .collect();
            assert_eq!(drafts, ["FIRST UNSAVED DRAFT", "SECOND UNSAVED DRAFT"]);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    #[cfg(unix)]
    fn failed_session_writes_keep_the_app_open_and_can_be_retried() {
        use std::os::unix::fs::PermissionsExt;
        for close_last in [true, false] {
            let root = std::env::temp_dir().join(format!(
                "texted-session-failure-{}-{close_last}",
                std::process::id()
            ));
            std::fs::create_dir_all(&root).unwrap();
            let dir = root.join("session");
            let path = root.join("clean.txt");
            std::fs::write(&path, "clean saved file").unwrap();
            {
                let store = SessionStore::open(dir.clone()).unwrap();
                store
                    .save(
                        &[TabState {
                            handwriting: None,
                            paragraphs: Vec::new(),
                            path: Some(path),
                            draft: None,
                            encoding: TextEncoding::Utf8,
                            bom: false,
                            ending: LineEnding::Lf,
                            line: 0,
                            column: 0,
                            disk: None,
                            publication: Default::default(),
                        }],
                        0,
                    )
                    .unwrap();
            }
            let mut app = App::from_shell(
                Shell {
                    host: Host::cells(80, 24, Default::default()),
                    renderer: RenderBackend::cells(None),
                    menus: None,
                    wake: Arc::new(|| {}),
                    preferences: None,
                },
                vec![],
            );
            app.keep_session(dir.clone());
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                assert!(!app.tick());
                if app.settled() {
                    break;
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
            if close_last {
                app.begin_close();
            } else {
                app.begin_quit();
            }
            let mut exited = false;
            while Instant::now() < deadline {
                if app.tick() {
                    exited = true;
                    break;
                }
                if app
                    .session
                    .message
                    .as_ref()
                    .is_some_and(|m| m.contains("Не вдалося зберегти сеанс"))
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
            assert!(!exited, "failed persistence must not exit");
            assert!(app
                .session
                .message
                .as_ref()
                .is_some_and(|m| m.contains("Не вдалося зберегти сеанс")));
            assert!(!app.locked(), "failure must unlock the app");
            if close_last {
                app.begin_close();
            } else {
                app.begin_quit();
            }
            let deadline = Instant::now() + Duration::from_secs(5);
            while !app.tick() {
                assert!(Instant::now() < deadline, "retry did not finish");
                std::thread::sleep(Duration::from_millis(2));
            }
            drop(app);
            let store = SessionStore::open(dir).unwrap();
            assert_eq!(store.load().unwrap().tabs.len(), usize::from(!close_last));
            drop(store);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
    #[test]
    fn a_window_types_clicks_and_scrolls_through_its_events() {
        use crate::keys::{Key, NamedKey, PhysicalKey};
        let mut app = App::from_shell(
            Shell {
                host: Host::cells(100, 30, Default::default()),
                renderer: RenderBackend::cells(None),
                menus: None,
                wake: Arc::new(|| {}),
                preferences: None,
            },
            vec![],
        );
        fn send(app: &mut App, event: WindowEvent) {
            assert!(!app.event(Event::Window(event)));
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                app.event(Event::Idle);
                if app.session.settled() {
                    break;
                }
                assert!(Instant::now() < until);
                std::thread::sleep(Duration::from_millis(1));
            }
            app.event(Event::Window(WindowEvent::RedrawRequested));
        }
        fn press(app: &mut App, logical: Key, text: Option<&str>) {
            for state in [ElementState::Pressed, ElementState::Released] {
                send(
                    app,
                    WindowEvent::Key(KeyEvent {
                        physical: PhysicalKey::Unidentified,
                        logical: logical.clone(),
                        text: text.map(Into::into),
                        state,
                    }),
                );
            }
        }
        send(&mut app, WindowEvent::Focused(true));
        for _ in 0..80 {
            press(&mut app, Key::Character("ї".into()), Some("ї"));
            press(&mut app, Key::Named(NamedKey::Enter), None);
        }
        let text = app.session.buffer.client.latest().snapshot.clone();
        assert_eq!(text.total_lines, 81, "a released key writes nothing");
        let bottom = app.session.viewport.top_line;
        assert!(bottom > 40, "the view follows the caret");
        send(&mut app, WindowEvent::CursorEntered);
        send(&mut app, WindowEvent::CursorMoved { x: 300., y: 200. });
        // The content moves down, so earlier lines come into view.
        send(&mut app, WindowEvent::Wheel(WheelDelta::Pixels(0., 160.)));
        let pixels = app.session.viewport.top_line;
        assert_eq!(pixels, bottom - 10);
        send(&mut app, WindowEvent::Wheel(WheelDelta::Lines(0., 2.)));
        let lines = app.session.viewport.top_line;
        assert_eq!(lines, pixels - 5);
        send(&mut app, WindowEvent::Button(ElementState::Pressed));
        send(&mut app, WindowEvent::Button(ElementState::Released));
        let caret = app.session.viewport.current.as_ref().unwrap().cur_line;
        assert!((lines..lines + 28).contains(&caret), "the click moved it");
        assert!(app.next_call() > Instant::now());
    }
}
