//! The editor inside a shell that owns the screen, the gestures and the files.
//! The iOS app uses it through `suviy-ios`.
use crate::{
    app::{App, Shell},
    appearance::{Appearance, EditorRender, Flourishes, Paper, Theme, Tool, VectorFontFamily},
    cursor_ui::Shape,
    events::{Event, WindowEvent},
    gpu,
    lace::sparks::Motion,
    surface::{Host, PhysicalSize, Renderer, SystemWindow},
    Wake,
};
pub mod own;
use std::{
    ffi::c_void,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Instant,
};
/// The shell's view, as far as the editor needs it.
struct View {
    size: Mutex<PhysicalSize>,
    redraw: AtomicBool,
    wake: Wake,
}
impl SystemWindow for View {
    fn inner_size(&self) -> PhysicalSize {
        *self.size.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn request_redraw(&self) {
        if !self.redraw.swap(true, Ordering::AcqRel) {
            (self.wake)();
        }
    }
    fn set_title(&self, _: &str) {}
    fn set_visible(&self, _: bool) {}
    fn set_minimized(&self, _: bool) {}
    fn focus_window(&self) {}
    fn set_cursor_visible(&self, _: bool) {}
    fn set_cursor_shape(&self, _: Shape) {}
}
/// What the shell does after a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Next {
    /// Something waits to be drawn, so call on the next screen refresh.
    pub again: bool,
    /// Otherwise call after this many seconds, or when woken.
    pub after: f64,
}
pub struct Reader {
    app: App,
    view: Arc<View>,
}
/// The hands a reader can choose, by the names the drawing engine has for them.
const HANDS: [(VectorFontFamily, &str, &str); 3] = [
    (VectorFontFamily::Cursive, "cursive", "Почерк"),
    (VectorFontFamily::Chancery, "chancery", "Канцелярський"),
    (VectorFontFamily::Bastarda, "bastarda", "Бастарда"),
];
/// A hand's name for the engine and for the reader. The reader's own comes last, once it has
/// letters.
pub fn hand(index: usize) -> Option<(&'static str, &'static str)> {
    match HANDS.get(index) {
        Some((_, id, name)) => Some((*id, *name)),
        None => own_hand(index).map(|_| (suviy_hand::own::ID, "Своя рука")),
    }
}
/// The reader's own face, if this is its place in the list.
pub fn own_hand(index: usize) -> Option<Arc<suviy_hand::Face>> {
    own::face().filter(|_| index == HANDS.len())
}
fn family(index: usize) -> Option<VectorFontFamily> {
    let own = || own_hand(index).map(|_| VectorFontFamily::Own(own::id()));
    HANDS.get(index).map(|hand| hand.0).or_else(own)
}
/// Inks by name, each for light paper and for dark; the first is the theme's own.
/// The warm paper, light and dark. White paper is the theme's own.
const WARM: [u32; 2] = [0xfaf3e3, 0x26211a];
const INKS: [(&str, [u32; 2]); 6] = [
    ("Звичайне", [0x202020, 0xd4d4d4]),
    ("Синє", [0x1d3c8f, 0x8fb0ff]),
    ("Фіолетове", [0x5b2a86, 0xc9a2f2]),
    ("Зелене", [0x1f5c3a, 0x8fcf9f]),
    ("Червоне", [0x9b1c1c, 0xff9d94]),
    ("Сепія", [0x6b4423, 0xd9b38c]),
];
pub fn tool_name(index: usize) -> Option<&'static str> {
    Tool::ALL.get(index).map(|tool| tool.name())
}
pub fn ruling_name(index: usize) -> Option<&'static str> {
    Paper::ALL.get(index).map(|paper| paper.name())
}
pub fn flourishes_name(index: usize) -> Option<&'static str> {
    Flourishes::ALL.get(index).map(|sweeps| sweeps.name())
}
/// A letter by a tool, in a line `size` pixels high: its width, its height and how much ink
/// lies on each pixel.
pub fn tool_sample(index: usize, size: f32) -> Option<(u32, u32, Vec<u8>)> {
    let tool = *Tool::ALL.get(index)?;
    let (face, style) = (suviy_hand::hands::cursive(), Default::default());
    let look = Default::default();
    let ink = crate::hands::render(
        face,
        'в',
        Default::default(),
        3,
        size,
        style,
        look,
        tool,
        1.,
    );
    let ink = ink.first()?;
    Some((ink.width, ink.height, ink.coverage.clone()))
}
pub fn ink_name(index: usize) -> Option<&'static str> {
    INKS.get(index).map(|ink| ink.0)
}
fn put_paper(look: &mut Appearance, warm: bool) {
    if warm {
        let colour = WARM[usize::from(look.theme == Theme::ModernDark)];
        look.colors.insert("bg".into(), format!("#{colour:06x}"));
    } else {
        look.colors.remove("bg");
    }
}
fn put_ink(look: &mut Appearance, index: usize) {
    if index == 0 {
        look.colors.remove("text");
    } else if let Some((_, colours)) = INKS.get(index) {
        let colour = colours[usize::from(look.theme == Theme::ModernDark)];
        look.colors.insert("text".into(), format!("#{colour:06x}"));
    }
}
/// How text looks before the reader chose anything: written by hand, about 26 points high.
fn first_look(scale: f64) -> Appearance {
    let mut look = Appearance {
        editor_render: EditorRender::Vector,
        ..Default::default()
    };
    look.vector_typography.family = VectorFontFamily::Cursive;
    look.vector_typography.size_px = (26.0 * scale).round().clamp(12.0, 96.0) as u16;
    look
}
impl Reader {
    /// Opens `file` on a `CAMetalLayer`. `wake` may be called from any thread.
    ///
    /// # Safety
    /// `layer` must be a live `CAMetalLayer`, and the reader must stay on the main thread.
    pub unsafe fn on_layer(
        layer: *mut c_void,
        size: (u32, u32),
        scale: f64,
        settings: PathBuf,
        file: PathBuf,
        wake: Wake,
    ) -> Result<Self, String> {
        let pixels = PhysicalSize::new(size.0.max(1), size.1.max(1));
        // Safety: passed on from the caller.
        let renderer = pollster::block_on(unsafe { gpu::Renderer::on_layer(layer, pixels) })?;
        let renderer = Renderer::Native(Box::new(renderer));
        Ok(Self::new(renderer, pixels, scale, settings, file, wake))
    }
    fn new(
        renderer: Renderer,
        size: PhysicalSize,
        scale: f64,
        settings: PathBuf,
        file: PathBuf,
        wake: Wake,
    ) -> Self {
        let view = Arc::new(View {
            size: Mutex::new(size),
            redraw: AtomicBool::new(true),
            wake: wake.clone(),
        });
        let first = !settings.exists();
        crate::hands::library::refresh(&own::folder(&settings));
        let mut app = App::from_shell(
            Shell {
                host: Host::native(view.clone()),
                renderer,
                menus: None,
                wake,
                preferences: Some(settings),
            },
            vec![file],
        );
        app.read_only();
        if first {
            app.restyle(|look| *look = first_look(scale));
        }
        app.event(Event::Window(WindowEvent::Focused(true)));
        Self { app, view }
    }
    /// Does what is due and draws if anything changed.
    pub fn frame(&mut self) -> Next {
        self.app.event(Event::Idle);
        if self.view.redraw.swap(false, Ordering::AcqRel) {
            self.app.event(Event::Window(WindowEvent::RedrawRequested));
        }
        let wait = self
            .app
            .next_call()
            .saturating_duration_since(Instant::now());
        Next {
            again: self.view.redraw.load(Ordering::Acquire),
            after: wait.as_secs_f64(),
        }
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        let size = PhysicalSize::new(width.max(1), height.max(1));
        let old = std::mem::replace(
            &mut *self.view.size.lock().unwrap_or_else(|e| e.into_inner()),
            size,
        );
        if old != size {
            self.app.reflow();
        }
    }
    /// Moves the page up by `dy` pixels; false when it is already at that end.
    pub fn scroll(&mut self, dy: f64) -> bool {
        self.app.read_on(dy)
    }
    /// Letters' size in percent of the chosen one.
    pub fn zoom(&self) -> u16 {
        self.app.settings().text_scale()
    }
    pub fn set_zoom(&mut self, percent: u16) {
        // Every size draws its letters anew, so sizes go in steps the eye still sees.
        let percent = (percent.clamp(40, 400) + 2) / 5 * 5;
        if percent != self.zoom() {
            self.app
                .restyle(|look| look.vector_typography.zoom_percent = percent);
        }
    }
    /// Whether a pen writes each new letter, or letters appear at once.
    pub fn set_pen(&mut self, writes: bool) {
        let mut visuals = self.app.settings().visuals();
        let styles = &mut visuals.lace.styles;
        styles.caret_sparks = writes;
        styles.typing_particles.motion = Motion::Pen.into();
        styles.typing_particles.guide = false;
        if self.app.settings().visuals.as_ref() != Some(&visuals) {
            self.app.restyle(|look| look.visuals = Some(visuals));
        }
    }
    /// Follows the system between light and dark.
    pub fn set_dark(&mut self, dark: bool) {
        let theme = if dark {
            Theme::ModernDark
        } else {
            Theme::ModernLight
        };
        if self.app.settings().theme != theme {
            let (ink, warm) = (self.ink(), self.warm());
            self.app.restyle(|look| {
                look.theme = theme;
                // A colour of the reader's own, which is no ink here, stays.
                if let Some(ink) = ink {
                    put_ink(look, ink);
                }
                if let Some(warm) = warm {
                    put_paper(look, warm);
                }
            });
        }
    }
    /// Whether the paper is warm rather than white, unless its colour is another.
    pub fn warm(&self) -> Option<bool> {
        let Some(colour) = self.app.settings().colors.get("bg") else {
            return Some(false);
        };
        let colour = u32::from_str_radix(colour.trim_start_matches('#'), 16).ok()?;
        WARM.contains(&colour).then_some(true)
    }
    pub fn set_warm(&mut self, warm: bool) {
        if self.warm() != Some(warm) {
            self.app.restyle(|look| put_paper(look, warm));
        }
    }
    /// What is printed on the paper, by its place in `Paper::ALL`.
    pub fn ruling(&self) -> usize {
        self.app.settings().paper as usize
    }
    pub fn set_ruling(&mut self, index: usize) {
        if let Some(paper) = Paper::ALL.get(index) {
            self.app.restyle(|look| look.paper = *paper);
        }
    }
    /// What the hand writes with, by its place in `Tool::ALL`.
    pub fn tool(&self) -> usize {
        self.app.settings().vector_typography.tool as usize
    }
    pub fn set_tool(&mut self, index: usize) {
        if let Some(tool) = Tool::ALL.get(index).filter(|_| index != self.tool()) {
            self.app.restyle(|look| look.vector_typography.tool = *tool);
        }
    }
    /// How far capitals sweep out, by its place in `Flourishes::ALL`; nothing if this hand's
    /// capitals have no sweeps.
    pub fn flourishes(&self) -> Option<usize> {
        let typography = &self.app.settings().vector_typography;
        crate::hands::face(typography.family)
            .is_some_and(|face| face.flourishes())
            .then_some(typography.flourishes as usize)
    }
    pub fn set_flourishes(&mut self, index: usize) {
        if let Some(sweeps) = Flourishes::ALL.get(index) {
            self.app
                .restyle(|look| look.vector_typography.flourishes = *sweeps);
        }
    }
    /// The chosen hand's place for `hand`, unless the text is set in something else.
    pub fn hand(&self) -> Option<usize> {
        let family = self.app.settings().vector_typography.family;
        (0..=HANDS.len()).find(|index| self::family(*index) == Some(family))
    }
    pub fn set_hand(&mut self, index: usize) {
        if let Some(family) = family(index).filter(|_| self.hand() != Some(index)) {
            self.app
                .restyle(|look| look.vector_typography.family = family);
        }
    }
    /// The chosen ink's place for `ink_name`, unless the colour is another.
    pub fn ink(&self) -> Option<usize> {
        let Some(colour) = self.app.settings().colors.get("text") else {
            return Some(0);
        };
        let colour = u32::from_str_radix(colour.trim_start_matches('#'), 16).ok()?;
        INKS.iter().position(|ink| ink.1.contains(&colour))
    }
    pub fn set_ink(&mut self, index: usize) {
        if index < INKS.len() && self.ink() != Some(index) {
            self.app.restyle(|look| put_ink(look, index));
        }
    }
    /// An ink's colour on this paper, 0xRRGGBB.
    pub fn ink_colour(&self, index: usize) -> u32 {
        let dark = self.app.settings().theme == Theme::ModernDark;
        INKS.get(index).map_or(0, |ink| ink.1[usize::from(dark)])
    }
    /// The paper's colour as 0xRRGGBB, for the shell to continue around it.
    pub fn paper(&self) -> u32 {
        self.app
            .settings()
            .palette()
            .map_or(0xffffff, |palette| palette.bg & 0xffffff)
    }
    /// Stops motion while the app is not in front.
    pub fn set_active(&mut self, active: bool) {
        self.app.event(Event::Window(WindowEvent::Focused(active)));
    }
    /// The text itself, for a system keyboard; see `app/touch.rs`.
    pub fn page(&mut self) -> &mut App {
        &mut self.app
    }
    /// How much of the document lies above the page, from 0 to 1.
    pub fn progress(&self) -> f32 {
        self.app.progress()
    }
    /// What went wrong since the last call, for the shell to show.
    pub fn take_error(&mut self) -> Option<String> {
        self.app.take_error()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn reader(name: &str, text: Option<&str>) -> (Reader, PathBuf) {
        let root = std::env::temp_dir().join(format!("suviy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("лист.txt");
        if let Some(text) = text {
            std::fs::write(&file, text).unwrap();
        }
        let settings = root.join("appearance.json");
        let size = PhysicalSize::new(900, 1200);
        let screen = crate::kitty::Size {
            columns: 90,
            rows: 60,
            cell_width: 10,
            cell_height: 20,
        };
        let paper = Renderer::kitty(screen, Box::new(std::io::sink()), Default::default());
        let mut reader = Reader::new(paper, size, 2.0, settings, file, Arc::new(|| {}));
        let until = Instant::now() + std::time::Duration::from_secs(60);
        for _ in 0..3 {
            while reader.frame().again || !reader.app.at_rest() {
                assert!(Instant::now() < until);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        (reader, root)
    }
    #[test]
    fn a_ruled_page_has_room_over_its_first_row_and_never_jumps() {
        let mut rows = 60;
        for long in [true, false] {
            let text = "Рядок.\n".repeat(rows - 1) + "Кінець.";
            let (mut reader, root) = reader(&format!("ruled-{long}"), Some(&text));
            reader.set_hand(0);
            reader.set_ruling(1);
            reader.frame();
            let top = |reader: &mut Reader| reader.app.caret_box(0)[1];
            let [_, _, _, high] = reader.app.caret_box(0);
            let first = top(&mut reader);
            assert!(first > 0.6 * high, "{first} of {high}");
            assert!(!reader.scroll(-5.));
            let mut last = first;
            while last > 16. - high && reader.scroll(8.) {
                reader.frame();
                let now = top(&mut reader);
                assert!((0.0..16.).contains(&(last - now)), "{last} {now}");
                last = now;
            }
            while reader.scroll(50.) {}
            reader.frame();
            let bottom = reader.app.last_row_bottom();
            assert!((bottom - 1200.).abs() <= 2., "{rows}: {bottom}");
            // The next page has room for its rows, but not for the paper over them.
            rows = (1200. / high) as usize;
            drop(reader);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
    #[test]
    fn a_page_moves_by_pixels_and_stops_at_both_ends() {
        let text: String = (0..60)
            .map(|i| format!("Рядок {i} про море, степ і дорогу додому, де чекають.\n"))
            .collect();
        let (mut reader, root) = reader("scroll", Some(&text));
        assert!(!reader.scroll(-40.0), "the first page has nothing above");
        assert!(reader.scroll(7.0));
        assert_eq!(reader.app.page_shift(), 7.0, "a page stops between rows");
        assert!(reader.scroll(-7.0));
        assert!(!reader.scroll(-1.0));
        assert_eq!(reader.progress(), 0.0);
        while reader.scroll(500.0) {}
        reader.frame();
        let bottom = reader.app.last_row_bottom();
        assert!((bottom - 1200.0).abs() <= 1.0, "{bottom}");
        assert!(reader.progress() > 0.5);
        drop(reader);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn the_same_words_stay_on_top_when_letters_or_the_screen_change() {
        let long = "Довгий абзац про дорогу, яка не закінчується за обрієм. ".repeat(120);
        let (mut reader, root) = reader("hold", Some(&long));
        assert!(reader.scroll(900.0));
        reader.frame();
        let (_, from, to) = reader.app.top_row();
        assert!(from > 0);
        for change in [
            (|r: &mut Reader| r.set_zoom(150)) as fn(&mut Reader),
            |r| r.resize(1200, 900),
            |r| r.set_dark(false),
        ] {
            let first = reader.app.top_row().1;
            change(&mut reader);
            reader.frame();
            let (_, start, end) = reader.app.top_row();
            assert!(
                (start..end).contains(&first),
                "{first} not in {start}..{end}"
            );
        }
        assert!(to > from);
        assert_eq!(reader.zoom(), 150);
        reader.set_zoom(151);
        assert_eq!(
            reader.zoom(),
            150,
            "a tremble of the fingers changes nothing"
        );
        drop(reader);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_keyboard_writes_corrects_and_undoes_at_once() {
        let (mut reader, root) = reader("write", Some("Привіт 🌻, світе\nдруге"));
        let page = reader.page();
        assert_eq!(page.selected(), 0..0);
        assert_eq!(page.text_in(7..9), "🌻", "places count UTF-16 units");
        let end = page.len();
        assert!(page.select(end..end));
        for letter in [" ", "р", "я", "д", "к"] {
            assert!(page.write(letter));
        }
        assert_eq!(page.selected(), end + 5..end + 5);
        assert_eq!(page.text_in(end..end + 5), " рядк");
        // The keyboard corrects a word; letters it keeps stay the same letters.
        let hand = |page: &App, at| {
            let snap = page.text_snapshot();
            let at = snap.content.char_to_byte(snap.content.utf16_cu_to_char(at));
            snap.character_ids.written(at)
        };
        let before = hand(page, end + 1);
        assert!(page.replace(end + 1..end + 5, "рядок"));
        assert_eq!(page.text_in(end..page.len()), " рядок");
        assert_eq!(page.selected(), end + 6..end + 6);
        assert_eq!(hand(page, end + 1), before);
        assert!(page.select(0..6) && page.write("Агов"));
        assert_eq!(page.text_in(0..7), "Агов 🌻");
        assert!(page.select(7..7) && page.erase());
        assert_eq!(page.text_in(0..6), "Агов ,");
        assert!(page.undo(true) && page.history().1);
        assert_eq!(page.text_in(0..7), "Агов 🌻");
        drop(reader);
        std::fs::remove_dir_all(root).unwrap();
    }
    fn settle(reader: &mut Reader) {
        let until = Instant::now() + std::time::Duration::from_secs(60);
        while reader.frame().again || !reader.app.at_rest() {
            assert!(Instant::now() < until);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    #[test]
    fn a_system_writes_the_file_in_its_own_format_and_brings_changes_back() {
        // Windows-1251 with CRLF, as an old letter may be.
        let (mut reader, root) = reader("save", Some("тимчасове"));
        let file = root.join("лист.txt");
        let old = [0xcc, 0xe0, 0xec, 0xee, b'\r', b'\n', 0xf2, 0xe0, 0xea];
        std::fs::write(&file, old).unwrap();
        reader.page().reread(file.clone());
        assert!(
            reader.page().contents().is_err(),
            "nothing to write while reading"
        );
        settle(&mut reader);
        let page = reader.page();
        assert_eq!(page.text_in(0..8), "Мамо\nтак");
        assert!(!page.unsaved());
        assert_eq!(page.contents().unwrap(), (old.to_vec(), false));
        let end = page.len();
        assert!(page.select(end..end) && page.write("і") && page.unsaved());
        let (bytes, changed) = page.contents().unwrap();
        assert_eq!((&bytes[..9], bytes[9], changed), (&old[..], 0xb3, false));
        // A letter typed while the system writes stays unsaved.
        assert!(page.write("!"));
        std::fs::write(&file, bytes).unwrap();
        page.written(file.clone());
        assert!(page.unsaved());
        // No old encoding has a sunflower: the file becomes UTF-8 instead of losing it.
        assert!(page.write("🌻"));
        let (bytes, changed) = page.contents().unwrap();
        assert!(changed);
        assert_eq!(bytes, "Мамо\r\nтакі!🌻".as_bytes());
        std::fs::write(&file, bytes).unwrap();
        page.written(file.clone());
        assert!(!page.unsaved());
        // Another device changed the file.
        std::fs::write(&file, "Мамо, я вдома").unwrap();
        page.reread(file.clone());
        settle(&mut reader);
        let page = reader.page();
        assert_eq!(page.text_in(0..page.len()), "Мамо, я вдома");
        assert!(!page.unsaved());
        drop(reader);
        std::fs::remove_dir_all(root).unwrap();
        // A file that could not be read is never overwritten.
        let (mut missing, root) = self::reader("save-missing", None);
        assert!(missing.page().contents().is_err() && !missing.page().unsaved());
        drop(missing);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn the_pen_writes_new_letters_and_leaves_the_others_alone() {
        let (mut reader, root) = reader("pen", Some("Мамо, пвіт тут"));
        reader.set_pen(true);
        settle(&mut reader);
        let queue = |reader: &mut Reader| {
            settle(reader);
            reader.page().pen_queue()
        };
        assert!(reader.page().select(5..5));
        assert_eq!(queue(&mut reader), "", "a tap writes nothing");
        assert!(reader.page().replace(6..10, "привіт"));
        assert_eq!(
            queue(&mut reader),
            "",
            "a correction leaves the word's end alone"
        );
        assert!(reader.page().erase());
        assert_eq!(queue(&mut reader), "", "nor does an eraser write");
        for letter in ["д", "о", "м"] {
            assert!(reader.page().write(letter));
        }
        assert_eq!(queue(&mut reader), "дом");
        assert!(reader.frame().after < 0.02, "the stroke grows smoothly");
        reader.set_pen(false);
        assert!(reader.page().write("я"));
        assert!(!queue(&mut reader).contains('я'));
        drop(reader);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_hand_and_an_ink_are_chosen_and_kept() {
        let (mut reader, root) = reader("look", Some("Мамо, я вдома"));
        assert_eq!((reader.hand(), reader.ink()), (Some(0), Some(0)));
        reader.set_dark(false);
        let text = |reader: &Reader| reader.app.settings().palette().unwrap().text;
        for dark in [false, true] {
            reader.set_dark(dark);
            reader.set_ink(0);
            assert_eq!(text(&reader), reader.ink_colour(0), "the theme's own");
            let light = |c: u32| {
                let part = |shift: u32| {
                    let v = f64::from((c >> shift) & 255) / 255.0;
                    if v <= 0.04045 {
                        v / 12.92
                    } else {
                        ((v + 0.055) / 1.055).powf(2.4)
                    }
                };
                0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0) + 0.05
            };
            for warm in [true, false] {
                reader.set_warm(warm);
                for ink in 0..INKS.len() {
                    let (a, b) = (light(reader.ink_colour(ink)), light(reader.paper()));
                    assert!(a.max(b) / a.min(b) > 7.0, "ink {ink} is hard to read");
                }
            }
        }
        reader.set_ink(1);
        reader.set_hand(2);
        reader.set_hand(9);
        reader.set_ink(9);
        assert_eq!((reader.hand(), reader.ink()), (Some(2), Some(1)));
        assert_eq!(text(&reader), 0x8fb0ff);
        reader.set_warm(true);
        assert_eq!(reader.paper(), WARM[1]);
        assert_eq!(reader.flourishes(), None, "bastarda has no sweeps");
        reader.set_tool(5);
        reader.set_ruling(2);
        assert_eq!((reader.tool(), reader.ruling()), (5, 2));
        reader.set_dark(false);
        assert_eq!((reader.ink(), text(&reader)), (Some(1), 0x1d3c8f));
        assert_eq!((reader.warm(), reader.paper()), (Some(true), WARM[0]));
        reader.set_hand(1);
        reader.set_flourishes(3);
        assert_eq!(reader.flourishes(), Some(3));
        reader.set_hand(2);
        settle(&mut reader);
        let kept = root.join("appearance.json");
        let until = Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let saved = std::fs::read_to_string(&kept).unwrap_or_default();
            if ["bastarda", "#1d3c8f", "pencil_2b", "grid", "grand"]
                .iter()
                .all(|kept| saved.contains(kept))
            {
                break;
            }
            assert!(Instant::now() < until, "{saved}");
            reader.frame();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        drop(reader);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_row_ends_on_itself_even_where_a_long_line_wraps() {
        let text = "Довгий рядок про дорогу додому, де чекають. ".repeat(6);
        let (mut reader, root) = reader("rows", Some(&text));
        let page = reader.page();
        let [_, top, _, high] = page.caret_box(3);
        let end = page.nearest(900.0, top + high / 2.0);
        assert!(end > 3 && end < page.len() / 2);
        assert_eq!(page.caret_box(end)[1], top, "the end of the first row");
        let next = page.nearest(0.0, top + high * 1.5);
        assert_eq!(page.caret_box(next)[1], top + high);
        assert!(next > end && next <= end + 1, "{end} {next}");
        drop(reader);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_touch_finds_the_caret_where_it_is_drawn() {
        let long = "Довгий абзац про дорогу, яка не закінчується за обрієм. ".repeat(60);
        let (mut reader, root) = reader("caret", Some(&long));
        assert!(reader.scroll(333.0));
        let page = reader.page();
        let first = page.nearest(0.0, 100.0);
        assert!(first > 0);
        for at in (first..first + 200).step_by(7) {
            let [x, y, _, high] = page.caret_box(at);
            assert_eq!(page.nearest(x, y + high / 2.0), at);
        }
        let boxes = page.boxes(first..first + 200);
        assert!(boxes.len() > 1);
        assert!(boxes
            .windows(2)
            .all(|two| two[1][1] == two[0][1] + two[0][3]));
        // A caret far below, or under the keyboard, comes into the free part of the page.
        page.cover(500.0);
        for at in [page.len(), 0, page.len() / 2] {
            assert!(page.select(at..at));
            page.reveal();
            let [_, y, _, high] = page.caret_box(at);
            assert!(y >= -0.5 && y + high <= 700.5, "{at}: {y}");
            assert!(!page.reveal());
        }
        drop(reader);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn a_short_letter_stays_put_and_a_missing_one_says_why_once() {
        let (mut short, root) = reader("short", Some("Лист із дороги"));
        assert!(!short.scroll(50.0) && !short.scroll(-50.0));
        assert!(short.take_error().is_none());
        drop(short);
        std::fs::remove_dir_all(root).unwrap();
        let (mut missing, root) = reader("missing", None);
        assert!(missing.take_error().is_some());
        missing.frame();
        assert!(missing.take_error().is_none());
        drop(missing);
        std::fs::remove_dir_all(root).unwrap();
    }
    /// Prints how long the keyboard waits for one letter: run it alone, in release.
    #[test]
    #[ignore]
    fn time_of_one_letter() {
        for size in [1, 200, 4000] {
            let text = "Довгий абзац про дорогу, яка не закінчується.\n".repeat(size);
            let (mut reader, root) = reader("time", Some(&text));
            let page = reader.page();
            let middle = page.len() / 2;
            assert!(page.select(middle..middle));
            page.reveal();
            let mut times: Vec<_> = (0..60)
                .map(|_| {
                    let page = reader.page();
                    let start = Instant::now();
                    assert!(page.write("р"));
                    page.reveal();
                    let written = start.elapsed();
                    reader.frame();
                    (written, start.elapsed())
                })
                .collect();
            times.sort();
            println!("{size} lines: {:?}, worst {:?}", times[30], times[59]);
            drop(reader);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
