//! Reads the zones of a PDF form, and writes into them by hand.
//!
//! A blank made here tells how to write in each of its zones. Of any other form the size of the
//! fields and what PDF itself says of them has to do. A zone for a signature or a stamp is
//! never written in: that is for a person to do.
use crate::{
    font,
    form::{is_color, Align, Only, TOOLS},
    layout::{Way, Zone, OVER, POINT},
    pdf::{typed, KEY},
};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use rukopys_kernel::{arguments, files, Command, Effect, Module, Outcome, State};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::{Path, PathBuf},
    sync::Arc,
};
use suviy_live::{hands::Hands, Options, Shape};

const LARGEST: u64 = 64 << 20;
const DEEPEST: usize = 16;
const REQUIRED: i64 = 1 << 1;
const MANY_LINES: i64 = 1 << 12;
const PASSWORD: i64 = 1 << 13;
const RADIO: i64 = 1 << 15;
const PUSH: i64 = 1 << 16;
const COMB: i64 = 1 << 24;
const MONTHS: [&str; 12] = [
    "січня",
    "лютого",
    "березня",
    "квітня",
    "травня",
    "червня",
    "липня",
    "серпня",
    "вересня",
    "жовтня",
    "листопада",
    "грудня",
];

pub struct Fill {
    hands: Arc<Hands>,
}
impl Fill {
    pub fn new(hands: Arc<Hands>) -> Self {
        Self { hands }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    path: PathBuf,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wish {
    path: PathBuf,
    to: PathBuf,
    #[serde(default)]
    values: Map<String, Value>,
    #[serde(default)]
    replace: bool,
    hand: Option<String>,
    tool: Option<String>,
    color: Option<String>,
    #[serde(default = "life")]
    life: f32,
    #[serde(default = "speed")]
    speed: f32,
    #[serde(default = "seed")]
    seed: u32,
}
fn life() -> f32 {
    0.5
}
fn speed() -> f32 {
    0.2
}
fn seed() -> u32 {
    1
}
impl Module for Fill {
    fn name(&self) -> &'static str {
        "fill"
    }
    fn commands(&self) -> Vec<Command> {
        let hands: Vec<_> = self.hands.list().map(|h| h.0.to_owned()).collect();
        let tools = TOOLS.map(|t| t.0);
        let path = |about: &str| json!({"type": "string", "description": about});
        vec![
            Command {
                name: "fill_read",
                about: "The zones of a PDF form: their names, labels, hints, what is in them already, whether they are required, and how to write there. Works with any PDF that has form fields; blanks made by Blank say more.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["path"], "properties": {"path": path("A full path of a PDF")}}),
                effect: Effect::Read,
            },
            Command {
                name: "fill_write",
                about: "Writes values by hand into the zones of a PDF form and saves the result as another PDF. Values that somebody typed into the form already are written by hand too. Nothing is saved if a text does not fit. Zones without a value stay fields. Signatures and stamps are left to a person.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["path", "to"], "properties": {
                    "path": path("A full path of the PDF form"),
                    "to": path("A full path for the filled PDF"),
                    "values": {"type": "object", "description": "By the name of the zone: a text; true or false for a tick; for a choice one of its options; for a date made by Blank also YYYY-MM-DD under the name of the whole date", "additionalProperties": {"type": ["string", "boolean"]}},
                    "replace": {"type": "boolean", "default": false, "description": "Write over a file that is there"},
                    "hand": {"type": "string", "enum": hands, "description": "Instead of the one the blank asks for"},
                    "tool": {"type": "string", "enum": tools, "description": "Instead of the one the blank asks for"},
                    "color": {"type": "string", "description": "#rrggbb instead of the colour the blank asks for"},
                    "life": {"type": "number", "minimum": 0, "maximum": 1, "default": 0.5, "description": "How far the writing strays from a ruler"},
                    "speed": {"type": "number", "minimum": 0, "maximum": 1, "default": 0.2, "description": "From a careful hand to a hurried one"},
                    "seed": {"type": "integer", "minimum": 0, "maximum": u32::MAX, "default": 1, "description": "Another number writes the same in other strokes"}}}),
                effect: Effect::Outside,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, _: &mut State) -> Result<Outcome, String> {
        if command == "fill_read" {
            let Read { path } = arguments(args)?;
            return Ok(Outcome::Later(Box::new(move || {
                Ok(open(&path)?.told().into())
            })));
        }
        let wish: Wish = arguments(args)?;
        files::ends(&wish.to, &["pdf"])?;
        if wish.hand.as_ref().is_some_and(|h| !self.hands.has(h)) {
            return Err("there is no such hand".into());
        }
        if wish
            .tool
            .as_ref()
            .is_some_and(|t| !TOOLS.iter().any(|k| k.0 == t))
        {
            return Err("there is no such tool".into());
        }
        if wish.color.as_ref().is_some_and(|c| !is_color(c)) {
            return Err("color must look like #1f2a5a".into());
        }
        let share = 0. ..=1.;
        if !share.contains(&wish.life) || !share.contains(&wish.speed) {
            return Err("life and speed go from 0 to 1".into());
        }
        if !wish.replace && wish.to.symlink_metadata().is_ok() {
            files::write(&wish.to, &[], false)?;
        }
        let hands = self.hands.clone();
        Ok(Outcome::Later(Box::new(move || {
            let (data, told) = open(&wish.path)?.write(&hands, &wish)?;
            files::write(&wish.to, &data, wish.replace)?;
            Ok(told.into())
        })))
    }
}

