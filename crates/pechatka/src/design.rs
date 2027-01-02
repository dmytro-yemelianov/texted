//! The drawing of a stamp: its shape, and the parts on it.
use crate::{draw, font, templates, trace, wheels};
use rukopys_kernel::{
    arguments,
    fields::{choice, field, number, patched, schema, tidy},
    Command, Effect, Module, Outcome, State,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{collections::BTreeSet, path::PathBuf};

const SLICE: &str = "design";
const MOST_PARTS: usize = 80;
const LONGEST: usize = 400;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// An ellipse; a circle if it is as wide as high.
    #[default]
    Round,
    Rect,
    Triangle,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A line along the edge.
    Ring,
    /// The whole face stands up.
    Plate,
    /// Words along the edge.
    Arc,
    #[default]
    Text,
    /// Today, or another day.
    Date,
    /// A number that goes on after each print.
    Number,
    Line,
    Sign,
    Picture,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    Solid,
    Double,
    Dashed,
    Dotted,
    Toothed,
    Wave,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Start,
    #[default]
    Center,
    End,
}
/// Lengths are in millimetres, from the middle of the stamp, with y down.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Part {
    pub id: String,
    pub kind: Kind,
    pub label: String,
    pub font: String,
    /// The height of a capital letter, a sign or a picture.
    pub size: f32,
    /// More between letters.
    pub spacing: f32,
    /// From one row of a text, or of lines, to the next.
    pub leading: f32,
    pub align: Align,
    /// A text that is wider is pressed together; 0 for none.
    pub room: f32,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    /// From the edge of the stamp.
    pub inset: f32,
    /// Where the middle of words along the edge is, in degrees from the top, clockwise.
    pub at: f32,
    /// Words along the edge read from the left at the foot of the stamp.
    pub foot: bool,
    /// How many degrees they take; 0 as many as they need.
    pub spread: f32,
    pub style: Style,
    /// How broad a line is.
    pub width: f32,
    pub length: f32,
    pub rows: u8,
    pub sign: String,
    /// Cut out of what is under it.
    pub cut: bool,
    /// A text is set of single letters.
    pub typeset: bool,
    /// How unevenly letters and wheels stand.
    pub play: f32,
    /// Which letter stands on its head, counted from 1; 0 for none.
    pub flip: u16,
    /// Rails of a row, or the digits beside the ones in use, may touch.
    pub edges: bool,
    /// As 2027-01-02; empty for today.
    pub date: String,
    pub format: String,
    /// The number of the next print, and how many digits it has.
    pub next: u32,
    pub digits: u8,
    /// How much it goes on, after how many prints with the same number, and how many were made.
    pub step: u32,
    pub repeat: u8,
    pub done: u8,
    /// The edges of a picture, one unit high.
    pub outline: Vec<Vec<[f32; 2]>>,
}
impl Default for Part {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: Kind::Text,
            label: String::new(),
            font: "sans_bold".into(),
            size: 2.4,
            spacing: 0.,
            leading: 4.,
            align: Align::Center,
            room: 0.,
            x: 0.,
            y: 0.,
            angle: 0.,
            inset: 0.,
            at: 0.,
            foot: false,
            spread: 0.,
            style: Style::Solid,
            width: 0.5,
            length: 20.,
            rows: 1,
            sign: "star".into(),
            cut: false,
            typeset: false,
            play: 0.4,
            flip: 0,
            edges: true,
            date: String::new(),
            format: "month".into(),
            next: 1,
            digits: 6,
            step: 1,
            repeat: 1,
            done: 0,
            outline: Vec::new(),
        }
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Design {
    pub title: String,
    pub shape: Shape,
    pub width: f32,
    pub height: f32,
    /// How round the corners of a rectangle are.
    pub corner: f32,
    /// From below to above.
    pub parts: Vec<Part>,
}
impl Default for Design {
    fn default() -> Self {
        Self {
            title: String::new(),
            shape: Shape::Round,
            width: 40.,
            height: 40.,
            corner: 1.,
            parts: Vec::new(),
        }
    }
}
impl Design {
    fn check(&self) -> Result<(), String> {
        let within = |name: &str, v: f32, [low, high]: [f32; 2]| match (low..=high).contains(&v) {
            true => Ok(()),
            false => Err(format!("{name} goes from {low} to {high}")),
        };
        within("width", self.width, SIDE)?;
        within("height", self.height, SIDE)?;
        within("corner", self.corner, [0., 20.])?;
        if self.parts.len() > MOST_PARTS {
            return Err(format!("{MOST_PARTS} parts are the most"));
        }
        let mut names = BTreeSet::new();
        for p in &self.parts {
            let id = &p.id;
            let sound = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
            if id.is_empty() || id.len() > 40 || !id.chars().all(sound) {
                return Err(format!(
                    "\"{id}\": an id has up to 40 Latin letters, digits, _ or -"
                ));
            }
            if !names.insert(id) {
                return Err(format!("two parts are called {id}"));
            }
            let of = |e: String| format!("{id}: {e}");
            if p.label.chars().count() > LONGEST {
                return Err(of(format!("{LONGEST} characters are the most")));
            }
            let font =
                font::named(&p.font).ok_or_else(|| of(format!("there is no font {}", p.font)))?;
            wheels::date(&p.date).map_err(of)?;
            if !wheels::FORMATS.iter().any(|f| f.0 == p.format) {
                return Err(of(format!("a date cannot be written as {}", p.format)));
            }
            if !(1..=9).contains(&p.digits) || p.next >= 10u32.pow(p.digits.into()) {
                return Err(of(
                    "a number has up to 9 digits, and next must fit in them".into()
                ));
            }
            if p.step > 1000 || !(1..=12).contains(&p.repeat) || p.done > 12 {
                return Err(of("step goes to 1000, repeat from 1 to 12".into()));
            }
            let words = wheels::words(p) + &p.label;
            if let Some(sign) = words.chars().find(|&c| c != '\n' && !font.has(c)) {
                return Err(of(format!("the typeface has no {sign:?}")));
            }
            if !draw::SIGNS.iter().any(|s| s.0 == p.sign) {
                return Err(of(format!("there is no sign {}", p.sign)));
            }
            let ranges = [
                ("size", p.size, [0.8, 60.]),
                ("spacing", p.spacing, [-1., 5.]),
                ("leading", p.leading, [1., 30.]),
                ("room", p.room, [0., 120.]),
                ("x", p.x, [-70., 70.]),
                ("y", p.y, [-70., 70.]),
                ("angle", p.angle, [-180., 180.]),
                ("inset", p.inset, [0., 40.]),
                ("at", p.at, [-180., 180.]),
                ("spread", p.spread, [0., 350.]),
                ("width", p.width, [0.1, 6.]),
                ("length", p.length, [0.5, 120.]),
                ("rows", p.rows.into(), [1., 12.]),
                ("play", p.play, [0., 1.]),
            ];
            for (name, v, range) in ranges {
                within(name, v, range).map_err(of)?;
            }
            let points: usize = p.outline.iter().map(Vec::len).sum();
            let far = |v: &f32| !(-10. ..=10.).contains(v);
            if points > trace::MOST_POINTS || p.outline.iter().flatten().flatten().any(far) {
                return Err(of("the picture is not sound".into()));
            }
        }
        Ok(())
    }
    fn at(&self, id: &str) -> Result<usize, String> {
        let at = self.parts.iter().position(|p| p.id == id);
        at.ok_or_else(|| format!("there is no part {id}"))
    }
    /// Where parts go that are to lie on the one called `over`; the very bottom if it is empty.
    fn over(&self, over: Option<&str>) -> Result<usize, String> {
        match over {
            None => Ok(self.parts.len()),
            Some("") => Ok(0),
            Some(id) => Ok(self.at(id)? + 1),
        }
    }
    /// Gives a part without an id one of its own.
    fn name(&self, part: &mut Part, more: &[Part]) {
        if !part.id.is_empty() {
            return;
        }
        let kind = serde_json::to_value(part.kind).unwrap_or_default();
        let kind = kind.as_str().unwrap_or("part").to_owned();
        let taken = |id: &str| self.parts.iter().chain(more).any(|p| p.id == id);
        part.id = (1..)
            .map(|n| format!("{kind}{n}"))
            .find(|id| !taken(id))
            .expect("numbers do not end");
    }
}
const SIDE: [f32; 2] = [8., 100.];

