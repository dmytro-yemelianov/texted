//! A4 PDF export using the preview's page layout, font masks and decoration paths.
//! Bitmap cells become vector runs in embedded Type-3 fonts with Unicode maps.
use crate::{appearance::Typography, graphics::FontEngine, initials, publication::Settings};
use flate2::{write::ZlibEncoder, Compression};
use pdf_writer::{
    types::{SystemInfo, UnicodeCmap},
    Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};
use texted_buffer::{BufferSnapshot, TextBuffer};
use texted_layout::page::{self, decoration::Ink, PageCursor};

pub(crate) const MAX_TEXT: usize = 8 * 1024 * 1024;
const MAX_PDF: usize = 64 * 1024 * 1024;
const MAX_PAGES: usize = 4096;

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub pages: usize,
    pub bytes: usize,
    pub unsupported_clusters: usize,
}

pub fn export_pdf(path: &Path, text: &str, settings: Settings) -> Result<Report, String> {
    if text.len() > MAX_TEXT {
        return Err("PDF export is limited to 8 MiB of UTF-8 text".into());
    }
    let snapshot = TextBuffer::from_string(text.into()).create_snapshot();
    export_snapshot(path, &snapshot, settings, &|| false)
}
/// For callers without an overwrite confirmation: refuses a path that is not named
/// `.pdf`, and an existing file that is not a PDF.
pub fn check_destination(path: &Path) -> Result<(), String> {
    use std::io::Read;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return Err("Use a path ending in .pdf".into());
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    let refused = |e: std::io::Error| format!("Refusing to replace an existing file: {e}");
    if !fs::metadata(path).map_err(refused)?.is_file() {
        return Err("Refusing to replace an existing path that is not a file".into());
    }
    let mut start = Vec::new();
    fs::File::open(path)
        .map_err(refused)?
        .take(5)
        .read_to_end(&mut start)
        .map_err(refused)?;
    if start != b"%PDF-" {
        return Err("Refusing to replace an existing file that is not a PDF".into());
    }
    Ok(())
}
pub fn export_snapshot(
    path: &Path,
    snapshot: &BufferSnapshot,
    settings: Settings,
    cancelled: &dyn Fn() -> bool,
) -> Result<Report, String> {
    let (bytes, mut report) = build(snapshot, settings, cancelled)?;
    save(path, &bytes, cancelled)?;
    report.bytes = bytes.len();
    Ok(report)
}
pub(crate) fn save(path: &Path, bytes: &[u8], cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    check_cancel(cancelled)?;
    // Keep an existing destination intact until composition and writing succeed.
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or("Choose a PDF file name")?
        .to_string_lossy();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temp = parent.join(format!(".{name}.{}-{nonce}.tmp", std::process::id()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        for chunk in bytes.chunks(1024 * 1024) {
            check_cancel(cancelled)?;
            file.write_all(chunk).map_err(|e| e.to_string())?;
        }
        file.sync_all().map_err(|e| e.to_string())?;
        check_cancel(cancelled)?;
        fs::rename(&temp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
pub(crate) fn check_cancel(cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        Err("PDF export cancelled".into())
    } else {
        Ok(())
    }
}
fn compress(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}
fn color(content: &mut Content, rgb: u32) {
    content.set_fill_rgb(
        ((rgb >> 16) & 255) as f32 / 255.0,
        ((rgb >> 8) & 255) as f32 / 255.0,
        (rgb & 255) as f32 / 255.0,
    );
}
fn mask(content: &mut Content, width: u32, height: u32, coverage: &[u8], rgb: u32) {
    color(content, rgb);
    for y in 0..height {
        let mut x = 0;
        while x < width {
            if coverage[(y * width + x) as usize] < 128 {
                x += 1;
                continue;
            }
            let start = x;
            while x < width && coverage[(y * width + x) as usize] >= 128 {
                x += 1;
            }
            content.rect(
                start as f32 / width as f32,
                (height - y - 1) as f32 / height as f32,
                (x - start) as f32 / width as f32,
                1.0 / height as f32,
            );
        }
    }
    content.fill_nonzero();
}
struct FontGlyph {
    name: String,
    stream: Ref,
    unicode: String,
}
struct Bank {
    id: Ref,
    name: String,
    glyphs: Vec<FontGlyph>,
}
type GlyphKey = (bool, bool, String, Vec<u32>);
struct Writer {
    pdf: Pdf,
    next: i32,
    banks: Vec<Bank>,
    glyphs: BTreeMap<GlyphKey, (usize, u8)>,
    vector: bool,
}
impl Writer {
    fn new(vector: bool) -> Self {
        Self {
            pdf: Pdf::new(),
            next: 4,
            banks: Vec::new(),
            glyphs: BTreeMap::new(),
            vector,
        }
    }
    fn id(&mut self) -> Ref {
        let id = Ref::new(self.next);
        self.next += 1;
        id
    }
    fn stream(&mut self, bytes: &[u8]) -> Result<Ref, String> {
        let id = self.id();
        let bytes = compress(bytes)?;
        self.pdf.stream(id, &bytes).filter(Filter::FlateDecode);
        self.budget()?;
        Ok(id)
    }
    fn budget(&self) -> Result<(), String> {
        if self.pdf.len() > MAX_PDF {
            Err("PDF exceeds the 64 MiB output limit".into())
        } else {
            Ok(())
        }
    }
    fn glyph(
        &mut self,
        font: &mut FontEngine,
        glyph: &page::Glyph,
        unicode: String,
        settings: Settings,
    ) -> Result<(usize, u8), String> {
        let key = (
            glyph.initial,
            glyph.role == page::GlyphRole::Rubric,
            unicode,
            crate::publication_vector::glyph_key(glyph),
        );
        if let Some(&code) = self.glyphs.get(&key) {
            return Ok(code);
        }
        let mut content = Content::new();
        content.op("d0").operand(1.0f32).operand(0.0f32);
        if settings.spec().vector {
            let scene = if glyph.initial {
                crate::publication_vector::initial(glyph.ch, settings.initial_art)
            } else {
                crate::publication_vector::body_glyph(glyph)
            };
            let palette = if glyph.initial {
                settings.initial_art.colors()
            } else {
                [if glyph.role == page::GlyphRole::Rubric {
                    crate::publication::rubric_color(settings.initial_art)
                } else {
                    0x292821
                }; 4]
            };
            crate::publication_vector::pdf(&scene, palette, &mut content);
        } else {
            let bitmap = font.glyph(glyph.ch);
            let layers = if glyph.initial {
                initials::generate(&bitmap, glyph.ch, settings.initial_art)
            } else {
                Vec::new()
            };
            if layers.is_empty() {
                mask(
                    &mut content,
                    bitmap.width,
                    bitmap.height,
                    &bitmap.coverage,
                    if glyph.role == page::GlyphRole::Rubric {
                        crate::publication::rubric_color(settings.initial_art)
                    } else {
                        0x292821
                    },
                );
            } else {
                for (rgb, sprite) in layers {
                    mask(
                        &mut content,
                        sprite.width,
                        sprite.height,
                        &sprite.coverage,
                        rgb,
                    );
                }
            }
        }
        let stream = self.stream(content.finish().as_slice())?;
        if self.banks.last().is_none_or(|b| b.glyphs.len() == 255) {
            let id = self.id();
            self.banks.push(Bank {
                id,
                name: format!("F{}", self.banks.len()),
                glyphs: Vec::new(),
            });
        }
        let index = self.banks.len() - 1;
        let bank = &mut self.banks[index];
        let code = (bank.glyphs.len() + 1) as u8;
        bank.glyphs.push(FontGlyph {
            name: format!("g{code}"),
            stream,
            unicode: key.2.clone(),
        });
        self.glyphs.insert(key, (index, code));
        Ok((index, code))
    }
    fn fonts(&mut self) -> Result<(), String> {
        for index in 0..self.banks.len() {
            let cmap_id = self.id();
            let bank = &self.banks[index];
            let mut cmap = UnicodeCmap::<u8>::new(
                Name(b"SuviyUnicode"),
                SystemInfo {
                    registry: Str(b"Adobe"),
                    ordering: Str(b"UCS"),
                    supplement: 0,
                },
            );
            for (i, g) in bank.glyphs.iter().enumerate() {
                cmap.pair_with_multiple((i + 1) as u8, g.unicode.chars());
            }
            let data = compress(cmap.finish().as_slice())?;
            self.pdf.stream(cmap_id, &data).filter(Filter::FlateDecode);
            let mut font = self.pdf.type3_font(bank.id);
            font.name(Name(bank.name.as_bytes()))
                .bbox(if self.vector {
                    Rect::new(-1.0, -1.0, 2.0, 2.0)
                } else {
                    Rect::new(0.0, 0.0, 1.0, 1.0)
                })
                .matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
                .first_char(1)
                .last_char(bank.glyphs.len() as u8)
                .widths(std::iter::repeat_n(1.0, bank.glyphs.len()))
                .to_unicode(cmap_id);
            font.char_procs().pairs(
                bank.glyphs
                    .iter()
                    .map(|g| (Name(g.name.as_bytes()), g.stream)),
            );
            font.encoding_custom()
                .differences()
                .consecutive(1, bank.glyphs.iter().map(|g| Name(g.name.as_bytes())));
            font.resources();
            font.finish();
            self.budget()?;
        }
        Ok(())
    }
}
fn decorations(content: &mut Content, scene: &page::PageScene, settings: Settings) {
    let palette = settings.initial_art.colors();
    let ink = |i| match i {
        Ink::Main => palette[0],
        Ink::Accent => palette[3],
    };
    let geometry = page::decoration::compose_page(
        scene,
        true,
        settings.frame_style.kind(settings.initial_art),
        settings.initial_art.seed,
    );
    for ring in geometry.rings {
        let rgb = ink(ring.ink);
        color(content, rgb);
        content.set_stroke_rgb(
            ((rgb >> 16) & 255) as f32 / 255.0,
            ((rgb >> 8) & 255) as f32 / 255.0,
            (rgb & 255) as f32 / 255.0,
        );
        content
            .set_line_width(ring.weight)
            .rect(
                ring.rect.x,
                page::A4[1] - ring.rect.y - ring.rect.h,
                ring.rect.w,
                ring.rect.h,
            )
            .stroke();
    }
    for path in geometry.paths {
        if let Some(p) = path.points.first() {
            let rgb = ink(path.ink);
            color(content, rgb);
            content.set_stroke_rgb(
                ((rgb >> 16) & 255) as f32 / 255.0,
                ((rgb >> 8) & 255) as f32 / 255.0,
                (rgb & 255) as f32 / 255.0,
            );
            content
                .set_line_width(page::decoration::PATH_WEIGHT)
                .move_to(p[0], page::A4[1] - p[1]);
            for p in &path.points[1..] {
                content.line_to(p[0], page::A4[1] - p[1]);
            }
            if path.filled {
                content.close_path().fill_nonzero();
            } else {
                content.stroke();
            }
        }
    }
}
fn build(
    snapshot: &BufferSnapshot,
    settings: Settings,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Vec<u8>, Report), String> {
    if snapshot.content.len_bytes() > MAX_TEXT {
        return Err("PDF export is limited to 8 MiB of UTF-8 text".into());
    }
    let settings = settings.validated()?;
    let family = settings.font.unwrap_or(crate::publication::DEFAULT_FONT);
    let mut font = FontEngine::with_typography(Typography {
        family,
        size_px: family.cell().1,
        ..Default::default()
    });
    let face = font.face();
    let mut writer = Writer::new(settings.spec().vector);
    let mut pages = Vec::new();
    let mut cursor = PageCursor::default();
    let mut unsupported_clusters = 0;
    loop {
        check_cancel(cancelled)?;
        if pages.len() == MAX_PAGES {
            return Err("PDF export is limited to 4096 pages".into());
        }
        let scene = if settings.spec().vector {
            crate::publication_vector::layout(snapshot, settings.spec(), cursor, cancelled)
        } else {
            page::layout_page(
                snapshot,
                settings.spec(),
                f32::from(face.width) / f32::from(face.height),
                cursor,
                cancelled,
                |ch| crate::page_worker::ink_bounds(face, ch),
            )
        }
        .ok_or("PDF export cancelled")?;
        unsupported_clusters += scene.unsupported_clusters;
        let mut content = Content::new();
        color(&mut content, 0xfffdf6);
        content
            .rect(0.0, 0.0, page::A4[0], page::A4[1])
            .fill_nonzero();
        decorations(&mut content, &scene, settings);
        let mut used = BTreeSet::new();
        // ActualText groups each source word, preserving searchable words whose
        // initial uses a larger text matrix. Unicode maps also cover clusters.
        let mut at = 0;
        while at < scene.glyphs.len() {
            check_cancel(cancelled)?;
            let first = at;
            at += 1;
            while at < scene.glyphs.len()
                && !scene.glyphs[first].ch.is_whitespace()
                && !scene.glyphs[at].ch.is_whitespace()
                && scene.glyphs[at - 1].source.end == scene.glyphs[at].source.start
            {
                at += 1;
            }
            let word = snapshot
                .content
                .slice(scene.glyphs[first].source.start..scene.glyphs[at - 1].source.end)
                .to_string();
            content
                .begin_marked_content_with_properties(Name(b"Span"))
                .properties()
                .actual_text(TextStr(&word));
            for glyph in &scene.glyphs[first..at] {
                let unicode = snapshot.content.slice(glyph.source.clone()).to_string();
                let (bank, code) = writer.glyph(&mut font, glyph, unicode, settings)?;
                used.insert(bank);
                let r = if settings.spec().vector && glyph.initial {
                    glyph.hit
                } else {
                    initials::placement(glyph, settings.initial_art)
                };
                content
                    .begin_text()
                    .set_font(Name(writer.banks[bank].name.as_bytes()), 1.0)
                    .set_text_matrix([r.w, 0.0, 0.0, r.h, r.x, page::A4[1] - r.y - r.h])
                    .show(Str(&[code]))
                    .end_text();
            }
            content.end_marked_content();
        }
        let stream = writer.stream(content.finish().as_slice())?;
        let id = writer.id();
        let mut p = writer.pdf.page(id);
        p.parent(Ref::new(2))
            .media_box(Rect::new(0.0, 0.0, page::A4[0], page::A4[1]))
            .contents(stream);
        p.resources().fonts().pairs(
            used.iter()
                .map(|&i| (Name(writer.banks[i].name.as_bytes()), writer.banks[i].id)),
        );
        p.finish();
        pages.push(id);
        writer.budget()?;
        if let Some(next) = scene.next {
            if next.scalar <= cursor.scalar {
                return Err("Page composition did not advance".into());
            }
            cursor = next;
        } else {
            break;
        }
    }
    writer.fonts()?;
    writer.pdf.catalog(Ref::new(1)).pages(Ref::new(2));
    writer
        .pdf
        .pages(Ref::new(2))
        .kids(pages.iter().copied())
        .count(pages.len() as i32);
    writer
        .pdf
        .document_info(Ref::new(3))
        .creator(TextStr("Suviy"))
        .producer(TextStr(concat!("Suviy ", env!("CARGO_PKG_VERSION"))));
    let bytes = writer.pdf.finish();
    if bytes.len() > MAX_PDF {
        return Err("PDF exceeds the 64 MiB output limit".into());
    }
    let report = Report {
        pages: pages.len(),
        bytes: bytes.len(),
        unsupported_clusters,
    };
    Ok((bytes, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_manuscript_keeps_sources_section_art_and_pdf_pagination() {
        use crate::publication::RenderMode;
        let project = crate::publication_project::load(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/publication/long-manuscript.textedpub"
        )))
        .unwrap();
        let snapshot = project.snapshot().unwrap();
        for mode in [RenderMode::Vector, RenderMode::Pixel] {
            let settings = Settings {
                render_mode: mode,
                ..project.settings
            };
            let mut cursor = PageCursor::default();
            let mut sources = String::new();
            let mut count = 0;
            let mut openings = 0;
            let mut closings = 0;
            let mut initials = 0;
            let font = FontEngine::with_typography(Typography {
                family: settings.font.unwrap_or(crate::publication::DEFAULT_FONT),
                ..Default::default()
            });
            let face = font.face();
            loop {
                let scene = if mode == RenderMode::Vector {
                    crate::publication_vector::layout(&snapshot, settings.spec(), cursor, &|| false)
                        .unwrap()
                } else {
                    page::layout_page(
                        &snapshot,
                        settings.spec(),
                        f32::from(face.width) / f32::from(face.height),
                        cursor,
                        &|| false,
                        |ch| crate::page_worker::ink_bounds(face, ch),
                    )
                    .unwrap()
                };
                count += 1;
                assert!(!scene.glyphs.is_empty());
                for glyph in &scene.glyphs {
                    sources.extend(
                        snapshot
                            .content
                            .slice(glyph.source.clone())
                            .chars()
                            .filter(|ch| !ch.is_whitespace()),
                    );
                    initials += usize::from(glyph.initial);
                    assert!(
                        glyph.hit.y >= scene.text.y - 0.01
                            && glyph.hit.y + glyph.hit.h <= scene.text.y + scene.text.h + 0.01
                    );
                }
                for ornament in &scene.section_ornaments {
                    openings += usize::from(!ornament.closing);
                    closings += usize::from(ornament.closing);
                    assert!(scene
                        .glyphs
                        .iter()
                        .all(|g| g.hit.y + g.hit.h <= ornament.rect.y + 0.01
                            || ornament.rect.y + ornament.rect.h <= g.hit.y + 0.01));
                }
                if let Some(next) = scene.next {
                    assert!(next.scalar > cursor.scalar);
                    cursor = next;
                } else {
                    break;
                }
                assert!(count < 30);
            }
            assert!(count > 3, "sample must exercise natural page continuations");
            assert_eq!((openings, closings, initials), (3, 3, 3));
            assert_eq!(
                sources,
                project
                    .text
                    .chars()
                    .filter(|ch| !ch.is_whitespace())
                    .collect::<String>()
            );
            let (bytes, report) = build(&snapshot, settings, &|| false).unwrap();
            assert_eq!(report.pages, count);
            assert_eq!(report.unsupported_clusters, 0);
            if let Some(dir) = std::env::var_os("TEXTED_PDF_EVIDENCE") {
                fs::create_dir_all(&dir).unwrap();
                fs::write(
                    std::path::PathBuf::from(dir).join(format!(
                        "long-manuscript-{}.pdf",
                        mode.name().to_lowercase()
                    )),
                    bytes,
                )
                .unwrap();
            }
        }
    }
    #[test]
    fn pdf_samples_use_the_preview_pagination_and_preserve_sources() {
        let cases = [
            (
                "verse",
                include_str!("../../../examples/publication/verse.txt"),
                1,
            ),
            (
                "essay",
                include_str!("../../../examples/publication/essay.txt"),
                2,
            ),
            (
                "journal",
                include_str!("../../../examples/publication/journal.txt"),
                1,
            ),
        ];
        for (name, text, pages) in cases {
            let settings = crate::publication_styles::builtins()
                .into_iter()
                .find(|s| s.id == name)
                .unwrap()
                .settings;
            let snapshot = TextBuffer::from_string(text.into()).create_snapshot();
            let (bytes, report) = build(&snapshot, settings, &|| false).unwrap();
            assert_eq!(report.pages, pages);
            assert_eq!(report.unsupported_clusters, 0);
            assert!(bytes.starts_with(b"%PDF-") && bytes.ends_with(b"%%EOF"));
            assert_eq!(snapshot.content.to_string(), text);
            if let Some(dir) = std::env::var_os("TEXTED_PDF_EVIDENCE") {
                fs::create_dir_all(&dir).unwrap();
                fs::write(
                    std::path::PathBuf::from(dir).join(format!("{name}.pdf")),
                    bytes,
                )
                .unwrap();
            }
        }
    }
    #[test]
    fn errors_and_cancellation_preserve_an_existing_destination() {
        let dir = std::env::temp_dir().join(format!(
            "suviy-pdf-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("output.pdf");
        fs::write(&path, b"original").unwrap();
        let snap = TextBuffer::from_string("Їжак".into()).create_snapshot();
        assert!(export_snapshot(&path, &snap, Settings::default(), &|| true).is_err());
        assert!(export_pdf(
            &path,
            "text",
            Settings {
                version: 99,
                ..Default::default()
            }
        )
        .is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let report = export_pdf(&path, "Їжак", Settings::default()).unwrap();
        assert_eq!(report.pages, 1);
        assert!(fs::read(&path).unwrap().starts_with(b"%PDF-"));
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn unicode_banks_and_complex_clusters_remain_exportable() {
        let text = format!(
            "І\u{301}мла 👩‍🌾 {}",
            (0x0400..0x0600)
                .filter_map(char::from_u32)
                .collect::<String>()
        );
        let snapshot = TextBuffer::from_string(text).create_snapshot();
        let (bytes, report) = build(&snapshot, Settings::default(), &|| false).unwrap();
        assert!(report.unsupported_clusters >= 2);
        assert!(report.pages > 0);
        if let Some(dir) = std::env::var_os("TEXTED_PDF_EVIDENCE") {
            fs::create_dir_all(&dir).unwrap();
            fs::write(std::path::PathBuf::from(dir).join("unicode.pdf"), bytes).unwrap();
        }
    }
}
