//! Continuous ornament and decorative-ligature layer for proportional editing.
//! Choices are source-seeded; the existing ornament recipes are shared with Pixel.
use crate::{
    appearance::{Palette, VectorTypography},
    bounded_cache::BoundedCache,
    editor_typography::VectorFont,
    graphics::{CachedGlyph, DrawList, GlyphKey},
    lace::{
        archive, layer,
        ornaments::Anchor,
        service::DocumentKey,
        style::{self, Drawing, P},
        table::Relation,
    },
    visuals::{LaceSettings, LaceStyle},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use texted_layout::{page, ViewportConfig, VisibleLine};
mod geometry;
use geometry::{Cluster, Glyph, Row, EM};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Connection,
    Divider,
    Flourish,
    Archive,
}
pub(crate) struct Paint {
    rect: [f32; 4],
    mask: Arc<CachedGlyph>,
    clip: [f32; 4],
    color: u32,
    electric: f32,
    #[cfg(test)]
    kind: Kind,
}
impl Paint {
    pub fn draw(&self, target: &mut DrawList, area: [f32; 4]) {
        let area = [
            area[0].max(self.clip[0]),
            area[1].max(self.clip[1]),
            area[2].min(self.clip[2]),
            area[3].min(self.clip[3]),
        ];
        let mut color = self.color;
        if self.electric > 0. {
            let halo = mix(target.clear, color, 0.3);
            for [dx, dy] in [
                [-1., 0.],
                [1., 0.],
                [0., -1.],
                [0., 1.],
                [-0.7, -0.7],
                [0.7, 0.7],
            ] {
                let mut rect = self.rect;
                rect[0] += dx;
                rect[1] += dy;
                target.push_within(rect, area, halo, Some(self.mask.clone()));
            }
            let light =
                ((target.clear >> 16) & 255) + ((target.clear >> 8) & 255) + (target.clear & 255)
                    > 450;
            color = mix(
                color,
                if light { 0x183768 } else { 0xe6f4ff },
                0.65 * self.electric,
            );
        }
        target.push_within(self.rect, area, color, Some(self.mask.clone()));
    }
}
struct Tile {
    glyph: Arc<CachedGlyph>,
    rect: [f32; 4],
    clip: [f32; 4],
}
struct Mask {
    tiles: Vec<Tile>,
}
#[derive(PartialEq)]
struct FrameKey {
    document: DocumentKey,
    settings: LaceSettings,
    font: VectorTypography,
    palette: Palette,
    geometry: [u32; 8],
    rows: Vec<(usize, usize, u32, String)>,
    anchors: Vec<Anchor>,
    tick: u64,
}
#[derive(Clone, Copy)]
struct Context<'a> {
    rows: &'a [Row],
    settings: LaceSettings,
    palette: Palette,
    scale: f32,
    clock: f64,
    edited: &'a HashSet<usize>,
}
type Connection = (usize, usize, usize, usize, u8);
pub(crate) struct Layer {
    glyphs: BoundedCache<Vec<u32>, Option<Arc<Glyph>>>,
    masks: BoundedCache<Vec<u32>, Arc<Mask>>,
    archive: archive::Cache,
    key: Option<FrameKey>,
    pub items: Vec<Paint>,
    pub next_motion: Option<f64>,
    born: HashMap<Connection, f64>,
}
impl Default for Layer {
    fn default() -> Self {
        Self {
            glyphs: BoundedCache::new(1024, 4 * 1024 * 1024),
            masks: BoundedCache::new(1024, 8 * 1024 * 1024),
            archive: Default::default(),
            key: None,
            items: Vec::new(),
            next_motion: None,
            born: HashMap::new(),
        }
    }
}
fn glyph_for(cluster: &page::ShapedCluster) -> page::Glyph {
    page::Glyph {
        shaped: Some(cluster.clone()),
        role: page::GlyphRole::Body,
        ch: '\0',
        source: 0..1,
        rect: page::Rect {
            x: 0.,
            y: 0.,
            w: 1.,
            h: 1.,
        },
        hit: page::Rect {
            x: 0.,
            y: 0.,
            w: 0.,
            h: 0.,
        },
        initial: false,
    }
}
fn translated(p: P, origin: P) -> P {
    [p[0] + origin[0], p[1] + origin[1]]
}
fn pick(
    settings: &LaceSettings,
    seed: u32,
    a: Option<&Glyph>,
    b: Option<&Glyph>,
) -> Option<LaceStyle> {
    let weights: Vec<_> = LaceStyle::ALL
        .into_iter()
        .filter_map(|s| {
            let look = settings.styles.get(s);
            if !look.on {
                return None;
            }
            let affinity = if settings.styles.by_letter {
                a.zip(b)
                    .map_or(1., |(a, b)| style::affinity(s, a.shape, b.shape))
            } else {
                1.
            };
            Some((s, look.mix * affinity))
        })
        .collect();
    let sum: f32 = weights.iter().map(|(_, w)| w).sum();
    let mut n = (seed as f64 / u32::MAX as f64) as f32 * sum;
    for (s, w) in &weights {
        n -= w;
        if n <= 0. {
            return Some(*s);
        }
    }
    weights.last().map(|(s, _)| *s)
}
fn active_variant(style: LaceStyle, seed: u32, settings: &LaceSettings, clock: f64) -> u32 {
    if settings.styles.flicker
        && matches!(
            style,
            LaceStyle::Lightning | LaceStyle::Sparks | LaceStyle::Flame
        )
    {
        seed ^ ((clock * 4.).floor() as u32).wrapping_mul(0x9e3779b9)
    } else {
        seed
    }
}
impl Layer {
    pub fn clear(&mut self) {
        self.key = None;
        self.items.clear();
        self.next_motion = None;
        self.born.clear();
    }
    fn outline(
        &mut self,
        family: crate::appearance::VectorFontFamily,
        cluster: &page::ShapedCluster,
    ) -> Option<Arc<Glyph>> {
        let mut key = crate::publication_vector::glyph_key(&glyph_for(cluster));
        // Handwriting takes its outlines from the same font, whoever writes.
        key.push(u32::from(
            family.handwritten() || family == crate::appearance::VectorFontFamily::Caveat,
        ));
        if let Some(geometry) = self.glyphs.get(&key) {
            return geometry.clone();
        }
        let geometry = Glyph::new(family, cluster).map(Arc::new);
        let bytes = geometry.as_ref().map_or(0, |g| g.bytes()) + key.capacity() * 4;
        self.glyphs.insert(key, geometry.clone(), bytes);
        geometry
    }
    fn rows(
        &mut self,
        lines: &[VisibleLine],
        config: &ViewportConfig,
        font: &VectorFont,
    ) -> Vec<Row> {
        let scale = font.settings.pixels() / EM;
        lines
            .iter()
            .map(|line| {
                let start = line.body_start();
                let body: std::borrow::Cow<str> = if start == line.start_col {
                    line.text.as_str().into()
                } else {
                    line.text
                        .chars()
                        .skip(start - line.start_col)
                        .collect::<String>()
                        .into()
                };
                let text: Vec<_> = body.chars().collect();
                let shaped = font.shape_at(&body, (line.line_index, start));
                let y = crate::editor_typography::row_origin_y(
                    line.y_px,
                    config,
                    font.settings.pixels(),
                ) / scale;
                let clusters = shaped
                    .runs
                    .iter()
                    .filter_map(|run| {
                        let glyph = self.outline(font.settings.family, &run.cluster)?;
                        Some(Cluster {
                            origin: [line.x_for_col(config, start + run.source.start) / scale, y],
                            glyph,
                            source: start + run.source.start,
                            ch: *text.get(run.source.start)?,
                        })
                    })
                    .collect();
                Row {
                    line: line.line_index,
                    start: line.start_col,
                    clusters,
                }
            })
            .collect()
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "One immutable viewport and its existing ornament configuration"
    )]
    pub fn prepare(
        &mut self,
        document: DocumentKey,
        lines: &[VisibleLine],
        config: &ViewportConfig,
        font: &VectorFont,
        anchors: &[Anchor],
        settings: LaceSettings,
        palette: Palette,
        clock: f64,
    ) {
        if !settings.enabled
            || font.settings.pixels() < 8.
            || lines.iter().map(|l| l.text.chars().count()).sum::<usize>() > 8192
        {
            self.clear();
            return;
        }
        let tick = if settings.styles.flicker || settings.styles.grow || settings.styles.tesla.on {
            (clock * 16.).floor() as u64
        } else {
            0
        };
        let key = FrameKey {
            document,
            settings,
            font: font.settings,
            palette,
            geometry: [
                config.text_x().to_bits(),
                config.width_px.to_bits(),
                config.height_px.to_bits(),
                config.line_height_px.to_bits(),
                config.left_px.to_bits(),
                u32::from(config.initials.lines),
                u32::from(config.initials.every_paragraph),
                config.initials.em_px.to_bits(),
            ],
            rows: lines
                .iter()
                .map(|r| (r.line_index, r.start_col, r.y_px.to_bits(), r.text.clone()))
                .collect(),
            anchors: anchors.to_vec(),
            tick,
        };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let edited: HashSet<_> = self
            .key
            .as_ref()
            .filter(|old| {
                old.document.id == document.id && old.document.revision != document.revision
            })
            .into_iter()
            .flat_map(|old| {
                key.rows
                    .iter()
                    .filter(|r| {
                        old.rows
                            .iter()
                            .any(|p| p.0 == r.0 && p.1 == r.1 && p.3 != r.3)
                    })
                    .map(|r| r.0)
            })
            .collect();
        if self
            .key
            .as_ref()
            .is_some_and(|k| k.document.id != document.id)
        {
            self.born.clear();
        }
        self.items.clear();
        self.next_motion = None;
        let rows = self.rows(lines, config, font);
        let scale = font.settings.pixels() / EM;
        let scene = Context {
            rows: &rows,
            settings,
            palette,
            scale,
            clock,
            edited: &edited,
        };
        self.connections(scene);
        self.vertical_connections(scene);
        self.ornaments(scene, lines, config, anchors);
        if self.born.len() > 4096 {
            self.born.clear();
        }
        self.key = Some(key);
    }

    fn connections(&mut self, scene: Context<'_>) {
        let Context {
            rows,
            settings,
            palette,
            scale,
            clock,
            edited,
        } = scene;
        for row in rows {
            let mut last = None;
            for pair in row.clusters.windows(2) {
                let [a, b] = [&pair[0], &pair[1]];
                if !a.ch.is_alphabetic()
                    || !b.ch.is_alphabetic()
                    || b.source.saturating_sub(a.source) > 4
                {
                    continue;
                }
                if last.is_some_and(|n| a.source <= n + usize::from(settings.spacing)) {
                    continue;
                }
                let seed = layer::variant(row.line, a.source, Relation::H, settings.seed);
                if seed as f64 / u32::MAX as f64 > f64::from(settings.density) {
                    continue;
                }
                let Some(style) = pick(
                    &settings,
                    seed.rotate_left(13),
                    Some(&a.glyph),
                    Some(&b.glyph),
                ) else {
                    continue;
                };
                let variant = active_variant(style, seed, &settings, clock);
                let fraction = self.growth(
                    (row.line, a.source, row.line, b.source, 0),
                    edited,
                    &settings,
                    clock,
                );
                let mut found = None;
                let mut departures = a.glyph.horizontal(true, settings.serifs);
                if !departures.is_empty() {
                    let turn = (seed as usize) % departures.len();
                    departures.rotate_left(turn);
                }
                'candidates: for pa in departures {
                    for pb in b.glyph.horizontal(false, settings.serifs) {
                        let start = translated(pa, a.origin);
                        let end = translated(pb, b.origin);
                        let gap = end[0] - start[0];
                        if !(0.08..=24.).contains(&gap) || (end[1] - start[1]).abs() > 3.5 {
                            continue;
                        }
                        let path = geometry::bridge(start, end, false, variant);
                        let path = style::truncate(&path, fraction);
                        let art = style::animated_paths(
                            &path,
                            style,
                            variant,
                            settings.styles.get(style).shape(),
                            clock,
                        );
                        if geometry::safe(&art, start, &[start, end], rows) {
                            found = Some((art, start));
                            break 'candidates;
                        }
                    }
                }
                if let Some((art, origin)) = found {
                    let first = self.items.len();
                    self.add(
                        &art,
                        origin,
                        scale,
                        mix(
                            palette.bg,
                            settings.styles.get(style).colour.resolve(&palette),
                            settings.strength,
                        ),
                        Kind::Connection,
                    );
                    if style == LaceStyle::Tesla {
                        for item in &mut self.items[first..] {
                            item.electric = settings.strength;
                        }
                    }
                    last = Some(a.source);
                    self.flicker(style, &settings, clock);
                }
            }
        }
    }
    fn vertical_connections(&mut self, scene: Context<'_>) {
        let Context {
            rows,
            settings,
            palette,
            scale,
            clock,
            edited,
        } = scene;
        // Sparse descender-to-stem connections between neighboring visual rows.
        for band in rows.windows(2) {
            for a in &band[0].clusters {
                if !a.ch.is_alphabetic() || !a.glyph.shape.descender {
                    continue;
                }
                let seed = layer::variant(band[0].line, a.source, Relation::V, settings.seed);
                if seed as f64 / u32::MAX as f64 > f64::from(settings.density) * 0.35 {
                    continue;
                }
                let Some(b) = band[1]
                    .clusters
                    .iter()
                    .filter(|b| b.ch.is_alphabetic() && (b.origin[0] - a.origin[0]).abs() < EM)
                    .min_by(|b, c| {
                        (b.origin[0] - a.origin[0])
                            .abs()
                            .total_cmp(&(c.origin[0] - a.origin[0]).abs())
                    })
                else {
                    continue;
                };
                let Some(style) = pick(
                    &settings,
                    seed.rotate_left(7),
                    Some(&a.glyph),
                    Some(&b.glyph),
                ) else {
                    continue;
                };
                let variant = active_variant(style, seed, &settings, clock);
                let fraction = self.growth(
                    (band[0].line, a.source, band[1].line, b.source, 1),
                    edited,
                    &settings,
                    clock,
                );
                let mut chosen = None;
                'ends: for pa in a.glyph.vertical(true) {
                    for pb in b.glyph.vertical(false) {
                        let start = translated(pa, a.origin);
                        let end = translated(pb, b.origin);
                        if end[1] - start[1] < 0.5 || end[1] - start[1] > EM * 2.5 {
                            continue;
                        }
                        let path =
                            style::truncate(&geometry::bridge(start, end, true, variant), fraction);
                        let art = style::animated_paths(
                            &path,
                            style,
                            variant,
                            settings.styles.get(style).shape(),
                            clock,
                        );
                        if geometry::safe(&art, start, &[start, end], rows) {
                            chosen = Some((art, start));
                            break 'ends;
                        }
                    }
                }
                if let Some((art, origin)) = chosen {
                    let first = self.items.len();
                    self.add(
                        &art,
                        origin,
                        scale,
                        mix(
                            palette.bg,
                            settings.styles.get(style).colour.resolve(&palette),
                            settings.strength,
                        ),
                        Kind::Connection,
                    );
                    if style == LaceStyle::Tesla {
                        for item in &mut self.items[first..] {
                            item.electric = settings.strength;
                        }
                    }
                    self.flicker(style, &settings, clock);
                }
            }
        }
    }
    fn ornaments(
        &mut self,
        scene: Context<'_>,
        lines: &[VisibleLine],
        config: &ViewportConfig,
        anchors: &[Anchor],
    ) {
        let Context {
            rows,
            settings,
            palette,
            scale,
            clock,
            ..
        } = scene;
        for anchor in anchors {
            match anchor.kind {
                layer::SpotKind::Divider { cells } if settings.styles.dividers => {
                    let Some(line) = lines
                        .iter()
                        .find(|l| l.line_index == anchor.line && !l.is_continuation)
                    else {
                        continue;
                    };
                    let available = (config.width_px - config.text_x() - 8.0) / scale;
                    let width = (f32::from(cells) * config.char_width_px / scale)
                        .min(available * 0.72)
                        .max(1.);
                    let height = config.line_height_px / scale;
                    let origin = [
                        config.text_x() / scale + (available - width) * 0.5
                            - config.left_px / scale,
                        line.y_px / scale + 2. / scale,
                    ];
                    if settings.styles.archive.enabled {
                        if let Some(tile) = self.archive.get(
                            settings
                                .styles
                                .archive
                                .for_divider(anchor.line, settings.seed),
                            width.floor().max(1.) as u16,
                            height.floor().max(1.) as u16,
                        ) {
                            for layer in &tile.layers {
                                let mut art = Drawing::default();
                                let sprite = &layer.sprite;
                                for y in 0..sprite.height {
                                    let mut x = 0;
                                    while x < sprite.width {
                                        if sprite.coverage[(y * sprite.width + x) as usize] == 0 {
                                            x += 1;
                                            continue;
                                        }
                                        let start = x;
                                        x += 1;
                                        while x < sprite.width
                                            && sprite.coverage[(y * sprite.width + x) as usize] > 0
                                        {
                                            x += 1;
                                        }
                                        let [a, b] = [
                                            sprite.origin[0] as f32 + start as f32,
                                            sprite.origin[1] as f32 + y as f32,
                                        ];
                                        let end = sprite.origin[0] as f32 + x as f32;
                                        art.fills.push(vec![
                                            [a, b],
                                            [end, b],
                                            [end, b + 1.],
                                            [a, b + 1.],
                                        ]);
                                    }
                                }
                                if geometry::safe(&art, origin, &[], rows) {
                                    self.add(
                                        &art,
                                        origin,
                                        scale,
                                        mix(
                                            palette.bg,
                                            settings
                                                .styles
                                                .archive
                                                .colours
                                                .resolve(layer.ink, &palette),
                                            settings.styles.archive.strength,
                                        ),
                                        Kind::Archive,
                                    );
                                }
                            }
                        }
                    } else {
                        let seed =
                            layer::variant(anchor.line, anchor.col, Relation::S(1), settings.seed);
                        if let Some(style) = pick(&settings, seed, None, None) {
                            let variant = active_variant(style, seed, &settings, clock);
                            let art = style::divider_paths(
                                width,
                                height,
                                style,
                                variant,
                                settings.styles.get(style).shape(),
                            );
                            if geometry::safe(&art, origin, &[], rows) {
                                self.add(
                                    &art,
                                    origin,
                                    scale,
                                    mix(
                                        palette.bg,
                                        settings.styles.get(style).colour.resolve(&palette),
                                        settings.strength,
                                    ),
                                    Kind::Divider,
                                );
                                self.flicker(style, &settings, clock);
                            }
                        }
                    }
                }
                layer::SpotKind::Flourish if settings.styles.flourishes => {
                    let Some(row) = rows.iter().find(|r| {
                        r.line == anchor.line
                            && r.start <= anchor.col
                            && r.clusters.iter().any(|g| g.source == anchor.col)
                    }) else {
                        continue;
                    };
                    let Some(glyph) = row
                        .clusters
                        .iter()
                        .find(|g| g.source == anchor.col && g.ch.is_alphabetic())
                    else {
                        continue;
                    };
                    let seed = layer::variant(anchor.line, anchor.col, Relation::H, settings.seed)
                        ^ 0xf10a;
                    let Some(style) = pick(&settings, seed, Some(&glyph.glyph), Some(&glyph.glyph))
                    else {
                        continue;
                    };
                    let mut chosen = None;
                    for at in glyph.glyph.vertical(false) {
                        let mut art = style::flourish_paths(
                            [EM * 0.5, EM],
                            at[1] - 0.5,
                            style,
                            seed,
                            settings.styles.get(style).shape(),
                            settings.styles.flourish,
                        );
                        let root = art
                            .lines
                            .first()
                            .and_then(|p| p.first())
                            .copied()
                            .unwrap_or([0., 0.]);
                        art.translate([-root[0], -root[1]]);
                        let origin = translated(at, glyph.origin);
                        if geometry::safe(&art, origin, &[origin], rows) {
                            chosen = Some((art, origin));
                            break;
                        }
                    }
                    if let Some((art, origin)) = chosen {
                        self.add(
                            &art,
                            origin,
                            scale,
                            mix(
                                palette.bg,
                                settings.styles.get(style).colour.resolve(&palette),
                                settings.strength,
                            ),
                            Kind::Flourish,
                        );
                    }
                }
                _ => {}
            }
        }
    }
    fn growth(
        &mut self,
        key: Connection,
        edited: &HashSet<usize>,
        settings: &LaceSettings,
        clock: f64,
    ) -> f32 {
        if !settings.styles.grow {
            return 1.;
        }
        let born = *self.born.entry(key).or_insert_with(|| {
            if edited.contains(&key.0) {
                clock
            } else {
                clock - 1.
            }
        });
        let age = (clock - born).max(0.);
        if age < 0.5 {
            self.next_motion = Some(clock + 1. / 16.);
        }
        (age / 0.5).clamp(0.05, 1.) as f32
    }
    fn flicker(&mut self, style: LaceStyle, settings: &LaceSettings, clock: f64) {
        if style == LaceStyle::Tesla {
            let at = ((clock * 16.).floor() + 1.) / 16.;
            self.next_motion = Some(self.next_motion.map_or(at, |old| old.min(at)));
        }
        if settings.styles.flicker
            && matches!(
                style,
                LaceStyle::Lightning | LaceStyle::Sparks | LaceStyle::Flame
            )
        {
            let at = ((clock * 4.).floor() + 1.) / 4.;
            self.next_motion = Some(self.next_motion.map_or(at, |old| old.min(at)));
        }
    }
    fn add(&mut self, art: &Drawing, origin: P, scale: f32, color: u32, kind: Kind) {
        let mut key = vec![scale.to_bits(), kind as u32];
        for paths in [&art.lines, &art.fills] {
            key.push(paths.len() as u32);
            for path in paths {
                key.push(path.len() as u32);
                for p in path {
                    key.extend(p.map(f32::to_bits));
                }
            }
        }
        let mask = if let Some(mask) = self.masks.get(&key) {
            mask.clone()
        } else {
            let Some(mask) = raster(art, scale) else {
                return;
            };
            let mask = Arc::new(mask);
            self.masks.insert(
                key.clone(),
                mask.clone(),
                key.capacity() * 4
                    + mask
                        .tiles
                        .iter()
                        .map(|t| {
                            t.glyph.coverage.capacity() + std::mem::size_of::<CachedGlyph>() + 32
                        })
                        .sum::<usize>()
                    + mask.tiles.capacity() * std::mem::size_of::<Tile>()
                    + 64,
            );
            mask
        };
        for tile in &mask.tiles {
            self.items.push(Paint {
                rect: [
                    origin[0] * scale + tile.rect[0],
                    origin[1] * scale + tile.rect[1],
                    tile.rect[2],
                    tile.rect[3],
                ],
                clip: [
                    origin[0] * scale + tile.clip[0],
                    origin[1] * scale + tile.clip[1],
                    origin[0] * scale + tile.clip[2],
                    origin[1] * scale + tile.clip[3],
                ],
                mask: tile.glyph.clone(),
                color,
                electric: 0.,
                #[cfg(test)]
                kind,
            });
        }
    }
}
fn raster(art: &Drawing, scale: f32) -> Option<Mask> {
    let points: Vec<_> = art.lines.iter().chain(&art.fills).flatten().collect();
    if points.is_empty() {
        return None;
    }
    let lo = [
        points.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min) - 0.8,
        points.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min) - 0.8,
    ];
    let hi = [
        points
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max)
            + 0.8,
        points
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max)
            + 0.8,
    ];
    let width = ((hi[0] - lo[0]) * scale).ceil().max(1.) as u32;
    let height = ((hi[1] - lo[1]) * scale).ceil().max(1.) as u32;
    if width > 8192 || height > 8192 || width as u64 * height as u64 > 2 * 1024 * 1024 {
        return None;
    }
    let mut mask = tiny_skia::Pixmap::new(width, height)?;
    let transform =
        tiny_skia::Transform::from_row(scale, 0., 0., scale, -lo[0] * scale, -lo[1] * scale);
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    for (paths, fill) in [(&art.lines, false), (&art.fills, true)] {
        for points in paths {
            let Some(first) = points.first() else {
                continue;
            };
            if !fill && points.len() == 1 {
                if let Some(dot) = tiny_skia::PathBuilder::from_circle(first[0], first[1], 0.21) {
                    mask.fill_path(&dot, &paint, tiny_skia::FillRule::Winding, transform, None);
                }
                continue;
            }
            let mut builder = tiny_skia::PathBuilder::new();
            builder.move_to(first[0], first[1]);
            for p in &points[1..] {
                builder.line_to(p[0], p[1]);
            }
            if fill {
                builder.close();
            }
            let Some(path) = builder.finish() else {
                continue;
            };
            if fill {
                mask.fill_path(&path, &paint, tiny_skia::FillRule::Winding, transform, None);
            } else {
                // Fill the actual stroked contour at every scale. The hairline
                // fast path can discard very thin, perfectly axis-aligned rules.
                if let Some(stroked) = path.stroke(
                    &tiny_skia::Stroke {
                        width: 0.42,
                        line_cap: tiny_skia::LineCap::Round,
                        line_join: tiny_skia::LineJoin::Round,
                        ..Default::default()
                    },
                    scale.max(1.),
                ) {
                    mask.fill_path(
                        &stroked,
                        &paint,
                        tiny_skia::FillRule::Winding,
                        transform,
                        None,
                    );
                }
            }
        }
    }
    let coverage: Vec<_> = mask.data().chunks_exact(4).map(|p| p[3]).collect();
    if coverage.iter().all(|&p| p == 0) {
        return None;
    }
    // Cores stay below the 1024² Metal atlas limit. One sampled neighbor pixel
    // on every side prevents bilinear-filter seams; only the core is painted.
    const CORE: u32 = 512;
    let mut tiles = Vec::new();
    for y in (0..height).step_by(CORE as usize) {
        for x in (0..width).step_by(CORE as usize) {
            let cw = (width - x).min(CORE);
            let ch = (height - y).min(CORE);
            let tw = cw + 2;
            let th = ch + 2;
            let mut pixels = vec![0; (tw * th) as usize];
            for ty in 0..th {
                for tx in 0..tw {
                    let sx = x as i64 + tx as i64 - 1;
                    let sy = y as i64 + ty as i64 - 1;
                    if sx >= 0 && sy >= 0 && sx < i64::from(width) && sy < i64::from(height) {
                        pixels[(ty * tw + tx) as usize] =
                            coverage[(sy as u32 * width + sx as u32) as usize];
                    }
                }
            }
            let left = lo[0] * scale + x as f32;
            let top = lo[1] * scale + y as f32;
            tiles.push(Tile {
                glyph: Arc::new(CachedGlyph {
                    pen: None,
                    smooth: true,
                    key: GlyphKey(crate::graphics::next_font_id(), 0),
                    width: tw,
                    height: th,
                    coverage: pixels,
                }),
                rect: [left - 1., top - 1., tw as f32, th as f32],
                clip: [left, top, left + cw as f32, top + ch as f32],
            });
        }
    }
    Some(Mask { tiles })
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    crate::editor_view::mix(a, b, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        appearance::{Appearance, EditorRender, Theme},
        graphics::FontEngine,
    };
    use texted_buffer::TextBuffer;
    use texted_layout::LayoutEngine;
    const TEXT:&str="Сувій — живе оздоблення\n\nОбрій і лоза. Гармонія слова та лінії, плавні зв’язки між літерами. Україна office affinity fluent.\n\nЇжак, Єдність, Ґанок та Історія. Діакритика залишається недоторканою.\n\nСад навесні росте повільно. Органічні візерунки, розчерки й розділювачі супроводжують письмо.";
    fn setup(
        style: LaceStyle,
    ) -> (
        FontEngine,
        Vec<VisibleLine>,
        ViewportConfig,
        Vec<Anchor>,
        LaceSettings,
    ) {
        setup_family(
            style,
            crate::appearance::VectorFontFamily::CormorantGaramond,
        )
    }
    fn setup_family(
        style: LaceStyle,
        family: crate::appearance::VectorFontFamily,
    ) -> (
        FontEngine,
        Vec<VisibleLine>,
        ViewportConfig,
        Vec<Anchor>,
        LaceSettings,
    ) {
        let appearance = Appearance {
            editor_render: EditorRender::Vector,
            vector_typography: VectorTypography {
                family,
                ..Default::default()
            },
            theme: Theme::ModernLight,
            ..Default::default()
        };
        let font = FontEngine::with_editor_settings(&appearance);
        let config = ViewportConfig {
            width_px: 1100.,
            height_px: 1000.,
            line_height_px: 64.,
            char_width_px: font.char_width_px,
            word_wrap: true,
            show_line_numbers: false,
            text_inset_px: 40.,
            ..Default::default()
        };
        let snap = TextBuffer::from_string(TEXT.into()).create_snapshot();
        let lines =
            LayoutEngine::compute_layout_with(&snap, &config, None, font.measurer()).visible_lines;
        let anchors = vec![
            Anchor {
                line: 1,
                col: 8,
                kind: layer::SpotKind::Divider { cells: 30 },
            },
            Anchor {
                line: 2,
                col: 0,
                kind: layer::SpotKind::Flourish,
            },
            Anchor {
                line: 3,
                col: 8,
                kind: layer::SpotKind::Divider { cells: 30 },
            },
            Anchor {
                line: 4,
                col: 0,
                kind: layer::SpotKind::Flourish,
            },
            Anchor {
                line: 5,
                col: 8,
                kind: layer::SpotKind::Divider { cells: 30 },
            },
            Anchor {
                line: 6,
                col: 0,
                kind: layer::SpotKind::Flourish,
            },
        ];
        let mut settings = LaceSettings {
            enabled: true,
            density: 1.,
            strength: 0.8,
            serifs: true,
            ..Default::default()
        };
        settings.styles.lines.on = false;
        *settings.styles.get_mut(style) = crate::visuals::LaceStyles::default_of(style);
        settings.styles.get_mut(style).on = true;
        settings.styles.flourishes = true;
        settings.styles.dividers = true;
        (font, lines, config, anchors, settings)
    }
    fn doc() -> DocumentKey {
        DocumentKey {
            id: 12,
            revision: 1,
        }
    }
    #[test]
    fn caveat_connections_use_the_selected_outlines_and_separate_font_caches() {
        use crate::appearance::VectorFontFamily as Family;
        let (font, lines, config, anchors, settings) =
            setup_family(LaceStyle::Tesla, Family::Caveat);
        let vector = font.vector_font().unwrap();
        let mut layer = Layer::default();
        layer.prepare(
            DocumentKey { id: 1, revision: 1 },
            &lines,
            &config,
            vector,
            &anchors,
            settings,
            Theme::ModernLight.palette(),
            0.5,
        );
        assert!(layer.items.iter().any(|p| p.kind == Kind::Connection));
        let shaped = vector.shape("а");
        let cluster = &shaped.runs[0].cluster;
        let hand = layer.outline(Family::Caveat, cluster).unwrap();
        let book = layer.outline(Family::CormorantGaramond, cluster).unwrap();
        assert!(!Arc::ptr_eq(&hand, &book));
        assert!(Arc::ptr_eq(
            &hand,
            &layer.outline(Family::Caveat, cluster).unwrap()
        ));
    }
    #[test]
    fn first_typing_frame_keeps_unchanged_text_and_ornaments_pixel_identical() {
        for embroidered in [false, true] {
            let (mut font, _, config, _, mut settings) = setup(LaceStyle::Vine);
            settings.styles.flicker = false;
            settings.styles.grow = false;
            settings.styles.archive.enabled = embroidered;
            let palette = Theme::ModernLight.palette();
            let mut ornaments = crate::lace::ornaments::Ornaments::new(|| {});
            let mut decoration = Layer::default();
            let mut previous: Option<Vec<u8>> = None;
            for (revision, suffix) in ["", " а", " аб", " довший абзац, який змінює довжину", ""]
                .iter()
                .enumerate()
            {
                let snap =
                    TextBuffer::from_string(format!("Перша невелика частина\n\nДругий{suffix}"))
                        .create_snapshot();
                let lines =
                    LayoutEngine::compute_layout_with(&snap, &config, None, font.measurer())
                        .visible_lines;
                let rows = lines
                    .iter()
                    .map(|line| layer::Row {
                        line: line.line_index,
                        start_col: line.start_col,
                        text: &line.text,
                    })
                    .collect::<Vec<_>>();
                let document = DocumentKey {
                    id: 12,
                    revision: revision as u64,
                };
                let anchors = ornaments.update(document, &snap, &rows);
                assert!(anchors
                    .iter()
                    .any(|a| matches!(a.kind, layer::SpotKind::Divider { .. })));
                assert!(anchors
                    .iter()
                    .any(|a| matches!(a.kind, layer::SpotKind::Flourish)));
                decoration.prepare(
                    document,
                    &lines,
                    &config,
                    font.vector_font().unwrap(),
                    &anchors,
                    settings,
                    palette,
                    0.,
                );
                if embroidered {
                    assert!(decoration.items.iter().any(|p| p.kind == Kind::Archive));
                }
                let mut draws = DrawList::default();
                draws.reset(palette.bg);
                for item in &decoration.items {
                    item.draw(
                        &mut draws,
                        [config.text_x(), 0., config.width_px, config.height_px],
                    );
                }
                for line in &lines {
                    font.draw_document_row(&mut draws, line, &config, 1000, palette.text);
                }
                let mut raster = crate::raster::Rasterizer::default();
                let pixels = raster
                    .render(
                        &draws,
                        1100,
                        1000,
                        crate::framebuffer::ScreenMapping::new((1100, 1000), None),
                    )
                    .unwrap();
                // Everything above the edited paragraph must stay byte-for-byte stable,
                // including its preceding divider, on the very first redraw after input.
                let end =
                    lines.iter().find(|l| l.line_index == 2).unwrap().y_px as usize * 1100 * 3;
                let unchanged = pixels[..end].to_vec();
                if let Some(previous) = &previous {
                    assert_eq!(
                        previous, &unchanged,
                        "unchanged content blinked at revision {revision}"
                    );
                }
                previous = Some(unchanged);
            }
        }
    }

    #[test]
    fn isolated_dots_survive_smooth_sampling_and_still_obey_ink_collision() {
        let dot = Drawing {
            lines: vec![vec![[0., 0.]]],
            fills: vec![],
        };
        let mask = raster(&dot, 2.).expect("single-point motifs must retain their dots");
        assert!(mask
            .tiles
            .iter()
            .any(|t| t.glyph.coverage.iter().any(|&v| v > 0 && v < 255)));
        let (font, lines, config, _, _) = setup(LaceStyle::Lines);
        let mut layer = Layer::default();
        let rows = layer.rows(&lines, &config, font.vector_font().unwrap());
        let g = &rows[0].clusters[0];
        let bb = g.glyph.bounds;
        let mut hit = None;
        for y in 0..32 {
            for x in 0..32 {
                let p = [
                    bb[0] + (bb[2] - bb[0]) * x as f32 / 32.,
                    bb[1] + (bb[3] - bb[1]) * y as f32 / 32.,
                ];
                if g.glyph.hit(p) {
                    hit = Some(p);
                }
            }
        }
        let dot = Drawing {
            lines: vec![vec![hit.unwrap()]],
            fills: vec![],
        };
        assert!(!geometry::safe(&dot, g.origin, &[], &rows));
    }
    #[test]
    fn wide_ornaments_fit_the_gpu_atlas_without_filter_seams() {
        let art = Drawing {
            lines: vec![vec![[0., 4.25], [1700., 4.25]]],
            fills: vec![],
        };
        let mut layer = Layer::default();
        layer.add(&art, [0., 0.], 1., 0xffffff, Kind::Divider);
        assert!(
            layer.items.len() >= 4,
            "a 1700px rule must be split below the atlas limit"
        );
        assert!(layer
            .items
            .iter()
            .all(|p| p.mask.width < 1024 && p.mask.height < 1024));
        let mut draws = DrawList::default();
        draws.reset(0);
        for item in &layer.items {
            item.draw(&mut draws, [0., 0., 1800., 30.]);
        }
        let mut raster = crate::raster::Rasterizer::default();
        let pixels = raster
            .render(
                &draws,
                1800,
                30,
                crate::framebuffer::ScreenMapping::new((1800, 30), None),
            )
            .unwrap();
        assert!(pixels.iter().any(|&v| v > 0));
        for y in 0..12 {
            let reference = &pixels[(y * 1800 + 100) * 3..(y * 1800 + 101) * 3];
            for x in (500..535).chain(1010..1035).chain(1530..1555) {
                assert_eq!(
                    &pixels[(y * 1800 + x) * 3..(y * 1800 + x + 1) * 3],
                    reference,
                    "seam at {x},{y}"
                );
            }
        }
    }
    #[test]
    fn outline_ligatures_dividers_and_flourishes_are_present_and_antialiased() {
        let (mut font, lines, config, anchors, settings) = setup(LaceStyle::Vine);
        let mut layer = Layer::default();
        let palette = Theme::ModernLight.palette();
        layer.prepare(
            doc(),
            &lines,
            &config,
            font.vector_font().unwrap(),
            &anchors,
            settings,
            palette,
            0.,
        );
        for kind in [Kind::Connection, Kind::Divider, Kind::Flourish] {
            let count = layer.items.iter().filter(|p| p.kind == kind).count();
            assert!(
                count > 0,
                "missing {kind:?}; kinds={:?}",
                layer.items.iter().map(|p| p.kind).collect::<Vec<_>>()
            );
        }
        assert!(layer.items.iter().all(|p| p.mask.smooth));
        assert!(layer
            .items
            .iter()
            .any(|p| p.mask.coverage.iter().any(|&v| v > 0 && v < 255)));
        if let Some(dir) = std::env::var_os("SUVIY_VECTOR_ORNAMENT_REVIEW") {
            let mut draws = DrawList::default();
            draws.reset(palette.bg);
            for item in &layer.items {
                item.draw(
                    &mut draws,
                    [config.text_x(), 0., config.width_px, config.height_px],
                );
            }
            for line in &lines {
                font.draw_document_row(&mut draws, line, &config, 1000, palette.text);
            }
            let mut raster = crate::raster::Rasterizer::default();
            let data = raster
                .render(
                    &draws,
                    1100,
                    1000,
                    crate::framebuffer::ScreenMapping::new((1100, 1000), None),
                )
                .unwrap();
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut bytes = b"P6\n1100 1000\n255\n".to_vec();
            bytes.extend_from_slice(data);
            std::fs::write(dir.join("ornaments.ppm"), bytes).unwrap();
        }
    }
    #[test]
    fn all_styles_honor_density_and_colours_without_modifying_text_geometry() {
        let palette = Theme::ModernLight.palette();
        for style in LaceStyle::ALL {
            let (font, lines, config, anchors, mut settings) = setup(style);
            let original = lines
                .iter()
                .map(|r| (r.start_col, r.end_col, r.carets.clone()))
                .collect::<Vec<_>>();
            let mut layer = Layer::default();
            layer.prepare(
                doc(),
                &lines,
                &config,
                font.vector_font().unwrap(),
                &anchors,
                settings,
                palette,
                0.,
            );
            assert!(
                layer.items.iter().any(|p| p.kind == Kind::Connection),
                "{style:?}"
            );
            assert!(
                layer.items.iter().any(|p| p.kind == Kind::Divider),
                "{style:?}"
            );
            let expected = mix(
                palette.bg,
                settings.styles.get(style).colour.resolve(&palette),
                settings.strength,
            );
            assert!(layer.items.iter().all(|p| p.color == expected));
            settings.density = 0.;
            layer.prepare(
                doc(),
                &lines,
                &config,
                font.vector_font().unwrap(),
                &anchors,
                settings,
                palette,
                0.,
            );
            assert!(layer.items.iter().all(|p| p.kind != Kind::Connection));
            assert_eq!(
                original,
                lines
                    .iter()
                    .map(|r| (r.start_col, r.end_col, r.carets.clone()))
                    .collect::<Vec<_>>()
            );
        }
    }
    #[test]
    fn source_seed_and_cached_masks_survive_vertical_scroll_and_palette_changes() {
        let (font, mut lines, mut config, anchors, settings) = setup(LaceStyle::Leaves);
        let palette = Theme::ModernLight.palette();
        let mut layer = Layer::default();
        layer.prepare(
            doc(),
            &lines,
            &config,
            font.vector_font().unwrap(),
            &anchors,
            settings,
            palette,
            0.,
        );
        let before = layer
            .items
            .iter()
            .map(|p| (p.mask.key, p.rect, p.kind))
            .collect::<Vec<_>>();
        for line in &mut lines {
            line.y_px += 32.;
        }
        config.height_px += 32.;
        layer.prepare(
            doc(),
            &lines,
            &config,
            font.vector_font().unwrap(),
            &anchors,
            settings,
            palette,
            0.,
        );
        assert_eq!(before.len(), layer.items.len());
        for ((key, rect, kind), paint) in before.iter().zip(&layer.items) {
            assert_eq!(*key, paint.mask.key);
            assert_eq!(*kind, paint.kind);
            assert!((paint.rect[1] - rect[1] - 32.).abs() < 0.01);
        }
        let keys = layer.items.iter().map(|p| p.mask.key).collect::<Vec<_>>();
        layer.prepare(
            doc(),
            &lines,
            &config,
            font.vector_font().unwrap(),
            &anchors,
            settings,
            Theme::ModernDark.palette(),
            0.,
        );
        assert_eq!(
            keys,
            layer.items.iter().map(|p| p.mask.key).collect::<Vec<_>>()
        );
        assert!(layer.glyphs.bytes() <= 4 * 1024 * 1024 && layer.masks.bytes() <= 8 * 1024 * 1024);
    }
    #[test]
    fn archive_dividers_keep_their_inks_even_with_all_connection_styles_disabled() {
        let (font, lines, config, anchors, mut settings) = setup(LaceStyle::Lines);
        settings.styles.lines.on = false;
        settings.styles.archive.enabled = true;
        let mut layer = Layer::default();
        layer.prepare(
            doc(),
            &lines,
            &config,
            font.vector_font().unwrap(),
            &anchors,
            settings,
            Theme::ModernLight.palette(),
            0.,
        );
        assert!(!layer.items.is_empty());
        assert!(layer.items.iter().all(|p| p.kind == Kind::Archive));
        let colours: HashSet<_> = layer.items.iter().map(|p| p.color).collect();
        assert!(colours.len() > 1);
    }
    #[test]
    fn real_ink_collision_guards_include_dots_and_neighboring_letters() {
        let (font, lines, config, _, _) = setup(LaceStyle::Lines);
        let mut layer = Layer::default();
        let rows = layer.rows(&lines, &config, font.vector_font().unwrap());
        let g = &rows[0].clusters[0];
        let bb = g.glyph.bounds;
        let art = Drawing {
            lines: vec![vec![
                [bb[0] - 1., (bb[1] + bb[3]) * 0.5],
                [bb[2] + 1., (bb[1] + bb[3]) * 0.5],
            ]],
            fills: vec![],
        };
        assert!(!geometry::safe(&art, g.origin, &[], &rows));
        let dot = rows
            .iter()
            .flat_map(|r| &r.clusters)
            .find(|g| g.ch == 'Ї')
            .unwrap();
        let bb = dot.glyph.bounds;
        let body = dot.glyph.body;
        assert!(body[1] > bb[1]);
        let art = Drawing {
            lines: vec![vec![[bb[0] - 1., bb[1] + 0.3], [bb[2] + 1., bb[1] + 0.3]]],
            fills: vec![],
        };
        assert!(
            !geometry::safe(&art, dot.origin, &[], &rows),
            "accent ink must remain protected"
        );
    }
    #[test]
    fn tesla_connections_animate_without_flicker_and_keep_text_geometry() {
        let (mut font, lines, config, anchors, mut settings) = setup(LaceStyle::Tesla);
        settings.styles.flicker = false;
        settings.styles.grow = false;
        settings.styles.dividers = false;
        settings.styles.flourishes = false;
        settings.strength = 0.9;
        let palette = Theme::ModernDark.palette();
        let mut layer = Layer::default();
        let mut previous = None;
        for (frame, clock) in [0., 0.75, 1.5].into_iter().enumerate() {
            layer.prepare(
                doc(),
                &lines,
                &config,
                font.vector_font().unwrap(),
                &anchors,
                settings,
                palette,
                clock,
            );
            assert!(
                !layer.items.is_empty(),
                "real glyphs must admit Tesla connections"
            );
            assert!(layer
                .next_motion
                .is_some_and(|t| t > clock && t <= clock + 0.07));
            let image = layer
                .items
                .iter()
                .map(|p| (p.rect, p.mask.coverage.clone()))
                .collect::<Vec<_>>();
            if let Some(previous) = previous {
                assert!(image != previous, "arcs must evolve while text stays still");
            }
            previous = Some(image);
            if let Some(dir) = std::env::var_os("TEXTED_INK_REVIEW") {
                use std::io::Write;
                let mut draws = DrawList::default();
                draws.reset(palette.bg);
                for p in &layer.items {
                    p.draw(&mut draws, [0., 0., config.width_px, config.height_px]);
                }
                for line in &lines {
                    font.draw_document_row(
                        &mut draws,
                        line,
                        &config,
                        config.height_px as usize,
                        palette.text,
                    );
                }
                let mut raster = crate::raster::Rasterizer::default();
                let pixels = raster
                    .render(
                        &draws,
                        config.width_px as u32,
                        config.height_px as u32,
                        crate::framebuffer::ScreenMapping::new(
                            (config.width_px as u32, config.height_px as u32),
                            None,
                        ),
                    )
                    .unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                let mut file = std::fs::File::create(
                    std::path::PathBuf::from(dir).join(format!("tesla-document-{frame}.ppm")),
                )
                .unwrap();
                write!(
                    file,
                    "P6\n{} {}\n255\n",
                    config.width_px as u32, config.height_px as u32
                )
                .unwrap();
                file.write_all(pixels).unwrap();
            }
        }
    }
}
