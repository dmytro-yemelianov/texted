//! How it is written. Every setting is described once, in [`fields`]: the window builds its
//! panel from that, and agents their schema.
use rukopys_kernel::{Command, Effect, Module, Outcome, State};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::sync::Arc;
use suviy_live::hands::Hands;

pub const SLICE: &str = "look";

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Look {
    pub hand: String,
    pub flourishes: String,
    pub letter: f32,
    pub speed: f32,
    pub life: f32,
    pub nib: f32,
    pub seed: u32,
    pub tool: String,
    pub ink: String,
    pub color: String,
    pub quality: String,
    pub press: f32,
    pub uneven: f32,
    pub side: String,
    pub format: String,
    pub landscape: bool,
    pub margin: f32,
    pub paper: String,
    pub spacing: f32,
    pub align: String,
    pub stock: String,
    pub under: String,
    pub typos: f32,
    pub mistakes: f32,
    pub doubts: f32,
    pub mended: f32,
    pub mend: String,
}
#[derive(Clone, Serialize)]
pub struct Choice {
    pub id: String,
    pub title: String,
}
#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    Choice {
        choices: Vec<Choice>,
    },
    Number {
        min: f64,
        max: f64,
        step: f64,
        unit: &'static str,
    },
    Whole {
        min: u32,
        max: u32,
    },
    Switch,
    /// `#rrggbb`, or empty for the colour of the tool.
    Color,
}
#[derive(Clone, Serialize)]
pub struct Field {
    pub id: &'static str,
    /// The name of an SF Symbol that shows what it changes.
    pub icon: &'static str,
    pub group: &'static str,
    pub title: &'static str,
    /// For agents, and for a hint in the window.
    pub about: &'static str,
    #[serde(flatten)]
    pub kind: Kind,
    pub default: Value,
    /// It matters only while another field has one of these values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only: Option<(&'static str, &'static [&'static str])>,
    /// It is seen only on real paper, not in the quick drawing.
    pub real: bool,
}
/// The groups of settings in the order of the panel, with their SF Symbols.
const GROUPS: [(&str, &str); 6] = [
    ("Почерк", "signature"),
    ("Рух руки", "hand.draw"),
    ("Чим писати", "pencil.tip"),
    ("Рядки", "list.bullet.indent"),
    ("Аркуш", "doc"),
    ("Помилки", "eraser.line.dashed"),
];
pub fn fields(hands: &Hands) -> Vec<Field> {
    let choice = |all: &[(&str, &str)]| Kind::Choice {
        choices: all
            .iter()
            .map(|(id, title)| Choice {
                id: (*id).into(),
                title: (*title).into(),
            })
            .collect(),
    };
    let share = Kind::Number {
        min: 0.,
        max: 1.,
        step: 0.05,
        unit: "",
    };
    let number = |min, max, step, unit| Kind::Number {
        min,
        max,
        step,
        unit,
    };
    let field =
        |group: &(&'static str, &str), id, icon, title, kind, default: Value, about| Field {
            id,
            icon,
            group: group.0,
            title,
            about,
            kind,
            default,
            only: None,
            real: false,
        };
    let only = |on, values, f: Field| Field {
        only: Some((on, values)),
        ..f
    };
    let real = |f: Field| Field { real: true, ..f };
    let all_hands = Kind::Choice {
        choices: hands
            .list()
            .map(|(id, title)| Choice {
                id: id.into(),
                title: title.into(),
            })
            .collect(),
    };
    let [hand_group, move_group, tool_group, rows_group, sheet_group, slips_group] = &GROUPS;
    vec![
        field(hand_group, "hand", "signature", "Рука", all_hands, json!("cursive"), "Whose hand writes"),
        field(hand_group, "flourishes", "scribble.variable", "Розчерки", choice(&[("off", "Немає"), ("modest", "Скромні"), ("rich", "Пишні"), ("grand", "Розмашисті")]), json!("off"), "Flourishes of capitals and tails, for hands that have them"),
        field(hand_group, "letter", "textformat.size", "Висота малої літери", number(1.5, 10., 0.1, "мм"), json!(2.5), "Height of a small letter in millimetres; people write 2 to 3, first forms 5"),
        field(move_group, "speed", "hare", "Поспіх", share.clone(), json!(0.2), "From a careful hand, 0, to a hurried one, 1"),
        field(move_group, "life", "water.waves", "Нерівність рядків", share.clone(), json!(0.5), "How far lines, words and gaps stray from a ruler"),
        only("hand", &["cursive"], field(hand_group, "nib", "paintbrush.pointed", "Широке перо", share.clone(), json!(0.), "How far the pen turns to its broad edge; only for the hand cursive")),
        field(hand_group, "seed", "dice", "Варіант", Kind::Whole { min: 1, max: 9999 }, json!(1), "Another number writes the same text anew"),

        field(tool_group, "tool", "pencil.and.outline", "Інструмент", choice(&[("pen", "Перо"), ("ballpoint", "Кулькова ручка"), ("gel", "Гелева ручка"), ("pencil_2h", "Олівець 2H"), ("pencil_hb", "Олівець HB"), ("pencil_2b", "Олівець 2B"), ("pencil_6b", "Олівець 6B")]), json!("ballpoint"), "What the hand writes with"),
        only("tool", &["pen"], field(tool_group, "ink", "drop", "Чорнило", choice(&[("school", "Шкільне синє"), ("india", "Туш"), ("gall", "Залізо-галове"), ("watery", "Розведене")]), json!("school"), "Ink of the pen")),
        field(tool_group, "color", "paintpalette", "Колір", Kind::Color, json!(""), "#rrggbb, or empty for the tool's own colour"),
        real(field(tool_group, "quality", "battery.50percent", "Стан", choice(&[("good", "Добрий"), ("plain", "Звичайний"), ("cheap", "Дешевий"), ("dying", "Пише востаннє")]), json!("plain"), "How good the pen or pencil is: gaps, blots, clots")),
        real(field(move_group, "press", "arrow.down.to.line", "Нажим", number(0.5, 2., 0.1, ""), json!(1.), "How hard the hand presses; 1 is ordinary")),
        real(field(move_group, "uneven", "waveform.path", "Нерівність нажиму", share.clone(), json!(0.5), "How much the pressure wavers")),
        real(field(move_group, "side", "hand.raised", "Яка рука", choice(&[("right", "Права"), ("left", "Ліва, під рядком"), ("left_side", "Ліва, за пером"), ("left_hook", "Ліва, згори")]), json!("right"), "A left hand that follows the pen smears what is not dry")),

        field(sheet_group, "format", "doc", "Формат", choice(&[("a4", "A4"), ("a5", "A5, зошит"), ("a6", "A6, листівка"), ("letter", "Letter")]), json!("a4"), "Size of the paper"),
        field(sheet_group, "landscape", "rectangle.landscape.rotate", "Поземо", Kind::Switch, json!(false), "The long side lies"),
        field(sheet_group, "margin", "squareshape.dashed.squareshape", "Поля", number(5., 50., 1., "мм"), json!(20.), "Empty space on all four sides, in millimetres"),
        field(rows_group, "paper", "squareshape.split.3x3", "Розлінування", choice(&[("plain", "Чистий"), ("lines", "У лінійку"), ("grid", "У клітинку")]), json!("plain"), "Lines are 8 mm apart, squares 5 mm; large letters take two or more"),
        field(rows_group, "spacing", "arrow.up.and.down.text.horizontal", "Відстань між рядками", number(0.8, 2.5, 0.05, "×"), json!(1.), "More than 1 is looser; on ruled paper rows still stand on its lines"),
        field(rows_group, "align", "text.alignleft", "Вирівнювання", choice(&[("start", "Ліворуч"), ("center", "По центру"), ("end", "Праворуч")]), json!("start"), "Where rows lie between the margins"),
        real(field(sheet_group, "stock", "newspaper", "Папір", choice(&[("notebook", "Зошитовий"), ("office", "Офісний"), ("glossy", "Глянцевий"), ("drawing", "Для малюнка"), ("newsprint", "Газетний"), ("kraft", "Крафт")]), json!("notebook"), "Kind of paper")),
        real(field(sheet_group, "under", "square.3.layers.3d.down.right", "Під аркушем", choice(&[("sheets", "Інші аркуші"), ("pad", "Блокнот"), ("table", "Стіл"), ("glass", "Скло"), ("cloth", "Скатертина")]), json!("sheets"), "What the sheet lies on: how deep the grooves are")),

        field(slips_group, "typos", "character.cursor.ibeam", "Описки", number(0., 0.5, 0.05, ""), json!(0.), "Share of words with a letter skipped, doubled or swapped. The text itself never changes"),
        field(slips_group, "mistakes", "textformat.abc.dottedunderline", "Помилки в словах", number(0., 0.5, 0.05, ""), json!(0.), "Share of words misspelt as by ear"),
        field(slips_group, "doubts", "questionmark.bubble", "Вагання", number(0., 0.5, 0.05, ""), json!(0.), "Share of words begun twice, repeated or put in later"),
        field(slips_group, "mended", "checkmark.circle", "Скільки виправлено", share, json!(0.8), "Share of slips the writer notices and mends"),
        field(slips_group, "mend", "eraser", "Як виправлено", choice(&[("any", "По-різному"), ("strike", "Закреслено"), ("scribble", "Вичеркано"), ("above", "Надписано"), ("erase", "Стерто гумкою")]), json!("any"), "How slips are mended"),
    ]
}
impl Field {
    fn check(&self, value: &Value) -> Result<(), String> {
        let id = self.id;
        match &self.kind {
            Kind::Choice { choices } => {
                if choices.iter().any(|c| value == c.id.as_str()) {
                    return Ok(());
                }
                let all: Vec<_> = choices.iter().map(|c| c.id.as_str()).collect();
                Err(format!("{id} is one of {}", all.join(", ")))
            }
            Kind::Number { min, max, .. } => {
                let inside = value.as_f64().is_some_and(|v| (*min..=*max).contains(&v));
                let wrong = || format!("{id} goes from {min} to {max}");
                inside.then_some(()).ok_or_else(wrong)
            }
            Kind::Whole { min, max } => {
                let (low, high) = (u64::from(*min), u64::from(*max));
                let inside = value.as_u64().is_some_and(|v| (low..=high).contains(&v));
                let wrong = || format!("{id} is a whole number from {min} to {max}");
                inside.then_some(()).ok_or_else(wrong)
            }
            Kind::Switch => {
                let wrong = || format!("{id} is true or false");
                value.is_boolean().then_some(()).ok_or_else(wrong)
            }
            Kind::Color => {
                let good = value
                    .as_str()
                    .is_some_and(|c| c.is_empty() || rgb(c).is_some());
                let wrong = || format!("{id} looks like #1f2a5a, or is empty");
                good.then_some(()).ok_or_else(wrong)
            }
        }
    }
    fn schema(&self) -> Value {
        let about = match self.only {
            Some((on, values)) => format!("{}. Only with {on} = {}", self.about, values.join(", ")),
            None => self.about.into(),
        };
        let about = match self.real {
            true => format!("{about}. Seen only on real paper"),
            false => about,
        };
        match &self.kind {
            Kind::Choice { choices } => {
                let ids: Vec<_> = choices.iter().map(|c| &c.id).collect();
                json!({"type": "string", "enum": ids, "description": about})
            }
            Kind::Number { min, max, .. } => {
                json!({"type": "number", "minimum": min, "maximum": max, "description": about})
            }
            Kind::Whole { min, max } => {
                json!({"type": "integer", "minimum": min, "maximum": max, "description": about})
            }
            Kind::Switch => json!({"type": "boolean", "description": about}),
            Kind::Color => json!({"type": "string", "description": about}),
        }
    }
}
pub fn rgb(color: &str) -> Option<[u8; 3]> {
    let digits = color.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// Looks to begin with; each stands on the defaults, not on what was chosen before.
fn presets() -> [(&'static str, &'static str, Value); 6] {
    [
        ("letter", "Лист", json!({"tool": "pen", "spacing": 1.1})),
        (
            "notes",
            "Конспект",
            json!({"format": "a5", "margin": 10, "paper": "grid", "speed": 0.45, "quality": "cheap"}),
        ),
        (
            "dictation",
            "Диктант із помилками",
            json!({"format": "a5", "margin": 12, "paper": "lines", "letter": 3.0, "typos": 0.15, "mistakes": 0.2, "doubts": 0.1, "mended": 0.75}),
        ),
        (
            "draft",
            "Чернетка олівцем",
            json!({"tool": "pencil_2b", "stock": "drawing", "under": "table", "press": 1.4, "mistakes": 0.1, "doubts": 0.1, "mend": "erase"}),
        ),
        (
            "old_letter",
            "Старий лист",
            json!({"hand": "chancery", "tool": "pen", "ink": "gall", "stock": "kraft", "flourishes": "rich", "quality": "cheap", "under": "cloth"}),
        ),
        (
            "card",
            "Листівка",
            json!({"format": "a6", "landscape": true, "margin": 10, "hand": "bastarda", "tool": "pen", "ink": "india", "stock": "drawing", "align": "center"}),
        ),
    ]
}

pub struct Looks {
    fields: Vec<Field>,
}
impl Looks {
    pub fn new(hands: &Arc<Hands>) -> Self {
        Self {
            fields: fields(hands),
        }
    }
    fn defaults(&self) -> Map<String, Value> {
        let all = self.fields.iter();
        all.map(|f| (f.id.into(), f.default.clone())).collect()
    }
}
/// The look, with defaults for what an older file does not have.
pub fn read(state: &State, hands: &Hands) -> Result<Look, String> {
    let all = fields(hands).into_iter();
    let mut look: Map<String, Value> = all.map(|f| (f.id.into(), f.default)).collect();
    if let Value::Object(own) = state.get(SLICE) {
        look.extend(own.clone());
    }
    Look::deserialize(Value::Object(look)).map_err(|e| format!("look: {e}"))
}
impl Module for Looks {
    fn name(&self) -> &'static str {
        SLICE
    }
    fn clean(&self) -> Option<Value> {
        Some(Value::Object(self.defaults()))
    }
    fn check(&self, slice: &Value) -> Result<(), String> {
        let slice = slice.as_object().ok_or("look: it is not an object")?;
        for field in &self.fields {
            match slice.get(field.id) {
                // A file may come from a Mac with other hands.
                Some(Value::String(_)) if field.id == "hand" => {}
                Some(value) => field.check(value)?,
                None => {}
            }
        }
        Ok(())
    }
    fn panel(&self) -> Value {
        let presets = presets().map(|(id, title, _)| json!({"id": id, "title": title}));
        let groups = GROUPS.map(|(title, icon)| json!({"title": title, "icon": icon}));
        json!({"groups": groups, "fields": self.fields, "presets": presets})
    }
    fn commands(&self) -> Vec<Command> {
        let fields = self.fields.iter();
        let fields: Map<String, Value> = fields.map(|f| (f.id.into(), f.schema())).collect();
        let presets = presets().map(|p| p.0);
        vec![
            Command {
                name: "look_get",
                about: "How the text is written: hand, tool, ink, paper, slips of the pen.",
                input: json!({"type": "object", "properties": {}, "additionalProperties": false}),
                effect: Effect::Read,
            },
            Command {
                name: "look_set",
                about: "Changes the settings that are given and leaves the others. Look at the result with pages_look.",
                input: json!({"type": "object", "properties": fields, "additionalProperties": false, "minProperties": 1}),
                effect: Effect::Change,
            },
            Command {
                name: "look_preset",
                about: "A look to begin with: letter, notes on squared paper, dictation with mistakes, pencil draft, old letter, card. Settings it does not name return to their defaults.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["preset"], "properties": {
                    "preset": {"type": "string", "enum": presets}}}),
                effect: Effect::Change,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let Value::Object(args) = args else {
            return match command {
                "look_get" => Ok(state.get(SLICE).clone().into()),
                _ => Err("settings are missing".into()),
            };
        };
        let mut look = match command {
            "look_preset" => self.defaults(),
            _ => state.get(SLICE).as_object().cloned().unwrap_or_default(),
        };
        let new = match command {
            "look_get" => return Ok(Value::Object(look).into()),
            "look_preset" => {
                let wish = args.get("preset").and_then(Value::as_str).unwrap_or("");
                let preset = presets().into_iter().find(|p| p.0 == wish);
                let (_, _, look) = preset.ok_or(format!("there is no preset \"{wish}\""))?;
                look.as_object().cloned().unwrap_or_default()
            }
            _ => args,
        };
        for (id, value) in new {
            let field = self.fields.iter().find(|f| f.id == id);
            let field = field.ok_or(format!("there is no setting \"{id}\""))?;
            field.check(&value)?;
            look.insert(id, value);
        }
        state.put(SLICE, &look)?;
        Ok(Value::Object(look).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_presets_are_sound() {
        let hands = Arc::new(Hands::default());
        let mut looks = Looks::new(&hands);
        looks.check(&looks.clean().unwrap()).unwrap();
        let known = |f: &Field| GROUPS.iter().any(|g| g.0 == f.group);
        assert!(looks.fields.iter().all(known));
        // A file that knows none of the settings still opens.
        let mut state = State::default();
        state.put(SLICE, json!({})).unwrap();
        assert_eq!(read(&state, &hands).unwrap().letter, 2.5);
        for (id, _, _) in presets() {
            looks
                .call("look_preset", json!({"preset": id}), &mut state)
                .unwrap();
            read(&state, &hands).unwrap();
        }
    }
    #[test]
    fn wrong_settings_are_named() {
        let hands = Arc::new(Hands::default());
        let mut looks = Looks::new(&hands);
        let mut state = State::default();
        for (bad, word) in [
            (json!({"letter": 99}), "letter"),
            (json!({"tool": "brush"}), "ballpoint"),
            (json!({"colour": "#000000"}), "colour"),
            (json!({"color": "#ййй"}), "color"),
        ] {
            let Err(error) = looks.call("look_set", bad, &mut state) else {
                panic!("took it")
            };
            assert!(error.contains(word), "{error}");
        }
    }
}
