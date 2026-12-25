//! Incremental page composition in physical points. Zoom and display pixels are
//! deliberately absent; source positions are Unicode scalar offsets in the rope.
use std::ops::Range;
use texted_buffer::{paragraphs::ParagraphRole, BufferSnapshot};
pub mod decoration;
mod flow;
use flow::{Break, Stream};

pub const PT_PER_MM: f32 = 72.0 / 25.4;
pub const A4: [f32; 2] = [210.0 * PT_PER_MM, 297.0 * PT_PER_MM];

/// Semantic role of the first nonblank paragraph; source text is unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Opening {
    #[default]
    Body,
    Title,
    Rubric,
    Illuminated,
}
impl Opening {
    pub const ALL: [Self; 4] = [Self::Body, Self::Title, Self::Rubric, Self::Illuminated];
    pub fn name(self) -> &'static str {
        match self {
            Self::Body => "Body text",
            Self::Title => "Title",
            Self::Rubric => "Rubric",
            Self::Illuminated => "Illuminated",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlyphRole {
    #[default]
    Body,
    Title,
    Rubric,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Typography {
    pub kerning: bool,
    pub ligatures: bool,
    pub leading_percent: u16,
    pub paragraph_gap_percent: u16,
    pub indent_em: u8,
}
impl Default for Typography {
    fn default() -> Self {
        Self {
            kerning: true,
            ligatures: true,
            leading_percent: 150,
            paragraph_gap_percent: 70,
            indent_em: 0,
        }
    }
}
impl Typography {
    pub fn normalized(self) -> Self {
        Self {
            leading_percent: self.leading_percent.clamp(120, 200),
            paragraph_gap_percent: self.paragraph_gap_percent.min(200),
            indent_em: self.indent_em.min(4),
            ..self
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSpec {
    pub typography: Typography,
    pub opening: Opening,
    pub closing_ornament: bool,
    pub vector: bool,
    pub margin_mm: u16,
    pub font_points: u16,
    pub initial_lines: u8,
    pub initial_every_paragraph: bool,
    pub border: bool,
    pub opening_divider: bool,
}
impl Default for PageSpec {
    fn default() -> Self {
        Self {
            typography: Typography::default(),
            opening: Opening::Body,
            closing_ornament: false,
            vector: false,
            margin_mm: 22,
            font_points: 12,
            initial_lines: 3,
            initial_every_paragraph: false,
            border: true,
            opening_divider: true,
        }
    }
}
impl PageSpec {
    pub fn normalized(self) -> Self {
        Self {
            typography: self.typography.normalized(),
            margin_mm: self.margin_mm.clamp(18, 36),
            font_points: self.font_points.clamp(8, 20),
            initial_lines: if self.initial_lines == 0 {
                0
            } else {
                self.initial_lines.clamp(2, 4)
            },
            ..self
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn contains(self, p: [f32; 2]) -> bool {
        p[0] >= self.x && p[1] >= self.y && p[0] < self.x + self.w && p[1] < self.y + self.h
    }
}
/// Shaped OpenType cluster. Positions and advance are in normalized font-height units.
#[derive(Clone, Debug, PartialEq)]
pub struct OutlineGlyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapedCluster {
    pub advance: f32,
    pub glyphs: Vec<OutlineGlyph>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ShapedRun {
    pub source: Range<usize>,
    pub cluster: ShapedCluster,
}
pub type Shaper<'a> = dyn Fn(&str) -> Vec<ShapedRun> + 'a;
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub shaped: Option<ShapedCluster>,
    pub role: GlyphRole,
    pub ch: char,
    pub source: Range<usize>,
    /// Full bitmap cell, including bearings. Hit testing uses the ink for initials.
    pub rect: Rect,
    pub hit: Rect,
    pub initial: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SectionOrnament {
    pub rect: Rect,
    pub seed: u32,
    pub closing: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct PageScene {
    pub size: [f32; 2],
    pub text: Rect,
    pub glyphs: Vec<Glyph>,
    pub divider: Option<Rect>,
    pub headpiece: Option<Rect>,
    pub closing: Option<Rect>,
    pub section_ornaments: Vec<SectionOrnament>,
    pub border: Option<Rect>,
    pub has_more: bool,
    pub next: Option<PageCursor>,
    pub unsupported_clusters: usize,
}
impl PageScene {
    /// Exact inverse of the painter's page transform is applied by the caller.
    /// Blank page areas intentionally have no text target.
    pub fn hit(&self, point: [f32; 2]) -> Option<usize> {
        self.glyphs
            .iter()
            .find(|g| g.hit.contains(point))
            .map(|g| g.source.start)
    }
}

/// A checkpoint is valid only for the same snapshot, font and PageSpec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageCursor {
    pub scalar: usize,
    first_paragraph: bool,
    first_body: bool,
    paragraph_start: bool,
    section_seed: Option<u32>,
}
impl Default for PageCursor {
    fn default() -> Self {
        Self {
            scalar: 0,
            first_paragraph: true,
            first_body: true,
            paragraph_start: true,
            section_seed: None,
        }
    }
}

/// Roll back a chain of headings if its following body cannot start on this page.
/// An empty page has no checkpoint, so even a page-long heading makes progress.
struct HeadingStart {
    cursor: PageCursor,
    glyphs: usize,
    ornaments: usize,
    unsupported: usize,
    divider: Option<Rect>,
    headpiece: Option<Rect>,
}

/// Compose only this page and at most one extra row for widow protection.
/// Cancellation is checked while traversing rope chunks and long whitespace runs.
/// `ink` returns a supported character's normalized bitmap ink bounds (0..1).
pub fn layout_page(
    snapshot: &BufferSnapshot,
    spec: PageSpec,
    cell_ratio: f32,
    cursor: PageCursor,
    cancelled: &dyn Fn() -> bool,
    ink: impl Fn(char) -> Option<Rect>,
) -> Option<PageScene> {
    let ratio = if cell_ratio.is_finite() {
        cell_ratio.clamp(0.25, 2.0)
    } else {
        0.5
    };
    layout_page_with_metrics(snapshot, spec, cursor, cancelled, ink, |_| ratio)
}
/// Proportional glyph advances, normalized to the font's cell height. The same
/// metrics must be used for pagination, preview and export.
pub fn layout_page_with_metrics(
    snapshot: &BufferSnapshot,
    spec: PageSpec,
    cursor: PageCursor,
    cancelled: &dyn Fn() -> bool,
    ink: impl Fn(char) -> Option<Rect>,
    metrics: impl Fn(char) -> f32,
) -> Option<PageScene> {
    layout_page_with_shaper(snapshot, spec, cursor, cancelled, ink, metrics, None)
}
pub fn layout_page_with_shaper(
    snapshot: &BufferSnapshot,
    spec: PageSpec,
    mut cursor: PageCursor,
    cancelled: &dyn Fn() -> bool,
    ink: impl Fn(char) -> Option<Rect>,
    metrics: impl Fn(char) -> f32,
    shaper: Option<&Shaper<'_>>,
) -> Option<PageScene> {
    let spec = spec.normalized();
    let margin = f32::from(spec.margin_mm) * PT_PER_MM;
    let base_em = f32::from(spec.font_points);
    let base_leading = base_em * f32::from(spec.typography.leading_percent) / 100.0;
    let area = Rect {
        x: margin,
        y: margin,
        w: A4[0] - 2.0 * margin,
        h: A4[1] - 2.0 * margin,
    };
    let mut page = PageScene {
        size: A4,
        text: area,
        glyphs: Vec::new(),
        divider: None,
        headpiece: None,
        closing: None,
        section_ornaments: Vec::new(),
        border: spec.border.then_some(Rect {
            x: 10.0 * PT_PER_MM,
            y: 10.0 * PT_PER_MM,
            w: A4[0] - 20.0 * PT_PER_MM,
            h: A4[1] - 20.0 * PT_PER_MM,
        }),
        has_more: false,
        next: None,
        unsupported_clusters: 0,
    };
    let mut stream = Stream::new(snapshot, cursor.scalar, cancelled);
    stream.shaper = shaper;
    if cursor.paragraph_start {
        stream.skip_blank().ok()?;
        cursor.scalar = stream.at;
    }
    let mut y = area.y;
    let mut pending_divider: Option<Rect> = None;
    let mut heading_start: Option<HeadingStart> = None;
    while cursor.scalar < snapshot.content.len_chars() {
        if cancelled() {
            return None;
        }
        let mark = snapshot
            .paragraphs
            .iter()
            .find(|p| p.range.contains(&cursor.scalar));
        let opening = mark.map_or_else(
            || {
                if cursor.first_paragraph {
                    spec.opening
                } else {
                    Opening::Body
                }
            },
            |p| match p.style.role {
                ParagraphRole::Body => Opening::Body,
                ParagraphRole::Heading => Opening::Rubric,
                ParagraphRole::Section => Opening::Illuminated,
            },
        );
        let section = mark.filter(|p| p.style.role == ParagraphRole::Section);
        if cursor.paragraph_start
            && mark.is_some_and(|p| p.style.new_page)
            && !page.glyphs.is_empty()
        {
            // An explicit break takes precedence over automatic keep rules.
            heading_start = None;
            break;
        }
        if opening != Opening::Body
            && cursor.paragraph_start
            && !page.glyphs.is_empty()
            && heading_start.is_none()
        {
            heading_start = Some(HeadingStart {
                cursor,
                glyphs: page.glyphs.len(),
                ornaments: page.section_ornaments.len(),
                unsupported: page.unsupported_clusters,
                divider: page.divider,
                headpiece: page.headpiece,
            });
        }
        let headpiece =
            (cursor.paragraph_start && opening == Opening::Illuminated).then_some(Rect {
                x: area.x + area.w * 0.12,
                y,
                w: area.w * 0.76,
                h: base_leading * 1.8,
            });
        if let Some(rect) = headpiece {
            y = rect.y
                + rect.h
                + base_leading * f32::from(spec.typography.paragraph_gap_percent) / 100.0;
        }
        let title = opening != Opening::Body;
        let em = base_em * if title { 1.35 } else { 1.0 };
        let leading = em * f32::from(spec.typography.leading_percent) / 100.0;
        let advance = |ch| {
            let width = metrics(ch);
            em * if width.is_finite() {
                width.clamp(0.05, 3.0)
            } else {
                0.5
            }
        };
        let role = if title {
            if matches!(opening, Opening::Rubric | Opening::Illuminated) {
                GlyphRole::Rubric
            } else {
                GlyphRole::Title
            }
        } else {
            GlyphRole::Body
        };
        let available_rows = |y: f32| {
            if y + em > area.y + area.h {
                0
            } else {
                ((area.y + area.h - y - em) / leading).floor() as usize + 1
            }
        };
        let mut capacity = available_rows(y);
        if capacity == 0 {
            break;
        }
        stream.seek(cursor.scalar);
        let mut initial = Vec::new();
        let mut inset = 0.0;
        let mut initial_rows = 0;
        if !title
            && (cursor.first_body || spec.initial_every_paragraph)
            && cursor.paragraph_start
            && spec.initial_lines > 0
        {
            let mut prefix = Vec::new();
            while let Some(t) = stream.raw_next().ok()? {
                if t.ending.is_some() {
                    break;
                }
                if prefix.len() < 4
                    && (t.space || matches!(t.ch, '«' | '“' | '„' | '"' | '(' | '[' | '{'))
                {
                    prefix.push(t);
                    continue;
                }
                if !t.cluster && t.ch.is_alphabetic() {
                    if let Some(bounds) = ink(t.ch).filter(|r| r.w > 0.0 && r.h > 0.0) {
                        let height = leading * f32::from(spec.initial_lines - 1) + em;
                        let cell_h = height / bounds.h;
                        let cell_w = cell_h * advance(t.ch) / em;
                        let prefix_w: f32 = prefix.iter().map(|t| t.width(em, &advance)).sum();
                        let width = cell_w * bounds.w;
                        if prefix_w + width + advance(' ') < area.w * 0.4 {
                            inset = prefix_w + width + advance(' ');
                            let mut x = area.x;
                            for t in prefix {
                                let rect = Rect {
                                    x,
                                    y,
                                    w: t.width(em, &advance),
                                    h: em,
                                };
                                initial.push(Glyph {
                                    shaped: t.shaped,
                                    role: GlyphRole::Body,
                                    ch: t.ch,
                                    source: t.source,
                                    rect,
                                    hit: rect,
                                    initial: false,
                                });
                                x += rect.w;
                            }
                            initial.push(Glyph {
                                shaped: None,
                                role: GlyphRole::Body,
                                ch: t.ch,
                                source: t.source,
                                rect: Rect {
                                    x: x - bounds.x * cell_w,
                                    y: y - bounds.y * cell_h,
                                    w: cell_w,
                                    h: cell_h,
                                },
                                hit: Rect {
                                    x,
                                    y,
                                    w: width,
                                    h: height,
                                },
                                initial: true,
                            });
                            initial_rows = usize::from(spec.initial_lines);
                        }
                    }
                }
                break;
            }
            if initial.is_empty() {
                stream.seek(cursor.scalar);
            }
        }
        let mut rows = Vec::new();
        for row in 0..=capacity {
            let indent = if row < initial_rows {
                inset
            } else if row == 0 && !title && cursor.paragraph_start {
                f32::from(spec.typography.indent_em) * em
            } else {
                0.0
            };
            let next = stream.row(area.w - indent, em, &advance).ok()?;
            let end = matches!(next.ending, Break::Paragraph | Break::End);
            if next.tokens.is_empty() && next.ending == Break::End && !rows.is_empty() {
                let previous: &mut flow::Row = rows.last_mut().unwrap();
                previous.end = next.end;
                previous.ending = Break::End;
                break;
            }
            rows.push(next);
            if end {
                break;
            }
        }
        // An opening rule belongs with the next paragraph. Try its spacing only
        // after lookahead proves the paragraph and its initial can stay together.
        // If the rule would force a bad break, retain the ordinary paragraph gap.
        let divider = pending_divider.take().filter(|r| {
            let decorated_y = r.y + leading * 2.0;
            rows_on_page(
                &rows,
                available_rows(decorated_y),
                initial_rows,
                cursor.paragraph_start,
                !page.glyphs.is_empty(),
            ) > 0
        });
        if let Some(r) = divider {
            let decorated_y = r.y + leading * 2.0;
            let shift = decorated_y - y;
            for g in &mut initial {
                g.rect.y += shift;
                g.hit.y += shift;
            }
            y = decorated_y;
            capacity = available_rows(y);
        }
        let next_section = rows.last().is_some_and(|r| {
            r.ending == Break::Paragraph
                && snapshot
                    .paragraphs
                    .iter()
                    .any(|p| p.range.start == r.end && p.style.role == ParagraphRole::Section)
        });
        let final_paragraph = rows
            .last()
            .is_some_and(|r| r.ending == Break::End || r.end >= snapshot.content.len_chars());
        // A complete heading carries the next body opening (including its initial).
        if title && rows.len() <= capacity && !final_paragraph {
            let following = base_leading * f32::from(spec.initial_lines.max(2))
                + leading * f32::from(spec.typography.paragraph_gap_percent) / 100.0;
            let reserved = available_rows(y + following);
            if rows.len() > reserved && !page.glyphs.is_empty() {
                break;
            }
        }
        if spec.closing_ornament && (final_paragraph || next_section) && rows.len() <= capacity {
            // available_rows measures the last glyph's bottom, whereas y after
            // painting advances by a full leading. Reserve that difference too.
            let reserved = available_rows(y + leading - em + base_leading * 1.45);
            if reserved < 2 && !page.glyphs.is_empty() {
                break;
            }
            capacity = reserved.max(1);
        }
        let count = rows_on_page(
            &rows,
            capacity,
            initial_rows,
            cursor.paragraph_start,
            !page.glyphs.is_empty(),
        );
        if count == 0 {
            break;
        }
        if divider.is_some() {
            page.divider = divider;
        }
        if cursor.paragraph_start {
            if let Some(section) = section {
                let seed = section.style.seed.unwrap_or_else(|| {
                    let id = section.id.wrapping_mul(0x9e3779b97f4a7c15);
                    (id ^ (id >> 32)) as u32
                });
                cursor.section_seed = Some(seed);
                cursor.first_body = true;
                if let Some(rect) = headpiece {
                    page.section_ornaments.push(SectionOrnament {
                        rect,
                        seed,
                        closing: false,
                    });
                }
            } else if let Some(rect) = headpiece {
                page.headpiece = Some(rect);
            }
        }
        let start_y = y;
        page.glyphs.extend(initial);
        if !title {
            heading_start = None;
        }
        for (row, line) in rows.iter().take(count).enumerate() {
            let line_width: f32 = line.tokens.iter().map(|t| t.width(em, &advance)).sum();
            let mut x = if title {
                area.x + (area.w - line_width).max(0.0) * 0.5
            } else {
                area.x
                    + if row < initial_rows {
                        inset
                    } else if row == 0 && cursor.paragraph_start {
                        f32::from(spec.typography.indent_em) * em
                    } else {
                        0.0
                    }
            };
            for t in &line.tokens {
                let mut w = t.width(em, &advance);
                if t.space {
                    // Hanging spaces take no room in the margin.
                    w = w.min((area.x + area.w - x).max(0.0));
                }
                let rect = Rect { x, y, w, h: em };
                page.glyphs.push(Glyph {
                    shaped: t.shaped.clone(),
                    role,
                    ch: t.ch,
                    source: t.source.clone(),
                    rect,
                    hit: rect,
                    initial: false,
                });
                page.unsupported_clusters += usize::from(t.cluster);
                x += rect.w;
            }
            cursor.scalar = line.end;
            y += leading;
        }
        let ending = rows[count - 1].ending;
        cursor.paragraph_start = matches!(ending, Break::Paragraph | Break::End);
        if !cursor.paragraph_start {
            break;
        }
        y = y.max(start_y + leading * initial_rows as f32);
        if spec.closing_ornament && next_section {
            let rect = Rect {
                x: area.x + area.w * 0.34,
                y: y + base_leading * 0.25,
                w: area.w * 0.32,
                h: base_leading * 1.2,
            };
            if rect.y + rect.h <= area.y + area.h + 0.01 {
                page.section_ornaments.push(SectionOrnament {
                    rect,
                    seed: cursor.section_seed.unwrap_or(0),
                    closing: true,
                });
                y = rect.y + rect.h;
            }
        }
        if cursor.scalar < snapshot.content.len_chars() {
            if cursor.first_body && !title && spec.opening_divider {
                pending_divider = Some(Rect {
                    x: area.x + area.w * 0.3,
                    y,
                    w: area.w * 0.4,
                    h: leading,
                });
            }
            y += leading * f32::from(spec.typography.paragraph_gap_percent) / 100.0;
        }
        cursor.first_paragraph = false;
        if !title {
            cursor.first_body = false;
        }
    }
    if cursor.scalar < snapshot.content.len_chars() {
        if let Some(start) = heading_start {
            cursor = start.cursor;
            page.glyphs.truncate(start.glyphs);
            page.section_ornaments.truncate(start.ornaments);
            page.unsupported_clusters = start.unsupported;
            page.divider = start.divider;
            page.headpiece = start.headpiece;
        }
    }
    if cursor.scalar >= snapshot.content.len_chars()
        && spec.closing_ornament
        && !page.glyphs.is_empty()
    {
        let top = y + base_leading * 0.25;
        let height = base_leading * 1.2;
        if top + height <= area.y + area.h + 0.01 {
            let rect = Rect {
                x: area.x + area.w * 0.34,
                y: top,
                w: area.w * 0.32,
                h: height,
            };
            if let Some(seed) = cursor.section_seed {
                page.section_ornaments.push(SectionOrnament {
                    rect,
                    seed,
                    closing: true,
                });
            } else {
                page.closing = Some(rect);
            }
        }
    }
    page.has_more = cursor.scalar < snapshot.content.len_chars();
    page.next = page.has_more.then_some(cursor);
    Some(page)
}

/// Avoid both a one-row paragraph opening and a one-row continuation. An initial
/// must fit in full, and a split paragraph must carry its accompanying rows.
fn rows_on_page(
    rows: &[flow::Row],
    capacity: usize,
    initial_rows: usize,
    paragraph_start: bool,
    occupied: bool,
) -> usize {
    if capacity == 0 {
        return 0;
    }
    if occupied && paragraph_start && (capacity < rows.len().min(2) || capacity < initial_rows) {
        return 0;
    }
    let mut count = rows.len().min(capacity);
    if rows.len() == capacity + 1
        && matches!(rows.last().unwrap().ending, Break::Paragraph | Break::End)
    {
        if count >= 3 {
            count -= 1;
        } else if occupied && paragraph_start {
            return 0;
        }
    }
    if occupied && paragraph_start && count < rows.len() && count < initial_rows {
        return 0;
    }
    count
}

#[cfg(test)]
fn first_page(
    snapshot: &BufferSnapshot,
    spec: PageSpec,
    cell_ratio: f32,
    ink: impl Fn(char) -> Option<Rect>,
) -> PageScene {
    layout_page(
        snapshot,
        spec,
        cell_ratio,
        PageCursor::default(),
        &|| false,
        ink,
    )
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use texted_buffer::TextBuffer;
    #[test]
    fn opening_heading_and_ornaments_keep_text_and_initial_in_separate_regions() {
        let text = "\n\nПро тишу між рядками\n\nЇжак береже написане.\n\nОстанні слова.\n\n";
        let snapshot = TextBuffer::from_string(text.into()).create_snapshot();
        for opening in Opening::ALL {
            let spec = PageSpec {
                opening,
                closing_ornament: true,
                ..Default::default()
            };
            let scene = first_page(&snapshot, spec, 0.5, |_| {
                Some(Rect {
                    x: 0.1,
                    y: 0.1,
                    w: 0.8,
                    h: 0.8,
                })
            });
            assert!(!scene.has_more);
            assert!(scene.closing.is_some());
            let source: String = scene
                .glyphs
                .iter()
                .filter(|g| !g.ch.is_whitespace())
                .flat_map(|g| snapshot.content.slice(g.source.clone()).chars())
                .collect();
            assert_eq!(
                source,
                text.chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
            );
            let first = scene.glyphs.iter().find(|g| g.ch == 'П').unwrap();
            let body = scene.glyphs.iter().find(|g| g.ch == 'Ї').unwrap();
            if opening == Opening::Body {
                assert!(first.initial);
                assert!(!body.initial);
            } else {
                assert!(!first.initial);
                assert!(body.initial);
                assert!(first.rect.h > f32::from(spec.font_points));
                assert_eq!(
                    first.role,
                    if opening == Opening::Title {
                        GlyphRole::Title
                    } else {
                        GlyphRole::Rubric
                    }
                );
                assert!(body.hit.y > first.hit.y + first.hit.h);
            }
            assert_eq!(scene.headpiece.is_some(), opening == Opening::Illuminated);
            for decoration in [scene.headpiece, scene.closing].into_iter().flatten() {
                for glyph in &scene.glyphs {
                    assert!(
                        decoration.y + decoration.h <= glyph.hit.y + 0.01
                            || glyph.hit.y + glyph.hit.h <= decoration.y + 0.01
                    );
                }
                assert!(
                    decoration.y >= scene.text.y
                        && decoration.y + decoration.h <= scene.text.y + scene.text.h + 0.01
                );
            }
        }
    }
    #[test]
    fn closing_ornament_stays_with_text_including_trailing_blank_lines() {
        let spec = PageSpec {
            initial_lines: 0,
            closing_ornament: true,
            ..Default::default()
        };
        let area = scene("", spec).text;
        let capacity = ((area.h - 12.0) / 18.0).floor() as usize + 1;
        for n in capacity - 3..=capacity * 2 + 3 {
            let text = format!("{}\n\n", "Рядок\n".repeat(n));
            let snapshot = TextBuffer::from_string(text.clone()).create_snapshot();
            let mut cursor = PageCursor::default();
            let mut pages = 0;
            let mut ornaments = 0;
            let mut source = String::new();
            loop {
                let page = layout_page(&snapshot, spec, 0.5, cursor, &|| false, |_| None).unwrap();
                pages += 1;
                for g in &page.glyphs {
                    if !g.ch.is_whitespace() {
                        source.extend(snapshot.content.slice(g.source.clone()).chars());
                    }
                }
                if let Some(end) = page.closing {
                    ornaments += 1;
                    assert!(!page.has_more);
                    assert!(!page.glyphs.is_empty());
                    let mut rows = page
                        .glyphs
                        .iter()
                        .map(|g| g.hit.y.to_bits())
                        .collect::<Vec<_>>();
                    rows.sort();
                    rows.dedup();
                    assert!(rows.len() >= 2, "keep at least two final text rows / {n}");
                    assert!(page.glyphs.iter().all(|g| g.hit.y + g.hit.h <= end.y));
                }
                if let Some(next) = page.next {
                    cursor = next;
                } else {
                    break;
                }
                assert!(pages < 5);
            }
            assert_eq!(ornaments, 1, "missing or repeated closing ornament / {n}");
            assert_eq!(
                source,
                text.chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
            );
        }
    }
    #[test]
    fn optional_opening_rule_never_strands_the_next_paragraph() {
        let spec = PageSpec {
            initial_lines: 0,
            ..Default::default()
        };
        let area = scene("", spec).text;
        let capacity = ((area.h - 12.0) / 18.0).floor() as usize + 1;
        let text = format!("{}\nАльфа\nБета\nГамма", "рядок\n".repeat(capacity - 4));
        let snap = TextBuffer::from_string(text).create_snapshot();
        let page = first_page(&snap, spec, 0.5, |_| None);
        assert!(
            !page.has_more,
            "omit an optional rule instead of creating a widow"
        );
        assert!(page.divider.is_none());
        assert!(page.glyphs.iter().any(|g| g.ch == 'Г'));
    }
    #[test]
    fn a_three_row_paragraph_moves_whole_when_only_two_rows_fit() {
        let spec = PageSpec {
            initial_lines: 0,
            opening_divider: false,
            ..Default::default()
        };
        let area = scene("", spec).text;
        let capacity = ((area.h - 12.0) / 18.0).floor() as usize + 1;
        let text = format!("{}\nАльфа\nБета\nГамма", "рядок\n".repeat(capacity - 3));
        let snap = TextBuffer::from_string(text).create_snapshot();
        let page = first_page(&snap, spec, 0.5, |_| None);
        assert!(!page.glyphs.iter().any(|g| g.ch == 'А'));
        let next = layout_page(&snap, spec, 0.5, page.next.unwrap(), &|| false, |_| None).unwrap();
        assert_eq!(
            next.glyphs
                .iter()
                .filter(|g| matches!(g.ch, 'А' | 'Б' | 'Г'))
                .count(),
            3
        );
        assert!(!next.has_more);
    }
    #[test]
    fn an_initial_stays_with_its_rows_when_widow_protection_moves_a_paragraph() {
        let spec = PageSpec {
            initial_lines: 4,
            initial_every_paragraph: true,
            opening_divider: false,
            ..Default::default()
        };
        let area = scene("", spec).text;
        let capacity = ((area.h - 12.0) / 18.0).floor() as usize + 1;
        // A numeric opening has no initial; the following five-row paragraph
        // would leave only three accompanying rows after widow adjustment.
        let text = format!(
            "{}\nАбетка\nБуква\nВікно\nГілка\nДім",
            "1 рядок\n".repeat(capacity - 5)
        );
        let snap = TextBuffer::from_string(text).create_snapshot();
        let first = first_page(&snap, spec, 0.5, |_| {
            Some(Rect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            })
        });
        assert!(!first.glyphs.iter().any(|g| g.initial));
        let next = layout_page(&snap, spec, 0.5, first.next.unwrap(), &|| false, |_| {
            Some(Rect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            })
        })
        .unwrap();
        assert!(next.glyphs.iter().any(|g| g.initial && g.ch == 'А'));
        assert!(!next.has_more);
    }
    #[test]
    fn pagination_preserves_every_non_whitespace_grapheme_across_rope_chunks() {
        use unicode_segmentation::UnicodeSegmentation;
        let text = format!(
            "\n \t\n«Їжак» {}\n\n{}\r\n\r\n{}\n\n ",
            "І\u{301}мла 👩‍🌾 🇺🇦 Є Ґ. ".repeat(2000),
            "слово".repeat(1000),
            "рядок\n".repeat(80)
        );
        let snapshot = TextBuffer::from_string(text.clone()).create_snapshot();
        let mut cursor = PageCursor::default();
        let mut sources = Vec::new();
        let mut pages = 0;
        loop {
            let page = layout_page(
                &snapshot,
                PageSpec::default(),
                0.5,
                cursor,
                &|| false,
                |_| None,
            )
            .unwrap();
            for g in &page.glyphs {
                if g.ch != ' ' {
                    sources.push(g.source.clone());
                }
                assert!(
                    g.hit.y >= page.text.y && g.hit.y + g.hit.h <= page.text.y + page.text.h + 0.01
                );
            }
            pages += 1;
            if let Some(next) = page.next {
                assert!(next.scalar > cursor.scalar);
                cursor = next;
            } else {
                break;
            }
            assert!(pages < 1000);
        }
        let actual: Vec<_> = sources
            .iter()
            .map(|r| snapshot.content.slice(r.clone()).to_string())
            .collect();
        let expected: Vec<_> = text
            .graphemes(true)
            .filter(|g| !g.chars().all(char::is_whitespace))
            .collect();
        for (i, (a, e)) in actual.iter().zip(&expected).enumerate() {
            assert_eq!(
                a,
                e,
                "grapheme {i}, source {:?}, chunk {:?}",
                sources[i],
                snapshot.content.chunk_at_char(sources[i].start).1
            );
        }
        assert_eq!(actual.len(), expected.len());
        assert!(pages > 10);
        assert!(sources.windows(2).all(|r| r[0].end <= r[1].start));
    }
    #[test]
    fn a_single_remaining_row_moves_with_its_previous_row() {
        let spec = PageSpec {
            initial_lines: 0,
            ..PageSpec::default()
        };
        let empty = scene("", spec);
        let capacity = ((empty.text.h - 12.0) / 18.0).floor() as usize + 1;
        let text = "рядок\n".repeat(capacity + 1);
        let snapshot = TextBuffer::from_string(text).create_snapshot();
        let first = first_page(&snapshot, spec, 0.5, |_| None);
        let second = layout_page(&snapshot, spec, 0.5, first.next.unwrap(), &|| false, |_| {
            None
        })
        .unwrap();
        assert_eq!(
            first.glyphs.iter().filter(|g| g.ch == 'р').count(),
            capacity - 1
        );
        assert_eq!(second.glyphs.iter().filter(|g| g.ch == 'р').count(), 2);
        assert!(!second.has_more);
    }
    #[test]
    fn pathological_whitespace_and_clusters_can_be_cancelled_without_flattening() {
        use std::cell::Cell;
        for text in [
            " \n".repeat(100_000),
            format!("І{}", "\u{301}".repeat(100_000)),
        ] {
            let snapshot = TextBuffer::from_string(text).create_snapshot();
            let calls = Cell::new(0);
            let stop = || {
                calls.set(calls.get() + 1);
                calls.get() >= 20
            };
            assert!(layout_page(
                &snapshot,
                PageSpec::default(),
                0.5,
                PageCursor::default(),
                &stop,
                |_| None
            )
            .is_none());
            assert_eq!(calls.get(), 20);
        }
    }
    fn scene(text: &str, spec: PageSpec) -> PageScene {
        first_page(
            &TextBuffer::from_string(text.into()).create_snapshot(),
            spec,
            0.5,
            |_| {
                Some(Rect {
                    x: 0.125,
                    y: 0.125,
                    w: 0.75,
                    h: 0.75,
                })
            },
        )
    }
    #[test]
    fn a4_and_source_mapping_survive_wrapping_initials_and_quotes() {
        let text = format!(
            "«Їжак у саду. {}»\n\nЄ тиха стежка.\nДругий рядок.",
            "Листя. ".repeat(90)
        );
        let page = scene(&text, PageSpec::default());
        assert!((page.size[0] / PT_PER_MM - 210.0).abs() < 0.001);
        assert!((page.size[1] / PT_PER_MM - 297.0).abs() < 0.001);
        let caps: Vec<_> = page.glyphs.iter().filter(|g| g.initial).collect();
        assert_eq!(caps.len(), 1);
        assert_eq!(caps[0].ch, 'Ї');
        assert_eq!(caps[0].source, 1..2);
        for g in &page.glyphs {
            let p = [g.hit.x + g.hit.w * 0.5, g.hit.y + g.hit.h * 0.5];
            assert_eq!(page.hit(p), Some(g.source.start));
            assert_eq!(text.chars().nth(g.source.start), Some(g.ch));
            assert!(g.hit.y + g.hit.h <= page.text.y + page.text.h + 0.01);
        }
        assert!(page.divider.is_some());
    }
    #[test]
    fn complex_initials_lists_and_missing_glyphs_do_not_reserve_drop_cap_space() {
        for text in ["І\u{301}мла у саду", "1. Перший пункт", "• Пункт", "👩‍🌾 Сад"]
        {
            let page = scene(text, PageSpec::default());
            assert!(!page.glyphs.iter().any(|g| g.initial));
            assert_eq!(page.glyphs[0].rect.x, page.text.x);
        }
        let page = scene("І\u{301}мла", PageSpec::default());
        assert_eq!(page.glyphs[0].source, 0..2);
        assert_eq!(page.unsupported_clusters, 1);
        let snap = TextBuffer::from_string("Їжак".into()).create_snapshot();
        assert!(!first_page(&snap, PageSpec::default(), 0.5, |_| None)
            .glyphs
            .iter()
            .any(|g| g.initial));
    }
    #[test]
    fn layout_is_bounded_and_reports_remainder_without_changing_text() {
        let text = "x".repeat(131_072);
        let buffer = TextBuffer::from_string(text.clone());
        let snap = buffer.create_snapshot();
        let page = first_page(&snap, PageSpec::default(), 0.5, |_| None);
        assert!(page.has_more && page.next.unwrap().scalar < 5000);
        assert!(page.glyphs.len() < 5000);
        assert_eq!(buffer.create_snapshot().content.to_string(), text);
        assert_eq!(page, first_page(&snap, PageSpec::default(), 0.5, |_| None));
        assert!(!scene(&"\n".repeat(65_536), PageSpec::default()).has_more);
    }
    #[test]
    fn short_paragraphs_leave_room_for_the_initial_and_settings_reflow() {
        let text = "Їжак\n\nДругий абзац.\n\nТретій абзац.";
        let page = scene(text, PageSpec::default());
        let cap = page.glyphs.iter().find(|g| g.initial).unwrap();
        let second = page.glyphs.iter().find(|g| g.ch == 'Д').unwrap();
        assert!(second.rect.y >= cap.hit.y + cap.hit.h);
        let changed = scene(
            text,
            PageSpec {
                typography: Typography::default(),
                opening: Opening::Body,
                closing_ornament: false,
                vector: false,
                margin_mm: 30,
                font_points: 16,
                initial_lines: 0,
                initial_every_paragraph: false,
                border: false,
                opening_divider: true,
            },
        );
        assert!(changed.text.w < page.text.w && changed.border.is_none());
        assert!(!changed.glyphs.iter().any(|g| g.initial));
    }
}

#[cfg(test)]
#[path = "page/sections_tests.rs"]
mod sections_tests;
