//! The lace worker: builds pair tables off the UI thread.
//!
//! One worker and one pending request, as in `DocumentStats`: the UI thread runs
//! `layer::select` on the latest snapshot and forwards the pairs it still lacks; the
//! worker fills them, publishes a copy of the tables and wakes the UI. A request
//! for another face (or cell, or serif setting) drops the work in progress, so a
//! frame never gets tables built for a different face. [`LaceService::place`] keeps
//! the last selection while its rows, tables and settings stay the same, so a
//! redraw that changes nothing (a caret blink, an effect frame) selects nothing, and
//! otherwise its [`Selector`] chooses again only the rows and bands that changed.

use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Condvar, Mutex,
};
use std::thread::{self, JoinHandle};

use super::layer::{
    pick, pick_spot, second_cell, spot_variant, variant, Placed, Row, Selector, Settings, Spot,
    SpotKind,
};
use super::style::{affinity, divider, flourish, styled, truncate};
use super::table::{Entry, Need, Relation, Tables};
use super::vectorize::FaceMetrics;
use super::{archive, sprite::Sprite};
use crate::bitmap_fonts::BitmapFace;
use crate::bounded_cache::BoundedCache;
use crate::visuals::{LaceStyle, LaceStyles};
use std::collections::HashMap;

/// How many keys' tables the worker keeps, so switching back (serifs, a font) reuses
/// them; the least recently used is dropped first.
const KEPT: usize = 4;

/// A bitmap strike: its records' address, width and height.
pub type FaceId = (usize, u16, u16);

/// Which tables a frame needs: the face, the cell in font pixels and whether serifs
/// count as strokes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceKey {
    pub id: FaceId,
    pub cell: [u16; 2],
    pub serifs: bool,
}

/// The buffer being drawn and its text revision; viewport changes do not change this key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentKey {
    pub id: u128,
    pub revision: u64,
}

struct Request {
    key: FaceKey,
    glyphs: BitmapFace,
    needs: Vec<Need>,
    epoch: u64,
}

#[derive(Default)]
struct Slots {
    pending: Option<Request>,
    published: Option<(FaceKey, Arc<Tables>)>,
    stop: bool,
}

struct Shared {
    slots: Mutex<Slots>,
    wake: Condvar,
    /// Bumped whenever the requested key changes; work from an older epoch is dropped.
    epoch: AtomicU64,
    /// Runs once on the worker after it takes a request, before it fills anything.
    #[cfg(test)]
    test_hook: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

pub struct LaceService {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    /// The last request sent, so a frame that needs the same work sends nothing.
    requested: Option<(FaceKey, Vec<Need>)>,
    /// Keeps each row's and band's choice, so a frame chooses again only what changed.
    selector: Selector,
    shown: Shown,
    document: Option<DocumentKey>,
    /// A pathological view can need more pairs than the budget holds. Stop refilling
    /// evicted pairs after a few passes; a changed view gets a fresh allowance.
    refinements: u8,
    /// Dressed sprites by entry, style and look, for `dressed_as`; each keeps its entry
    /// alive so the address stays its own.
    dressed: BoundedCache<DressedKey, (Arc<Entry>, Arc<Sprite>)>,
    /// Empty-space ornaments' sprites by kind, style and look, for `dressed_as` too.
    spot_sprites: BoundedCache<(SpotKind, LaceStyle, u32), Arc<Sprite>>,
    archive_sprites: archive::Cache,
    /// When each growing connection appeared, and when each recently edited line changed.
    born: HashMap<Place, f64>,
    edited: HashMap<usize, f64>,
    /// The flourish recipe used by the paragraph sprite cache.
    flourish_as: Option<crate::visuals::FlourishSettings>,
    /// The face and every style's shape the dressed sprites were made for.
    dressed_as: Option<(FaceKey, [[f32; 3]; LaceStyle::ALL.len()])>,
}

/// A dressed sprite's entry address, style and look.
type DressedKey = (usize, LaceStyle, u32, Option<usize>);

/// One connection's style and its sprite in that style.
#[derive(Clone, Debug)]
pub struct Look {
    pub style: LaceStyle,
    pub sprite: Arc<Sprite>,
}

/// An empty-space ornament to draw: its sprite is placed from `col` on `row`, like a
/// connection's.
#[derive(Clone, Debug)]
pub struct Extra {
    pub row: usize,
    pub col: isize,
    pub look: ExtraLook,
}
#[derive(Clone, Debug)]
pub enum ExtraLook {
    Procedural(Look),
    Archive {
        tile: Arc<archive::Tile>,
        colours: archive::Colours,
        strength: f32,
    },
}

/// What to draw: the chosen connections and, for each, its look (none when every style
/// is off), and the empty-space ornaments.
pub struct Lace<'a> {
    pub placed: &'a [Placed],
    pub looks: &'a [Look],
    pub extras: &'a [Extra],
}

/// Dressed sprites are bounded by count and retained bytes, including their entries.
const MAX_DRESSED: usize = 8192;
/// How often flickering styles change their look, per second.
const FLICKER_HZ: f64 = 4.0;
/// A growing connection's stages: each lasts this long and draws this much of the path.
const GROW_STAGE: f64 = 0.15;
const GROW_SHARES: [f32; 3] = [0.35, 0.6, 0.85];
/// How long after an edit a line's new connections still grow in, in seconds.
const EDIT_MEMORY: f64 = 1.0;

/// A connection by its place in the document.
type Place = (usize, usize, Relation);

fn flickers(style: LaceStyle) -> bool {
    matches!(
        style,
        LaceStyle::Lightning | LaceStyle::Sparks | LaceStyle::Flame
    )
}

/// The last selection and what it was made from.
#[derive(Default)]
struct Shown {
    made_from: Option<(FaceKey, Option<Arc<Tables>>, Settings)>,
    rows: Vec<(usize, usize, String)>,
    placed: Vec<Placed>,
    /// `placed`'s looks in `styles`.
    looks: Vec<Look>,
    extras: Vec<Extra>,
    spots: Vec<Spot>,
    styles: Option<LaceStyles>,
    /// The clock at which flicker or growth next changes a look.
    next_motion: Option<f64>,
}

impl Shown {
    fn holds(
        &self,
        face: FaceKey,
        tables: &Option<Arc<Tables>>,
        s: Settings,
        rows: &[Row],
    ) -> bool {
        let same_tables = |t: &Option<Arc<Tables>>| match (t, tables) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        self.made_from
            .as_ref()
            .is_some_and(|(k, t, was)| *k == face && same_tables(t) && *was == s)
            && self.rows.len() == rows.len()
            && self
                .rows
                .iter()
                .zip(rows)
                .all(|(a, b)| a.0 == b.line && a.1 == b.start_col && a.2 == b.text)
    }
}