/// A place of a field on a page.
struct Widget {
    id: ObjectId,
    page: usize,
    zone: Zone,
    /// The name of its ticked state.
    on: Option<Vec<u8>>,
    /// Apple's programs keep the state here, and not where the standard has it.
    ticked: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Text,
    Tick,
    Choice,
    Sign,
    /// A list or a button that is nothing to write in.
    Other,
}
struct Field {
    id: ObjectId,
    name: String,
    sort: Sort,
    value: Value,
    widgets: Vec<Widget>,
    /// The boxes are printed on the page, so a tick can take the place of the field.
    ours: bool,
}
struct Paper {
    doc: Document,
    pages: Vec<(ObjectId, [f32; 4])>,
    fields: Vec<Field>,
}
fn said(object: &Object) -> String {
    let bytes = match object {
        Object::String(bytes, _) | Object::Name(bytes) => bytes.as_slice(),
        _ => return String::new(),
    };
    match bytes {
        [0xfe, 0xff, rest @ ..] => {
            let units = rest
                .chunks_exact(2)
                .map(|u| u16::from_be_bytes([u[0], u[1]]));
            String::from_utf16_lossy(&units.collect::<Vec<_>>())
        }
        [0xff, 0xfe, rest @ ..] => {
            let units = rest
                .chunks_exact(2)
                .map(|u| u16::from_le_bytes([u[0], u[1]]));
            String::from_utf16_lossy(&units.collect::<Vec<_>>())
        }
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}
fn rect(doc: &Document, object: &Object) -> Option<[f32; 4]> {
    let list = doc.dereference(object).ok()?.1.as_array().ok()?;
    let mut all = [0.; 4];
    for (to, from) in all.iter_mut().zip(list) {
        *to = doc.dereference(from).ok()?.1.as_float().ok()?;
    }
    let [a, b, c, d] = all;
    let sound = list.len() == 4 && all.iter().all(|v| v.is_finite());
    sound.then(|| [a.min(c), b.min(d), a.max(c), b.max(d)])
}
/// What a page has itself or from the tree over it.
fn inherited<'a>(doc: &'a Document, page: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut at = doc.get_dictionary(page).ok()?;
    for _ in 0..DEEPEST {
        if let Ok(found) = at.get_deref(key, doc) {
            return Some(found);
        }
        at = at.get_deref(b"Parent", doc).ok()?.as_dict().ok()?;
    }
    None
}
fn open(path: &Path) -> Result<Paper, String> {
    let wrong = |e: std::io::Error| format!("{}: {e}", path.display());
    if std::fs::metadata(path).map_err(wrong)?.len() > LARGEST {
        return Err("the file is too large".into());
    }
    let data = std::fs::read(path).map_err(wrong)?;
    let doc = Document::load_mem(&data).map_err(|e| format!("this PDF cannot be read: {e}"))?;
    if doc.is_encrypted() || doc.was_encrypted() {
        return Err("the PDF is protected: save it without a password first".into());
    }
    let mut pages = Vec::new();
    for id in doc.get_pages().into_values() {
        let turned = inherited(&doc, id, b"Rotate").and_then(|r| r.as_i64().ok());
        if turned.unwrap_or(0) % 360 != 0 {
            return Err("a page of this PDF is turned: save it upright first".into());
        }
        let size = inherited(&doc, id, b"MediaBox").and_then(|b| rect(&doc, b));
        pages.push((id, size.ok_or("a page of this PDF has no size")?));
    }
    let form = doc
        .catalog()
        .ok()
        .and_then(|c| c.get_deref(b"AcroForm", &doc).ok());
    let Some(form) = form.and_then(|f| f.as_dict().ok()) else {
        return Err("this PDF has no fields to fill in".into());
    };
    if form.has(b"XFA") {
        return Err("this is an XFA form, which only Adobe's programs can fill in".into());
    }
    let mut places = BTreeMap::new();
    for (i, (id, _)) in pages.iter().enumerate() {
        let page = doc.get_dictionary(*id).map_err(|e| e.to_string())?;
        let list = page.get_deref(b"Annots", &doc).and_then(Object::as_array);
        for widget in list.into_iter().flatten() {
            if let Ok(widget) = widget.as_reference() {
                places.insert(widget, i);
            }
        }
    }
    let roots = form.get_deref(b"Fields", &doc).and_then(Object::as_array);
    let roots: Vec<_> = roots
        .into_iter()
        .flatten()
        .filter_map(|f| f.as_reference().ok())
        .collect();
    let mut fields = Vec::new();
    let mut walk = Walk {
        doc: &doc,
        pages: &pages,
        places: &places,
        seen: BTreeSet::new(),
        fields: &mut fields,
    };
    for root in roots {
        walk.go(root, "", &Dictionary::new(), 0)?;
    }
    if fields.is_empty() {
        return Err("this PDF has no fields to fill in".into());
    }
    Ok(Paper { doc, pages, fields })
}
struct Walk<'a> {
    doc: &'a Document,
    pages: &'a [(ObjectId, [f32; 4])],
    places: &'a BTreeMap<ObjectId, usize>,
    seen: BTreeSet<ObjectId>,
    fields: &'a mut Vec<Field>,
}
impl Walk<'_> {
    /// `above` is what fields hand down to those under them.
    fn go(
        &mut self,
        id: ObjectId,
        name: &str,
        above: &Dictionary,
        deep: usize,
    ) -> Result<(), String> {
        if deep > DEEPEST || !self.seen.insert(id) {
            return Err("the fields of this PDF are tangled".into());
        }
        let Ok(own) = self.doc.get_dictionary(id) else {
            return Ok(());
        };
        let name = match own.get_deref(b"T", self.doc).map(said) {
            Ok(part) if name.is_empty() => part,
            Ok(part) => format!("{name}.{part}"),
            Err(_) => name.into(),
        };
        let mut all = above.clone();
        for key in [&b"FT"[..], b"Ff", b"V", b"DA", b"Q", b"MaxLen", b"TU"] {
            if let Ok(value) = own.get_deref(key, self.doc) {
                all.set(key, value.clone());
            }
        }
        let kids = own.get_deref(b"Kids", self.doc).and_then(Object::as_array);
        let kids: Vec<_> = kids
            .into_iter()
            .flatten()
            .filter_map(|k| k.as_reference().ok())
            .collect();
        let named = |k: &ObjectId| self.doc.get_dictionary(*k).is_ok_and(|d| d.has(b"T"));
        if kids.iter().any(named) {
            for kid in kids {
                self.go(kid, &name, &all, deep + 1)?;
            }
            return Ok(());
        }
        let widgets = if kids.is_empty() { vec![id] } else { kids };
        self.field(id, name, &all, &widgets);
        Ok(())
    }
    fn field(&mut self, id: ObjectId, name: String, all: &Dictionary, widgets: &[ObjectId]) {
        let flags = all.get(b"Ff").and_then(Object::as_i64).unwrap_or(0);
        let sort = match all.get(b"FT").and_then(Object::as_name).unwrap_or(b"") {
            b"Tx" if flags & PASSWORD == 0 => Sort::Text,
            b"Btn" if flags & PUSH != 0 => Sort::Other,
            b"Btn" if flags & RADIO != 0 || widgets.len() > 1 => Sort::Choice,
            b"Btn" => Sort::Tick,
            b"Sig" => Sort::Sign,
            _ => Sort::Other,
        };
        let mut ours = true;
        let mut found = Vec::new();
        for &widget in widgets {
            let Some(&page) = self.places.get(&widget) else {
                continue;
            };
            let Ok(own) = self.doc.get_dictionary(widget) else {
                continue;
            };
            let place = own.get(b"Rect").ok().and_then(|r| rect(self.doc, r));
            let Some([x, y, to_x, to_y]) = place.filter(|[x, y, a, b]| a - x > 1. && b - y > 1.)
            else {
                continue;
            };
            let [left, _, _, top] = self.pages[page].1;
            let place = [x - left, top - to_y, to_x - x, to_y - y].map(|v| v * POINT);
            let on = || {
                let looks = own.get_deref(b"AP", self.doc).ok()?.as_dict().ok()?;
                let states = looks.get_deref(b"N", self.doc).ok()?.as_dict().ok()?;
                states.iter().map(|s| s.0.clone()).find(|s| s != b"Off")
            };
            let on = on();
            let told = own.get_deref(KEY, self.doc).ok().map(said);
            let told = told
                .and_then(|t| serde_json::from_str::<Zone>(&t).ok())
                .filter(sound);
            ours &= told.is_some();
            let zone = match told {
                // It may have been moved since.
                Some(zone) => Zone {
                    rect: place,
                    ..zone
                },
                None => guess(&name, sort, all, flags, place, on.as_deref()),
            };
            found.push(Widget {
                id: widget,
                page,
                zone,
                on,
                ticked: own.get_deref(b"V", self.doc).is_ok_and(ticked),
            });
        }
        if found.is_empty() {
            return;
        }
        let value = all.get(b"V").unwrap_or(&Object::Null);
        let value = match sort {
            Sort::Text => {
                // Apple's programs may keep it in one of its places.
                let own = found.iter().find_map(|w| {
                    let own = self.doc.get_dictionary(w.id).ok()?;
                    let text = own.get_deref(b"V", self.doc).ok().map(said)?;
                    (!text.is_empty()).then_some(text)
                });
                let text = Some(said(value)).filter(|t| !t.is_empty()).or(own);
                text.map_or(Value::Null, Value::from)
            }
            Sort::Tick => ticked(value).into(),
            Sort::Choice => {
                let state = value.as_name().ok();
                let of = found
                    .iter()
                    .find(|w| w.ticked || w.on.as_deref() == state && state.is_some());
                of.map_or(Value::Null, |w| w.zone.option.clone().into())
            }
            _ => Value::Null,
        };
        self.fields.push(Field {
            id,
            name,
            sort,
            value,
            widgets: found,
            ours,
        });
    }
}
/// Whether the state of a button, a name or a string, is another than `Off`.
fn ticked(value: &Object) -> bool {
    !matches!(said(value).as_str(), "" | "Off")
}
/// Whether a zone from a file by a stranger can be written in.
fn sound(zone: &Zone) -> bool {
    (0.5..=50.).contains(&zone.letter)
        && (1. ..=100.).contains(&zone.line)
        && zone.count > 0
        && (zone.color.is_empty() || is_color(&zone.color))
        && TOOLS.iter().any(|t| t.0 == zone.tool)
}
/// How to write in a field that does not say so.
fn guess(
    name: &str,
    sort: Sort,
    all: &Dictionary,
    flags: i64,
    rect: [f32; 4],
    on: Option<&[u8]>,
) -> Zone {
    let high = rect[3];
    let most = all.get(b"MaxLen").and_then(Object::as_i64).unwrap_or(0);
    let many = flags & MANY_LINES != 0 && high > 9.;
    let cells = flags & COMB != 0 && (1..=100).contains(&most);
    let letter = (high * 0.36).clamp(0.8, 2.3);
    let line = if many { (letter * 3.).min(high) } else { high };
    let label = all.get(b"TU").map(said).unwrap_or_default();
    Zone {
        name: name.into(),
        block: name.into(),
        label: if label.is_empty() { name.into() } else { label },
        hint: String::new(),
        way: match sort {
            Sort::Tick | Sort::Choice => Way::Tick,
            Sort::Sign => Way::Sign,
            _ if cells => Way::Cells,
            _ => Way::Lines,
        },
        rect,
        required: flags & REQUIRED != 0,
        only: Only::Any,
        count: match (cells, many) {
            (true, _) => most as u8,
            (_, true) => (high / line).floor().clamp(1., 200.) as u8,
            _ => 1,
        },
        most: most.clamp(0, 255) as u8,
        printed: false,
        letter,
        line: line.max(1.),
        align: match all.get(b"Q").and_then(Object::as_i64) {
            Ok(1) => Align::Center,
            Ok(2) => Align::End,
            _ => Align::Start,
        },
        option: on
            .filter(|_| sort == Sort::Choice)
            .map(|on| said(&Object::Name(on.to_vec()))),
        hand: "cursive".into(),
        tool: "pen".into(),
        color: String::new(),
    }
}
/// The ink of a pen when it is drawn plainly.
fn ink(tool: &str, color: &str) -> [f32; 3] {
    let part = |i: usize| u8::from_str_radix(color.get(i..i + 2)?, 16).ok();
    let own = part(1)
        .zip(part(3))
        .zip(part(5))
        .map(|((r, g), b)| [r, g, b]);
    let base = own.unwrap_or(match tool {
        "pen" => [40, 58, 150],
        "gel" => [26, 30, 78],
        "ballpoint" => [38, 58, 150],
        _ => [54, 54, 60],
    });
    let cover = match tool {
        "pencil_2h" => 0.55,
        "pencil_hb" => 0.68,
        "pencil_2b" => 0.8,
        "pencil_6b" => 0.9,
        _ => 1.,
    };
    base.map(|v| 1. - cover * (1. - f32::from(v) / 255.))
}
struct Writer<'a> {
    hands: &'a Hands,
    wish: &'a Wish,
    missing: BTreeSet<char>,
}
impl Writer<'_> {
    /// The ink of a text in a zone, in millimetres from its left top corner. None if the text
    /// does not fit.
    fn write(&mut self, zone: &Zone, text: &str, seed: u32) -> Result<Option<Vec<Shape>>, String> {
        let wish = self.wish;
        if zone.way == Way::Underline {
            return Ok(Some(vec![underline(zone.rect, seed)]));
        }
        let hand = wish.hand.as_ref().unwrap_or(&zone.hand);
        let tool = wish.tool.as_ref().unwrap_or(&zone.tool);
        let [_, _, width, height] = zone.rect;
        let count = f32::from(zone.count);
        let tick = zone.way == Way::Tick;
        let letter = if tick { height * 0.62 } else { zone.letter };
        let size = letter / self.hands.x_height(hand);
        let mut how = json!({
            "size": size, "tool": tool, "seed": seed, "life": wish.life, "speed": wish.speed,
        });
        match zone.way {
            Way::Tick => how["life"] = 0.into(),
            Way::Cells => how["cell"] = (width / count).into(),
            _ => {
                let align = match zone.align {
                    Align::Start => "start",
                    Align::Center => "center",
                    Align::End => "end",
                };
                how["align"] = align.into();
                how["width"] = width.into();
                how["line"] = zone.line.into();
                how["fit"] = true.into();
                // So many rows, whatever the size of the letters is.
                how["height"] = ((count - 1.) * zone.line + zone.line.max(size) + 0.1).into();
            }
        }
        let options: Options = serde_json::from_value(how).map_err(|e| e.to_string())?;
        let mut live = self.hands.writer(hand, options)?;
        live.set_text(text);
        let page = live.page();
        self.missing.extend(page.missing.chars());
        let over = page.rows.len() > usize::from(zone.count)
            || page.rows.iter().any(|r| r.width > width * 1.02);
        if !tick && (page.rest.is_some() || zone.way == Way::Lines && over) {
            return Ok(None);
        }
        let Some(first) = page.rows.first().map(|r| r.baseline) else {
            return Ok(Some(Vec::new()));
        };
        let mut shapes = page.shapes(|_| 1.);
        let [x, y] = match zone.way {
            Way::Tick => {
                // In the middle of its box, whatever the hand makes of it.
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                let mut take = |[x, y]: [f32; 2]| {
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                };
                for shape in &shapes {
                    match shape {
                        Shape::Ribbon(points) => points.iter().for_each(|&p| take(p)),
                        Shape::Dot(at, _) => take(*at),
                    }
                }
                [(width - b[0] - b[2]) / 2., (height - b[1] - b[3]) / 2.]
            }
            Way::Cells => [0., height / 2. + letter * 0.75 - first],
            // The field of a single line may be lower than the line.
            _ if zone.count == 1 => [0., height - OVER - first],
            _ => [0., zone.line - OVER - first],
        };
        for shape in &mut shapes {
            let points = match shape {
                Shape::Ribbon(points) => points.as_mut_slice(),
                Shape::Dot(at, _) => std::slice::from_mut(at),
            };
            for p in points {
                p[0] += x;
                p[1] += y;
            }
        }
        Ok(Some(shapes))
    }
}
/// A line drawn under printed words without a ruler.
fn underline([_, _, width, height]: [f32; 4], seed: u32) -> Shape {
    let part = |n: u32| (seed.rotate_right(n * 8) & 255) as f32 / 255. - 0.5;
    let (slope, bend, from, to) = (part(0) * 0.35, part(1) * 0.3, part(2), part(3));
    let (left, right) = (from * 0.8 - 0.2, width + to * 0.8 + 0.2);
    let edge = |i: u8, side: f32| {
        let t = f32::from(i) / 16.;
        let y = height - 0.5 + slope * (t - 0.5) + bend * 4. * t * (1. - t);
        // The pen sets down and leaves lightly.
        let thick = 0.16 * (0.5 + (t * 8.).min((1. - t) * 8.).min(1.) * 0.5);
        [left + (right - left) * t, y + side * thick]
    };
    let there = (0..=16).map(|i| edge(i, -1.));
    Shape::Ribbon(there.chain((0..=16).rev().map(|i| edge(i, 1.))).collect())
}
/// Type as outlines, so that the PDF needs no typeface for it.
fn type_out(out: &mut String, text: &str, at: [f32; 2], size: f32) {
    use tiny_skia::PathSegment as S;
    let mut path = tiny_skia::PathBuilder::new();
    font::draw(&mut path, text, at, size, false);
    let mut from = [0.; 2];
    for segment in path.finish().iter().flat_map(|p| p.segments()) {
        let _ = match segment {
            S::MoveTo(p) => writeln!(out, "{:.3} {:.3} m", p.x, p.y),
            S::LineTo(p) => writeln!(out, "{:.3} {:.3} l", p.x, p.y),
            S::QuadTo(c, p) => {
                let near = |a: f32, c: f32| a + (c - a) * 2. / 3.;
                let (a, b) = (near(from[0], c.x), near(from[1], c.y));
                let (d, e) = (near(p.x, c.x), near(p.y, c.y));
                writeln!(out, "{a:.3} {b:.3} {d:.3} {e:.3} {:.3} {:.3} c", p.x, p.y)
            }
            S::CubicTo(c, d, p) => writeln!(
                out,
                "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c",
                c.x, c.y, d.x, d.y, p.x, p.y
            ),
            S::Close => writeln!(out, "h"),
        };
        if let S::MoveTo(p) | S::LineTo(p) | S::QuadTo(_, p) | S::CubicTo(_, _, p) = segment {
            from = [p.x, p.y];
        }
    }
}
fn outline(out: &mut String, shapes: &[Shape]) {
    for shape in shapes {
        match shape {
            Shape::Ribbon(points) => {
                for (i, [x, y]) in points.iter().enumerate() {
                    let _ = write!(out, "{x:.3} {y:.3} {} ", if i == 0 { 'm' } else { 'l' });
                }
                out.push_str("h\n");
            }
            Shape::Dot([x, y], r) => {
                // The same way round as the ribbons, or they would cut holes in each other.
                let (l, t, k) = (x - r, y - r, 0.5523 * r);
                let (right, foot) = (x + r, y + r);
                let _ = writeln!(
                    out,
                    "{l:.3} {y:.3} m {l:.3} {:.3} {:.3} {foot:.3} {x:.3} {foot:.3} c {:.3} {foot:.3} {right:.3} {:.3} {right:.3} {y:.3} c {right:.3} {:.3} {:.3} {t:.3} {x:.3} {t:.3} c {:.3} {t:.3} {l:.3} {:.3} {l:.3} {y:.3} c h",
                    y + k, x - k, x + k, y + k, y - k, x + k, x - k, y - k
                );
            }
        }
    }
}
impl Paper {
    fn told(&self) -> Value {
        let fields = self.fields.iter().map(|f| {
            let first = &f.widgets[0];
            let zone = &first.zone;
            let kind = match f.sort {
                Sort::Text => "text",
                Sort::Tick => "tick",
                Sort::Choice => "choice",
                Sort::Sign => "signature",
                Sort::Other => "other",
            };
            let mut told = json!({
                "name": f.name, "kind": kind, "label": zone.label, "hint": zone.hint,
                "required": f.widgets.iter().any(|w| w.zone.required), "value": f.value,
                "page": first.page + 1, "rect": zone.rect.map(|v| (v * 100.).round() / 100.),
                "ours": f.ours,
            });
            match f.sort {
                Sort::Text => {
                    told["write"] = json!({"way": zone.way, "count": zone.count, "only": zone.only,
                        "letter": zone.letter, "line": zone.line, "printed": zone.printed, "align": zone.align,
                        "hand": zone.hand, "tool": zone.tool, "color": zone.color});
                }
                Sort::Choice => {
                    told["options"] = f.widgets.iter().map(|w| json!(w.zone.option)).collect();
                }
                _ => {}
            }
            told
        });
        let title = self
            .doc
            .trailer
            .get_deref(b"Info", &self.doc)
            .and_then(Object::as_dict);
        let title = title
            .and_then(|i| i.get_deref(b"Title", &self.doc))
            .map(said);
        json!({"title": title.unwrap_or_default(), "pages": self.pages.len(), "zones": fields.collect::<Vec<_>>()})
    }
    /// What goes into each field: what is asked, or else what it holds already.
    fn values(&self, asked: &Map<String, Value>) -> Result<BTreeMap<usize, Value>, String> {
        let mut values: BTreeMap<usize, Value> = BTreeMap::new();
        for (i, f) in self.fields.iter().enumerate() {
            if !matches!(f.value, Value::Null | Value::Bool(false)) {
                values.insert(i, f.value.clone());
            }
        }
        let at = |name: &str| self.fields.iter().position(|f| f.name == name);
        for (name, value) in asked {
            if let Some(i) = at(name) {
                values.insert(i, value.clone());
                continue;
            }
            let parts = ["day", "month", "year"].map(|p| at(&format!("{name}.{p}")));
            let [Some(day), Some(month), Some(year)] = parts else {
                return Err(format!("there is no zone {name}: see fill_read"));
            };
            let parts: Vec<_> = value.as_str().unwrap_or("").split('-').collect();
            let number =
                |s: &str, most: usize| s.parse::<usize>().ok().filter(|n| (1..=most).contains(n));
            let date = match parts[..] {
                [y, m, d] if y.len() == 4 && number(y, 9999).is_some() => {
                    number(m, 12).zip(number(d, 31)).map(|(m, d)| (y, m, d))
                }
                _ => None,
            };
            let (y, m, d) = date.ok_or_else(|| format!("{name}: a date looks like 2027-01-31"))?;
            values.insert(day, format!("{d:02}").into());
            values.insert(month, MONTHS[m - 1].into());
            let whole = self.fields[year].widgets[0].zone.most == 4;
            if !whole && !y.starts_with("20") {
                return Err(format!("{name}: this blank has 20 printed before the year"));
            }
            values.insert(year, if whole { y } else { &y[2..] }.into());
        }
        Ok(values)
    }
    fn write(mut self, hands: &Hands, wish: &Wish) -> Result<(Vec<u8>, Value), String> {
        for f in &self.fields {
            let signed = self.doc.get_dictionary(f.id).is_ok_and(|d| d.has(b"V"));
            if f.sort == Sort::Sign && signed {
                return Err("the PDF is signed, and any change would break the signature".into());
            }
        }
        let values = self.values(&wish.values)?;
        let mut writer = Writer {
            hands,
            wish,
            missing: BTreeSet::new(),
        };
        let (mut wrong, mut written) = (Vec::new(), Vec::new());
        let mut inks = vec![String::new(); self.pages.len()];
        let mut gone = BTreeSet::new();
        let mut set: Vec<(usize, Option<usize>)> = Vec::new();
        let mut clear = Vec::new();
        for (&i, value) in &values {
            let f = &self.fields[i];
            let name = &f.name;
            // Which of its places to write in, and what.
            let (places, text) = match (f.sort, value) {
                (Sort::Text, Value::String(text)) => {
                    let text = text.replace("\r\n", "\n").replace('\r', "\n");
                    let text = text.trim_end().to_owned();
                    if text.is_empty() {
                        clear.push(i);
                        continue;
                    }
                    (f.widgets.iter().collect::<Vec<_>>(), text)
                }
                (Sort::Tick, Value::Bool(on)) => {
                    if !f.ours {
                        set.push((i, on.then_some(0)));
                        written.push(name.clone());
                        continue;
                    }
                    if !on {
                        clear.push(i);
                        continue;
                    }
                    (f.widgets.iter().collect(), "х".to_owned())
                }
                (Sort::Choice, Value::String(option)) if option.is_empty() => {
                    clear.push(i);
                    continue;
                }
                (Sort::Choice, Value::String(option)) => {
                    let at = f
                        .widgets
                        .iter()
                        .position(|w| w.zone.option.as_ref() == Some(option));
                    let Some(at) = at else {
                        let all: Vec<_> = f
                            .widgets
                            .iter()
                            .filter_map(|w| w.zone.option.as_deref())
                            .collect();
                        wrong.push(format!("{name}: choose one of {}", all.join(", ")));
                        continue;
                    };
                    if !f.ours {
                        set.push((i, Some(at)));
                        written.push(name.clone());
                        continue;
                    }
                    (vec![&f.widgets[at]], "х".to_owned())
                }
                (Sort::Sign, _) => {
                    wrong.push(format!("{name} is for a person to sign"));
                    continue;
                }
                (Sort::Other, _) => {
                    wrong.push(format!("{name} is not a zone to write in"));
                    continue;
                }
                (Sort::Text, _) => {
                    wrong.push(format!("{name} takes a text"));
                    continue;
                }
                (Sort::Tick, _) => {
                    wrong.push(format!("{name} takes true or false"));
                    continue;
                }
                (Sort::Choice, _) => {
                    wrong.push(format!("{name} takes one of its options"));
                    continue;
                }
            };
            for (n, widget) in places.into_iter().enumerate() {
                let zone = &widget.zone;
                if zone.only == Only::Digits && !text.chars().all(|c| c.is_ascii_digit()) {
                    wrong.push(format!("{name} takes digits only"));
                    break;
                }
                let count = text.chars().count();
                if zone.way == Way::Cells && (count > zone.count.into() || text.contains('\n')) {
                    wrong.push(format!(
                        "{name}: {count} characters for {} boxes",
                        zone.count
                    ));
                    break;
                }
                if zone.most > 0 && count > zone.most.into() {
                    wrong.push(format!(
                        "{name}: {count} characters, and {} are the most",
                        zone.most
                    ));
                    break;
                }
                if zone.printed {
                    if let Some(sign) = text.chars().find(|&c| !font::has(c)) {
                        wrong.push(format!("{name}: the typeface has no {sign:?}"));
                        break;
                    }
                    let Ok([words]) = typed(zone, &text) else {
                        wrong.push(format!("{name}: the text does not fit in its zone"));
                        break;
                    };
                    let (_, [left, _, _, top]) = self.pages[widget.page];
                    let scale = 1. / POINT;
                    let out = &mut inks[widget.page];
                    let _ = writeln!(
                        out,
                        "q {scale} 0 0 {} {left} {top} cm 0.1 0.1 0.12 rg",
                        -scale
                    );
                    type_out(out, &words.text, words.at, words.size);
                    out.push_str("f Q\n");
                    continue;
                }
                // Each zone has strokes of its own, and a change in one leaves the others.
                let own = zone.name.bytes().fold(wish.seed ^ n as u32, |h, b| {
                    (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
                });
                let Some(shapes) = writer.write(zone, &text, own)? else {
                    wrong.push(format!("{name}: the text does not fit in its zone"));
                    break;
                };
                let (_, [left, _, _, top]) = self.pages[widget.page];
                let [x, y, ..] = zone.rect;
                let scale = 1. / POINT;
                let tool = wish.tool.as_ref().unwrap_or(&zone.tool);
                let [r, g, b] = ink(tool, wish.color.as_ref().unwrap_or(&zone.color));
                let out = &mut inks[widget.page];
                let _ = writeln!(
                    out,
                    "q {scale} 0 0 {} {} {} cm {r:.3} {g:.3} {b:.3} rg",
                    -scale,
                    left + x * scale,
                    top - y * scale
                );
                outline(out, &shapes);
                out.push_str("f Q\n");
            }
            gone.insert(f.id);
            gone.extend(f.widgets.iter().map(|w| w.id));
            written.push(name.clone());
        }
        if !wrong.is_empty() {
            return Err(format!("nothing is written. {}", wrong.join("; ")));
        }
        let left: Vec<_> = self
            .fields
            .iter()
            .filter(|f| !written.contains(&f.name) && f.widgets.iter().any(|w| w.zone.required))
            .map(|f| f.name.clone())
            .collect();
        for (i, on) in set {
            self.tick(i, on)?;
        }
        for i in clear {
            self.clear(i)?;
        }
        self.put(&inks)?;
        self.remove(&gone)?;
        let mut data = Vec::new();
        self.doc.save_to(&mut data).map_err(|e| e.to_string())?;
        let missing: String = writer.missing.into_iter().collect();
        let told = json!({"path": wish.to, "written": written, "required_left": left, "missing_letters": missing, "bytes": data.len()});
        Ok((data, told))
    }
    /// Ticks a box of a form that draws it itself.
    fn tick(&mut self, field: usize, on: Option<usize>) -> Result<(), String> {
        let f = &self.fields[field];
        let state = on
            .and_then(|at| f.widgets[at].on.clone())
            .unwrap_or_else(|| b"Off".to_vec());
        for (i, w) in f.widgets.iter().enumerate() {
            let own = if Some(i) == on {
                state.clone()
            } else {
                b"Off".to_vec()
            };
            let widget = self
                .doc
                .get_dictionary_mut(w.id)
                .map_err(|e| e.to_string())?;
            widget.set("AS", Object::Name(own));
        }
        let whole = self
            .doc
            .get_dictionary_mut(f.id)
            .map_err(|e| e.to_string())?;
        whole.set("V", Object::Name(state));
        Ok(())
    }
    /// Empties a field that has something in it.
    fn clear(&mut self, field: usize) -> Result<(), String> {
        let f = &self.fields[field];
        if matches!(f.value, Value::Null | Value::Bool(false)) {
            return Ok(());
        }
        if f.sort != Sort::Text && !f.ours {
            return self.tick(field, None);
        }
        let text = f.sort == Sort::Text;
        let lone = f.sort == Sort::Tick;
        let widgets: Vec<_> = f
            .widgets
            .iter()
            .map(|w| (w.id, [2, 3].map(|i| w.zone.rect[i] / POINT), w.zone.way))
            .collect();
        for id in widgets.iter().map(|w| w.0).chain([f.id]) {
            let part = self.doc.get_dictionary_mut(id).map_err(|e| e.to_string())?;
            part.remove(b"V");
            if text {
                part.remove(b"AP");
            }
        }
        for (i, (id, size, way)) in widgets.into_iter().enumerate().filter(|_| !text) {
            // The looks may have been replaced by those of another program.
            let looks = crate::pdf::looks(&mut self.doc, size, way, (!lone).then_some(i));
            let widget = self.doc.get_dictionary_mut(id).map_err(|e| e.to_string())?;
            widget.set("AP", looks);
            widget.set("AS", "Off");
        }
        Ok(())
    }
    /// Adds the ink over what is on each page.
    fn put(&mut self, inks: &[String]) -> Result<(), String> {
        for (ink, (page, _)) in inks.iter().zip(self.pages.clone()) {
            if ink.is_empty() {
                continue;
            }
            // The page may leave its own scale behind.
            let before = self
                .doc
                .add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
            let mut after = Stream::new(Dictionary::new(), format!("\nQ\n{ink}").into_bytes());
            let _ = after.compress();
            let after = self.doc.add_object(after);
            let mut all: Vec<Object> = vec![before.into()];
            all.extend(
                self.doc
                    .get_page_contents(page)
                    .into_iter()
                    .map(Object::from),
            );
            all.push(after.into());
            let page = self
                .doc
                .get_dictionary_mut(page)
                .map_err(|e| e.to_string())?;
            page.set("Contents", all);
        }
        Ok(())
    }
    /// Takes written fields out of the form, so that nobody types over the ink.
    fn remove(&mut self, gone: &BTreeSet<ObjectId>) -> Result<(), String> {
        let wrong = |e: lopdf::Error| e.to_string();
        let stays = |o: &Object| o.as_reference().map_or(true, |id| !gone.contains(&id));
        for (page, _) in self.pages.clone() {
            let list = self.doc.get_dictionary(page).map_err(wrong)?;
            let list = list
                .get_deref(b"Annots", &self.doc)
                .and_then(Object::as_array);
            let list: Option<Vec<Object>> = list
                .ok()
                .map(|l| l.iter().filter(|o| stays(o)).cloned().collect());
            if let Some(list) = list {
                self.doc
                    .get_dictionary_mut(page)
                    .map_err(wrong)?
                    .set("Annots", list);
            }
        }
        // Parents that have lost all their kids go too.
        let mut empty = gone.clone();
        let form = self
            .doc
            .catalog()
            .and_then(|c| c.get_deref(b"AcroForm", &self.doc));
        let mut form: Dictionary = form.and_then(Object::as_dict).map_err(wrong)?.clone();
        let roots = form
            .get_deref(b"Fields", &self.doc)
            .and_then(Object::as_array)
            .map_err(wrong)?
            .clone();
        let roots = self.sift(&roots, &mut empty, 0);
        form.set("Fields", roots);
        self.doc.catalog_mut().map_err(wrong)?.set("AcroForm", form);
        self.doc.prune_objects();
        Ok(())
    }
    fn sift(&mut self, list: &[Object], gone: &mut BTreeSet<ObjectId>, deep: usize) -> Vec<Object> {
        let mut kept = Vec::new();
        for object in list {
            let Ok(id) = object.as_reference() else {
                kept.push(object.clone());
                continue;
            };
            if gone.contains(&id) {
                continue;
            }
            let field = self.doc.get_dictionary(id).ok();
            let kids = field.and_then(|f| f.get_deref(b"Kids", &self.doc).ok());
            let kids = kids
                .and_then(|k| k.as_array().ok())
                .filter(|_| deep < DEEPEST)
                .cloned();
            if let Some(kids) = kids {
                let left = self.sift(&kids, gone, deep + 1);
                if left.is_empty() {
                    gone.insert(id);
                    continue;
                }
                if let Ok(field) = self.doc.get_dictionary_mut(id) {
                    field.set("Kids", left);
                }
            }
            kept.push(object.clone());
        }
        kept
    }
}
