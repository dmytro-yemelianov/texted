//! Small, source-bound UPA repeat units, rendered as cached colour masks.
//! Repeats are never stretched or cropped to fit a divider. All twelve source
//! units use whole-cell fills, so one cell maps exactly to an integer pixel block.
use super::sprite::Sprite;
use crate::{appearance::Palette, bounded_cache::BoundedCache};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

#[path = "archive_composition.rs"]
mod composition;

const DATA: &str = include_str!("../../../../assets/ornaments/upa-local.json");
const DEFAULT_PATTERN: u16 = 70;
const INKS: &[u8; 6] = b"ACDEFG";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Colours {
    #[default]
    Theme,
    Classic,
}
fn mix(a: u32, b: u32, amount: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |rgb, shift| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        rgb | (((x + (y - x) * amount).round() as u32) << shift)
    })
}
impl Colours {
    pub fn name(self) -> &'static str {
        match self {
            Self::Theme => "Тема",
            Self::Classic => "Класичні",
        }
    }
    pub fn resolve(self, ink: usize, palette: &Palette) -> u32 {
        match self {
            // All six inks come from the active palette. Monochrome and custom
            // palettes must not acquire unrelated fixed blue/green pigments.
            Self::Theme => [
                palette.status_accent,
                mix(palette.text, palette.status_accent, 0.65),
                palette.text,
                mix(palette.text, palette.gutter_text, 0.35),
                palette.caret,
                mix(palette.text, palette.status_accent, 0.3),
            ][ink],
            // Black follows the text ink so it stays visible on dark palettes.
            Self::Classic => [
                0xdc143c,
                0x3977c9,
                palette.text,
                0x388947,
                0xd6b842,
                0xd2691e,
            ][ink],
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    #[default]
    Small,
    FitRow,
}
impl Size {
    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "Малий",
            Self::FitRow => "За рядком",
        }
    }
}
/// Generated arrangements stay separate from the exact archived repeat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Arrangement {
    #[default]
    Repeat,
    Spaced,
    Balanced,
}
impl Arrangement {
    pub const ALL: [Self; 3] = [Self::Repeat, Self::Spaced, Self::Balanced];
    pub fn name(self) -> &'static str {
        match self {
            Self::Repeat => "Оригінал",
            Self::Spaced => "Інтервали",
            Self::Balanced => "Баланс",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    /// UPA's persistent display number, independent of pack order and source page.
    pub pattern: u16,
    pub colours: Colours,
    pub size: Size,
    pub strength: f32,
    pub arrangement: Arrangement,
    pub variation: u8,
    /// Select a stable source motif per editor divider, instead of one global motif.
    pub varied: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            pattern: DEFAULT_PATTERN,
            colours: Colours::Theme,
            size: Size::Small,
            strength: 0.65,
            arrangement: Arrangement::Repeat,
            variation: 1,
            varied: true,
        }
    }
}
impl Settings {
    /// Only document position and the explicit pattern seed choose the motif.
    /// Text length, viewport clipping, revisions and animation time cannot change it.
    pub fn for_divider(self, line: usize, seed: u32) -> Self {
        if !self.varied {
            return self;
        }
        let pack = patterns();
        let base = pack
            .iter()
            .position(|p| p.number == pattern(self.pattern).number)
            .unwrap();
        let variant = super::layer::spot_variant(
            line,
            0,
            super::layer::SpotKind::Divider { cells: 40 },
            seed,
        ) as usize;
        Self {
            pattern: pack[(base + variant % pack.len()) % pack.len()].number,
            ..self
        }
    }
    pub fn normalized(self) -> Self {
        Self {
            pattern: pattern(self.pattern).number,
            variation: self.variation.clamp(1, 8),
            strength: if self.strength.is_finite() {
                self.strength.clamp(0.05, 1.0)
            } else {
                Self::default().strength
            },
            ..self
        }
    }
}
#[derive(Deserialize)]
struct Pack {
    patterns: Vec<Pattern>,
}
#[derive(Debug, Deserialize)]
pub struct Pattern {
    pub id: String,
    pub number: u16,
    pub pdf_page: u16,
    pub rows: Vec<String>,
}
impl Pattern {
    pub fn width(&self) -> usize {
        self.rows[0].len()
    }
    pub fn height(&self) -> usize {
        self.rows.len()
    }
    pub fn name(&self) -> String {
        format!("Візерунок {:03}", self.number)
    }
}
pub fn patterns() -> &'static [Pattern] {
    static PACK: OnceLock<Pack> = OnceLock::new();
    &PACK
        .get_or_init(|| serde_json::from_str(DATA).expect("validated built-in UPA pack"))
        .patterns
}
pub fn pattern(number: u16) -> &'static Pattern {
    patterns()
        .iter()
        .find(|p| p.number == number)
        .or_else(|| patterns().iter().find(|p| p.number == DEFAULT_PATTERN))
        .expect("UPA pack has a default pattern")
}
#[derive(Debug)]
pub struct Layer {
    pub ink: usize,
    pub sprite: Arc<Sprite>,
}
#[derive(Debug)]
pub struct Tile {
    /// Full divider canvas. The sprites' origins centre the complete repeats in it.
    pub width: u16,
    pub height: u16,
    pub scale: u16,
    pub layers: Vec<Layer>,
}
impl Tile {
    fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.layers.capacity() * std::mem::size_of::<Layer>()
            + self
                .layers
                .iter()
                .map(|l| l.sprite.retained_bytes())
                .sum::<usize>()
    }
}
fn render(pattern: &Pattern, width: u16, height: u16, settings: Settings) -> Option<Tile> {
    if width == 0 || width > 4096 || height == 0 || height > 256 {
        return None;
    }
    let (w, h) = (pattern.width(), pattern.height());
    let (width, height) = (usize::from(width), usize::from(height));
    if width < w || height < h {
        return None;
    }
    // Prefer a pixel of breathing room; a native eight-row unit can still fit an
    // eight-pixel strike exactly. Never downsample or drop a source row.
    let available = height.saturating_sub(2).max(h);
    let scale = match settings.size {
        Size::Small => 1,
        Size::FitRow => (available / h).min(3).min(width / w),
    };
    let band = composition::compose(
        pattern,
        width / scale,
        settings.arrangement,
        settings.variation,
    );
    let (span, high) = (band.width * scale, h * scale);
    let origin = [((width - span) / 2) as i32, ((height - high) / 2) as i32];
    let mut layers = Vec::new();
    for (ink, symbol) in INKS.iter().enumerate() {
        if !pattern
            .rows
            .iter()
            .any(|row| row.as_bytes().contains(symbol))
        {
            continue;
        }
        let mut coverage = vec![0; span * high];
        for y in 0..high {
            for x in 0..span {
                if band.cells[(y / scale) * band.width + x / scale] == *symbol {
                    coverage[y * span + x] = 255;
                }
            }
        }
        layers.push(Layer {
            ink,
            sprite: Arc::new(Sprite {
                origin,
                width: span as u32,
                height: high as u32,
                coverage,
            }),
        });
    }
    Some(Tile {
        width: width as u16,
        height: height as u16,
        scale: scale as u16,
        layers,
    })
}
/// Both the editor and settings use the same bounded geometry cache. Palette changes
/// reuse the masks; there is no parsing, tiling or per-cell work during a redraw.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    pattern: u16,
    width: u16,
    height: u16,
    size: Size,
    arrangement: Arrangement,
    variation: u8,
}
pub(crate) struct Cache(BoundedCache<Key, Arc<Tile>>);
impl Default for Cache {
    fn default() -> Self {
        Self(BoundedCache::new(64, 2 * 1024 * 1024))
    }
}
impl Cache {
    pub fn get(&mut self, settings: Settings, width: u16, height: u16) -> Option<Arc<Tile>> {
        let p = pattern(settings.pattern);
        let key = Key {
            pattern: p.number,
            width,
            height,
            size: settings.size,
            arrangement: settings.arrangement,
            variation: if settings.arrangement == Arrangement::Repeat {
                1
            } else {
                settings.variation.clamp(1, 8)
            },
        };
        if let Some(tile) = self.0.get(&key) {
            return Some(tile.clone());
        }
        let tile = Arc::new(render(p, width, height, settings)?);
        self.0.insert(key, tile.clone(), tile.retained_bytes());
        Some(tile)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn divider_motifs_are_varied_repeatable_and_can_be_locked_to_one_pattern() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.varied);
        let choices: Vec<_> = (1..40)
            .step_by(2)
            .map(|line| settings.for_divider(line, 1))
            .collect();
        let unique: std::collections::HashSet<_> = choices.iter().map(|s| s.pattern).collect();
        assert!(
            unique.len() >= 6,
            "different dividers should use the source pack"
        );
        for (line, chosen) in (1..40).step_by(2).zip(choices) {
            assert_eq!(chosen, settings.for_divider(line, 1));
            let fixed = Settings {
                varied: false,
                ..settings
            };
            assert_eq!(fixed.for_divider(line, 1), fixed);
            assert!(Cache::default().get(chosen, 240, 16).is_some());
        }
        assert_eq!(
            serde_json::from_str::<Settings>(&serde_json::to_string(&settings).unwrap()).unwrap(),
            settings
        );
    }
    #[test]
    fn pack_is_small_unique_and_retains_its_source_identity() {
        let value: serde_json::Value = serde_json::from_str(DATA).unwrap();
        assert_eq!(value["version"], "texted:upa:v1");
        assert_eq!(value["rights_status"], "undetermined");
        assert_eq!(value["corpus_sha256"].as_str().unwrap().len(), 64);
        assert_eq!(patterns().len(), 12);
        let mut ids = std::collections::HashSet::new();
        let mut numbers = std::collections::HashSet::new();
        for p in patterns() {
            assert!(ids.insert(&p.id) && numbers.insert(p.number));
            assert!((1..=48).contains(&p.width()) && (1..=8).contains(&p.height()));
            assert!(p.pdf_page > 0);
            assert!(p
                .rows
                .iter()
                .all(|r| r.len() == p.width() && r.bytes().all(|b| b"ABCDEFG".contains(&b))));
        }
    }
    #[test]
    fn tiled_masks_reconstruct_every_source_cell_at_integer_scale() {
        for p in patterns() {
            for size in [Size::Small, Size::FitRow] {
                for height in [8, 14, 16, 24] {
                    let tile = render(
                        p,
                        131,
                        height,
                        Settings {
                            size,
                            ..Settings::default()
                        },
                    )
                    .unwrap();
                    let first = &tile.layers[0].sprite;
                    assert_eq!(
                        first.width as usize % (p.width() * usize::from(tile.scale)),
                        0
                    );
                    assert!(first.origin[0] >= 0 && first.origin[1] >= 0);
                    assert!(first.origin[0] as u32 + first.width <= 131);
                    assert!(first.origin[1] as u32 + first.height <= u32::from(height));
                    for y in 0..first.height as usize {
                        for x in 0..first.width as usize {
                            let color = p.rows[y / usize::from(tile.scale)].as_bytes()
                                [(x / usize::from(tile.scale)) % p.width()];
                            let inks: Vec<_> = tile
                                .layers
                                .iter()
                                .filter(|l| l.sprite.coverage[y * first.width as usize + x] != 0)
                                .map(|l| INKS[l.ink])
                                .collect();
                            assert_eq!(inks, if color == b'B' { vec![] } else { vec![color] });
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn masks_are_cached_across_palette_changes_and_small_slots_are_rejected() {
        let mut cache = Cache::default();
        let settings = Settings::default();
        let a = cache.get(settings, 180, 16).unwrap();
        let b = cache
            .get(
                Settings {
                    colours: Colours::Classic,
                    ..settings
                },
                180,
                16,
            )
            .unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        let composed = Settings {
            arrangement: Arrangement::Balanced,
            ..settings
        };
        let c = cache.get(composed, 180, 16).unwrap();
        assert!(!Arc::ptr_eq(&a, &c));
        assert!(Arc::ptr_eq(&c, &cache.get(composed, 180, 16).unwrap()));
        let d = cache
            .get(
                Settings {
                    variation: 5,
                    ..composed
                },
                180,
                16,
            )
            .unwrap();
        assert!(!Arc::ptr_eq(&c, &d));
        assert_ne!(c.layers[0].sprite.coverage, d.layers[0].sprite.coverage);
        assert!(Arc::ptr_eq(
            &a,
            &cache
                .get(
                    Settings {
                        variation: 8,
                        ..settings
                    },
                    180,
                    16
                )
                .unwrap()
        ));
        assert!(cache.get(settings, 2, 16).is_none());
        assert!(cache.get(settings, 180, 2).is_none());
        assert_eq!(
            Settings {
                pattern: u16::MAX,
                ..settings
            }
            .normalized()
            .pattern,
            DEFAULT_PATTERN
        );
    }

    #[test]
    fn theme_inks_respect_monochrome_and_custom_palettes() {
        use crate::appearance::Theme;
        for ink in 0..INKS.len() {
            let amber = Colours::Theme.resolve(ink, &Theme::Amber.palette());
            assert!((amber >> 16) >= ((amber >> 8) & 255));
            assert!(((amber >> 8) & 255) >= (amber & 255));
            let grey = Colours::Theme.resolve(ink, &Theme::MacSystem2.palette());
            assert_eq!(grey >> 16, grey & 255);
            assert_eq!((grey >> 8) & 255, grey & 255);
            let custom = Palette {
                text: 0x24685a,
                status_accent: 0x24685a,
                caret: 0x24685a,
                gutter_text: 0x24685a,
                ..Palette::default()
            };
            assert_eq!(Colours::Theme.resolve(ink, &custom), 0x24685a);
        }
        // Old saved settings keep the exact source, with variation inert.
        let old: Settings = serde_json::from_str(r#"{"enabled":true,"pattern":70}"#).unwrap();
        assert_eq!(old.arrangement, Arrangement::Repeat);
        assert_eq!(old.variation, 1);
    }

    #[test]
    #[ignore = "exports a visual review sheet when TEXTED_UPA_SHEET is set"]
    fn export_archive_composition_sheet() {
        use std::fmt::Write;
        let mut svg = String::from("<svg xmlns='http://www.w3.org/2000/svg' width='1200' height='1190'><rect width='1200' height='1190' fill='#1e1e1e'/><g font-family='Menlo,monospace' fill='#d4d4d4'>");
        let palette = Palette::default();
        for (column, mode) in Arrangement::ALL.into_iter().enumerate() {
            write!(
                svg,
                "<text x='{}' y='28' font-size='18'>{}</text>",
                20 + column * 400,
                mode.name()
            )
            .unwrap();
            for (row, p) in patterns().iter().enumerate() {
                let base_y = 62 + row * 93;
                write!(
                    svg,
                    "<text x='{}' y='{base_y}' font-size='12'>#{:03}</text>",
                    20 + column * 400,
                    p.number
                )
                .unwrap();
                for (width, y) in [(180, base_y + 4), (60, base_y + 40)] {
                    let tile = render(
                        p,
                        width,
                        16,
                        Settings {
                            arrangement: mode,
                            variation: 3,
                            ..Settings::default()
                        },
                    )
                    .unwrap();
                    for layer in &tile.layers {
                        let s = &layer.sprite;
                        for yy in 0..s.height as usize {
                            for xx in 0..s.width as usize {
                                if s.coverage[yy * s.width as usize + xx] != 0 {
                                    write!(
                                        svg,
                                        "<rect x='{}' y='{}' width='2' height='2' fill='#{:06x}'/>",
                                        20 + column * 400 + (xx + s.origin[0] as usize) * 2,
                                        y + (yy + s.origin[1] as usize) * 2,
                                        Colours::Theme.resolve(layer.ink, &palette)
                                    )
                                    .unwrap();
                                }
                            }
                        }
                    }
                }
            }
        }
        svg.push_str("</g></svg>");
        std::fs::write(
            std::env::var_os("TEXTED_UPA_SHEET").expect("TEXTED_UPA_SHEET"),
            svg,
        )
        .unwrap();
    }
}
