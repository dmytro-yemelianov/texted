//! What the stamp is made of, and how it is pressed on what paper.
use rukopys_kernel::{
    arguments,
    fields::{choice, field, number, patched, schema, tidy},
    Command, Effect, Module, Outcome, State,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use suviy_ink::{Backing, Ink, Rubber, Stamp, Stock};

const SLICE: &str = "print";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Print {
    pub rubber: String,
    /// How deep the ground is cut, in millimetres.
    pub depth: f32,
    pub wear: f32,
    pub dirt: f32,
    pub ink: String,
    /// `#rrggbb`, or empty for that of the ink.
    pub color: String,
    /// How much ink the pad gives.
    pub pad: f32,
    /// Which print it is since the stamp was on the pad.
    pub nth: u8,
    /// How far the print has faded with time.
    pub faded: f32,
    pub press: f32,
    /// How much heavier one side is, and which: degrees from the top, clockwise.
    pub lean: f32,
    pub lean_to: f32,
    /// How the stamp is turned on the paper, in degrees.
    pub turn: f32,
    /// How far it slid, in millimetres, and where to.
    pub slip: f32,
    pub slip_to: f32,
    pub bounce: f32,
    pub stock: String,
    pub under: String,
    /// The same number gives the same print.
    pub seed: u16,
}
impl Default for Print {
    fn default() -> Self {
        Self {
            rubber: "laser".into(),
            depth: 0.6,
            wear: 0.1,
            dirt: 0.1,
            ink: "water".into(),
            color: String::new(),
            pad: 1.,
            nth: 1,
            faded: 0.,
            press: 1.,
            lean: 0.15,
            lean_to: 120.,
            turn: -2.,
            slip: 0.,
            slip_to: 90.,
            bounce: 0.,
            stock: "office".into(),
            under: "sheets".into(),
            seed: 1,
        }
    }
}
/// What the stamp and its sheet are, as `suviy-ink` has them.
pub struct Set {
    pub stamp: Stamp,
    pub stock: Stock,
    pub backing: Backing,
}
fn rgb(colour: &str) -> Option<[u8; 3]> {
    let part = |i: usize| u8::from_str_radix(colour.get(i..i + 2)?, 16).ok();
    let right = colour.len() == 7 && colour.starts_with('#');
    right.then(|| Some([part(1)?, part(3)?, part(5)?]))?
}
impl Print {
    /// Each print of a run is a little different: the `more`th after this one.
    pub fn after(&self, more: usize) -> Self {
        let mut next = self.clone();
        if more > 0 {
            let chance = |salt: u32| {
                let mixed =
                    (more as u32 * 8 + salt).wrapping_mul(0x9e37_79b9) ^ u32::from(self.seed);
                ((mixed.wrapping_mul(0x85eb_ca6b) >> 16) & 1023) as f32 / 511.5 - 1.
            };
            next.seed = self.seed.wrapping_add(more as u16);
            next.press = (self.press * (1. + 0.14 * chance(1))).clamp(0.4, 2.);
            next.pad = (self.pad * (1. + 0.12 * chance(2))).clamp(0.15, 2.);
            next.turn = (self.turn + 2.5 * chance(3)).clamp(-180., 180.);
            next.lean = (self.lean + 0.12 * chance(4)).clamp(0., 1.);
            next.lean_to = (self.lean_to + 60. * chance(5)).rem_euclid(360.);
        }
        next
    }
    pub fn set(&self) -> Result<Set, String> {
        let rubber = Rubber::named(&self.rubber)
            .ok_or_else(|| format!("there is no rubber {}", self.rubber))?;
        let ink = Ink::PADS.iter().find(|i| i.0 == self.ink);
        let ink = ink
            .ok_or_else(|| format!("there is no ink {}", self.ink))?
            .1;
        let stock =
            Stock::named(&self.stock).ok_or_else(|| format!("there is no paper {}", self.stock))?;
        let backing = Backing::named(&self.under)
            .ok_or_else(|| format!("nothing called {} can lie under a sheet", self.under))?;
        let colour = match self.color.as_str() {
            "" => ink.colour,
            own => rgb(own).ok_or("color must look like #1f2a5a, or be empty")?,
        };
        let ranges = [
            ("depth", self.depth, [0.05, 2.]),
            ("wear", self.wear, [0., 1.]),
            ("dirt", self.dirt, [0., 1.]),
            ("pad", self.pad, [0.15, 2.]),
            ("nth", self.nth.into(), [1., 20.]),
            ("faded", self.faded, [0., 1.]),
            ("press", self.press, [0.4, 2.]),
            ("lean", self.lean, [0., 1.]),
            ("lean_to", self.lean_to, [0., 360.]),
            ("turn", self.turn, [-180., 180.]),
            ("slip", self.slip, [0., 4.]),
            ("slip_to", self.slip_to, [0., 360.]),
            ("bounce", self.bounce, [0., 1.]),
        ];
        for (name, v, [low, high]) in ranges {
            if !(low..=high).contains(&v) {
                return Err(format!("{name} goes from {low} to {high}"));
            }
        }
        let to = |degrees: f32, far: f32| {
            let t = degrees.to_radians();
            [far * t.sin(), -far * t.cos()]
        };
        let stamp = Stamp {
            rubber,
            ink: Ink {
                colour,
                dye: ink.dye * (1. - 0.72 * self.faded),
                ..ink
            },
            // Every print takes a part of the ink with it.
            film: (self.pad * 0.84f32.powi(i32::from(self.nth) - 1)).max(0.05),
            press: self.press,
            lean: to(self.lean_to, self.lean),
            slip: to(self.slip_to, self.slip),
            bounce: self.bounce,
            wear: self.wear,
            dirt: self.dirt,
            depth: self.depth,
            seed: self.seed.into(),
        };
        Ok(Set {
            stamp,
            stock,
            backing,
        })
    }
}
pub fn read(state: &State) -> Result<Print, String> {
    state.read(SLICE)
}
/// The id, the title, and what differs from an ordinary print.
pub fn presets() -> [(&'static str, &'static str, Value); 7] {
    [
        (
            "neat",
            "Охайно",
            json!({"wear": 0, "dirt": 0, "lean": 0.05, "turn": 0}),
        ),
        ("office", "Як у конторі", json!({})),
        (
            "hurried",
            "Похапцем",
            json!({"press": 0.8, "lean": 0.5, "turn": -7, "slip": 0.6, "slip_to": 75, "bounce": 0.3, "pad": 1.1}),
        ),
        (
            "dry",
            "Суха подушка",
            json!({"pad": 0.42, "press": 1.1, "wear": 0.25}),
        ),
        (
            "soaked",
            "Забагато чорнила",
            json!({"pad": 1.8, "press": 1.5, "dirt": 0.45, "stock": "notebook"}),
        ),
        (
            "archive",
            "Старий архів",
            json!({"rubber": "brass", "ink": "oil", "wear": 0.45, "dirt": 0.35, "faded": 0.35, "pad": 0.8, "stock": "newsprint"}),
        ),
        (
            "craft",
            "Лінорит на крафті",
            json!({"rubber": "lino", "ink": "pigment", "color": "#1d1b1a", "stock": "kraft", "pad": 1.1, "wear": 0.1, "dirt": 0.2}),
        ),
    ]
}
/// A print by a preset. The colour stays unless the preset has its own.
pub fn preset(id: &str, old: &Print) -> Result<Print, String> {
    let found = presets().into_iter().find(|p| p.0 == id);
    let (_, _, patch) = found.ok_or_else(|| format!("there is no preset {id}"))?;
    let base = Print {
        color: old.color.clone(),
        seed: old.seed,
        ..Print::default()
    };
    patched(&base, arguments(patch)?)
}
fn fields() -> Vec<Value> {
    let share = || number(0., 1., 0.01, "");
    let turn = |low: f64, high: f64| number(low, high, 1., "°");
    vec![
        field("rubber", "square.stack.3d.up", "Гума", "Матеріал", "What the face is made of: laser-cut rubber, smooth polymer, foam that holds ink in itself, hand-cut linoleum, or brass", choice(&[("laser", "Гума, лазер"), ("polymer", "Фотополімер"), ("flash", "Флеш, сама з чорнилом"), ("lino", "Лінолеум, вручну"), ("brass", "Латунь")])),
        field("depth", "arrow.up.and.line.horizontal.and.arrow.down", "Гума", "Глибина рельєфу", "How deep the ground between the letters is cut, in millimetres. If it is shallow and the hand heavy, the ground prints too", number(0.05, 2., 0.05, "мм")),
        field("wear", "circle.dotted", "Гума", "Зношеність", "How much of its edges has crumbled away", share()),
        field("dirt", "aqi.medium", "Гума", "Бруд і ворсинки", "Lint that leaves white specks and hairs, and ink between the letters", share()),
        field("ink", "drop", "Чорнило", "Чорнило", "water: an ordinary pad. quick: on alcohol. oil: thick, for metal. pigment: lies on the paper", choice(&[("water", "Водне"), ("quick", "Спиртове"), ("oil", "Олійне"), ("pigment", "Пігментне")])),
        field("color", "paintpalette", "Чорнило", "Колір", "#rrggbb, or empty for that of the ink", json!({"kind": "color"})),
        field("pad", "drop.halffull", "Чорнило", "Подушка", "How much ink the pad gives: 1 is a good one, below it is dry, above it drips", number(0.15, 2., 0.05, "")),
        field("nth", "number", "Чорнило", "Відбиток після подушки", "1 is fresh from the pad; each next one is paler", json!({"kind": "count", "min": 1, "max": 20})),
        field("faded", "sun.max", "Чорнило", "Вицвіло", "How far the print has faded with time", share()),
        field("press", "arrow.down.to.line", "Рука", "Натиск", "1 is ordinary", number(0.4, 2., 0.05, "")),
        field("lean", "rectangle.lefthalf.filled", "Рука", "Перекіс", "How much harder one side is pressed than the other", share()),
        field("lean_to", "location.north", "Рука", "Куди перекіс", "The heavy side: degrees from the top, clockwise", turn(0., 360.)),
        field("turn", "rotate.right", "Рука", "Поворот", "How the stamp is turned on the paper", turn(-180., 180.)),
        field("slip", "wind", "Рука", "Змазано на", "How far it slid before it was lifted, in millimetres", number(0., 4., 0.1, "мм")),
        field("slip_to", "arrow.up.right", "Рука", "Куди змазано", "Degrees from the top, clockwise", turn(0., 360.)),
        field("bounce", "square.on.square", "Рука", "Подвійний дотик", "How plainly it touched a second time", share()),
        field("stock", "doc", "Папір", "Папір", "The paper", choice(&[("office", "Офісний"), ("notebook", "Зошитовий"), ("glossy", "Глянцевий"), ("drawing", "Для малювання"), ("newsprint", "Газетний"), ("kraft", "Крафтовий")])),
        field("under", "square.3.layers.3d.down.right", "Папір", "Що під аркушем", "What the sheet lies on", choice(&[("sheets", "Інші аркуші"), ("pad", "Товстий блокнот"), ("table", "Дерев’яний стіл"), ("glass", "Скло"), ("cloth", "Тканина")])),
        field("seed", "dice", "Папір", "Варіант", "The same number gives the same print", json!({"kind": "whole", "min": 1, "max": 9999})),
    ]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pick {
    preset: String,
}
pub struct Prints;
impl Module for Prints {
    fn name(&self) -> &'static str {
        SLICE
    }
    fn clean(&self) -> Option<Value> {
        tidy(&Print::default()).ok()
    }
    fn check(&self, slice: &Value) -> Result<(), String> {
        let print = Print::deserialize(slice).map_err(|e| e.to_string())?;
        print.set().map(|_| ())
    }
    fn panel(&self) -> Value {
        let presets = presets().map(|p| json!({"id": p.0, "title": p.1}));
        let inks: Map<String, Value> = Ink::PADS
            .iter()
            .map(|(id, ink)| ((*id).into(), json!(ink.colour)))
            .collect();
        json!({"print": fields(), "presets": presets, "inks": inks})
    }
    fn commands(&self) -> Vec<Command> {
        let of = |properties: Value, required: Value| json!({"type": "object", "additionalProperties": false, "properties": properties, "required": required});
        vec![
            Command {
                name: "print_get",
                about: "Rubber, ink, hand and paper as they are now.",
                input: of(json!({}), json!([])),
                effect: Effect::Read,
            },
            Command {
                name: "print_preset",
                about: "Sets rubber, ink, hand and paper at once: neat, as in an office, in a hurry, from a dry pad, with too much ink, from an old archive, or lino on brown paper. The colour stays unless the preset has its own.",
                input: of(json!({"preset": {"type": "string", "enum": presets().map(|p| p.0)}}), json!(["preset"])),
                effect: Effect::Change,
            },
            Command {
                name: "print_set",
                about: "Changes some of rubber, ink, hand and paper.",
                input: of(Value::Object(schema(&fields())), json!([])),
                effect: Effect::Change,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let old = read(state)?;
        let new = match command {
            "print_get" => return Ok(tidy(&old)?.into()),
            "print_preset" => {
                let Pick { preset } = arguments(args)?;
                self::preset(&preset, &old)?
            }
            _ => patched(&old, arguments::<Map<String, Value>>(args)?)?,
        };
        state.put(SLICE, tidy(&new)?)?;
        Ok(json!({}).into())
    }
}
