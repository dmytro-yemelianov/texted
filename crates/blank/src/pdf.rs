//! Takes the blank out as a PDF. Its zones are fields of a PDF form, so any reader can fill
//! them in, and each carries its [`Zone`] as JSON under [`KEY`], so a hand knows how to write.
use crate::{
    font,
    form::{self, Align, Form, Only},
    layout::{lay, Layout, Sheet, Way, Words, Zone, OVER, POINT},
    pages::{INK, LINES, RULE},
};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use rukopys_kernel::{arguments, files, Command, Effect, Module, Outcome, State};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, fmt::Write, path::PathBuf};

/// The key of a zone in its field. Programs may add keys of their own; readers pass them by.
pub const KEY: &[u8] = b"SuviyZone";
const A4: [f32; 2] = [210., 297.];

pub struct Export;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wish {
    path: PathBuf,
    #[serde(default)]
    replace: bool,
    #[serde(default)]
    print: bool,
    number: Option<String>,
    sheets: Option<usize>,
}
const MOST_SHEETS: usize = 500;
/// The number that is `more` after the first: `АБ 0099` becomes `АБ 0100`.
fn after(first: &str, more: usize) -> Result<String, String> {
    let digits = first.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (front, number) = first.split_at(digits);
    let wrong = || "number ends in up to 15 digits, such as 000001".to_owned();
    if number.is_empty() || number.len() > 15 || front.chars().count() > 10 {
        return Err(wrong());
    }
    if let Some(sign) = front.chars().find(|&c| !font::has(c)) {
        return Err(format!("the typeface has no {sign:?}"));
    }
    let next = number.parse::<u64>().map_err(|_| wrong())? + more as u64;
    Ok(format!("{front}{next:0wide$}", wide = number.len()))
}
impl Module for Export {
    fn name(&self) -> &'static str {
        "export"
    }
    fn commands(&self) -> Vec<Command> {
        vec![Command {
            name: "export_pdf",
            about: "The blank as a PDF. Its zones are form fields to be filled in with any PDF reader, or by hand with fill_write. print = true gives plain sheets for a printer instead: no fields, and as many copies on an A4 sheet as fit.",
            input: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {
                "path": {"type": "string", "description": "A full path that ends in .pdf"},
                "print": {"type": "boolean", "default": false},
                "number": {"type": "string", "description": "With print: the number of the first blank, such as 000001. It goes in type into the zones that are printed, and each next blank has the next number"},
                "sheets": {"type": "integer", "minimum": 1, "maximum": MOST_SHEETS, "default": 1, "description": "With print: how many sheets of paper. Backs follow their fronts, for printing on both sides"},
                "replace": {"type": "boolean", "default": false, "description": "Write over a file that is there"}}}),
            effect: Effect::Outside,
        }]
    }
    fn call(&mut self, _: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let Wish {
            path,
            replace,
            print,
            number,
            sheets,
        } = arguments(args)?;
        files::ends(&path, &["pdf"])?;
        let form = form::read(state)?;
        let run = Run {
            first: number,
            sheets: sheets.unwrap_or(1),
        };
        if !print && (run.first.is_some() || run.sheets != 1) {
            return Err("number and sheets go with print".into());
        }
        if !(1..=MOST_SHEETS).contains(&run.sheets) {
            return Err(format!("sheets go from 1 to {MOST_SHEETS}"));
        }
        if run.first.is_some() && !form.blocks.iter().any(|b| b.printed) {
            return Err(
                "no zone of this blank is printed, so there is no place for a number".into(),
            );
        }
        Ok(Outcome::Later(Box::new(move || {
            let made = write(&form, print.then_some(run))?;
            files::write(&path, &made.data, replace)?;
            Ok(json!({"path": path, "pages": made.pages, "fields": made.fields, "copies": made.copies, "last_number": made.last, "bytes": made.data.len()}).into())
        })))
    }
}
pub struct Made {
    pub data: Vec<u8>,
    pub pages: usize,
    pub fields: usize,
    /// How many of the blank are on a sheet.
    pub copies: usize,
    pub last: Option<String>,
}
/// Blanks for a printer.
pub struct Run {
    first: Option<String>,
    sheets: usize,
}
pub fn text(text: &str) -> Object {
    let mut bytes = vec![0xfe, 0xff];
    bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    Object::String(bytes, StringFormat::Hexadecimal)
}
fn packed(dict: Dictionary, content: Vec<u8>) -> Stream {
    let mut stream = Stream::new(dict, content);
    // It stays as it is if that fails.
    let _ = stream.compress();
    stream
}
fn typeface(doc: &mut Document, bold: bool) -> ObjectId {
    let face = font::face(bold);
    let unit = 1000. / f32::from(face.units_per_em());
    let of = |v: i16| (f32::from(v) * unit).round() as i64;
    let name = if bold {
        "PTSans-Bold"
    } else {
        "PTSans-Regular"
    };
    let data = if bold { font::BOLD } else { font::REGULAR };
    let file = doc.add_object(packed(
        dictionary! {"Length1" => data.len() as i64},
        data.to_vec(),
    ));
    let b = face.global_bounding_box();
    let descriptor = doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => name, "Flags" => 32,
        "FontBBox" => [b.x_min, b.y_min, b.x_max, b.y_max].map(|v| of(v).into()).to_vec(),
        "ItalicAngle" => 0, "Ascent" => of(face.ascender()), "Descent" => of(face.descender()),
        "CapHeight" => of(face.capital_height().unwrap_or(700)), "StemV" => if bold { 140 } else { 80 },
        "FontFile2" => file,
    });
    let widths: Vec<Object> = (0..face.number_of_glyphs())
        .map(|g| ((1000. * font::advance(ttf_parser::GlyphId(g), bold)).round() as i64).into())
        .collect();
    let inner = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => name,
        "CIDSystemInfo" => dictionary! {"Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0},
        "FontDescriptor" => descriptor, "CIDToGIDMap" => "Identity",
        "W" => vec![0.into(), widths.into()],
    });
    let letters: Vec<_> = font::letters(bold)
        .into_iter()
        .filter(|l| l.0 > 0)
        .collect();
    let mut map = String::from("/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Adobe-Identity-UCS def /CMapType 2 def\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n");
    for some in letters.chunks(100) {
        let _ = writeln!(map, "{} beginbfchar", some.len());
        for (glyph, ch) in some {
            let _ = write!(map, "<{glyph:04X}> <");
            for unit in ch.encode_utf16(&mut [0; 2]) {
                let _ = write!(map, "{unit:04X}");
            }
            map.push_str(">\n");
        }
        map.push_str("endbfchar\n");
    }
    map.push_str("endcmap CMapName currentdict /CMap defineresource pop end end\n");
    let map = doc.add_object(packed(Dictionary::new(), map.into_bytes()));
    doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => name, "Encoding" => "Identity-H",
        "DescendantFonts" => vec![inner.into()], "ToUnicode" => map,
    })
}
/// What is printed on a sheet, in millimetres from its left top corner.
fn draw(out: &mut String, sheet: &Sheet) {
    let [r, g, b] = LINES;
    let _ = writeln!(out, "{r} {g} {b} RG {RULE} w");
    for [x, y, to_x, to_y] in &sheet.lines {
        let _ = writeln!(out, "{x:.3} {y:.3} m {to_x:.3} {to_y:.3} l");
    }
    for [x, y, w, h] in &sheet.boxes {
        let _ = writeln!(out, "{x:.3} {y:.3} {w:.3} {h:.3} re");
    }
    out.push_str("S\n");
    if !sheet.broken.is_empty() {
        out.push_str("[1.5 1.2] 0 d\n");
        for [x, y, w, h] in &sheet.broken {
            let _ = writeln!(out, "{x:.3} {y:.3} {w:.3} {h:.3} re");
        }
        out.push_str("S [] 0 d\n");
    }
    say(out, &sheet.words);
}
fn say(out: &mut String, words: &[Words]) {
    let [r, g, b] = INK;
    let _ = writeln!(out, "{r} {g} {b} rg BT");
    for w in words {
        let font = if w.bold { "B" } else { "R" };
        let [x, y] = w.at;
        let _ = write!(out, "/{font} {:.3} Tf 1 0 0 -1 {x:.3} {y:.3} Tm <", w.size);
        for ch in w.text.chars() {
            let _ = write!(out, "{:04X}", font::glyph(ch, w.bold).0);
        }
        out.push_str("> Tj\n");
    }
    out.push_str("ET\n");
}
/// A text set in type on the line of a zone, or an error if it is too long.
pub fn typed(zone: &Zone, text: &str) -> Result<[Words; 1], String> {
    let [x, y, width, height] = zone.rect;
    let size = (zone.letter * 2.).min(height * 0.75);
    let wide = font::width(text, size, false);
    if wide > width {
        return Err(format!("{}: {text} does not fit in its zone", zone.name));
    }
    let room = match zone.align {
        Align::Start => 0.,
        Align::Center => (width - wide) / 2.,
        Align::End => width - wide,
    };
    Ok([Words {
        at: [x + room, y + height - OVER],
        size,
        bold: false,
        text: text.into(),
    }])
}
/// Where copies go on an A4 sheet: the size of the sheet and the corner of each.
fn copies([w, h]: [f32; 2]) -> ([f32; 2], Vec<[f32; 2]>) {
    let fit = |paper: [f32; 2]| {
        // Halves of A4 are a hair larger than it.
        let count = |room: f32, side: f32| ((room + 1.) / side).floor() as usize;
        (paper, count(paper[0], w), count(paper[1], h))
    };
    let (up, flat) = (fit(A4), fit([A4[1], A4[0]]));
    let (paper, across, down) = if flat.1 * flat.2 > up.1 * up.2 {
        flat
    } else {
        up
    };
    if across * down == 0 {
        return ([w, h], vec![[0., 0.]]);
    }
    let left = (paper[0] - across as f32 * w) / 2.;
    let top = (paper[1] - down as f32 * h) / 2.;
    let places =
        (0..down).flat_map(|r| (0..across).map(move |c| [left + c as f32 * w, top + r as f32 * h]));
    (paper, places.collect())
}
/// How a PDF is meant to be used.
enum Use {
    Fill,
    Print(Run),
    Show,
}
pub fn write(form: &Form, print: Option<Run>) -> Result<Made, String> {
    make(form, print.map_or(Use::Fill, Use::Print))
}
/// One blank to a sheet, without fields.
pub fn plain(form: &Form) -> Result<Made, String> {
    make(form, Use::Show)
}
fn make(form: &Form, used: Use) -> Result<Made, String> {
    let Layout { size, sheets } = lay(form)?;
    let mut doc = Document::with_version("1.7");
    let (regular, bold) = (typeface(&mut doc, false), typeface(&mut doc, true));
    let tree = doc.new_object_id();
    let (paper, places) = match used {
        Use::Print(_) => copies(size),
        _ => (size, vec![[0., 0.]]),
    };
    let [width, height] = paper.map(|v| v / POINT);
    let mut pages = Vec::new();
    let run = match &used {
        Use::Print(run) => run,
        _ => &Run {
            first: None,
            sheets: 1,
        },
    };
    let mut last = None;
    let whole = (0..run.sheets).flat_map(|at| sheets.iter().map(move |sheet| (at, sheet)));
    for (at, sheet) in whole {
        let scale = 1. / POINT;
        let mut content = format!("{scale} 0 0 {} 0 {height} cm\n", -scale);
        for (i, [x, y]) in places.iter().enumerate() {
            let _ = writeln!(content, "q 1 0 0 1 {x:.3} {y:.3} cm");
            draw(&mut content, sheet);
            if let Some(first) = &run.first {
                let number = after(first, at * places.len() + i)?;
                for zone in sheet.zones.iter().filter(|z| z.printed) {
                    say(&mut content, &typed(zone, &number)?);
                }
                last = Some(number);
            }
            content.push_str("Q\n");
        }
        if places.len() > 1 {
            // Where to cut.
            let _ = writeln!(content, "0.7 G 0.1 w [1 2] 0 d");
            for [x, y] in &places {
                if *x > 1. {
                    let _ = writeln!(content, "{x} 0 m {x} {} l", paper[1]);
                }
                if *y > 1. {
                    let _ = writeln!(content, "0 {y} m {} {y} l", paper[0]);
                }
            }
            content.push_str("S\n");
        }
        let content = doc.add_object(packed(Dictionary::new(), content.into_bytes()));
        pages.push(doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => tree, "Contents" => content, "Tabs" => "R",
            "MediaBox" => vec![0.into(), 0.into(), width.into(), height.into()],
            "Resources" => dictionary! {"Font" => dictionary! {"R" => regular, "B" => bold}},
        }));
    }
    let kids: Vec<Object> = pages.iter().map(|&p| p.into()).collect();
    doc.set_object(
        tree,
        dictionary! {"Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids},
    );
    let title = if form.title.trim().is_empty() {
        "Бланк"
    } else {
        form.title.trim()
    };
    let mut catalog = dictionary! {
        "Type" => "Catalog", "Pages" => tree, "Lang" => Object::string_literal("uk"),
        "ViewerPreferences" => dictionary! {"DisplayDocTitle" => true},
    };
    let mut count = 0;
    if matches!(used, Use::Fill) {
        let fields = fields(&mut doc, &sheets, &pages, height)?;
        count = fields.len();
        let fields = doc.add_object(dictionary! {
            "Fields" => fields, "DA" => Object::string_literal("/R 12 Tf 0.1 0.15 0.4 rg"),
            "DR" => dictionary! {"Font" => dictionary! {"R" => regular}},
        });
        catalog.set("AcroForm", fields);
    }
    let catalog = doc.add_object(catalog);
    let info = doc.add_object(dictionary! {"Title" => text(title), "Creator" => text("Бланк")});
    doc.trailer.set("Root", catalog);
    doc.trailer.set("Info", info);
    let mut data = Vec::new();
    doc.save_to(&mut data).map_err(|e| e.to_string())?;
    Ok(Made {
        data,
        pages: pages.len(),
        fields: count,
        copies: places.len(),
        last,
    })
}
/// A tick or a line under words, or nothing, as the look of a place to choose.
fn look(doc: &mut Document, [w, h]: [f32; 2], way: Way, on: bool) -> ObjectId {
    let (a, b) = (w * 0.2, w * 0.8);
    let content = match (on, way) {
        // Some readers take an empty one for a fault.
        (false, _) => "q Q".into(),
        (_, Way::Underline) => format!("q 0.1 0.15 0.4 RG 1 w 0 1.2 m {w} 1.2 l S Q"),
        _ => format!(
            "q 0.1 0.15 0.4 RG {} w 1 J {a} {a} m {b} {b} l {a} {b} m {b} {a} l S Q",
            w * 0.11
        ),
    };
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Form",
        "BBox" => vec![0.into(), 0.into(), w.into(), h.into()],
    };
    doc.add_object(Stream::new(dict, content.into_bytes()))
}
/// The looks of a box by itself, or of the one at a place in a choice.
pub fn looks(doc: &mut Document, size: [f32; 2], way: Way, at: Option<usize>) -> Dictionary {
    let mut states = dictionary! {"Off" => look(doc, size, way, false)};
    let on = at.map_or_else(|| "Yes".into(), |at| format!("o{at}"));
    states.set(on, look(doc, size, way, true));
    dictionary! {"N" => states}
}
/// A row of the typeface, as a share of its size.
const HIGH: f32 = 1.294;
const REQUIRED: i64 = 1 << 1;
const MANY_LINES: i64 = 1 << 12;
const RADIO: i64 = 1 << 15;
const NO_SPELLING: i64 = 1 << 22;
const NO_SCROLL: i64 = 1 << 23;
const COMB: i64 = 1 << 24;