impl LaceService {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            slots: Mutex::new(Slots::default()),
            wake: Condvar::new(),
            epoch: AtomicU64::new(0),
            #[cfg(test)]
            test_hook: Mutex::new(None),
        });
        let work = shared.clone();
        let worker = thread::spawn(move || {
            let mut kept: Vec<(FaceKey, Tables)> = Vec::new();
            loop {
                let request = {
                    let mut slots = work.slots.lock().unwrap();
                    while slots.pending.is_none() && !slots.stop {
                        slots = work.wake.wait(slots).unwrap();
                    }
                    if slots.stop {
                        return;
                    }
                    slots.pending.take().unwrap()
                };
                #[cfg(test)]
                {
                    let hook = work.test_hook.lock().unwrap().take();
                    if let Some(hook) = hook {
                        hook();
                    }
                }
                let current = || work.epoch.load(Ordering::Relaxed) == request.epoch;
                let Some(tables) = fill(&mut kept, &request, current) else {
                    continue;
                };
                let mut slots = work.slots.lock().unwrap();
                if !slots.stop && current() {
                    slots.published = Some((request.key, tables));
                    drop(slots);
                    wake();
                }
            }
        });
        Self {
            shared,
            worker: Some(worker),
            requested: None,
            selector: Selector::default(),
            shown: Shown::default(),
            document: None,
            refinements: 0,
            dressed: BoundedCache::new(MAX_DRESSED, 8 * 1024 * 1024),
            spot_sprites: BoundedCache::new(2048, 4 * 1024 * 1024),
            archive_sprites: archive::Cache::default(),
            born: HashMap::new(),
            edited: HashMap::new(),
            dressed_as: None,
            flourish_as: None,
        }
    }

    /// The connections for `rows`, selected on the latest tables for `face` (empty
    /// tables for `metrics` until the worker publishes some) and requesting the pairs
    /// they lack. The last selection is reused while nothing it depends on changed.
    /// `document` identifies the buffer and text revision, so only edits start growth.
    // The face, its bitmaps and metrics, the document, rows, selection settings, styles and
    // motion clock are separate inputs from the frame.
    #[allow(clippy::too_many_arguments)]
    pub fn place(
        &mut self,
        face: FaceKey,
        glyphs: BitmapFace,
        metrics: FaceMetrics,
        document: DocumentKey,
        rows: &[Row],
        spots: &[Spot],
        settings: Settings,
        styles: &LaceStyles,
        clock: f64,
    ) -> Lace<'_> {
        let previous = self.document.replace(document);
        let changed_document = previous.is_none_or(|old| old.id != document.id);
        let text_changed =
            previous.is_some_and(|old| old.id == document.id && old.revision != document.revision);
        if changed_document {
            self.shown = Shown::default();
        }
        let same_setup = self
            .shown
            .made_from
            .as_ref()
            .is_some_and(|(key, _, old)| *key == face && *old == settings);
        if changed_document || !same_setup || !styles.grow {
            self.born.clear();
            self.edited.clear();
        }
        if changed_document
            || text_changed
            || !same_setup
            || self.shown.rows.len() != rows.len()
            || self
                .shown
                .rows
                .iter()
                .zip(rows)
                .any(|(a, b)| a.0 != b.line || a.1 != b.start_col || a.2 != b.text)
        {
            self.refinements = 0;
            self.requested = None;
        }
        let tables = self.tables(face);
        if !self.shown.holds(face, &tables, settings, rows) {
            let empty;
            let on = match &tables {
                Some(t) => t.as_ref(),
                None => {
                    empty = Tables::new(metrics, face.serifs, face.cell);
                    &empty
                }
            };
            let selection = self.selector.select(rows, on, &settings);
            if styles.grow {
                self.note_growth(rows, &selection.placed, clock, text_changed && same_setup);
            }
            if self.refinements < 4 {
                self.request(face, glyphs, &selection.missing);
                self.refinements += 1;
            }
            self.shown = Shown {
                made_from: Some((face, tables, settings)),
                rows: rows
                    .iter()
                    .map(|r| (r.line, r.start_col, r.text.to_owned()))
                    .collect(),
                placed: selection.placed,
                looks: Vec::new(),
                extras: Vec::new(),
                spots: Vec::new(),
                styles: None,
                next_motion: None,
            };
        }
        let moved = self.shown.next_motion.is_some_and(|at| clock >= at);
        if self.shown.styles.as_ref() != Some(styles) || moved || self.shown.spots != spots {
            self.shown.spots = spots.to_vec();
            self.dress(face, metrics, rows, settings.seed, styles, clock);
        }
        Lace {
            placed: &self.shown.placed,
            looks: &self.shown.looks,
            extras: &self.shown.extras,
        }
    }

    /// The clock at which a flickering or growing look next changes, if any does.
    pub fn motion_until(&self) -> Option<f64> {
        self.shown.next_motion
    }

    /// Remembers which lines' text changed since the last selection, and when the new
    /// connections on recently edited lines appeared. Only a new buffer revision can
    /// mark a line edited; scrolling and reflow only change the visible slices.
    fn note_growth(&mut self, rows: &[Row], placed: &[Placed], clock: f64, text_changed: bool) {
        let old_rows = &self.shown.rows;
        if text_changed {
            let old_lines: std::collections::HashSet<usize> =
                old_rows.iter().map(|r| r.0).collect();
            for r in rows {
                let same = old_rows
                    .iter()
                    .any(|o| o.0 == r.line && o.1 == r.start_col && o.2 == r.text);
                if old_lines.contains(&r.line) && !same {
                    self.edited.insert(r.line, clock);
                }
            }
        } else if old_rows.len() != rows.len()
            || old_rows
                .iter()
                .zip(rows)
                .any(|(old, row)| old.0 != row.line || old.1 != row.start_col || old.2 != row.text)
        {
            // A later table result may grow an edited slice, but newly revealed text
            // must not inherit that slice's pending growth after a scroll or reflow.
            self.edited.clear();
        }
        self.edited.retain(|_, at| clock - *at < EDIT_MEMORY);
        let place_of = |starts: &[(usize, usize)], p: &Placed| {
            let (line, start) = starts[p.row];
            (line, start + p.col, p.rel)
        };
        let old_starts: Vec<(usize, usize)> = old_rows.iter().map(|r| (r.0, r.1)).collect();
        let old: std::collections::HashSet<Place> = self
            .shown
            .placed
            .iter()
            .map(|p| place_of(&old_starts, p))
            .collect();
        let starts: Vec<(usize, usize)> = rows.iter().map(|r| (r.line, r.start_col)).collect();
        for p in placed {
            let at = place_of(&starts, p);
            if !old.contains(&at) && self.edited.contains_key(&at.0) {
                self.born.entry(at).or_insert(clock);
            }
        }
        self.born
            .retain(|_, at| clock - *at < GROW_STAGE * GROW_SHARES.len() as f64);
    }

    /// The shown connections' looks: each takes one of the styles that are on, by its
    /// place; Lines draw the entry's own sprite and other styles dress its path. Flicker
    /// moves flickering styles to their next look every quarter second, and a growing
    /// connection draws part of its path.
    fn dress(
        &mut self,
        face: FaceKey,
        m: FaceMetrics,
        rows: &[Row],
        seed: u32,
        styles: &LaceStyles,
        clock: f64,
    ) {
        let shapes = LaceStyle::ALL.map(|s| styles.get(s).shape());
        if self.dressed_as != Some((face, shapes)) {
            self.dressed.clear();
            self.spot_sprites.clear();
            self.dressed_as = Some((face, shapes));
        }
        if self.flourish_as != Some(styles.flourish) {
            self.spot_sprites.clear();
            self.flourish_as = Some(styles.flourish);
        }
        let weights: Vec<(LaceStyle, f32)> = LaceStyle::ALL
            .into_iter()
            .filter(|&s| styles.get(s).on)
            .map(|s| (s, styles.get(s).mix))
            .collect();
        // Matching letters: each connection's two letters, and the tables that know their shapes.
        let tables = styles.by_letter.then(|| self.tables(face)).flatten();
        let cells: Vec<Vec<char>> = if tables.is_some() {
            rows.iter().map(|r| r.text.chars().collect()).collect()
        } else {
            Vec::new()
        };
        let letter = |row: usize, col: usize| cells.get(row)?.get(col).copied();
        let mut here: Vec<(LaceStyle, f32)> = Vec::with_capacity(weights.len());
        let hz = if styles.tesla.on { 16. } else { FLICKER_HZ };
        let tick = (clock * hz).floor().max(0.0) as u64;
        let born = &self.born;
        let grow_len = GROW_STAGE * GROW_SHARES.len() as f64;
        let mut flickering = false;
        let mut growing = false;
        let k = m.k;
        let baseline = f32::from(m.baseline);
        let dressed = &mut self.dressed;
        self.shown.looks = if weights.is_empty() {
            Vec::new()
        } else {
            self.shown
                .placed
                .iter()
                .map(|p| {
                    let row = &rows[p.row];
                    let doc_col = row.start_col + p.col;
                    let shapes = tables.as_ref().and_then(|t| {
                        let (r2, c2) = second_cell(p.row, p.col, p.rel)?;
                        let a = t.shape(letter(p.row, p.col)?)?;
                        Some((a, t.shape(letter(r2, c2)?)?))
                    });
                    let choice = match shapes {
                        Some((a, b)) => {
                            here.clear();
                            here.extend(weights.iter().map(|&(s, w)| (s, w * affinity(s, a, b))));
                            &here
                        }
                        None => &weights,
                    };
                    let style =
                        pick(row.line, doc_col, p.rel, seed, choice).unwrap_or(LaceStyle::Lines);
                    let stage = born
                        .get(&(row.line, doc_col, p.rel))
                        .map(|at| clock - at)
                        .filter(|age| (0.0..grow_len).contains(age))
                        .map(|age| (age / GROW_STAGE) as usize);
                    growing |= stage.is_some();
                    if style == LaceStyle::Lines && stage.is_none() {
                        let sprite = p.entry.sprite.clone();
                        return Look { style, sprite };
                    }
                    let stable_look = variant(row.line, doc_col, p.rel, seed);
                    let mut look = stable_look;
                    if style == LaceStyle::Tesla {
                        flickering = true;
                        look = look.wrapping_add(tick as u32);
                    }
                    if styles.flicker && flickers(style) {
                        flickering = true;
                        look = look.wrapping_add(tick as u32);
                    }
                    // A growing look's key keeps its stage apart from the full look.
                    let at = (Arc::as_ptr(&p.entry) as usize, style, look, stage);
                    let sprite = if let Some((_, sprite)) = dressed.get(&at) {
                        sprite.clone()
                    } else {
                        // The path in font pixels: x right, y down from the cell's top.
                        let px: Vec<[f32; 2]> = p
                            .entry
                            .path
                            .iter()
                            .map(|q| [q[0] / k, baseline - q[1] / k])
                            .collect();
                        let px = match stage {
                            Some(s) => truncate(&px, GROW_SHARES[s.min(GROW_SHARES.len() - 1)]),
                            None => px,
                        };
                        let shape = styles.get(style).shape();
                        let sprite = Arc::new(if style == LaceStyle::Tesla {
                            super::style::animated_paths(&px, style, stable_look, shape, clock)
                                .paint_smooth()
                        } else {
                            styled(&px, style, look, shape)
                        });
                        let bytes = p.entry.retained_bytes() + sprite.retained_bytes();
                        dressed.insert(at, (p.entry.clone(), sprite.clone()), bytes);
                        sprite
                    };
                    Look { style, sprite }
                })
                .collect()
        };
        // Empty-space ornaments, each in one of the styles that are on.
        let cell = [f32::from(face.cell[0]), f32::from(face.cell[1])];
        let x_top = f32::from(m.x_top);
        let found = if weights.is_empty() && !styles.archive.enabled {
            Vec::new()
        } else {
            self.shown.spots.clone()
        };
        let sprites = &mut self.spot_sprites;
        let archive_sprites = &mut self.archive_sprites;
        self.shown.extras = found
            .into_iter()
            .filter_map(|spot| {
                let row = &rows[spot.row];
                let doc_col = spot.col;
                if let SpotKind::Divider { cells } = spot.kind {
                    if styles.archive.enabled && styles.dividers {
                        let tile = archive_sprites.get(
                            styles.archive.for_divider(row.line, seed),
                            cells.saturating_mul(face.cell[0]),
                            face.cell[1],
                        )?;
                        return Some(Extra {
                            row: spot.row,
                            col: spot.col as isize - row.start_col as isize,
                            look: ExtraLook::Archive {
                                tile,
                                colours: styles.archive.colours,
                                strength: styles.archive.strength,
                            },
                        });
                    }
                }
                if weights.is_empty() {
                    return None;
                }
                let style = pick_spot(row.line, doc_col, spot.kind, seed, &weights)
                    .unwrap_or(LaceStyle::Lines);
                let look = spot_variant(row.line, doc_col, spot.kind, seed);
                let shape = styles.get(style).shape();
                let key = (spot.kind, style, look);
                let sprite = if let Some(sprite) = sprites.get(&key) {
                    sprite.clone()
                } else {
                    let sprite = Arc::new(match spot.kind {
                        SpotKind::Divider { cells } => {
                            divider(f32::from(cells) * cell[0], cell[1], style, look, shape)
                        }
                        SpotKind::Flourish => {
                            flourish(cell, x_top, style, look, shape, styles.flourish)
                        }
                    });
                    sprites.insert(key, sprite.clone(), sprite.retained_bytes());
                    sprite
                };
                Some(Extra {
                    row: spot.row,
                    col: spot.col as isize - row.start_col as isize,
                    look: ExtraLook::Procedural(Look { style, sprite }),
                })
            })
            .collect();
        self.shown.styles = Some(*styles);
        let next_tick = flickering.then(|| (tick + 1) as f64 / hz);
        let next_stage = growing.then_some(clock + GROW_STAGE);
        self.shown.next_motion = match (next_tick, next_stage) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }

    /// Ask for `missing` in the tables of `face`, whose bitmaps are `glyphs`. A new
    /// key is always sent, even with nothing missing, so its tables get published.
    pub fn request(&mut self, face: FaceKey, glyphs: BitmapFace, missing: &[Need]) {
        debug_assert_eq!(face.id, glyphs.id());
        let same_key = self.requested.as_ref().is_some_and(|(k, _)| *k == face);
        if same_key
            && (missing.is_empty() || self.requested.as_ref().is_some_and(|r| r.1 == missing))
        {
            return;
        }
        let epoch = if same_key {
            self.shared.epoch.load(Ordering::Relaxed)
        } else {
            self.shared.epoch.fetch_add(1, Ordering::Relaxed) + 1
        };
        let mut slots = self.shared.slots.lock().unwrap();
        slots.pending = Some(Request {
            key: face,
            glyphs,
            needs: missing.to_vec(),
            epoch,
        });
        self.requested = Some((face, missing.to_vec()));
        self.shared.wake.notify_one();
    }

    /// The latest tables the worker published for `face`, if they are for it.
    pub fn tables(&self, face: FaceKey) -> Option<Arc<Tables>> {
        let slots = self.shared.slots.lock().unwrap();
        slots
            .published
            .as_ref()
            .filter(|(k, _)| *k == face)
            .map(|(_, t)| t.clone())
    }
}

