//! What a blank consists of: blocks one under another, or side by side when they share a row.
use crate::{font, templates};
use rukopys_kernel::{arguments, Command, Effect, Module, Outcome, State};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub const SLICE: &str = "form";
const MOST_BLOCKS: usize = 300;
const LONGEST: usize = 3000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Title,
    Text,
    Rule,
    Space,
    Line,
    Lines,
    Cells,
    Check,
    Choice,
    Date,
    Sign,
    Stamp,
    /// What follows begins on a new sheet, such as the back of this one.
    Page,
}
/// How an option is chosen.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    #[default]
    Box,
    /// The options are words of the label, and one of them is underlined.
    Underline,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    #[default]
    Before,
    Above,
    Below,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Start,
    Center,
    End,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Tiny,
    Small,
    #[default]
    Normal,
    Large,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Only {
    #[default]
    Any,
    Digits,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Block {
    pub id: String,
    pub kind: Kind,
    pub label: String,
    /// How to fill it in.
    pub hint: String,
    /// Twelfths of the width.
    pub span: u8,
    pub place: Place,
    pub align: Option<Align>,
    pub size: Size,
    pub bold: bool,
    pub required: bool,
    pub only: Only,
    /// Of a date: whether all four digits of the year are written.
    pub full_year: bool,
    pub lines: u8,
    pub cells: u8,
    pub options: Vec<String>,
    pub mark: Mark,
    /// Blocks of one group are one field: what is written in one of them is in all, and of the
    /// options of them all one is chosen.
    pub group: String,
    /// Whether its lines, or the frame of a stamp, are printed.
    pub ruled: bool,
    /// Lines beside a bar, with the label in front of the first.
    pub bar: bool,
    /// Filled in with type, as the number of a blank is, and never by hand.
    pub printed: bool,
    /// Of a printed line: made of dots, as where a sheet is cut.
    pub dotted: bool,
    pub height: f32,
    /// Instead of what the form says.
    pub letter: Option<f32>,
    pub line: Option<f32>,
}
impl Default for Block {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: Kind::Text,
            label: String::new(),
            hint: String::new(),
            span: 12,
            place: Place::Before,
            align: None,
            size: Size::Normal,
            bold: false,
            required: false,
            only: Only::Any,
            full_year: false,
            lines: 3,
            cells: 6,
            options: Vec::new(),
            mark: Mark::Box,
            group: String::new(),
            ruled: true,
            bar: false,
            printed: false,
            dotted: false,
            height: 25.,
            letter: None,
            line: None,
        }
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Form {
    pub title: String,
    pub paper: String,
    pub landscape: bool,
    pub margin: f32,
    /// Between rows of blocks.
    pub gap: f32,
    /// The size of printed words, in points.
    pub text: f32,
    /// Whether hints are printed under their zones too.
    pub hints: bool,
    /// Whether labels of required zones get a star.
    pub stars: bool,
    /// The height of a small letter to write with.
    pub letter: f32,
    /// From one line to write on to the next.
    pub line: f32,
    pub hand: String,
    pub tool: String,
    pub color: String,
    pub blocks: Vec<Block>,
}
impl Default for Form {
    fn default() -> Self {
        Self {
            title: String::new(),
            paper: "a4".into(),
            landscape: false,
            margin: 18.,
            gap: 3.,
            text: 11.,
            hints: true,
            stars: true,
            letter: 2.3,
            line: 8.,
            hand: "cursive".into(),
            tool: "pen".into(),
            color: String::new(),
            blocks: Vec::new(),
        }
    }
}
pub const PAPERS: [(&str, &str, [f32; 2]); 4] = [
    ("a4", "A4", [210., 297.]),
    ("a5", "A5", [148., 210.]),
    ("a6", "A6", [105., 148.]),
    ("letter", "Letter", [215.9, 279.4]),
];
pub const TOOLS: [(&str, &str); 7] = [
    ("pen", "Перо"),
    ("ballpoint", "Кулькова ручка"),
    ("gel", "Гелева ручка"),
    ("pencil_2h", "Олівець 2H"),
    ("pencil_hb", "Олівець HB"),
    ("pencil_2b", "Олівець 2B"),
    ("pencil_6b", "Олівець 6B"),
];
/// Whether `color` looks like `#1f2a5a`.
pub fn is_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
impl Form {
    pub fn paper(&self) -> [f32; 2] {
        let paper = PAPERS.iter().find(|p| p.0 == self.paper);
        let [width, height] = paper.map_or([210., 297.], |p| p.2);
        match self.landscape {
            true => [height, width],
            false => [width, height],
        }
    }
    fn check(&self) -> Result<(), String> {
        let within = |name: &str, v: f32, [low, high]: [f32; 2]| match (low..=high).contains(&v) {
            true => Ok(()),
            false => Err(format!("{name} goes from {low} to {high}")),
        };
        if !PAPERS.iter().any(|p| p.0 == self.paper) {
            return Err("paper is a4, a5, a6 or letter".into());
        }
        if !TOOLS.iter().any(|t| t.0 == self.tool) {
            return Err(format!("there is no tool {}", self.tool));
        }
        if !self.color.is_empty() && !is_color(&self.color) {
            return Err("color must look like #1f2a5a, or be empty".into());
        }
        within("margin", self.margin, [3., 40.])?;
        within("gap", self.gap, [0., 15.])?;
        within("text", self.text, [5., 20.])?;
        within("letter", self.letter, LETTER)?;
        within("line", self.line, LINE)?;
        if self.blocks.len() > MOST_BLOCKS {
            return Err(format!("{MOST_BLOCKS} blocks are the most"));
        }
        let long = |text: &str| text.chars().count() > LONGEST;
        let mut names = BTreeSet::new();
        for b in &self.blocks {
            let id = &b.id;
            let sound = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
            if id.is_empty() || id.len() > 40 || !id.chars().all(sound) {
                return Err(format!(
                    "\"{id}\": an id has up to 40 Latin letters, digits, _ or -"
                ));
            }
            if !names.insert(id) {
                return Err(format!("two blocks are called {id}"));
            }
            let of = |e: String| format!("{id}: {e}");
            if long(&b.label) || long(&b.hint) || b.options.iter().any(|o| long(o)) {
                return Err(of(format!("{LONGEST} characters are the most")));
            }
            let words = [&b.label, &b.hint].into_iter().chain(&b.options);
            let mut signs = words.flat_map(|w| w.chars());
            if let Some(sign) = signs.find(|&c| c != '\n' && !font::has(c)) {
                return Err(of(format!("the typeface has no {sign:?}")));
            }
            within("span", b.span.into(), [1., 12.]).map_err(of)?;
            within("lines", b.lines.into(), [1., 40.]).map_err(of)?;
            within("cells", b.cells.into(), [1., 40.]).map_err(of)?;
            within("height", b.height, [1., 200.]).map_err(of)?;
            within("letter", b.letter.unwrap_or(2.), LETTER).map_err(of)?;
            within("line", b.line.unwrap_or(8.), LINE).map_err(of)?;
            let unique: BTreeSet<_> = b.options.iter().collect();
            let blank = b.options.iter().any(|o| o.trim().is_empty());
            let least = if b.group.is_empty() { 2 } else { 1 };
            if b.kind == Kind::Choice
                && (!(least..=30).contains(&b.options.len())
                    || unique.len() < b.options.len()
                    || blank)
            {
                return Err(of("a choice has from 2 to 30 different options".into()));
            }
            if b.kind == Kind::Choice && b.mark == Mark::Underline && b.parts().is_none() {
                return Err(of(
                    "options to underline are words of the label, in its order".into(),
                ));
            }
            if !b.group.is_empty() {
                if b.group.len() > 40 || !b.group.chars().all(sound) {
                    return Err(of("a group is named as an id is".into()));
                }
                let all = || self.blocks.iter().filter(|o| o.group == b.group);
                if all().any(|o| o.kind != b.kind) {
                    return Err(of(format!(
                        "blocks of the group {} are of one kind",
                        b.group
                    )));
                }
                if self
                    .blocks
                    .iter()
                    .any(|o| o.id == b.group && o.group != b.group)
                {
                    return Err(of(format!("{} is the id of another block", b.group)));
                }
                let options: Vec<_> = all().flat_map(|o| &o.options).collect();
                let unique: BTreeSet<_> = options.iter().collect();
                if b.kind == Kind::Choice && (options.len() < 2 || unique.len() < options.len()) {
                    return Err(of(
                        "a group of choices has at least 2 different options".into()
                    ));
                }
            }
        }
        Ok(())
    }
}
impl Block {
    /// What its field is called.
    pub fn field(&self) -> &str {
        if self.group.is_empty() {
            &self.id
        } else {
            &self.group
        }
    }
    /// Where in the label each option begins and ends.
    pub fn parts(&self) -> Option<Vec<[usize; 2]>> {
        let mut from = 0;
        let found = self.options.iter().map(|option| {
            let at = from + self.label[from..].find(option.as_str())?;
            from = at + option.len();
            Some([at, from])
        });
        found.collect()
    }
}
const LETTER: [f32; 2] = [1., 8.];
const LINE: [f32; 2] = [4., 20.];

pub fn read(state: &State) -> Result<Form, String> {
    state.read(SLICE)
}
/// Lays `patch` over what `old` is. An unknown name is an error.
fn patched<T: Serialize + for<'a> Deserialize<'a>>(
    old: &T,
    patch: Map<String, Value>,
) -> Result<T, String> {
    let mut all = serde_json::to_value(old).map_err(|e| e.to_string())?;
    if let Some(all) = all.as_object_mut() {
        all.extend(patch);
    }
    T::deserialize(all).map_err(|e| e.to_string())
}

pub struct Forms {
    /// The hands there are, with what they are called.
    pub hands: Vec<(String, String)>,
}
impl Forms {
    /// The settings of the form and of its blocks, for schemas and for the window at once.
    fn fields(&self) -> [Vec<Value>; 2] {
        let choice = |list: &[(&str, &str)]| -> Value {
            list.iter()
                .map(|(id, title)| json!({"id": id, "title": title}))
                .collect()
        };
        let hands: Vec<_> = self
            .hands
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let papers = PAPERS.map(|p| (p.0, p.1));
        const ALL: &[&str] = &[
            "title", "text", "line", "lines", "cells", "check", "choice", "date", "sign", "stamp",
        ];
        const ZONES: &[&str] = &["line", "lines", "cells", "check", "choice", "date", "sign"];
        const WRITTEN: &[&str] = &["line", "lines", "cells", "date"];
        let whole = |low: i32, high: i32| json!({"kind": "count", "min": low, "max": high});
        let number = |low: f32, high: f32, step: f32, unit: &str| json!({"kind": "number", "min": low, "max": high, "step": (f64::from(step) * 100.).round() / 100., "unit": unit});
        let of = |id: &str, icon: &str, group: &str, title: &str, about: &str, how: Value| {
            let mut field =
                json!({"id": id, "icon": icon, "group": group, "title": title, "about": about});
            if let (Some(field), Value::Object(how)) = (field.as_object_mut(), how) {
                field.extend(how);
            }
            field
        };
        let only = |mut field: Value, kinds: &[&str]| {
            field["for"] = json!(kinds);
            field
        };
        let text = || json!({"kind": "text"});
        let switch = || json!({"kind": "switch"});
        let list = |l: &[(&str, &str)]| json!({"kind": "choice", "choices": choice(l)});
        let form = vec![
            of(
                "title",
                "textformat",
                "Аркуш",
                "Назва",
                "The name of the blank; readers show it, it is not printed",
                text(),
            ),
            of(
                "paper",
                "doc",
                "Аркуш",
                "Формат",
                "The size of the sheet",
                list(&papers),
            ),
            of(
                "landscape",
                "rectangle",
                "Аркуш",
                "Альбомний",
                "The sheet lies on its long side",
                switch(),
            ),
            of(
                "margin",
                "rectangle.inset.filled",
                "Аркуш",
                "Поля",
                "Margins in millimetres",
                number(3., 40., 1., "мм"),
            ),
            of(
                "gap",
                "arrow.up.and.down",
                "Аркуш",
                "Проміжок",
                "Between rows of blocks, in millimetres",
                number(0., 15., 0.5, "мм"),
            ),
            of(
                "text",
                "textformat.size",
                "Друк",
                "Кегль",
                "The size of printed words, in points",
                number(5., 20., 0.5, "пт"),
            ),
            of(
                "hints",
                "questionmark.circle",
                "Друк",
                "Друкувати підказки",
                "Hints stand under their zones on paper; in a PDF they show in any case",
                switch(),
            ),
            of(
                "stars",
                "asterisk",
                "Друк",
                "Зірочки обов’язкових",
                "Labels of required zones get a star",
                switch(),
            ),
            of(
                "letter",
                "character.cursor.ibeam",
                "Як писати",
                "Висота малої літери",
                "The height of a small letter to write, in millimetres",
                number(1., 8., 0.1, "мм"),
            ),
            of(
                "line",
                "line.3.horizontal",
                "Як писати",
                "Крок рядків",
                "From one line to write on to the next, in millimetres",
                number(4., 20., 0.5, "мм"),
            ),
            of(
                "hand",
                "signature",
                "Як писати",
                "Почерк",
                "The hand it is meant to be filled in with",
                list(&hands),
            ),
            of(
                "tool",
                "pencil.tip",
                "Як писати",
                "Чим писати",
                "The pen it is meant to be filled in with",
                list(&TOOLS),
            ),
            of(
                "color",
                "paintpalette",
                "Як писати",
                "Колір чорнила",
                "#rrggbb, or empty for that of the pen",
                json!({"kind": "color"}),
            ),
        ];
        let places = list(&[
            ("before", "Ліворуч"),
            ("above", "Над зоною"),
            ("below", "Під зоною"),
        ]);
        let aligns = list(&[
            ("start", "Ліворуч"),
            ("center", "По центру"),
            ("end", "Праворуч"),
        ]);
        let sizes = list(&[
            ("tiny", "Дуже дрібний"),
            ("small", "Дрібний"),
            ("normal", "Звичайний"),
            ("large", "Великий"),
        ]);
        let block = vec![
            only(of("label", "textformat", "Напис", "Напис", "The printed words: the text itself, or the name of a zone", json!({"kind": "long"})), ALL),
            only(of("size", "textformat.size", "Напис", "Розмір", "The size of its words beside the others", sizes), ALL),
            only(of("bold", "bold", "Напис", "Жирний", "Printed in bold", switch()), ALL),
            only(of("align", "text.aligncenter", "Напис", "Вирівнювання", "Where a title or text stands, or where writing begins in a zone", aligns), &["title", "text", "line", "lines"]),
            only(of("place", "rectangle.leadinghalf.inset.filled", "Напис", "Де напис", "Where the label stands beside its zone. lines always have it above", places), &["line", "cells", "choice", "date", "sign"]),
            only(of("span", "rectangle.split.3x1", "Місце", "Ширина, з 12", "How many twelfths of the width it takes; blocks that fit together share a row", whole(1, 12)), &["title", "text", "rule", "space", "line", "lines", "cells", "check", "choice", "date", "sign", "stamp"]),
            only(of("height", "arrow.up.and.down", "Місце", "Висота", "The height of a space or a stamp, in millimetres", number(1., 200., 1., "мм")), &["space", "stamp"]),
            only(of("hint", "questionmark.circle", "Як заповнити", "Підказка", "How to fill it in: shown by PDF readers, given to agents, and printed small under the zone", json!({"kind": "long"})), &["line", "lines", "cells", "check", "choice", "date", "sign", "stamp"]),
            only(of("required", "asterisk", "Як заповнити", "Обов’язкове", "It must be filled in; the label gets a star", switch()), ZONES),
            only(of("lines", "line.3.horizontal", "Як заповнити", "Рядків", "How many lines there are to write on", whole(1, 40)), &["lines"]),
            only(of("cells", "squareshape.split.3x3", "Як заповнити", "Клітинок", "How many boxes, one for each letter", whole(1, 40)), &["cells"]),
            only(of("only", "number", "Як заповнити", "Що писати", "What may be written there", list(&[("any", "Будь-що"), ("digits", "Лише цифри")])), &["line", "cells"]),
            only(of("full_year", "calendar", "Як заповнити", "Рік повністю", "All four digits of the year are written, as in a birthday; or else 20 is printed before two", switch()), &["date"]),
            only(of("options", "list.bullet", "Як заповнити", "Варіанти", "What to choose from, one of them", json!({"kind": "list"})), &["choice"]),
            only(of("mark", "underline", "Як заповнити", "Як вибирати", "box: a box before each option. underline: the options are words of the label, in its order, and one is underlined", list(&[("box", "Позначка"), ("underline", "Підкреслення")])), &["choice"]),
            only(of("group", "link", "Як заповнити", "Спільне поле", "Blocks with the same group are one field: written once, it is in each of them; of choices, one option of them all is chosen. Empty for none", json!({"kind": "name"})), &["line", "choice", "date"]),
            only(of("printed", "textformat.123", "Як заповнити", "Друкарським способом", "Filled in with type and never by hand, as the number of a blank; export_pdf can number it", switch()), &["line"]),
            only(of("ruled", "pencil.and.ruler", "Як заповнити", "Друкувати лінії", "Whether its lines, or the frame of a stamp, are printed", switch()), &["line", "lines", "sign", "stamp"]),
            only(of("bar", "poweron", "Як заповнити", "Риска ліворуч", "A bar along the lines, with the label in front of the first, as for Rp:", switch()), &["lines"]),
            only(of("dotted", "ellipsis", "Напис", "Крапками", "A row of dots, as where a sheet is cut; the label stands over it", switch()), &["rule"]),
            only(of("letter", "character.cursor.ibeam", "Як заповнити", "Висота малої літери", "In millimetres; null takes that of the form", json!({"kind": "number", "min": 1., "max": 8., "step": 0.1, "unit": "мм", "own": true})), WRITTEN),
            only(of("line", "arrow.up.and.down.text.horizontal", "Як заповнити", "Крок рядків", "In millimetres; null takes that of the form", json!({"kind": "number", "min": 4., "max": 20., "step": 0.5, "unit": "мм", "own": true})), &["line", "lines", "cells", "date", "sign"]),
        ];
        [form, block]
    }
}
const KINDS: [(&str, &str, &str, &str); 13] = [
    ("title", "Заголовок", "textformat.size.larger", "a heading"),
    ("text", "Текст", "text.alignleft", "printed words"),
    ("line", "Рядок", "minus", "one line to write on"),
    (
        "lines",
        "Кілька рядків",
        "line.3.horizontal",
        "several lines to write on",
    ),
    (
        "cells",
        "Клітинки",
        "squareshape.split.3x3",
        "a box for each letter or digit",
    ),
    ("check", "Позначка", "checkmark.square", "a box to tick"),
    (
        "choice",
        "Вибір",
        "circle.grid.2x1.left.filled",
        "boxes, one of which is ticked",
    ),
    (
        "date",
        "Дата",
        "calendar",
        "the day, month and year: id.day, id.month, id.year",
    ),
    ("sign", "Підпис", "signature", "a place to sign by a person"),
    (
        "stamp",
        "Печатка",
        "seal",
        "a place for a stamp, never filled in by this program",
    ),
    ("rule", "Лінія", "divide", "a printed line across"),
    ("space", "Відступ", "arrow.up.and.down", "nothing"),
    (
        "page",
        "Новий аркуш",
        "doc.badge.plus",
        "what follows is on a new sheet or on the back",
    ),
];
/// The JSON Schema of settings.
fn schema(fields: &[Value]) -> Map<String, Value> {
    let mut all = Map::new();
    for f in fields {
        let choices = || -> Vec<&Value> {
            f["choices"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| &c["id"])
                .collect()
        };
        let mut about = f["about"].as_str().unwrap_or("").to_owned();
        if let Some(kinds) = f["for"].as_array().filter(|k| k.len() < 10) {
            let kinds: Vec<_> = kinds.iter().filter_map(Value::as_str).collect();
            about += &format!(". For: {}", kinds.join(", "));
        }
        let mut one = match f["kind"].as_str() {
            Some("switch") => json!({"type": "boolean"}),
            Some("count") => json!({"type": "integer", "minimum": f["min"], "maximum": f["max"]}),
            Some("number") if f["own"] == true => {
                json!({"type": ["number", "null"], "minimum": f["min"], "maximum": f["max"]})
            }
            Some("number") => json!({"type": "number", "minimum": f["min"], "maximum": f["max"]}),
            Some("choice") => json!({"type": "string", "enum": choices()}),
            Some("list") => json!({"type": "array", "items": {"type": "string"}}),
            _ => json!({"type": "string"}),
        };
        one["description"] = about.into();
        all.insert(f["id"].as_str().unwrap_or("").into(), one);
    }
    all
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    blocks: Vec<Map<String, Value>>,
    after: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ids {
    ids: Vec<String>,
    after: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pick {
    template: String,
}
impl Form {
    fn at(&self, id: &str) -> Result<usize, String> {
        let at = self.blocks.iter().position(|b| b.id == id);
        at.ok_or_else(|| format!("there is no block {id}"))
    }
    /// Where blocks go after the one called `after`; the very start if that is empty.
    fn behind(&self, after: Option<&str>) -> Result<usize, String> {
        match after {
            None => Ok(self.blocks.len()),
            Some("") => Ok(0),
            Some(id) => Ok(self.at(id)? + 1),
        }
    }
    /// Gives a block without an id one of its own.
    fn name(&self, block: &mut Block, more: &[Block]) {
        if !block.id.is_empty() {
            return;
        }
        let kind = serde_json::to_value(block.kind).unwrap_or_default();
        let kind = kind.as_str().unwrap_or("block").to_owned();
        let taken = |id: &str| self.blocks.iter().chain(more).any(|b| b.id == id);
        block.id = (1..)
            .map(|n| format!("{kind}{n}"))
            .find(|id| !taken(id))
            .expect("numbers do not end");
    }
}
impl Module for Forms {
    fn name(&self) -> &'static str {
        SLICE
    }
    fn clean(&self) -> Option<Value> {
        serde_json::to_value(Form::default()).ok()
    }
    fn check(&self, slice: &Value) -> Result<(), String> {
        Form::deserialize(slice).map_err(|e| e.to_string())?.check()
    }
    fn panel(&self) -> Value {
        let [form, block] = self.fields();
        let kinds =
            KINDS.map(|(id, title, icon, _)| json!({"id": id, "title": title, "icon": icon}));
        let templates = templates::ALL
            .iter()
            .map(|t| json!({"id": t.id, "title": t.title}));
        json!({"form": form, "block": block, "kinds": kinds, "templates": templates.collect::<Vec<_>>()})
    }
    fn commands(&self) -> Vec<Command> {
        let [form, block] = self.fields();
        let (form, mut block) = (schema(&form), schema(&block));
        let kinds: Vec<_> = KINDS.iter().map(|k| k.0).collect();
        let told: Vec<_> = KINDS.iter().map(|k| format!("{}: {}", k.0, k.3)).collect();
        block.insert(
            "kind".into(),
            json!({"type": "string", "enum": kinds, "description": told.join("; ")}),
        );
        block.insert("id".into(), json!({"type": "string", "description": "Its name, which the PDF field has too: Latin letters, digits, _ and -"}));
        let templates: Vec<_> = templates::ALL.iter().map(|t| t.id).collect();
        let after = json!({"type": "string", "description": "The id of the block before the new place; empty for the very start, left out for the end"});
        let of = |properties: Value, required: Value| json!({"type": "object", "additionalProperties": false, "properties": properties, "required": required});
        let ids = json!({"type": "array", "items": {"type": "string"}, "minItems": 1});
        vec![
            Command {
                name: "form_get",
                about: "The whole blank: its settings and its blocks from top to bottom.",
                input: of(json!({}), json!([])),
                effect: Effect::Read,
            },
            Command {
                name: "form_template",
                about: "Puts a ready blank in place of this one. desk_undo brings the old one back.",
                input: of(json!({"template": {"type": "string", "enum": templates}}), json!(["template"])),
                effect: Effect::Change,
            },
            Command {
                name: "form_set",
                about: "Changes settings of the whole blank: paper, print, and how it is to be written in.",
                input: of(Value::Object(form), json!([])),
                effect: Effect::Change,
            },
            Command {
                name: "form_add",
                about: "Adds blocks. Blocks whose spans make 12 or less together stand side by side. Gives the ids of the new ones.",
                input: of(
                    json!({"blocks": {"type": "array", "minItems": 1, "items": of(Value::Object(block.clone()), json!(["kind"]))}, "after": after}),
                    json!(["blocks"]),
                ),
                effect: Effect::Change,
            },
            Command {
                name: "form_change",
                about: "Changes one block; what is left out stays as it is. To rename it give new_id.",
                input: {
                    block.insert("new_id".into(), json!({"type": "string"}));
                    of(Value::Object(block), json!(["id"]))
                },
                effect: Effect::Change,
            },
            Command {
                name: "form_remove",
                about: "Removes blocks.",
                input: of(json!({"ids": ids}), json!(["ids"])),
                effect: Effect::Change,
            },
            Command {
                name: "form_move",
                about: "Moves blocks, in the order given, to another place.",
                input: of(json!({"ids": ids, "after": after}), json!(["ids"])),
                effect: Effect::Change,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let mut form = read(state)?;
        let mut told = json!({});
        match command {
            "form_get" => return Ok(state.get(SLICE).clone().into()),
            "form_template" => {
                let Pick { template } = arguments(args)?;
                form = templates::get(&template)?;
            }
            "form_set" => {
                let patch: Map<String, Value> = arguments(args)?;
                if patch.contains_key("blocks") {
                    return Err(
                        "blocks are changed with form_add, form_change and form_remove".into(),
                    );
                }
                form = patched(&form, patch)?;
                if !self.hands.iter().any(|h| h.0 == form.hand) {
                    return Err(format!("there is no hand {}", form.hand));
                }
            }
            "form_add" => {
                let Add { blocks, after } = arguments(args)?;
                let at = form.behind(after.as_deref())?;
                let mut new: Vec<Block> = Vec::new();
                for patch in blocks {
                    if !patch.contains_key("kind") {
                        return Err("every block needs a kind".into());
                    }
                    let mut block = patched(&Block::default(), patch)?;
                    form.name(&mut block, &new);
                    new.push(block);
                }
                told = json!({"ids": new.iter().map(|b| &b.id).collect::<Vec<_>>()});
                form.blocks.splice(at..at, new);
            }
            "form_change" => {
                let mut patch: Map<String, Value> = arguments(args)?;
                let id = patch.remove("id");
                let id = id
                    .as_ref()
                    .and_then(Value::as_str)
                    .ok_or("which block? give its id")?;
                if let Some(new) = patch.remove("new_id") {
                    patch.insert("id".into(), new);
                }
                let at = form.at(id)?;
                form.blocks[at] = patched(&form.blocks[at], patch)?;
            }
            "form_remove" => {
                let Ids { ids, .. } = arguments(args)?;
                for id in ids {
                    let at = form.at(&id)?;
                    form.blocks.remove(at);
                }
            }
            _ => {
                let Ids { ids, after } = arguments(args)?;
                if after.as_ref().is_some_and(|a| ids.contains(a)) {
                    return Err("a block cannot stand after itself".into());
                }
                let mut moved = Vec::new();
                for id in ids {
                    let at = form.at(&id)?;
                    moved.push(form.blocks.remove(at));
                }
                let at = form.behind(after.as_deref())?;
                form.blocks.splice(at..at, moved);
            }
        }
        state.put(SLICE, form)?;
        Ok(told.into())
    }
}