pub fn read(state: &State) -> Result<Design, String> {
    state.read(SLICE)
}
/// What a part may be: its id, title, icon, and what an agent is told.
const KINDS: [(&str, &str, &str, &str); 9] = [
    (
        "ring",
        "Обідок",
        "circle",
        "a line along the edge, inset from it",
    ),
    (
        "plate",
        "Суцільна основа",
        "circle.fill",
        "the whole face prints; put parts with cut on it",
    ),
    (
        "arc",
        "Напис по колу",
        "textformat.abc.dottedunderline",
        "words along the edge of a round stamp",
    ),
    ("text", "Напис", "textformat", "words in straight rows"),
    (
        "line",
        "Лінія",
        "line.diagonal",
        "one or more straight or wavy lines",
    ),
    (
        "date",
        "Дата",
        "calendar",
        "a date on bands: today if date is empty",
    ),
    (
        "number",
        "Номер",
        "number",
        "a number on wheels that goes on after each print: label is what stands before it",
    ),
    ("sign", "Знак", "star.fill", "a small ornament"),
    (
        "picture",
        "Малюнок",
        "photo",
        "a picture of one's own, added with design_picture",
    ),
];
pub fn kinds() -> [&'static str; 9] {
    KINDS.map(|k| k.0)
}
fn fields() -> [Vec<Value>; 2] {
    let only = |mut field: Value, kinds: &[&str]| {
        field["for"] = json!(kinds);
        field
    };
    let mm = |low: f64, high: f64, step: f64| number(low, high, step, "мм");
    let turn = |low: f64, high: f64| number(low, high, 1., "°");
    let switch = || json!({"kind": "switch"});
    let signs: Vec<_> = draw::SIGNS.iter().map(|s| (s.0, s.1)).collect();
    let styles = choice(&[
        ("solid", "Суцільна"),
        ("double", "Подвійна"),
        ("dashed", "Штрихи"),
        ("dotted", "Крапки"),
        ("toothed", "Зубчики"),
        ("wave", "Хвиля"),
    ]);
    let aligns = choice(&[
        ("start", "Ліворуч"),
        ("center", "По центру"),
        ("end", "Праворуч"),
    ]);
    let shapes = choice(&[
        ("round", "Кругла чи овальна"),
        ("rect", "Прямокутна"),
        ("triangle", "Трикутна"),
    ]);
    let design = vec![
        field(
            "title",
            "textformat",
            "Форма",
            "Назва",
            "The name of the stamp; it is not printed",
            json!({"kind": "name"}),
        ),
        field(
            "shape",
            "square.on.circle",
            "Форма",
            "Обрис",
            "The outline of the face. round is an ellipse if its sides differ",
            shapes,
        ),
        field(
            "width",
            "arrow.left.and.right",
            "Форма",
            "Ширина",
            "In millimetres",
            mm(8., 100., 0.5),
        ),
        field(
            "height",
            "arrow.up.and.down",
            "Форма",
            "Висота",
            "In millimetres",
            mm(8., 100., 0.5),
        ),
        field(
            "corner",
            "rectangle.roundedtop",
            "Форма",
            "Заокруглення кутів",
            "Of a rectangle, in millimetres",
            mm(0., 20., 0.5),
        ),
    ];
    const WORDS: &[&str] = &["arc", "text", "number"];
    const SET: &[&str] = &["arc", "text", "date", "number"];
    const ROWS: &[&str] = &["text", "date", "number"];
    const FREE: &[&str] = &["text", "date", "number", "line", "sign", "picture"];
    let count = |low: u32, high: u32| json!({"kind": "count", "min": low, "max": high});
    let part = vec![
        only(field("date", "calendar", "Дата", "День", "As 2027-01-02, or empty for the day it is printed", json!({"kind": "date"})), &["date"]),
        only(field("format", "calendar.badge.clock", "Дата", "Як записати", "How the date is written", choice(&wheels::FORMATS)), &["date"]),
        only(field("next", "number", "Номер", "Наступний номер", "The number of the next print. design_advance makes it go on", json!({"kind": "digits", "min": 0, "max": 999_999_999})), &["number"]),
        only(field("digits", "textformat.123", "Номер", "Скільки цифр", "Zeros stand before a shorter number", count(1, 9)), &["number"]),
        only(field("step", "plus.forwardslash.minus", "Номер", "Крок", "How much the number goes on", count(0, 1000)), &["number"]),
        only(field("repeat", "repeat", "Номер", "Відбитків з одним номером", "How many prints have the same number before it goes on", count(1, 12)), &["number"]),
        only(field("label", "textformat", "Напис", "Напис", "The words; a text may have several rows", json!({"kind": "long"})), WORDS),
        only(field("font", "character", "Напис", "Шрифт", "The typeface", choice(&font::list())), SET),
        only(field("size", "textformat.size", "Напис", "Висота", "The height of a capital letter, a sign or a picture, in millimetres", mm(0.8, 60., 0.1)), &["arc", "text", "date", "number", "sign", "picture"]),
        only(field("spacing", "arrow.left.and.right.text.vertical", "Напис", "Розрядка", "More room between letters, in millimetres", mm(-1., 5., 0.05)), SET),
        only(field("leading", "arrow.up.and.down.text.horizontal", "Напис", "Крок рядків", "From one row to the next, in millimetres", mm(1., 30., 0.1)), &["text", "line"]),
        only(field("align", "text.aligncenter", "Напис", "Вирівнювання", "How its rows stand to each other and to x", aligns), ROWS),
        only(field("room", "arrow.right.and.line.vertical.and.arrow.left", "Напис", "Не ширше ніж", "Wider rows are pressed together to this many millimetres; 0 for no limit", mm(0., 120., 0.5)), ROWS),
        only(field("typeset", "square.grid.3x1.below.line.grid.1x2", "Набір", "Набрати з літер", "Single rubber letters in a holder: each stands a little askew, higher or lower", switch()), &["text"]),
        only(field("play", "arrow.up.and.down.and.arrow.left.and.right", "Набір", "Нерівність", "How unevenly set letters, or the digits on wheels, stand", number(0., 1., 0.01, "")), ROWS),
        only(field("edges", "rectangle.split.1x2", "Набір", "Сусіднє може торкнутися", "The rails that hold letters, or the next digits on the wheels, stand a little lower: they print under a heavy hand", switch()), ROWS),
        only(field("flip", "arrow.up.arrow.down", "Набір", "Догори дриґом літера №", "Which letter of a typeset text was put in upside down; 0 for none", count(0, 400)), &["text"]),
        only(field("sign", "star", "Знак", "Знак", "Which ornament", choice(&signs)), &["sign"]),
        only(field("style", "scribble.variable", "Лінія", "Вигляд", "How the line is drawn", styles), &["ring", "line"]),
        only(field("width", "lineweight", "Лінія", "Товщина", "Of the line, in millimetres", mm(0.1, 6., 0.05)), &["ring", "line"]),
        only(field("length", "ruler", "Лінія", "Довжина", "In millimetres", mm(0.5, 120., 0.5)), &["line"]),
        only(field("rows", "line.3.horizontal", "Лінія", "Скільки ліній", "One under another, leading apart", json!({"kind": "count", "min": 1, "max": 12})), &["line"]),
        only(field("inset", "arrow.down.right.and.arrow.up.left", "Місце", "Від краю", "How far inside the edge of the stamp it begins, in millimetres", mm(0., 40., 0.1)), &["ring", "plate", "arc"]),
        only(field("at", "clock", "Місце", "Де по колу", "Where the middle of the words is: degrees from the top, clockwise; 180 is the foot", turn(-180., 180.)), &["arc"]),
        only(field("spread", "circle.dotted", "Місце", "Розтягнути на", "How many degrees the words take; 0 as many as they need", turn(0., 350.)), &["arc"]),
        only(field("foot", "arrow.turn.right.up", "Місце", "Читати знизу", "The feet of the letters are outside, as at the foot of a stamp", switch()), &["arc"]),
        only(field("x", "arrow.left.and.right", "Місце", "Праворуч від центру", "In millimetres; negative to the left", mm(-70., 70., 0.1)), FREE),
        only(field("y", "arrow.up.and.down", "Місце", "Нижче від центру", "In millimetres; negative above. Of a text it is the middle of all its rows", mm(-70., 70., 0.1)), FREE),
        only(field("angle", "angle", "Місце", "Поворот", "In degrees, clockwise", turn(-180., 180.)), FREE),
        field("cut", "scissors", "Місце", "Вирізати", "It is cut out of the parts under it, and stays white in print", switch()),
    ];
    [design, part]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    parts: Vec<Map<String, Value>>,
    over: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ids {
    ids: Vec<String>,
    over: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pick {
    template: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Take {
    path: PathBuf,
    #[serde(default)]
    light: bool,
    size: Option<f32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    x: f32,
    y: f32,
}
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Turn {
    prints: usize,
}
impl Default for Turn {
    fn default() -> Self {
        Self { prints: 1 }
    }
}
pub struct Designs;
impl Module for Designs {
    fn name(&self) -> &'static str {
        SLICE
    }
    fn clean(&self) -> Option<Value> {
        tidy(&Design::default()).ok()
    }
    fn check(&self, slice: &Value) -> Result<(), String> {
        Design::deserialize(slice)
            .map_err(|e| e.to_string())?
            .check()
    }
    fn panel(&self) -> Value {
        let [design, part] = fields();
        let kinds =
            KINDS.map(|(id, title, icon, _)| json!({"id": id, "title": title, "icon": icon}));
        let templates = templates::ALL.map(|t| json!({"id": t.0, "title": t.1}));
        json!({"design": design, "part": part, "kinds": kinds, "templates": templates})
    }
    fn commands(&self) -> Vec<Command> {
        let [design, part] = fields();
        let (design, mut part) = (schema(&design), schema(&part));
        let kinds: Vec<_> = KINDS.iter().map(|k| k.0).collect();
        let told: Vec<_> = KINDS.iter().map(|k| format!("{}: {}", k.0, k.3)).collect();
        part.insert(
            "kind".into(),
            json!({"type": "string", "enum": kinds, "description": told.join("; ")}),
        );
        part.insert(
            "id".into(),
            json!({"type": "string", "description": "Its name: Latin letters, digits, _ and -"}),
        );
        let templates = templates::ALL.map(|t| t.0);
        let over = json!({"type": "string", "description": "The id of the part it is to lie on; empty for the very bottom, left out for the top"});
        let of = |properties: Value, required: Value| json!({"type": "object", "additionalProperties": false, "properties": properties, "required": required});
        let ids = json!({"type": "array", "items": {"type": "string"}, "minItems": 1});
        vec![
            Command {
                name: "design_get",
                about: "The whole drawing: shape, sides in millimetres, and its parts from below to above. Of pictures only the number of points is told.",
                input: of(json!({}), json!([])),
                effect: Effect::Read,
            },
            Command {
                name: "design_info",
                about: "Where each part lies: left, top, width, height in millimetres from the middle of the stamp. outside lists parts that go over its edge.",
                input: of(json!({}), json!([])),
                effect: Effect::Read,
            },
            Command {
                name: "design_at",
                about: "Which part is at a place, or null if none is near.",
                input: of(json!({"x": {"type": "number"}, "y": {"type": "number"}}), json!(["x", "y"])),
                effect: Effect::Read,
            },
            Command {
                name: "design_template",
                about: "Puts a ready stamp in place of this one. desk_undo brings the old one back.",
                input: of(json!({"template": {"type": "string", "enum": templates}}), json!(["template"])),
                effect: Effect::Change,
            },
            Command {
                name: "design_set",
                about: "Changes the shape and the sides of the stamp.",
                input: of(Value::Object(design), json!([])),
                effect: Effect::Change,
            },
            Command {
                name: "design_add",
                about: "Adds parts. Lengths are in millimetres from the middle, y down. Gives the ids of the new ones.",
                input: of(
                    json!({"parts": {"type": "array", "minItems": 1, "items": of(Value::Object(part.clone()), json!(["kind"]))}, "over": over}),
                    json!(["parts"]),
                ),
                effect: Effect::Change,
            },
            Command {
                name: "design_picture",
                about: "Adds a part from a PNG file, such as a logo of one's own: what is dark prints, or what is light if light = true. Its edges become lines, so any size is sharp.",
                input: of(
                    json!({"path": {"type": "string", "description": "A full path that ends in .png"}, "light": {"type": "boolean", "default": false}, "size": {"type": "number", "minimum": 0.8, "maximum": 60, "description": "Its height in millimetres"}}),
                    json!(["path"]),
                ),
                effect: Effect::Change,
            },
            Command {
                name: "design_change",
                about: "Changes one part; what is left out stays as it is. To rename it give new_id.",
                input: {
                    part.insert("new_id".into(), json!({"type": "string"}));
                    of(Value::Object(part), json!(["id"]))
                },
                effect: Effect::Change,
            },
            Command {
                name: "design_advance",
                about: "Turns the wheels of all numbers as after so many prints. export_picture does not do it by itself: call this once the prints are kept.",
                input: of(json!({"prints": {"type": "integer", "minimum": 1, "maximum": 10000, "default": 1}}), json!([])),
                effect: Effect::Change,
            },
            Command {
                name: "design_remove",
                about: "Removes parts.",
                input: of(json!({"ids": ids}), json!(["ids"])),
                effect: Effect::Change,
            },
            Command {
                name: "design_move",
                about: "Puts parts, in the order given, over another one.",
                input: of(json!({"ids": ids, "over": over}), json!(["ids"])),
                effect: Effect::Change,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let mut design = read(state)?;
        let mut told = json!({});
        match command {
            "design_get" => {
                // A file of an earlier version may lack what parts have now.
                let mut all = tidy(&design)?;
                for part in all["parts"].as_array_mut().into_iter().flatten() {
                    let lines = part["outline"].as_array().into_iter().flatten();
                    let count: usize = lines.filter_map(Value::as_array).map(Vec::len).sum();
                    part["outline"] = count.into();
                }
                return Ok(all.into());
            }
            "design_at" => {
                let Place { x, y } = arguments(args)?;
                return Ok(json!({"id": draw::at(&design, x, y)}).into());
            }
            "design_info" => return draw::info(&design).map(Into::into),
            "design_template" => {
                let Pick { template } = arguments(args)?;
                design = templates::get(&template)?;
            }
            "design_set" => {
                let patch: Map<String, Value> = arguments(args)?;
                if patch.contains_key("parts") {
                    return Err(
                        "parts are changed with design_add, design_change and design_remove".into(),
                    );
                }
                design = patched(&design, patch)?;
            }
            "design_add" => {
                let Add { parts, over } = arguments(args)?;
                let at = design.over(over.as_deref())?;
                let mut new: Vec<Part> = Vec::new();
                for patch in parts {
                    if !patch.contains_key("kind") {
                        return Err("every part needs a kind".into());
                    }
                    let mut part = patched(&Part::default(), patch)?;
                    design.name(&mut part, &new);
                    new.push(part);
                }
                told = json!({"ids": new.iter().map(|p| &p.id).collect::<Vec<_>>()});
                design.parts.splice(at..at, new);
            }
            "design_picture" => {
                let Take { path, light, size } = arguments(args)?;
                let mut part = Part {
                    kind: Kind::Picture,
                    size: size.unwrap_or(0.4 * design.width.min(design.height)),
                    outline: trace::file(&path, light)?,
                    ..Part::default()
                };
                design.name(&mut part, &[]);
                told = json!({"ids": [part.id]});
                design.parts.push(part);
            }
            "design_change" => {
                let mut patch: Map<String, Value> = arguments(args)?;
                let id = patch.remove("id");
                let id = id
                    .as_ref()
                    .and_then(Value::as_str)
                    .ok_or("which part? give its id")?;
                if let Some(new) = patch.remove("new_id") {
                    patch.insert("id".into(), new);
                }
                let at = design.at(id)?;
                design.parts[at] = patched(&design.parts[at], patch)?;
            }
            "design_advance" => {
                let Turn { prints } = arguments(args)?;
                if !(1..=10_000).contains(&prints) {
                    return Err("prints goes from 1 to 10000".into());
                }
                if !design.counts() {
                    return Err("there is no number on the stamp".into());
                }
                design = design.after(prints);
                let numbers = design.parts.iter().filter(|p| p.kind == Kind::Number);
                told = json!({"next": numbers.map(wheels::words).collect::<Vec<_>>()});
            }
            "design_remove" => {
                let Ids { ids, .. } = arguments(args)?;
                for id in ids {
                    let at = design.at(&id)?;
                    design.parts.remove(at);
                }
            }
            _ => {
                let Ids { ids, over } = arguments(args)?;
                if over.as_ref().is_some_and(|o| ids.contains(o)) {
                    return Err("a part cannot lie on itself".into());
                }
                let mut moved = Vec::new();
                for id in ids {
                    let at = design.at(&id)?;
                    moved.push(design.parts.remove(at));
                }
                let at = design.over(over.as_deref())?;
                design.parts.splice(at..at, moved);
            }
        }
        state.put(SLICE, tidy(&design)?)?;
        Ok(told.into())
    }
}