/// The fields that are over others.
#[derive(Default)]
struct Tree {
    nodes: BTreeMap<String, Node>,
    roots: Vec<Object>,
}
struct Node {
    id: ObjectId,
    own: Dictionary,
    kids: Vec<Object>,
}
impl Tree {
    fn node(&mut self, doc: &mut Document, name: &str, over: Option<&str>, mut own: Dictionary) {
        if self.nodes.contains_key(name) {
            return;
        }
        let id = doc.new_object_id();
        if let Some(over) = self.hang(id, over) {
            own.set("Parent", over);
        }
        let kids = Vec::new();
        self.nodes.insert(name.into(), Node { id, own, kids });
    }
    /// Puts a field under another, or at the top.
    fn hang(&mut self, id: ObjectId, over: Option<&str>) -> Option<ObjectId> {
        match over.and_then(|name| self.nodes.get_mut(name)) {
            Some(node) => {
                node.kids.push(id.into());
                Some(node.id)
            }
            None => {
                self.roots.push(id.into());
                None
            }
        }
    }
    fn plant(self, doc: &mut Document) -> Vec<Object> {
        for Node { id, mut own, kids } in self.nodes.into_values() {
            own.set("Kids", kids);
            doc.set_object(id, own);
        }
        self.roots
    }
}
/// Makes the fields of the form and puts them on their pages.
fn fields(
    doc: &mut Document,
    sheets: &[Sheet],
    pages: &[ObjectId],
    height: f32,
) -> Result<Vec<Object>, String> {
    let mut tree = Tree::default();
    // How many places each field has.
    let mut places: BTreeMap<&str, usize> = BTreeMap::new();
    for zone in sheets.iter().flat_map(|s| &s.zones) {
        *places.entry(&zone.name).or_default() += 1;
    }
    for (sheet, &page) in sheets.iter().zip(pages) {
        let mut widgets: Vec<Object> = Vec::new();
        for zone in sheet.zones.iter().filter(|z| z.way != Way::Stamp) {
            let [x, y, w, h] = zone.rect.map(|v| v / POINT);
            let choice = zone.option.is_some();
            let mut field = dictionary! {
                "Type" => "Annot", "Subtype" => "Widget", "F" => 4, "P" => page,
                "Rect" => vec![x.into(), (height - y - h).into(), (x + w).into(), (height - y).into()],
            };
            field.set(
                KEY,
                text(&serde_json::to_string(zone).map_err(|e| e.to_string())?),
            );
            field.set("TU", text(&told(zone)));
            let mut flags = if zone.required { REQUIRED } else { 0 };
            match zone.way {
                Way::Lines | Way::Cells => {
                    field.set("FT", "Tx");
                    flags |= NO_SPELLING;
                    // Readers put rows of this typeface so far apart, and leave room around them;
                    // then they meet the lines, and all of them are seen.
                    let rows = (h - 5.) / f32::from(zone.count) / HIGH;
                    let single = (zone.letter / POINT / 0.5).min(h * 0.75);
                    let size = match zone.way {
                        Way::Cells => {
                            flags |= COMB | NO_SCROLL;
                            single.min(w / f32::from(zone.count) * 1.3)
                        }
                        _ if zone.count > 1 => {
                            flags |= MANY_LINES;
                            rows
                        }
                        _ => {
                            // Readers write in the middle, so the middle is brought down.
                            let high = (single * HIGH + 1.).min(h);
                            let foot = height - y - h;
                            field.set(
                                "Rect",
                                vec![x.into(), foot.into(), (x + w).into(), (foot + high).into()],
                            );
                            single
                        }
                    };
                    let ink = if zone.printed {
                        "0.1 0.1 0.12"
                    } else {
                        "0.1 0.15 0.4"
                    };
                    if zone.most > 0 {
                        field.set("MaxLen", i64::from(zone.most));
                    }
                    field.set(
                        "DA",
                        Object::string_literal(format!("/R {size:.1} Tf {ink} rg")),
                    );
                    field.set(
                        "Q",
                        match zone.align {
                            Align::Start => 0,
                            Align::Center => 1,
                            Align::End => 2,
                        },
                    );
                    field.set("MK", Dictionary::new());
                }
                Way::Tick | Way::Underline => {
                    let at = tree.nodes.get(&zone.name).map_or(0, |n| n.kids.len());
                    field.set("AP", looks(doc, [w, h], zone.way, choice.then_some(at)));
                    field.set("AS", "Off");
                    field.set("MK", dictionary! {"CA" => Object::string_literal("8")});
                    if !choice {
                        field.set("FT", "Btn");
                        field.set("V", "Off");
                    }
                }
                Way::Sign | Way::Stamp => field.set("FT", "Sig"),
            }
            let id = doc.new_object_id();
            let (top, part) = match zone.name.split_once('.') {
                Some((top, part)) => (Some(top), part),
                None => (None, zone.name.as_str()),
            };
            if let Some(top) = top {
                tree.node(doc, top, None, dictionary! {"T" => text(top)});
            }
            let over = if choice {
                let own = dictionary! {
                    "T" => text(part), "FT" => "Btn", "Ff" => RADIO | flags, "V" => "Off",
                    "TU" => text(&said(&zone.label, &zone.hint)),
                };
                tree.node(doc, &zone.name, top, own);
                Some(zone.name.as_str())
            } else if places[zone.name.as_str()] > 1 {
                // One field with several places: what is typed into one is in all.
                let mut own = dictionary! {"T" => text(part), "Ff" => flags};
                for key in [&b"FT"[..], b"MaxLen", b"TU"] {
                    if let Some(value) = field.remove(key) {
                        own.set(key, value);
                    }
                }
                tree.node(doc, &zone.name, top, own);
                Some(zone.name.as_str())
            } else {
                field.set("T", text(part));
                field.set("Ff", flags);
                top
            };
            if let Some(over) = tree.hang(id, over) {
                field.set("Parent", over);
            }
            doc.set_object(id, field);
            widgets.push(id.into());
        }
        let page = doc.get_dictionary_mut(page).map_err(|e| e.to_string())?;
        page.set("Annots", widgets);
    }
    Ok(tree.plant(doc))
}
fn said(label: &str, hint: &str) -> String {
    match (label.trim(), hint.trim()) {
        (label, "") => label.into(),
        ("", hint) => hint.into(),
        (label, hint) => format!("{label}: {hint}"),
    }
}
/// What a reader shows when the pointer is over the zone.
fn told(zone: &Zone) -> String {
    let mut out = said(&zone.label, &zone.hint);
    let more = match zone.name.split_once('.') {
        Some((_, "day")) => Some("день, дві цифри".into()),
        Some((_, "month")) => Some("місяць словом".into()),
        Some((_, "year")) if zone.most == 4 => Some("рік, чотири цифри".into()),
        Some((_, "year")) => Some("рік, останні дві цифри".into()),
        _ => match (&zone.option, zone.way, zone.only) {
            (Some(option), ..) => Some(option.clone()),
            (_, Way::Cells, Only::Digits) => Some(format!("лише цифри, до {}", zone.count)),
            (_, Way::Cells, _) => Some(format!("до {} знаків", zone.count)),
            (_, _, Only::Digits) => Some("лише цифри".into()),
            _ => None,
        },
    };
    if let Some(more) = more {
        if !out.is_empty() {
            out.push_str(". ");
        }
        out.push_str(&more);
    }
    match out.is_empty() {
        true => zone.name.clone(),
        false => out,
    }
}
