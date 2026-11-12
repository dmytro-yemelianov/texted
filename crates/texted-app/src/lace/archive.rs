//! Small, source-bound UPA repeat units, rendered as cached colour masks.
//! Repeats are never stretched or cropped to fit a divider. All twelve source
//! units use whole-cell fills, so one cell maps exactly to an integer pixel block.
use super::sprite::Sprite;
use crate::{appearance::Palette, bounded_cache::BoundedCache, visuals::LaceColour};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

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
impl Colours {
    pub fn name(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Classic => "Classic",
        }
    }
    pub fn resolve(self, ink: usize, palette: &Palette) -> u32 {
        match self {
            Self::Theme => [
                LaceColour::Accent,
                LaceColour::Sky,
                LaceColour::Ink,
                LaceColour::Leaf,
                LaceColour::Gold,
                LaceColour::Ember,
            ][ink]
                .resolve(palette),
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
            Self::Small => "Small",
            Self::FitRow => "Fit row",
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
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            pattern: DEFAULT_PATTERN,
            colours: Colours::Theme,
            size: Size::Small,
            strength: 0.65,
        }
    }
}
impl Settings {
    pub fn normalized(self) -> Self {
        Self {
            pattern: pattern(self.pattern).number,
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
        format!("Pattern {:03}", self.number)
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
fn render(pattern: &Pattern, width: u16, height: u16, size: Size) -> Option<Tile> {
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
    let scale = match size {
        Size::Small => 1,
        Size::FitRow => (available / h).min(3).min(width / w),
    };
    let repeats = width / (w * scale);
    let (span, high) = (repeats * w * scale, h * scale);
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
                if pattern.rows[y / scale].as_bytes()[(x / scale) % w] == *symbol {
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
pub(crate) struct Cache(BoundedCache<(u16, u16, u16, Size), Arc<Tile>>);
impl Default for Cache {
    fn default() -> Self {
        Self(BoundedCache::new(64, 2 * 1024 * 1024))
    }
}
impl Cache {
    pub fn get(&mut self, settings: Settings, width: u16, height: u16) -> Option<Arc<Tile>> {
        let p = pattern(settings.pattern);
        let key = (p.number, width, height, settings.size);
        if let Some(tile) = self.0.get(&key) {
            return Some(tile.clone());
        }
        let tile = Arc::new(render(p, width, height, settings.size)?);
        self.0.insert(key, tile.clone(), tile.retained_bytes());
        Some(tile)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
                    let tile = render(p, 131, height, size).unwrap();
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
}