/// Fill the request's needs into the kept tables for its key and return a copy to
/// publish, or `None` when the face cannot be measured or the key went stale.
fn fill(
    kept: &mut Vec<(FaceKey, Tables)>,
    request: &Request,
    current: impl Fn() -> bool,
) -> Option<Arc<Tables>> {
    let glyphs = request.glyphs;
    let rows = |c: char| glyphs.glyph(c).map(<[u8]>::to_vec);
    let mut tables = match kept.iter().position(|(k, _)| *k == request.key) {
        Some(at) => kept.remove(at).1,
        None => {
            let metrics = FaceMetrics::measure(rows, glyphs.width, glyphs.height).ok()?;
            Tables::new(metrics, request.key.serifs, request.key.cell)
        }
    };
    let mut done = true;
    for &need in &request.needs {
        if !current() {
            done = false;
            break;
        }
        tables.supply(need, &rows);
    }
    let snapshot = done.then(|| tables.snapshot());
    // Filled entries stay valid for their key, even when the work was cut short.
    kept.push((request.key, tables));
    if kept.len() > KEPT {
        kept.remove(0);
    }
    snapshot
}

impl Drop for LaceService {
    fn drop(&mut self) {
        self.shared.epoch.fetch_add(1, Ordering::Relaxed);
        {
            let mut slots = self.shared.slots.lock().unwrap();
            slots.stop = true;
            slots.pending = None;
        }
        self.shared.wake.notify_one();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unchanged_views_have_a_bounded_refinement_allowance() {
        let (mut service, _) = service();
        let font = face(FontFamily::Vga);
        let face = key(font);
        let metrics = FaceMetrics::measure(
            |c| font.glyph(c).map(<[u8]>::to_vec),
            font.width,
            font.height,
        )
        .unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let rows = [Row {
            line: 0,
            start_col: 0,
            text: "fifth office",
        }];
        for _ in 0..8 {
            // Simulate a cache too small to retain this view's pairs across publications.
            service.shared.slots.lock().unwrap().published =
                Some((face, Tables::new(metrics, false, face.cell).snapshot()));
            service.place(
                face,
                font,
                metrics,
                DOCUMENT,
                &rows,
                &[],
                settings,
                &LaceStyles::default(),
                0.0,
            );
        }
        assert_eq!(service.refinements, 4);
        let changed = [Row { line: 1, ..rows[0] }];
        service.place(
            face,
            font,
            metrics,
            DOCUMENT,
            &changed,
            &[],
            settings,
            &LaceStyles::default(),
            0.0,
        );
        assert_eq!(service.refinements, 1);
    }
    use crate::appearance::FontFamily;
    use crate::bitmap_fonts::face;
    use crate::lace::ligatures::Mech;
    use crate::lace::table::Relation;
    use crate::lace::vectorize::FaceMetrics;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::{Duration, Instant};

    const DOCUMENT: DocumentKey = DocumentKey { id: 1, revision: 0 };

    fn key(f: BitmapFace) -> FaceKey {
        FaceKey {
            id: f.id(),
            cell: [f.width, f.height],
            serifs: false,
        }
    }

    fn service() -> (LaceService, Receiver<()>) {
        let (send, recv) = channel();
        let service = LaceService::new(move || {
            let _ = send.send(());
        });
        (service, recv)
    }

    /// Opt-in CPU profile, not a timing assertion or a hardware input-latency test.
    /// Includes buffer edits/snapshots, viewport layout, ornament selection and
    /// editor drawing commands. Pair discovery remains on its normal worker.
    #[test]
    #[ignore = "release CPU profile: long document typing, scroll and idle frames"]
    fn profile_botanical_editor() {
        use crate::{
            editor_view::{self, LaceLayer, ViewModel},
            graphics::{DrawList, FontEngine},
            search::SearchState,
            selection::SelectionState,
        };
        use texted_buffer::TextBuffer;
        use texted_layout::{LayoutEngine, ViewportConfig};
        let paragraph = "Тихий сад. Листя тягнеться до світла, а стежка веде поміж дерев. A quiet page gives each word room to breathe.\n\n";
        let mut buffer = TextBuffer::from_string(paragraph.repeat(20_000));
        let snap = buffer.create_snapshot();
        eprintln!(
            "document: {} lines, {} bytes; viewport 1280x800; Spleen 8x16, line height 150%",
            snap.total_lines,
            snap.content.len_bytes()
        );
        let mut font = FontEngine::with_typography(crate::appearance::Typography {
            family: FontFamily::Spleen,
            line_spacing: 150,
            ..Default::default()
        });
        let mut ui_font = FontEngine::new(16.0);
        let glyphs = font.face();
        let metrics = FaceMetrics::measure(
            |c| glyphs.glyph(c).map(<[u8]>::to_vec),
            glyphs.width,
            glyphs.height,
        )
        .unwrap();
        let face = FaceKey {
            id: glyphs.id(),
            cell: [glyphs.width, font.line_height_px as u16],
            serifs: false,
        };
        let (mut service, recv) = service();
        let mut config = ViewportConfig {
            width_px: 1280.0,
            height_px: 800.0,
            line_height_px: font.line_height_px,
            char_width_px: font.char_width_px,
            word_wrap: true,
            show_line_numbers: false,
            line_number_gutter_width_px: 0.0,
            ..Default::default()
        };
        let mut styles = LaceStyles {
            dividers: true,
            flourishes: true,
            ..Default::default()
        };
        for style in LaceStyle::ALL {
            styles.get_mut(style).on = matches!(
                style,
                LaceStyle::Vine | LaceStyle::Leaves | LaceStyle::Roots
            );
        }
        let selection = SelectionState::default();
        let search = SearchState::default();
        let palette = crate::appearance::Palette::default();
        let mut draws = DrawList::default();
        let mut connections = 0;
        for phase in ["warm", "idle", "typing", "scroll"] {
            let mut times = Vec::new();
            for frame in 0..if phase == "warm" { 12 } else { 300 } {
                let started = Instant::now();
                if phase == "typing" {
                    // One Unicode character followed by a wrapped reflow near the caret.
                    buffer.insert(0, "ї");
                }
                if phase == "scroll" {
                    config.top_line = frame * 38;
                }
                let snap = buffer.create_snapshot();
                let layout = LayoutEngine::compute_layout(&snap, &config, None);
                let rows: Vec<Row<'_>> = layout
                    .visible_lines
                    .iter()
                    .map(|r| Row {
                        line: r.line_index,
                        start_col: r.start_col,
                        text: &r.text,
                    })
                    .collect();
                // This fixture has exactly one blank line between its paragraphs.
                let spots: Vec<Spot> = rows
                    .iter()
                    .enumerate()
                    .filter_map(|(row, r)| {
                        (r.line % 2 == 1).then_some(Spot {
                            row,
                            col: 20,
                            kind: SpotKind::Divider { cells: 24 },
                        })
                    })
                    .collect();
                let shown = service.place(
                    face,
                    glyphs,
                    metrics,
                    DocumentKey {
                        id: 1,
                        revision: snap.revision,
                    },
                    &rows,
                    &spots,
                    Settings {
                        density: 0.6,
                        spacing: 1,
                        seed: 1,
                    },
                    &styles,
                    0.0,
                );
                connections = connections.max(shown.looks.len());
                editor_view::paint(
                    &mut draws,
                    &mut font,
                    &mut ui_font,
                    &ViewModel {
                        palette: &palette,
                        snap: &snap,
                        layout: &layout,
                        config: &config,
                        selection: &selection,
                        search_state: &search,
                        compact: false,
                        width: 1280,
                        height: 800,
                        text_height: 800,
                        line_digits: 0,
                        caret_visible: false,
                        current_scrollbar: None,
                        show_perf_hud: false,
                        gpu_name: "",
                        frame_start: started,
                        layout_time: Duration::ZERO,
                        lace: Some(LaceLayer {
                            placed: shown.placed,
                            looks: shown.looks,
                            extras: shown.extras,
                            colours: LaceStyle::ALL.map(|s| styles.get(s).colour.resolve(&palette)),
                            first_row: 0,
                            strength: 0.75,
                        }),
                    },
                );
                std::hint::black_box(&draws);
                times.push(started.elapsed().as_secs_f64() * 1000.0);
                if phase == "warm" {
                    let _ = recv.recv_timeout(Duration::from_millis(100));
                }
            }
            times.sort_by(f64::total_cmp);
            eprintln!(
                "{phase}: p50 {:.3}ms p95 {:.3}ms max {:.3}ms",
                times[times.len() / 2],
                times[times.len() * 95 / 100],
                times[times.len() - 1]
            );
        }
        assert!(
            connections > 0,
            "profile must include rendered letter connections"
        );
        eprintln!("max visible connections {connections}; retained dressed sprites {} / {} bytes; ornament sprites {} / {} bytes",service.dressed.len(),service.dressed.bytes(),service.spot_sprites.len(),service.spot_sprites.bytes());
        assert!(service.dressed.bytes() <= 8 * 1024 * 1024);
        assert!(service.spot_sprites.bytes() <= 4 * 1024 * 1024);
    }

    /// Waits for wakes until `done` holds, failing after `limit`.
    fn wait_until(recv: &Receiver<()>, limit: Duration, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + limit;
        while !done() {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                recv.recv_timeout(left).is_ok(),
                "no wake within {limit:?} with the condition unmet"
            );
        }
    }

