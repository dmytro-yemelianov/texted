//! Transient ink on existing shaped glyphs. Geometry and source text never change.
//! Exact draw fingerprints retire effects when reflow, scrolling or shaping moves
//! their ink. Only ordinary insertion can preserve effects across buffer revisions.
//! One timeline owns the nib. Waiting letters retain only a stationary faint guide until their turn.
use crate::{
    bounded_cache::BoundedCache,
    graphics::{CachedGlyph, Draw, GlyphKey},
    ink_path::Plan,
};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
struct Fingerprint {
    glyph: GlyphKey,
    rect: [u32; 4],
    crop: [u32; 4],
}
impl Fingerprint {
    fn of(d: &Draw) -> Option<Self> {
        Some(Self {
            glyph: d.glyph.as_ref()?.key,
            rect: d.rect.map(f32::to_bits),
            crop: d.crop.map(f32::to_bits),
        })
    }
    fn key(&self) -> Vec<u64> {
        let mut k = vec![self.glyph.0, u64::from(self.glyph.1)];
        k.extend(self.rect.into_iter().chain(self.crop).map(u64::from));
        k
    }
}
struct Letter {
    id: u64,
    bounds: [f32; 4],
    parts: Vec<Fingerprint>,
    ink: Arc<CachedGlyph>,
    character: Option<char>,
    plan: Option<Arc<Plan>>,
    route_crop: [f32; 4],
    /// Left, right and top of a handwritten letter's cell.
    cell: Option<[f32; 3]>,
    mark: bool,
    born: f64,
    life: f64,
    colour: u32,
}
impl Letter {
    fn progress(&self, now: f64) -> Option<f32> {
        (now >= self.born).then(|| ((now - self.born) / self.life).clamp(0., 1.) as f32)
    }
}
// Pending letters retain only bounded source masks. Skeletons are built on demand.
const MAX_LETTERS: usize = 256;
const GUIDE: f32 = 0.28;
pub(crate) struct Pen {
    letters: Vec<Letter>,
    context: Option<(u128, u64, usize, usize)>,
    next: u64,
    /// How strongly a letter shows before the pen reaches it.
    guide: f32,
    cache: BoundedCache<Vec<u64>, Arc<CachedGlyph>>,
}
impl Default for Pen {
    fn default() -> Self {
        Self {
            letters: Vec::new(),
            context: None,
            next: 0,
            guide: GUIDE,
            cache: BoundedCache::new(128, 4 * 1024 * 1024),
        }
    }
}
pub(crate) struct Tip {
    pub at: [f32; 2],
    pub pressure: f32,
    pub colour: u32,
}
/// Left, right and top of the cell a handwritten layer was drawn for, however clipped.
fn cell(d: &Draw) -> Option<[f32; 3]> {
    let glyph = d.glyph.as_ref()?;
    let pen = glyph.pen.as_ref()?;
    let scale = [
        d.rect[2] / (d.crop[2] - d.crop[0]) / glyph.width as f32,
        d.rect[3] / (d.crop[3] - d.crop[1]) / glyph.height as f32,
    ];
    let left = d.rect[0] + (pen.origin[0] - d.crop[0] * glyph.width as f32) * scale[0];
    let top = d.rect[1] + (pen.origin[1] - d.crop[1] * glyph.height as f32) * scale[1];
    Some([left, left + pen.advance * scale[0], top])
}
impl Pen {
    /// Whether waiting letters show faintly or stay hidden until their turn.
    pub fn show_guide(&mut self, shown: bool) {
        let guide = if shown { GUIDE } else { 0. };
        if guide != self.guide {
            self.guide = guide;
            self.cache.clear();
        }
    }
    pub fn clear(&mut self) {
        self.letters.clear();
        self.cache.clear();
    }
    #[allow(clippy::too_many_arguments)]
    pub fn begin_frame(
        &mut self,
        document: u128,
        revision: u64,
        bytes: usize,
        cursor: usize,
        now: f64,
        enabled: bool,
    ) {
        let keep = self.context.is_none_or(|(doc, rev, len, caret)| {
            doc == document
                && (rev == revision
                    || (bytes > len && cursor.checked_sub(caret) == Some(bytes - len)))
        });
        if !keep || !enabled {
            self.clear();
        }
        self.context = Some((document, revision, bytes, cursor));
        self.letters.retain(|l| now < l.born + l.life);
        if self.letters.is_empty() {
            self.cache.clear();
        }
    }
    /// Characters still being written or waiting for the nib, in writing order.
    #[cfg(test)]
    pub fn queue(&self) -> Vec<(Option<char>, f64, f64)> {
        self.letters
            .iter()
            .map(|l| (l.character, l.born, l.life))
            .collect()
    }
    pub fn active(&self) -> bool {
        !self.letters.is_empty()
    }
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        draws: &[Draw],
        bounds: [f32; 4],
        now: f64,
        lifetime: u8,
        colour: u32,
        background: u32,
    ) {
        self.start_letter(draws, bounds, now, lifetime, colour, background, None);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn start_letter(
        &mut self,
        draws: &[Draw],
        bounds: [f32; 4],
        now: f64,
        lifetime: u8,
        colour: u32,
        background: u32,
        character: Option<char>,
    ) {
        if !now.is_finite()
            || bounds.iter().any(|v| !v.is_finite())
            || bounds[2] <= 0.
            || bounds[3] <= 0.
        {
            return;
        }
        let authored: Vec<_> = draws
            .iter()
            .filter(|d| {
                let Some(g) = &d.glyph else {
                    return false;
                };
                if g.pen.is_none() || d.color == background || d.crop[2] <= d.crop[0] {
                    return false;
                }
                let [left, right, _] = cell(d).unwrap();
                let owner = if g.pen.as_ref().unwrap().connection {
                    right
                } else {
                    left
                };
                (owner - bounds[0]).abs() < 0.1
                    && d.rect[1] < bounds[1] + bounds[3]
                    && d.rect[1] + d.rect[3] > bounds[1]
            })
            .collect();
        if !authored.is_empty() {
            for d in authored {
                self.enqueue_written(d, now, lifetime, colour, character);
            }
            return;
        }
        if self.letters.len() >= MAX_LETTERS || self.letters.iter().any(|l| l.bounds == bounds) {
            return;
        }
        let scale = (126. / bounds[2].max(bounds[3])).min(1.);
        let width = (bounds[2] * scale).ceil().max(1.) as u32;
        let height = (bounds[3] * scale).ceil().max(1.) as u32;
        let mut coverage = vec![0u8; (width * height) as usize];
        let mut parts = Vec::new();
        for d in draws {
            let Some(g) = &d.glyph else {
                continue;
            };
            let [x, y, w, h] = d.rect;
            if d.color == background
                || w <= 0.
                || h <= 0.
                || x >= bounds[0] + bounds[2]
                || y >= bounds[1] + bounds[3]
                || x + w <= bounds[0]
                || y + h <= bounds[1]
            {
                continue;
            }
            let mut ink = false;
            for row in 0..height {
                for col in 0..width {
                    let px = bounds[0] + (col as f32 + 0.5) * bounds[2] / width as f32;
                    let py = bounds[1] + (row as f32 + 0.5) * bounds[3] / height as f32;
                    if px < x || px >= x + w || py < y || py >= y + h {
                        continue;
                    }
                    let u = d.crop[0] + (px - x) / w * (d.crop[2] - d.crop[0]);
                    let v = d.crop[1] + (py - y) / h * (d.crop[3] - d.crop[1]);
                    let gx = (u * g.width as f32) as usize;
                    let gy = (v * g.height as f32) as usize;
                    let a = g.coverage[gy.min(g.height as usize - 1) * g.width as usize
                        + gx.min(g.width as usize - 1)];
                    let cell = &mut coverage[(row * width + col) as usize];
                    *cell = (*cell).max(a);
                    ink |= a >= 32;
                }
            }
            if ink {
                parts.push(Fingerprint::of(d).unwrap());
            }
        }
        if parts.is_empty() {
            return;
        }
        let glyph = Arc::new(CachedGlyph {
            pen: None,
            key: GlyphKey(0, 0),
            width,
            height,
            coverage,
            smooth: true,
        });
        self.next = self.next.wrapping_add(1);
        let born = self
            .letters
            .last()
            .map_or(now, |l| (l.born + l.life).max(now));
        self.letters.push(Letter {
            id: self.next,
            bounds,
            parts,
            ink: glyph,
            character,
            plan: None,
            route_crop: [0., 0., 1., 1.],
            cell: None,
            mark: false,
            born,
            life: 0.65 * f64::from(lifetime.clamp(25, 200)) / 100.,
            colour,
        });
    }
    fn enqueue_written(
        &mut self,
        d: &Draw,
        now: f64,
        lifetime: u8,
        colour: u32,
        character: Option<char>,
    ) {
        let signature = Fingerprint::of(d).unwrap();
        if self.letters.len() >= MAX_LETTERS
            || self.letters.iter().any(|l| l.parts.contains(&signature))
        {
            return;
        }
        let ink = d.glyph.as_ref().unwrap().clone();
        let written = ink.pen.as_ref().unwrap();
        let mark = written.mark;
        let connection = written.connection;
        let seconds = written.seconds;
        // The more letters wait, the quicker the hand, so it never falls far behind.
        let waiting = self.letters.iter().filter(|l| l.born > now).count() as f64;
        let place = cell(d).unwrap();
        let continuous = self
            .letters
            .iter()
            .rev()
            .find(|l| !l.mark)
            .or_else(|| self.letters.last())
            .and_then(|l| l.cell)
            .is_some_and(|[before, after, top]| {
                let [left, right, line] = place;
                ((after - left).abs() < 0.2
                    || (connection && (before - left).abs() < 0.2 && (after - right).abs() < 0.2))
                    && (top - line).abs() < 0.2
            });
        let mut index = self.letters.len();
        if !mark && continuous {
            while index > 0 && self.letters[index - 1].mark && self.letters[index - 1].born > now {
                index -= 1;
            }
        }
        let born = index.checked_sub(1).map_or(now, |i| {
            (self.letters[i].born + self.letters[i].life).max(now)
        });
        self.next = self.next.wrapping_add(1);
        self.letters.insert(
            index,
            Letter {
                id: self.next,
                bounds: d.rect,
                cell: Some(place),
                parts: vec![signature],
                plan: Some(written.plan.clone()),
                route_crop: d.crop,
                mark,
                ink,
                character,
                born,
                life: seconds * f64::from(lifetime.clamp(25, 200)) / 100. / (1. + waiting * 0.5),
                colour,
            },
        );
        for i in index + 1..self.letters.len() {
            self.letters[i].born = self.letters[i - 1].born + self.letters[i - 1].life;
        }
    }
    pub fn apply(&mut self, draws: &mut [Draw], now: f64) -> Vec<Tip> {
        let fingerprints: Vec<_> = draws.iter().map(Fingerprint::of).collect();
        self.letters.retain(|l| {
            now < l.born + l.life
                && l.parts
                    .iter()
                    .all(|p| fingerprints.iter().flatten().any(|f| f == p))
        });
        // Close holes left by invalidated/reflowed letters, preserving the active
        // letter's progress and keeping every subsequent interval disjoint.
        let mut end = now;
        for l in &mut self.letters {
            if l.born > end {
                l.born = end;
            }
            end = l.born + l.life;
            if l.born <= now && l.plan.is_none() {
                let seed = l
                    .ink
                    .coverage
                    .iter()
                    .fold(17u32, |h, &a| h.wrapping_mul(31).wrapping_add(u32::from(a)));
                l.plan = Some(Arc::new(Plan::for_letter(
                    &[(l.colour, l.ink.clone())],
                    seed,
                    l.character,
                )));
            }
        }
        for (d, signature) in draws.iter_mut().zip(&fingerprints) {
            let Some(signature) = signature else {
                continue;
            };
            let matching: Vec<_> = self
                .letters
                .iter()
                .filter(|l| l.parts.contains(signature))
                .collect();
            if matching.is_empty() {
                continue;
            }
            let mut key = signature.key();
            for l in &matching {
                key.extend([
                    l.id,
                    l.progress(now).map_or(0, |p| 1 + (p * 30.).floor() as u64),
                ]);
            }
            if let Some(glyph) = self.cache.get(&key) {
                d.glyph = Some(glyph.clone());
                continue;
            }
            let g = d.glyph.as_ref().unwrap();
            let mut coverage = g.coverage.clone();
            for (i, a) in coverage.iter_mut().enumerate() {
                if *a == 0 {
                    continue;
                }
                let uv = [
                    (i % g.width as usize) as f32 + 0.5,
                    (i / g.width as usize) as f32 + 0.5,
                ];
                let u = uv[0] / g.width as f32;
                let v = uv[1] / g.height as f32;
                if u < d.crop[0] || u >= d.crop[2] || v < d.crop[1] || v >= d.crop[3] {
                    continue;
                }
                let px = d.rect[0] + (u - d.crop[0]) / (d.crop[2] - d.crop[0]) * d.rect[2];
                let py = d.rect[1] + (v - d.crop[1]) / (d.crop[3] - d.crop[1]) * d.rect[3];
                for l in &matching {
                    let [x, y, w, h] = l.bounds;
                    if px < x || px >= x + w || py < y || py >= y + h {
                        continue;
                    }
                    let strength = match l.progress(now) {
                        None => self.guide,
                        Some(progress) => {
                            let progress = (progress * 30.).floor() / 30.;
                            let reveal = l.plan.as_ref().unwrap().reveal(
                                [
                                    l.route_crop[0]
                                        + (px - x) / w * (l.route_crop[2] - l.route_crop[0]),
                                    l.route_crop[1]
                                        + (py - y) / h * (l.route_crop[3] - l.route_crop[1]),
                                ],
                                progress,
                            );
                            self.guide + (1. - self.guide) * reveal
                        }
                    };
                    *a = (*a as f32 * strength).round() as u8;
                }
            }
            let glyph = Arc::new(CachedGlyph {
                pen: None,
                key: GlyphKey(crate::graphics::next_font_id(), 0),
                width: g.width,
                height: g.height,
                smooth: g.smooth,
                coverage,
            });
            self.cache
                .insert(key, glyph.clone(), glyph.coverage.capacity() + 128);
            d.glyph = Some(glyph);
        }
        self.letters
            .iter()
            .filter_map(|l| {
                let progress = l.progress(now)?;
                let (p, pressure) = l.plan.as_ref()?.tip(progress)?;
                Some(Tip {
                    at: [
                        l.bounds[0]
                            + (p[0] - l.route_crop[0]) / (l.route_crop[2] - l.route_crop[0])
                                * l.bounds[2],
                        l.bounds[1]
                            + (p[1] - l.route_crop[1]) / (l.route_crop[3] - l.route_crop[1])
                                * l.bounds[3],
                    ],
                    pressure,
                    colour: l.colour,
                })
            })
            .collect()
    }
}
pub(crate) fn paint_tips(draws: &mut crate::graphics::DrawList, tips: Vec<Tip>, clip: [f32; 4]) {
    for tip in tips {
        let r = 0.6 + tip.pressure * 0.5;
        draws.push_within(
            [tip.at[0] - r, tip.at[1] - r, r * 2., r * 2.],
            clip,
            tip.colour,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn copies(draws: &[Draw]) -> Vec<Draw> {
        draws
            .iter()
            .map(|d| Draw {
                rect: d.rect,
                color: d.color,
                glyph: d.glyph.clone(),
                crop: d.crop,
            })
            .collect()
    }
    fn sample() -> Vec<Draw> {
        let mut coverage = vec![0; 8 * 8];
        for y in 1..7 {
            for x in 1..7 {
                if x == 1 || x == 6 || y == 1 || y == 6 {
                    coverage[y * 8 + x] = 255;
                }
            }
        }
        let g = Arc::new(CachedGlyph {
            pen: None,
            key: GlyphKey(1, 0),
            width: 8,
            height: 8,
            smooth: true,
            coverage,
        });
        [10., 30.]
            .into_iter()
            .map(|x| Draw {
                rect: [x, 10., 8., 8.],
                color: 0xffffff,
                glyph: Some(g.clone()),
                crop: [0., 0., 1., 1.],
            })
            .collect()
    }
    fn row(count: usize) -> Vec<Draw> {
        let sample = sample();
        (0..count)
            .map(|i| Draw {
                rect: [10. + i as f32 * 20., 10., 8., 8.],
                color: sample[0].color,
                glyph: sample[0].glyph.clone(),
                crop: sample[0].crop,
            })
            .collect()
    }
    #[test]
    fn burst_waits_in_order_with_one_nib_and_stationary_pending_guides() {
        let original = row(32);
        let mut pen = Pen::default();
        pen.begin_frame(1, 1, 32, 32, 0., true);
        for d in &original {
            pen.start(&original, d.rect, 0., 100, 0xffcc66, 0);
        }
        assert_eq!(
            pen.letters.len(),
            32,
            "a burst must not evict the first letter"
        );
        assert!(pen.letters.iter().all(|l| l.plan.is_none()));
        for active in 0..32 {
            let now = active as f64 * 0.65 + 0.1;
            pen.begin_frame(1, 1, 32, 32, now, true);
            let mut frame = copies(&original);
            let tips = pen.apply(&mut frame, now);
            assert!(tips.len() <= 1, "multiple nibs at {now}");
            assert_eq!(pen.letters.iter().filter(|l| l.plan.is_some()).count(), 1);
            for (i, d) in frame.iter().enumerate() {
                let ink = &d.glyph.as_ref().unwrap().coverage;
                if i < active {
                    assert_eq!(*ink, original[i].glyph.as_ref().unwrap().coverage);
                } else if i == active {
                    assert!(ink.iter().any(|&a| a > 0));
                    assert_ne!(*ink, original[i].glyph.as_ref().unwrap().coverage);
                } else {
                    let guide: Vec<_> = original[i]
                        .glyph
                        .as_ref()
                        .unwrap()
                        .coverage
                        .iter()
                        .map(|&a| (a as f32 * 0.28).round() as u8)
                        .collect();
                    assert_eq!(*ink, guide, "letter {i} started before {active} finished");
                }
            }
        }
        let mut done = copies(&original);
        pen.begin_frame(1, 1, 32, 32, 22., true);
        assert!(pen.apply(&mut done, 22.).is_empty());
        assert!(!pen.active());
        assert!(done
            .iter()
            .zip(&original)
            .all(|(a, b)| a.glyph.as_ref().unwrap().key == b.glyph.as_ref().unwrap().key));
    }
    #[test]
    fn new_keystrokes_append_without_restarting_the_active_letter() {
        let original = row(3);
        let mut pen = Pen::default();
        for (i, d) in original.iter().enumerate() {
            let now = i as f64 * 0.1;
            pen.begin_frame(1, i as u64 + 1, i + 1, i + 1, now, true);
            pen.start(&original, d.rect, now, 100, 0xffcc66, 0);
            let mut frame = copies(&original);
            assert!(pen.apply(&mut frame, now).len() <= 1);
            assert_eq!(pen.letters[0].born, 0.);
            assert_eq!(pen.letters.len(), i + 1);
        }
        assert_eq!(pen.letters[1].born, 0.65);
        assert_eq!(pen.letters[2].born, 1.3);
        // Reflow invalidates the active glyph, so the next surviving letter can
        // begin immediately; it must not inherit the old gap or a cached blank.
        let mut moved = copies(&original);
        moved[0].rect[0] += 1.;
        assert!(pen.apply(&mut moved, 0.3).len() <= 1);
        assert_eq!(pen.letters.len(), 2);
        assert_eq!(pen.letters[0].born, 0.3);
        assert!(moved[1]
            .glyph
            .as_ref()
            .unwrap()
            .coverage
            .iter()
            .any(|&a| a > 0));
        let guide: Vec<_> = original[2]
            .glyph
            .as_ref()
            .unwrap()
            .coverage
            .iter()
            .map(|&a| (a as f32 * 0.28).round() as u8)
            .collect();
        assert_eq!(moved[2].glyph.as_ref().unwrap().coverage, guide);
        // Delete/document change clears active and waiting symbols together.
        pen.begin_frame(1, 4, 2, 2, 0.4, true);
        assert!(!pen.active());
    }
    #[test]
    fn queue_timing_does_not_depend_on_repaint_rate() {
        let original = row(4);
        let mut fast = Pen::default();
        let mut slow = Pen::default();
        for pen in [&mut fast, &mut slow] {
            for d in &original {
                pen.start(&original, d.rect, 0., 100, 0xffcc66, 0);
            }
        }
        for frame in 0..49 {
            fast.apply(&mut copies(&original), frame as f64 * 0.025);
        }
        let mut a = copies(&original);
        let mut b = copies(&original);
        let tips_a = fast.apply(&mut a, 1.2);
        let tips_b = slow.apply(&mut b, 1.2);
        assert_eq!(tips_a.len(), tips_b.len());
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(
                a.glyph.as_ref().unwrap().coverage,
                b.glyph.as_ref().unwrap().coverage
            );
        }
    }
    #[test]
    fn waiting_letters_stay_hidden_without_the_guide() {
        let original = sample();
        for shown in [true, false] {
            let mut pen = Pen::default();
            pen.show_guide(shown);
            pen.begin_frame(1, 1, 32, 32, 0., true);
            for d in &original {
                pen.start(&original, d.rect, 0., 100, 0xffcc66, 0);
            }
            let mut frame = copies(&original);
            pen.apply(&mut frame, 0.01);
            let waiting = frame.last().unwrap().glyph.as_ref().unwrap();
            assert_eq!(waiting.coverage.iter().any(|&a| a > 0), shown);
            let mut done = copies(&original);
            pen.begin_frame(1, 1, 32, 32, 60., true);
            pen.apply(&mut done, 60.);
            for (a, b) in done.iter().zip(&original) {
                assert!(a.glyph.as_ref().unwrap().coverage == b.glyph.as_ref().unwrap().coverage);
            }
        }
    }
    #[test]
    fn a_quick_typist_never_leaves_the_pen_far_behind() {
        use crate::{
            appearance::{VectorFontFamily, VectorTypography},
            editor_typography::VectorFont,
            graphics::DrawList,
        };
        let mut font = VectorFont::new(VectorTypography {
            family: VectorFontFamily::Chancery,
            size_px: 24,
            ..Default::default()
        });
        let mut pen = Pen::default();
        let mut text = String::new();
        for (i, ch) in "пишемолистивідрукинаостанок".chars().enumerate()
        {
            text.push(ch);
            let now = i as f64 * 0.15;
            pen.begin_frame(1, i as u64, text.len(), text.len(), now, true);
            let mut draws = DrawList::default();
            font.draw(&mut draws, &text, [0., 0.], [0., 0., 2000., 90.], 0xffffff);
            let shape = font.shape(&text);
            let [from, to] = [shape.metrics.carets[i], shape.metrics.carets[i + 1]];
            pen.start_letter(
                &draws.draws,
                [from, 0., to - from, 90.],
                now,
                100,
                0xffffff,
                0,
                Some(ch),
            );
            let queue = pen.queue();
            assert!(queue.iter().any(|q| q.0 == Some(ch)), "«{ch}» skipped");
            let last = queue.last().unwrap();
            assert!(
                last.1 + last.2 - now < 1.6,
                "{} behind",
                last.1 + last.2 - now
            );
        }
    }
    #[test]
    fn chancery_letters_append_without_restarting_existing_ink() {
        use crate::{
            appearance::{VectorFontFamily, VectorTypography},
            editor_typography::VectorFont,
            graphics::DrawList,
        };
        for clip_left in [0., 5.] {
            let mut font = VectorFont::new(VectorTypography {
                family: VectorFontFamily::Chancery,
                size_px: 48,
                ..Default::default()
            });
            let mut pen = Pen::default();
            let mut text = String::new();
            let mut bodies = Vec::new();
            let mut original = DrawList::default();
            for (i, ch) in "ооявіва".chars().enumerate() {
                text.push(ch);
                let now = i as f64 * 0.02;
                pen.begin_frame(1, i as u64, text.len(), text.len(), now, true);
                original = DrawList::default();
                font.draw(
                    &mut original,
                    &text,
                    [0., 0.],
                    [clip_left, 0., 600., 120.],
                    0xffffff,
                );
                let next_bodies: Vec<_> = original
                    .draws
                    .iter()
                    .filter_map(|d| {
                        let ink = d.glyph.as_ref()?;
                        let stroke = ink.pen.as_ref()?;
                        (!stroke.mark && !stroke.connection).then_some(ink.key)
                    })
                    .collect();
                assert_eq!(
                    &next_bodies[..bodies.len()],
                    bodies.as_slice(),
                    "append changed body masks"
                );
                bodies = next_bodies;
                let shape = font.shape(&text);
                pen.start_letter(
                    &original.draws,
                    [
                        shape.metrics.carets[i],
                        0.,
                        shape.metrics.carets[i + 1] - shape.metrics.carets[i],
                        120.,
                    ],
                    now,
                    100,
                    0xffffff,
                    0,
                    Some(ch),
                );
                assert_eq!(pen.letters[0].born, 0., "existing oval restarted");
                if i == 1 || i == 2 || i == 4 || i == 6 {
                    let owned: Vec<_> = pen
                        .letters
                        .iter()
                        .filter(|l| l.character == Some(ch) && !l.mark)
                        .collect();
                    assert!(
                        owned
                            .windows(2)
                            .any(|p| p[0].ink.pen.as_ref().unwrap().connection
                                && !p[1].ink.pen.as_ref().unwrap().connection),
                        "join not queued before {ch}"
                    );
                }
                assert!(pen.apply(&mut copies(&original.draws), now).len() <= 1);
            }
            assert!(
                pen.letters.last().unwrap().mark,
                "pending і dot must follow the whole word, including joins"
            );
            assert!(pen.letters[..pen.letters.len() - 1].iter().all(|l| !l.mark));
            let end = pen.letters.last().unwrap().born + pen.letters.last().unwrap().life;
            for i in 15..(end * 120.).ceil() as usize {
                assert!(
                    pen.apply(&mut copies(&original.draws), i as f64 / 120.)
                        .len()
                        <= 1
                );
            }
            let mut done = copies(&original.draws);
            assert!(pen.apply(&mut done, end + 1.).is_empty());
            for (a, b) in done.iter().zip(&original.draws) {
                assert_eq!(
                    a.glyph.as_ref().unwrap().coverage,
                    b.glyph.as_ref().unwrap().coverage
                );
            }
        }
    }
    #[test]
    fn contextual_joins_append_before_the_new_body_without_restarting_existing_ink() {
        use crate::{
            appearance::{VectorFontFamily, VectorTypography},
            editor_typography::VectorFont,
            graphics::DrawList,
        };
        for clip_left in [0., 5.] {
            let mut font = VectorFont::new(VectorTypography {
                family: VectorFontFamily::Cursive,
                size_px: 48,
                ..Default::default()
            });
            let mut pen = Pen::default();
            let mut text = String::new();
            let mut bodies = Vec::new();
            let mut original = DrawList::default();
            for (i, ch) in "ооябіва".chars().enumerate() {
                text.push(ch);
                let now = i as f64 * 0.02;
                pen.begin_frame(1, i as u64, text.len(), text.len(), now, true);
                original = DrawList::default();
                font.draw(
                    &mut original,
                    &text,
                    [0., 0.],
                    [clip_left, 0., 600., 120.],
                    0xffffff,
                );
                let next_bodies: Vec<_> = original
                    .draws
                    .iter()
                    .filter_map(|d| {
                        let ink = d.glyph.as_ref()?;
                        let stroke = ink.pen.as_ref()?;
                        (!stroke.mark && !stroke.connection).then_some(ink.key)
                    })
                    .collect();
                assert_eq!(
                    &next_bodies[..bodies.len()],
                    bodies.as_slice(),
                    "append changed body masks"
                );
                bodies = next_bodies;
                let shape = font.shape(&text);
                pen.start_letter(
                    &original.draws,
                    [
                        shape.metrics.carets[i],
                        0.,
                        shape.metrics.carets[i + 1] - shape.metrics.carets[i],
                        120.,
                    ],
                    now,
                    100,
                    0xffffff,
                    0,
                    Some(ch),
                );
                assert_eq!(pen.letters[0].born, 0., "existing oval restarted");
                if i == 1 || i == 2 || i == 4 || i == 6 {
                    let owned: Vec<_> = pen
                        .letters
                        .iter()
                        .filter(|l| l.character == Some(ch) && !l.mark)
                        .collect();
                    assert!(
                        owned
                            .windows(2)
                            .any(|p| p[0].ink.pen.as_ref().unwrap().connection
                                && !p[1].ink.pen.as_ref().unwrap().connection),
                        "join not queued before {ch}"
                    );
                }
                assert!(pen.apply(&mut copies(&original.draws), now).len() <= 1);
            }
            assert!(
                pen.letters.last().unwrap().mark,
                "pending і dot must follow the whole word, including joins"
            );
            assert!(pen.letters[..pen.letters.len() - 1].iter().all(|l| !l.mark));
            let end = pen.letters.last().unwrap().born + pen.letters.last().unwrap().life;
            for i in 15..(end * 120.).ceil() as usize {
                assert!(
                    pen.apply(&mut copies(&original.draws), i as f64 / 120.)
                        .len()
                        <= 1
                );
            }
            let mut done = copies(&original.draws);
            assert!(pen.apply(&mut done, end + 1.).is_empty());
            for (a, b) in done.iter().zip(&original.draws) {
                assert_eq!(
                    a.glyph.as_ref().unwrap().coverage,
                    b.glyph.as_ref().unwrap().coverage
                );
            }
        }
    }
    #[test]
    fn cursive_append_keeps_prefix_ink_and_defers_marks_until_word_body_finishes() {
        use crate::{
            appearance::{VectorFontFamily, VectorTypography},
            editor_typography::VectorFont,
            graphics::DrawList,
        };
        let mut font = VectorFont::new(VectorTypography {
            family: VectorFontFamily::Cursive,
            size_px: 48,
            ..Default::default()
        });
        let mut pen = Pen::default();
        let mut text = String::new();
        let mut original = DrawList::default();
        let mut prefix_keys = Vec::new();
        for (i, ch) in "Україна".chars().enumerate() {
            text.push(ch);
            pen.begin_frame(1, i as u64, text.len(), text.len(), 0., true);
            original = DrawList::default();
            font.draw(
                &mut original,
                &text,
                [0., 0.],
                [0., 0., 600., 120.],
                0xffffff,
            );
            let keys: Vec<_> = original
                .draws
                .iter()
                .map(|d| d.glyph.as_ref().unwrap().key)
                .collect();
            assert_eq!(
                &keys[..prefix_keys.len()],
                prefix_keys.as_slice(),
                "typing changed previously written ink"
            );
            prefix_keys = keys;
            let shape = font.shape(&text);
            pen.start_letter(
                &original.draws,
                [
                    shape.metrics.carets[i],
                    0.,
                    shape.metrics.carets[i + 1] - shape.metrics.carets[i],
                    120.,
                ],
                0.,
                100,
                0xffffff,
                0,
                Some(ch),
            );
        }
        // Seven letters, five joins (a capital «У» lifts the pen) and the dots of «ї».
        assert_eq!(pen.letters.len(), 13);
        assert!(pen.letters[..12].iter().all(|l| !l.mark));
        assert!(pen.letters[12].mark);
        for pair in pen.letters[1..12].windows(2) {
            let a = pair[0].plan.as_ref().unwrap().tip(1.).unwrap().0;
            let b = pair[1].plan.as_ref().unwrap().tip(0.).unwrap().0;
            let end = [
                pair[0].bounds[0] + a[0] * pair[0].bounds[2],
                pair[0].bounds[1] + a[1] * pair[0].bounds[3],
            ];
            let start = [
                pair[1].bounds[0] + b[0] * pair[1].bounds[2],
                pair[1].bounds[1] + b[1] * pair[1].bounds[3],
            ];
            // A word that climbs or sinks does it by steps of a hundredth of a small letter,
            // far less than the line is wide.
            let step = 0.012 * 0.37 * font.settings.pixels();
            assert!(
                (end[0] - start[0]).abs() < 0.05 && (end[1] - start[1]).abs() < 0.05 + step,
                "disconnected word trajectory"
            );
        }
        let end = pen.letters.last().unwrap().born + pen.letters.last().unwrap().life;
        for i in 0..=150 {
            let mut frame = copies(&original.draws);
            assert!(pen.apply(&mut frame, i as f64 / 150. * (end + 0.01)).len() <= 1);
        }
        assert!(!pen.active());
        let mut done = copies(&original.draws);
        pen.apply(&mut done, end + 1.);
        for (a, b) in done.iter().zip(&original.draws) {
            assert_eq!(
                a.glyph.as_ref().unwrap().coverage,
                b.glyph.as_ref().unwrap().coverage
            );
        }
    }
    #[test]
    fn pen_preserves_geometry_neighbors_and_restores_the_exact_original_masks() {
        let original = sample();
        let mut pen = Pen::default();
        pen.begin_frame(1, 1, 2, 2, 0., true);
        pen.start(&original, [10., 10., 8., 8.], 0., 100, 0xffcc66, 0);
        let mut early = copies(&original);
        let tips = pen.apply(&mut early, 0.1);
        assert_eq!(tips.len(), 1);
        assert_ne!(
            early[0].glyph.as_ref().unwrap().coverage,
            original[0].glyph.as_ref().unwrap().coverage
        );
        assert_eq!(
            early[1].glyph.as_ref().unwrap().key,
            original[1].glyph.as_ref().unwrap().key
        );
        for (a, b) in early.iter().zip(&original) {
            assert_eq!((a.rect, a.crop, a.color), (b.rect, b.crop, b.color));
        }
        let mut same = copies(&original);
        pen.apply(&mut same, 0.1);
        assert_eq!(
            early[0].glyph.as_ref().unwrap().key,
            same[0].glyph.as_ref().unwrap().key
        );
        let mut late = copies(&original);
        pen.apply(&mut late, 0.4);
        assert!(early[0]
            .glyph
            .as_ref()
            .unwrap()
            .coverage
            .iter()
            .zip(&late[0].glyph.as_ref().unwrap().coverage)
            .all(|(a, b)| a <= b));
        pen.begin_frame(1, 1, 2, 2, 1., true);
        let mut done = copies(&original);
        assert!(pen.apply(&mut done, 1.).is_empty());
        assert_eq!(
            done[0].glyph.as_ref().unwrap().key,
            original[0].glyph.as_ref().unwrap().key
        );
        assert!(!pen.active());
    }
    #[test]
    fn cropped_ligature_changes_only_the_chosen_letter_region() {
        let mut draws = sample();
        draws.truncate(1);
        draws[0].crop = [0.25, 0., 0.75, 1.];
        draws[0].rect[2] = 4.;
        let mut pen = Pen::default();
        pen.begin_frame(1, 1, 3, 3, 0., true);
        pen.start(&draws, [10., 10., 2., 8.], 0., 100, 0xffcc66, 0);
        let original = draws[0].glyph.as_ref().unwrap().coverage.clone();
        pen.apply(&mut draws, 0.);
        let next = &draws[0].glyph.as_ref().unwrap().coverage;
        assert_ne!(*next, original);
        for (i, &a) in original.iter().enumerate() {
            if i % 8 < 2 || i % 8 >= 4 {
                assert_eq!(next[i], a, "outside the targeted part of the ligature");
            }
        }
    }
    #[test]
    fn insertion_keeps_ink_but_reflow_deletion_disable_and_document_switch_retire_it() {
        let original = sample();
        let mut pen = Pen::default();
        pen.begin_frame(1, 1, 2, 2, 0., true);
        pen.start(&original, [10., 10., 8., 8.], 0., 100, 0xffcc66, 0);
        pen.begin_frame(1, 2, 4, 4, 0.1, true);
        assert!(pen.active());
        let mut moved = copies(&original);
        moved[0].rect[0] += 1.;
        assert!(pen.apply(&mut moved, 0.2).is_empty());
        assert!(!pen.active());
        pen.start(&original, [10., 10., 8., 8.], 0.2, 100, 0xffcc66, 0);
        pen.begin_frame(1, 3, 2, 2, 0.3, true);
        assert!(!pen.active());
        pen.start(&original, [10., 10., 8., 8.], 0.3, 100, 0xffcc66, 0);
        pen.begin_frame(2, 3, 2, 2, 0.4, true);
        assert!(!pen.active());
        pen.start(&original, [10., 10., 8., 8.], 0.4, 100, 0xffcc66, 0);
        pen.begin_frame(2, 3, 2, 2, 0.5, false);
        assert!(!pen.active());
    }
    #[test]
    fn actual_ukrainian_ink_and_ligatures_animate_in_both_editor_modes() {
        use crate::appearance::{VectorFontFamily as Family, VectorTypography};
        use crate::{
            appearance::{Appearance, EditorRender},
            graphics::{DrawList, FontEngine},
        };
        for (mode, family) in [
            (EditorRender::Pixel, Family::CormorantGaramond),
            (EditorRender::Vector, Family::CormorantGaramond),
            (EditorRender::Vector, Family::Caveat),
        ] {
            let settings = Appearance {
                editor_render: mode,
                vector_typography: VectorTypography {
                    family,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut font = FontEngine::with_editor_settings(&settings);
            let snap =
                texted_buffer::TextBuffer::from_string("іщЇЄҐ office".into()).create_snapshot();
            let config = texted_layout::ViewportConfig {
                width_px: 700.,
                height_px: 120.,
                text_top_px: 30.,
                line_height_px: font.line_height_px,
                char_width_px: font.char_width_px,
                word_wrap: true,
                show_line_numbers: false,
                ..Default::default()
            };
            let layout = texted_layout::LayoutEngine::compute_layout_with(
                &snap,
                &config,
                None,
                font.measurer(),
            );
            let mut original = DrawList::default();
            original.reset(0x202020);
            for row in &layout.visible_lines {
                font.draw_document_row(&mut original, row, &config, 120, 0xeeeeee);
            }
            let mut pen = Pen::default();
            pen.begin_frame(
                1,
                1,
                snap.content.len_bytes(),
                snap.content.len_bytes(),
                0.,
                true,
            );
            for i in 1..=snap.content.len_chars() {
                let bounds = crate::typing_effects::letter_bounds(
                    &snap,
                    &layout,
                    &config,
                    snap.content.char_to_byte(i),
                )
                .unwrap();
                pen.start_letter(
                    &original.draws,
                    bounds,
                    0.,
                    100,
                    0xffcc66,
                    0x202020,
                    Some(snap.content.char(i - 1)),
                );
            }
            assert!(pen.letters.len() >= 8);
            let mut gallery = DrawList::default();
            gallery.reset(0x202020);
            let finish = pen.letters.last().map(|l| l.born + l.life).unwrap();
            for (row, t) in [0.1, finish * 0.35, finish * 0.7, finish + 0.01]
                .into_iter()
                .enumerate()
            {
                let mut frame = copies(&original.draws);
                let tips = pen.apply(&mut frame, t);
                assert!(tips.len() <= 1);
                let mut layer = DrawList {
                    draws: frame,
                    ..Default::default()
                };
                paint_tips(&mut layer, tips, [0., 0., 700., 120.]);
                layer.translate(0., row as f32 * 100.);
                gallery.draws.extend(layer.draws);
            }
            assert!(!pen.active());
            assert!(pen.cache.bytes() <= 4 * 1024 * 1024);
            if let Some(dir) = std::env::var_os("SUVIY_BODY_PEN_REVIEW") {
                let mut raster = crate::raster::Rasterizer::default();
                let pixels = raster
                    .render(
                        &gallery,
                        700,
                        440,
                        crate::framebuffer::ScreenMapping::new((700, 440), None),
                    )
                    .unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                let mut image = b"P6\n700 440\n255\n".to_vec();
                image.extend_from_slice(pixels);
                std::fs::write(
                    std::path::PathBuf::from(dir).join(format!("body-pen-{mode:?}-{family:?}.ppm")),
                    image,
                )
                .unwrap();
            }
        }
    }
}