    #[test]
    fn worker_builds_tables_and_wakes() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        s.request(key(vga), vga, &[Need::Pair(Relation::H, 'f', 'i')]);
        wait_until(&recv, Duration::from_secs(2), || {
            s.tables(key(vga)).is_some()
        });
        let t = s.tables(key(vga)).unwrap();
        let fi = t.get(Relation::H, 'f', 'i').expect("f,i filled");
        assert!(fi.iter().any(|e| e.mech == Mech::Hook), "{fi:?}");
    }

    #[test]
    fn stale_tables_are_ignored_after_a_face_change() {
        let (mut s, recv) = service();
        let (vga, bios) = (face(FontFamily::Vga), face(FontFamily::Bios));
        let many: Vec<_> = [Relation::H, Relation::V, Relation::Dr, Relation::Dl]
            .into_iter()
            .flat_map(|rel| {
                ('a'..='z').flat_map(move |a| ('a'..='z').map(move |b| Need::Pair(rel, a, b)))
            })
            .collect();
        // Hold the worker once it has taken the VGA request, switch to BIOS, then let it go.
        let (started, taken) = channel();
        let (release, gate) = channel::<()>();
        *s.shared.test_hook.lock().unwrap() = Some(Box::new(move || {
            started.send(()).unwrap();
            gate.recv_timeout(Duration::from_secs(30)).unwrap();
        }));
        s.request(key(vga), vga, &many);
        taken.recv_timeout(Duration::from_secs(5)).unwrap();
        s.request(key(bios), bios, &[Need::Pair(Relation::H, 'f', 'i')]);
        release.send(()).unwrap();

        let rows = |c| bios.glyph(c).map(<[u8]>::to_vec);
        let metrics = FaceMetrics::measure(rows, bios.width, bios.height).unwrap();
        let mut want = Tables::new(metrics, false, [bios.width, bios.height]);
        want.fill(Relation::H, 'f', 'i', &rows);
        let want = want.get(Relation::H, 'f', 'i').unwrap().to_vec();

        // A BIOS frame sees BIOS tables or none, never the VGA work.
        wait_until(&recv, Duration::from_secs(5), || {
            s.tables(key(bios)).is_some()
        });
        let t = s.tables(key(bios)).unwrap();
        assert_eq!(t.get(Relation::H, 'f', 'i'), Some(want.as_slice()));
        assert!(t.get(Relation::H, 'a', 'b').is_none(), "VGA pairs in BIOS");
        assert!(s.tables(key(vga)).is_none());
        // The VGA batch was dropped before its first pair: back on VGA, only the newly
        // requested pair is filled.
        s.request(key(vga), vga, &[Need::Pair(Relation::H, 'a', 'a')]);
        wait_until(&recv, Duration::from_secs(5), || {
            s.tables(key(vga)).is_some()
        });
        let t = s.tables(key(vga)).unwrap();
        let filled: Vec<_> = many
            .iter()
            .filter(|n| matches!(n, Need::Pair(rel, a, b) if t.get(*rel, *a, *b).is_some()))
            .collect();
        assert_eq!(filled, [&Need::Pair(Relation::H, 'a', 'a')]);
    }

    #[test]
    fn placing_requests_what_is_missing_and_keeps_an_unchanged_frame() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        let rows = |c| vga.glyph(c).map(<[u8]>::to_vec);
        let metrics = FaceMetrics::measure(rows, vga.width, vga.height).unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let row = |text| Row {
            line: 0,
            start_col: 0,
            text,
        };
        let lines = &LaceStyles::default();
        // Nothing is filled yet: no connections, and the pairs go to the worker.
        assert!(s
            .place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &[row("fifth office")],
                &[],
                settings,
                lines,
                0.0,
            )
            .placed
            .is_empty());
        let mut first = std::ptr::null();
        wait_until(&recv, Duration::from_secs(5), || {
            let placed = s
                .place(
                    key(vga),
                    vga,
                    metrics,
                    DOCUMENT,
                    &[row("fifth office")],
                    &[],
                    settings,
                    lines,
                    0.0,
                )
                .placed;
            first = placed.as_ptr();
            !placed.is_empty()
        });
        // The same rows, tables and settings reuse the selection.
        let again = s.place(
            key(vga),
            vga,
            metrics,
            DOCUMENT,
            &[row("fifth office")],
            &[],
            settings,
            lines,
            0.0,
        );
        assert_eq!(again.placed.as_ptr(), first);
        let other = s.place(
            key(vga),
            vga,
            metrics,
            DOCUMENT,
            &[row("fifth offices")],
            &[],
            settings,
            lines,
            0.0,
        );
        assert_ne!(other.placed.as_ptr(), first);
    }

    #[test]
    fn matching_letters_gives_round_letters_vines_and_sharp_ones_thorns() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        let rows = |c| vga.glyph(c).map(<[u8]>::to_vec);
        let metrics = FaceMetrics::measure(rows, vga.width, vga.height).unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let mut styles = LaceStyles::default();
        styles.lines.on = false;
        styles.vine.on = true;
        styles.thorns.on = true;
        styles.by_letter = true;
        let count = |s: &mut LaceService, text: &'static str| {
            let rows: Vec<Row> = (0..4)
                .map(|line| Row {
                    line,
                    start_col: 0,
                    text,
                })
                .collect();
            wait_until(&recv, Duration::from_secs(5), || {
                let l = s.place(
                    key(vga),
                    vga,
                    metrics,
                    DOCUMENT,
                    &rows,
                    &[],
                    settings,
                    &styles,
                    0.0,
                );
                l.placed.len() >= 8 && l.looks.len() == l.placed.len()
            });
            let l = s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &rows,
                &[],
                settings,
                &styles,
                0.0,
            );
            let vines = l
                .looks
                .iter()
                .filter(|l| l.style == LaceStyle::Vine)
                .count();
            (vines, l.looks.len() - vines)
        };
        let (vines, thorns) = count(&mut s, "ooeo ocoo eoco ooce");
        assert!(
            vines > thorns,
            "round letters: {vines} vines, {thorns} thorns"
        );
        let (vines, thorns) = count(&mut s, "vxwv xvvx wvxv vxwx");
        assert!(
            thorns > vines,
            "sharp letters: {vines} vines, {thorns} thorns"
        );
    }

    #[test]
    fn archive_dividers_work_without_letter_styles_and_reuse_masks_when_scrolled() {
        let (mut service, _recv) = service();
        let face = face(FontFamily::Vga);
        let metrics = FaceMetrics::measure(
            |c| face.glyph(c).map(<[u8]>::to_vec),
            face.width,
            face.height,
        )
        .unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let mut styles = LaceStyles::default();
        styles.lines.on = false;
        styles.dividers = true;
        styles.archive.enabled = true;
        let spots = [Spot {
            row: 0,
            col: 12,
            kind: SpotKind::Divider { cells: 24 },
        }];
        let get = |service: &mut LaceService, start_col, styles: &LaceStyles| {
            let rows = [Row {
                line: 11,
                start_col,
                text: "",
            }];
            let shown = service.place(
                key(face),
                face,
                metrics,
                DOCUMENT,
                &rows,
                &spots,
                settings,
                styles,
                0.0,
            );
            assert!(shown.looks.is_empty());
            assert_eq!(shown.extras.len(), 1);
            assert_eq!(shown.extras[0].col, 12 - start_col as isize);
            match &shown.extras[0].look {
                ExtraLook::Archive { tile, .. } => tile.clone(),
                _ => panic!("archive divider expected"),
            }
        };
        let initial = get(&mut service, 0, &styles);
        assert!(Arc::ptr_eq(&initial, &get(&mut service, 8, &styles)));
        styles.archive.colours = archive::Colours::Classic;
        styles.archive.strength = 0.9;
        assert!(Arc::ptr_eq(&initial, &get(&mut service, 8, &styles)));
        styles.archive.pattern = 8;
        assert!(!Arc::ptr_eq(&initial, &get(&mut service, 8, &styles)));
        styles.archive.enabled = false;
        let rows = [Row {
            line: 11,
            start_col: 0,
            text: "",
        }];
        assert!(service
            .place(
                key(face),
                face,
                metrics,
                DOCUMENT,
                &rows,
                &spots,
                settings,
                &styles,
                0.0
            )
            .extras
            .is_empty());
    }

    #[test]
    fn dividers_and_flourishes_fill_the_blank_row_between_paragraphs() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        let rows = |c| vga.glyph(c).map(<[u8]>::to_vec);
        let metrics = FaceMetrics::measure(rows, vga.width, vga.height).unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let text = [
            Row {
                line: 0,
                start_col: 0,
                text: "fifth office lattice after",
            },
            Row {
                line: 1,
                start_col: 0,
                text: "",
            },
            Row {
                line: 2,
                start_col: 0,
                text: "staff thrifty office",
            },
        ];
        let mut styles = LaceStyles::default();
        wait_until(&recv, Duration::from_secs(5), || {
            !s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &text,
                &[],
                settings,
                &styles,
                0.0,
            )
            .placed
            .is_empty()
        });
        assert!(s
            .place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &text,
                &[],
                settings,
                &styles,
                0.0
            )
            .extras
            .is_empty());
        styles.dividers = true;
        styles.flourishes = true;
        styles.vine.on = true;
        let l = s.place(
            key(vga),
            vga,
            metrics,
            DOCUMENT,
            &text,
            &[
                Spot {
                    row: 1,
                    col: 5,
                    kind: SpotKind::Divider { cells: 9 },
                },
                Spot {
                    row: 2,
                    col: 0,
                    kind: SpotKind::Flourish,
                },
            ],
            settings,
            &styles,
            0.0,
        );
        let kinds: Vec<(usize, isize)> = l.extras.iter().map(|e| (e.row, e.col)).collect();
        assert_eq!(kinds.len(), 2, "{kinds:?}");
        assert_eq!(kinds[0].0, 1, "the divider is on the blank row");
        assert_eq!(kinds[1], (2, 0), "the flourish starts the second paragraph");
        assert!(l
            .extras
            .iter()
            .all(|e| matches!(&e.look, ExtraLook::Procedural(look) if look.sprite.width > 8)));
        // Every style off: no ornaments either.
        for style in LaceStyle::ALL {
            styles.get_mut(style).on = false;
        }
        assert!(s
            .place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &text,
                &[],
                settings,
                &styles,
                0.0
            )
            .extras
            .is_empty());
    }

    #[test]
    fn changing_flourish_traits_rebuilds_cached_paragraph_art() {
        let (mut s, _) = service();
        let face = face(FontFamily::Vga);
        let metrics = FaceMetrics::measure(
            |ch| face.glyph(ch).map(<[u8]>::to_vec),
            face.width,
            face.height,
        )
        .unwrap();
        let rows = [Row {
            line: 0,
            start_col: 0,
            text: "Garden",
        }];
        let spots = [Spot {
            row: 0,
            col: 0,
            kind: SpotKind::Flourish,
        }];
        let mut styles = LaceStyles {
            flourishes: true,
            ..Default::default()
        };
        let paint = |s: &mut LaceService, styles: &LaceStyles| {
            let view = s.place(
                key(face),
                face,
                metrics,
                DOCUMENT,
                &rows,
                &spots,
                Settings {
                    density: 0.0,
                    spacing: 1,
                    seed: 1,
                },
                styles,
                0.0,
            );
            match &view.extras[0].look {
                ExtraLook::Procedural(look) => look.sprite.clone(),
                _ => panic!("procedural flourish"),
            }
        };
        let original = paint(&mut s, &styles);
        assert!(Arc::ptr_eq(&original, &paint(&mut s, &styles)));
        styles.flourish.reach = 1.0;
        let changed = paint(&mut s, &styles);
        assert_ne!(original, changed);
        assert!(Arc::ptr_eq(&changed, &paint(&mut s, &styles)));
        styles.flourish = Default::default();
        assert_eq!(original, paint(&mut s, &styles));
    }
    #[test]
    fn flicker_changes_lightning_four_times_a_second_and_leaves_vines_alone() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        let rows = |c| vga.glyph(c).map(<[u8]>::to_vec);
        let metrics = FaceMetrics::measure(rows, vga.width, vga.height).unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let text = [
            Row {
                line: 0,
                start_col: 0,
                text: "fifth office lattice after",
            },
            Row {
                line: 1,
                start_col: 0,
                text: "staff thrifty office first",
            },
        ];
        let mut styles = LaceStyles::default();
        styles.lines.on = false;
        styles.vine.on = true;
        styles.lightning.on = true;
        styles.flicker = true;
        wait_until(&recv, Duration::from_secs(5), || {
            !s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &text,
                &[],
                settings,
                &styles,
                0.0,
            )
            .placed
            .is_empty()
        });
        let looks = |s: &mut LaceService, styles: &LaceStyles, clock| {
            s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &text,
                &[],
                settings,
                styles,
                clock,
            )
            .looks
            .to_vec()
        };
        let first = looks(&mut s, &styles, 0.0);
        assert_eq!(s.motion_until(), Some(0.25));
        let same = looks(&mut s, &styles, 0.2);
        assert!(first
            .iter()
            .zip(&same)
            .all(|(a, b)| Arc::ptr_eq(&a.sprite, &b.sprite)));
        let next = looks(&mut s, &styles, 0.3);
        let pairs = first.iter().zip(&next);
        assert!(pairs
            .clone()
            .filter(|(a, _)| a.style == LaceStyle::Vine)
            .all(|(a, b)| Arc::ptr_eq(&a.sprite, &b.sprite)));
        assert!(pairs
            .filter(|(a, _)| a.style == LaceStyle::Lightning)
            .any(|(a, b)| *a.sprite != *b.sprite));
        styles.flicker = false;
        looks(&mut s, &styles, 0.6);
        assert_eq!(s.motion_until(), None);
    }

    #[test]
    fn connections_new_on_an_edited_line_grow_in_and_scrolling_grows_nothing() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        let rows = |c| vga.glyph(c).map(<[u8]>::to_vec);
        let metrics = FaceMetrics::measure(rows, vga.width, vga.height).unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let styles = LaceStyles {
            grow: true,
            ..Default::default()
        };
        let row = |line, text| Row {
            line,
            start_col: 0,
            text,
        };
        let full = |l: &Lace| {
            l.looks
                .iter()
                .zip(l.placed)
                .all(|(look, p)| Arc::ptr_eq(&look.sprite, &p.entry.sprite))
        };
        // Everything the worker knows is filled before the edit.
        let before = [row(0, "fifth office"), row(1, "lattice after")];
        wait_until(&recv, Duration::from_secs(5), || {
            s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &before,
                &[],
                settings,
                &styles,
                0.0,
            )
            .placed
            .len()
                >= 4
        });
        assert!(full(&s.place(
            key(vga),
            vga,
            metrics,
            DOCUMENT,
            &before,
            &[],
            settings,
            &styles,
            0.5
        )));
        // Typing on line 0: its new connections start short.
        let edited_document = DocumentKey {
            revision: 1,
            ..DOCUMENT
        };
        let edited = [row(0, "fifth office staff"), row(1, "lattice after")];
        let mut grew = false;
        wait_until(&recv, Duration::from_secs(5), || {
            let l = s.place(
                key(vga),
                vga,
                metrics,
                edited_document,
                &edited,
                &[],
                settings,
                &styles,
                1.0,
            );
            grew = !full(&l);
            grew
        });
        assert!(grew);
        assert_eq!(s.motion_until(), Some(1.15));
        assert!(full(&s.place(
            key(vga),
            vga,
            metrics,
            edited_document,
            &edited,
            &[],
            settings,
            &styles,
            1.6
        )));
        assert_eq!(s.motion_until(), None);
        // A line scrolled into view is not an edit.
        let scrolled = [row(1, "lattice after"), row(2, "thrifty first fifth")];
        wait_until(&recv, Duration::from_secs(5), || {
            s.place(
                key(vga),
                vga,
                metrics,
                edited_document,
                &scrolled,
                &[],
                settings,
                &styles,
                3.0,
            )
            .placed
            .iter()
            .any(|p| p.row == 1)
        });
        assert!(full(&s.place(
            key(vga),
            vga,
            metrics,
            edited_document,
            &scrolled,
            &[],
            settings,
            &styles,
            3.0
        )));
    }

    #[test]
    fn styles_dress_the_chosen_connections_without_choosing_again() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        let rows = |c| vga.glyph(c).map(<[u8]>::to_vec);
        let metrics = FaceMetrics::measure(rows, vga.width, vga.height).unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let text = [
            Row {
                line: 0,
                start_col: 0,
                text: "fifth office lattice",
            },
            Row {
                line: 1,
                start_col: 0,
                text: "after staff thrifty",
            },
        ];
        let only = |on: &[LaceStyle]| {
            let mut styles = LaceStyles::default();
            for style in LaceStyle::ALL {
                styles.get_mut(style).on = on.contains(&style);
            }
            styles
        };
        let place = |s: &mut LaceService, styles: &LaceStyles| {
            let l = s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &text,
                &[],
                settings,
                styles,
                0.0,
            );
            let own: Vec<Arc<Sprite>> = l.placed.iter().map(|p| p.entry.sprite.clone()).collect();
            (l.placed.as_ptr(), l.looks.to_vec(), own)
        };
        wait_until(&recv, Duration::from_secs(5), || {
            !s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &text,
                &[],
                settings,
                &LaceStyles::default(),
                0.0,
            )
            .placed
            .is_empty()
        });
        // Lines alone draw each entry's own sprite.
        let (chosen, lines, own) = place(&mut s, &LaceStyles::default());
        assert_eq!(lines.len(), own.len());
        assert!(lines
            .iter()
            .zip(&own)
            .all(|(l, o)| l.style == LaceStyle::Lines && Arc::ptr_eq(&l.sprite, o)));
        // Vines alone keep the chosen connections and dress the longer ones.
        let (again, vine, _) = place(&mut s, &only(&[LaceStyle::Vine]));
        assert_eq!(again, chosen);
        assert!(vine.iter().all(|l| l.style == LaceStyle::Vine));
        assert!(
            vine.iter().zip(&own).any(|(l, o)| *l.sprite != **o),
            "nothing was dressed"
        );
        // The same styles again reuse the dressed sprites; a new colour or mix does too.
        let mut tinted = only(&[LaceStyle::Vine]);
        tinted.vine.colour = crate::visuals::LaceColour::Gold;
        let (_, same, _) = place(&mut s, &tinted);
        assert!(vine
            .iter()
            .zip(&same)
            .all(|(a, b)| Arc::ptr_eq(&a.sprite, &b.sprite)));
        // A new shape dresses again.
        let mut wider = tinted;
        wider.vine.size = 2.0;
        let (_, reshaped, _) = place(&mut s, &wider);
        assert!(vine
            .iter()
            .zip(&reshaped)
            .any(|(a, b)| *a.sprite != *b.sprite));
        // Two styles on share the connections; none on draws nothing.
        let (_, both, _) = place(&mut s, &only(&[LaceStyle::Vine, LaceStyle::Thorns]));
        let kinds: std::collections::BTreeSet<_> = both.iter().map(|l| l.style.name()).collect();
        assert_eq!(kinds.len(), 2, "{kinds:?}");
        let (_, none, _) = place(&mut s, &only(&[]));
        assert!(none.is_empty());
    }

    #[test]
    fn scrolling_and_reflow_without_an_edit_do_not_start_growth() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        let metrics =
            FaceMetrics::measure(|c| vga.glyph(c).map(<[u8]>::to_vec), vga.width, vga.height)
                .unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let styles = LaceStyles {
            grow: true,
            ..Default::default()
        };
        let row = |start_col, text| Row {
            line: 0,
            start_col,
            text,
        };
        let before = [row(0, "fifth office fifth office fifth office ")];
        wait_until(&recv, Duration::from_secs(5), || {
            s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &before,
                &[],
                settings,
                &styles,
                0.0,
            )
            .placed
            .len()
                >= 4
        });
        // Same long line scrolled right, then wrapped into different visual rows.
        for (clock, rows) in [
            (1.0, vec![row(12, before[0].text)]),
            (
                2.0,
                vec![
                    row(0, "fifth office "),
                    row(12, "fifth office fifth office "),
                ],
            ),
        ] {
            let shown = s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &rows,
                &[],
                settings,
                &styles,
                clock,
            );
            assert!(shown
                .looks
                .iter()
                .zip(shown.placed)
                .all(|(look, p)| Arc::ptr_eq(&look.sprite, &p.entry.sprite)));
            assert_eq!(s.motion_until(), None, "viewport changes are not edits");
        }
    }

    #[test]
    fn scrolling_after_an_edit_does_not_grow_newly_revealed_text() {
        let (mut s, recv) = service();
        let vga = face(FontFamily::Vga);
        let metrics =
            FaceMetrics::measure(|c| vga.glyph(c).map(<[u8]>::to_vec), vga.width, vga.height)
                .unwrap();
        let settings = Settings {
            density: 1.0,
            spacing: 1,
            seed: 1,
        };
        let styles = LaceStyles {
            grow: true,
            ..Default::default()
        };
        let row = |start_col, text| Row {
            line: 0,
            start_col,
            text,
        };
        let before = [row(0, "fifth office")];
        wait_until(&recv, Duration::from_secs(5), || {
            !s.place(
                key(vga),
                vga,
                metrics,
                DOCUMENT,
                &before,
                &[],
                settings,
                &styles,
                0.0,
            )
            .placed
            .is_empty()
        });
        let edited_document = DocumentKey {
            revision: 1,
            ..DOCUMENT
        };
        let edited = [row(0, "fifth office staff")];
        wait_until(&recv, Duration::from_secs(5), || {
            let shown = s.place(
                key(vga),
                vga,
                metrics,
                edited_document,
                &edited,
                &[],
                settings,
                &styles,
                1.0,
            );
            shown
                .looks
                .iter()
                .zip(shown.placed)
                .any(|(look, p)| !Arc::ptr_eq(&look.sprite, &p.entry.sprite))
        });
        // Reveal another part of the same physical line while its edit is still remembered.
        let scrolled = [row(100, "fifth office staff")];
        let shown = s.place(
            key(vga),
            vga,
            metrics,
            edited_document,
            &scrolled,
            &[],
            settings,
            &styles,
            1.1,
        );
        assert!(shown
            .looks
            .iter()
            .zip(shown.placed)
            .all(|(look, p)| Arc::ptr_eq(&look.sprite, &p.entry.sprite)));
        assert_eq!(s.motion_until(), None);
        // Switching to a document with the same row numbers also resets growth history.
        let other = DocumentKey { id: 2, revision: 0 };
        s.place(
            key(vga),
            vga,
            metrics,
            other,
            &edited,
            &[],
            settings,
            &styles,
            1.2,
        );
        assert_eq!(s.motion_until(), None);
    }
}
