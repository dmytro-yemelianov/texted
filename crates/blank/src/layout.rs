//! Puts blocks on sheets. Lengths are in millimetres from the left top corner of a sheet.
use crate::{
    font,
    form::{Align, Block, Form, Kind, Mark, Only, Place, Size},
};
use serde::{Deserialize, Serialize};

pub const POINT: f32 = 25.4 / 72.;
/// From one row of printed words to the next, as a share of their size.
const LEADING: f32 = 1.22;
/// Between blocks side by side.
const GUTTER: f32 = 4.;
/// How far over a line the foot of letters stands.
pub const OVER: f32 = 0.5;
const BOX: f32 = 3.8;
const MOST_SHEETS: usize = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// Text on lines.
    Lines,
    /// A letter to a box.
    Cells,
    /// A tick.
    Tick,
    /// A line under printed words.
    Underline,
    /// By a person's own hand.
    Sign,
    Stamp,
}
/// Where to write, and how. A PDF carries it in each of its fields.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Zone {
    /// That of the field: `name`, or `date.day`.
    pub name: String,
    pub block: String,
    pub label: String,
    pub hint: String,
    pub way: Way,
    /// Its left, top, width and height.
    pub rect: [f32; 4],
    pub required: bool,
    pub only: Only,
    /// How many lines, or boxes.
    pub count: u8,
    /// The most characters it takes; 0 if it does not matter.
    #[serde(default)]
    pub most: u8,
    /// With type, and never by hand.
    #[serde(default)]
    pub printed: bool,
    pub letter: f32,
    pub line: f32,
    pub align: Align,
    /// What a tick here stands for, in a choice.
    pub option: Option<String>,
    pub hand: String,
    pub tool: String,
    pub color: String,
}
#[derive(Clone, Debug)]
pub struct Words {
    pub at: [f32; 2],
    pub size: f32,
    pub bold: bool,
    pub text: String,
}
#[derive(Clone, Default, Debug)]
pub struct Sheet {
    pub words: Vec<Words>,
    pub lines: Vec<[f32; 4]>,
    /// Boxes as their left, top, width and height.
    pub boxes: Vec<[f32; 4]>,
    /// The same, with a broken line.
    pub broken: Vec<[f32; 4]>,
    pub zones: Vec<Zone>,
    /// Where each block is.
    pub blocks: Vec<(String, [f32; 4])>,
}
impl Sheet {
    fn take(&mut self, piece: Self, x: f32, y: f32) {
        let moved = |[a, b, c, d]: [f32; 4]| [a + x, b + y, c, d];
        self.words.extend(piece.words.into_iter().map(|w| Words {
            at: [w.at[0] + x, w.at[1] + y],
            ..w
        }));
        let lines = piece.lines.into_iter();
        self.lines
            .extend(lines.map(|[a, b, c, d]| [a + x, b + y, c + x, d + y]));
        self.boxes.extend(piece.boxes.into_iter().map(moved));
        self.broken.extend(piece.broken.into_iter().map(moved));
        self.zones.extend(piece.zones.into_iter().map(|z| Zone {
            rect: moved(z.rect),
            ..z
        }));
    }
}
pub struct Layout {
    pub size: [f32; 2],
    pub sheets: Vec<Sheet>,
}
pub fn lay(form: &Form) -> Result<Layout, String> {
    let size = form.paper();
    let [width, height] = size.map(|v| v - 2. * form.margin);
    if width < 30. || height < 30. {
        return Err("the margins leave no room on this sheet".into());
    }
    let mut sheets = vec![Sheet::default()];
    let mut y = 0.;
    let mut blocks = form.blocks.iter().peekable();
    while blocks.peek().is_some() {
        if blocks.next_if(|b| b.kind == Kind::Page).is_some() {
            sheets.push(Sheet::default());
            y = 0.;
            continue;
        }
        // As many as share a row.
        let (mut row, mut used) = (Vec::new(), 0);
        while let Some(b) = blocks.next_if(|b| b.kind != Kind::Page && used + b.span <= 12) {
            let whole = |spans: u8| f32::from(spans) / 12. * (width + GUTTER);
            let wide = whole(b.span) - GUTTER;
            let (piece, high) = piece(form, b, wide);
            row.push((b, whole(used), wide, piece, high));
            used += b.span;
        }
        // Words side by side stand on one line.
        let foot = row
            .iter()
            .filter_map(|r| foot(r.0, &r.3))
            .fold(0., f32::max);
        for (b, _, _, piece, high) in &mut row {
            let down = self::foot(b, piece).map_or(0., |own| foot - own);
            let mut moved = Sheet::default();
            moved.take(std::mem::take(piece), 0., down);
            (*piece, *high) = (moved, *high + down);
        }
        let high = row.iter().fold(0_f32, |h, r| h.max(r.4));
        if high > height {
            return Err(format!("{} is higher than a sheet", row[0].0.id));
        }
        if y + high > height + 0.01 {
            if sheets.len() == MOST_SHEETS {
                return Err(format!("{MOST_SHEETS} sheets are the most"));
            }
            sheets.push(Sheet::default());
            y = 0.;
        }
        let sheet = sheets.last_mut().expect("there is one");
        for (b, x, wide, piece, _) in row {
            let (x, y) = (x + form.margin, y + form.margin);
            sheet.take(piece, x, y);
            sheet.blocks.push((b.id.clone(), [x, y, wide, high]));
        }
        y += high + form.gap;
    }
    Ok(Layout { size, sheets })
}
/// Where the first words of a block stand, or would stand if it had any there.
fn foot(b: &Block, piece: &Sheet) -> Option<f32> {
    if matches!(b.kind, Kind::Rule | Kind::Space | Kind::Stamp | Kind::Page) {
        return None;
    }
    let words = piece.words.iter().map(|w| w.at[1]);
    let lines = piece
        .zones
        .iter()
        .filter(|z| matches!(z.way, Way::Lines | Way::Sign));
    let lines = lines.map(|z| z.rect[1] + z.line - OVER);
    words.chain(lines).min_by(f32::total_cmp)
}
fn shift(align: Align, room: f32) -> f32 {
    match align {
        Align::Start => 0.,
        Align::Center => room / 2.,
        Align::End => room,
    }
}
/// Rows of printed words, and how high they are together.
fn print(
    out: &mut Sheet,
    text: &str,
    [x, y, width]: [f32; 3],
    size: f32,
    bold: bool,
    align: Align,
) -> f32 {
    if text.trim().is_empty() {
        return 0.;
    }
    let rows = font::wrap(text, size, bold, width);
    let high = rows.len() as f32 * size * LEADING;
    for (i, text) in rows.into_iter().enumerate() {
        let room = width - font::width(&text, size, bold);
        let foot = y + (i as f32 + 0.5) * size * LEADING + 0.35 * size;
        out.words.push(Words {
            at: [x + shift(align, room), foot],
            size,
            bold,
            text,
        });
    }
    high
}
/// A block by itself, with its height.
fn piece(form: &Form, b: &Block, width: f32) -> (Sheet, f32) {
    let mut out = Sheet::default();
    let base = form.text * POINT;
    let size = base
        * match b.size {
            Size::Tiny => 0.7,
            Size::Small => 0.85,
            Size::Normal => 1.,
            Size::Large => 1.45,
        };
    let tiny = base * 0.68;
    let line = b.line.unwrap_or(form.line);
    let star = if b.required && form.stars { " *" } else { "" };
    let label = match b.label.trim() {
        "" => String::new(),
        label => format!("{label}{star}"),
    };
    let zone = |name: String, way: Way, rect: [f32; 4]| Zone {
        name,
        block: b.id.clone(),
        label: b.label.clone(),
        hint: b.hint.clone(),
        way,
        rect,
        required: b.required,
        only: b.only,
        count: 1,
        most: 0,
        printed: b.printed && b.kind == Kind::Line,
        letter: b.letter.unwrap_or(form.letter),
        line,
        align: b.align.unwrap_or(Align::Start),
        option: None,
        hand: form.hand.clone(),
        tool: form.tool.clone(),
        color: form.color.clone(),
    };
    let hint = |out: &mut Sheet, [x, y, width]: [f32; 3], align: Align| match form.hints {
        true => print(out, &b.hint, [x, y + 1.1, width], tiny, false, align),
        false => 0.,
    };
    let wide = font::width(&label, size, b.bold);
    // Where the zone begins, and how high the label over it is.
    let beside = |least: f32| b.place == Place::Before && wide + 1.5 + least <= width;
    let high = match b.kind {
        Kind::Title => {
            let align = b.align.unwrap_or(Align::Center);
            let size = if b.size == Size::Normal {
                1.3 * size
            } else {
                size
            };
            print(&mut out, &b.label, [0., 0., width], size, true, align)
        }
        Kind::Text => {
            let align = b.align.unwrap_or(Align::Start);
            print(&mut out, &b.label, [0., 0., width], size, b.bold, align)
        }
        Kind::Rule => {
            let align = b.align.unwrap_or(Align::Center);
            let y = print(&mut out, &b.label, [0., 0., width], size, b.bold, align);
            if b.dotted {
                let count = (width / font::width(".", size, false)) as usize;
                let dots = ".".repeat(count);
                y + print(&mut out, &dots, [0., y, width], size, false, align)
            } else {
                out.lines.push([0., y + 0.5, width, y + 0.5]);
                y + 1.
            }
        }
        Kind::Page => 0.,
        Kind::Space => b.height,
        Kind::Line | Kind::Sign | Kind::Lines => {
            let many = b.kind == Kind::Lines;
            let (mut x, mut y) = (0., 0.);
            let bar = many && b.bar;
            if bar {
                let high = f32::from(b.lines) * line;
                out.lines.push([1., 0., 1., high]);
                out.words.push(Words {
                    at: [2.5, line - OVER],
                    size,
                    bold: b.bold,
                    text: label.clone(),
                });
                x = 4. + wide;
            } else if !label.is_empty() && b.place != Place::Below || many {
                if !many && beside(width * 0.3) {
                    x = wide + 1.5;
                    out.words.push(Words {
                        at: [0., line - OVER],
                        size,
                        bold: b.bold,
                        text: label.clone(),
                    });
                } else {
                    y = print(
                        &mut out,
                        &label,
                        [0., 0., width],
                        size,
                        b.bold,
                        Align::Start,
                    );
                }
            }
            let count = if many { b.lines } else { 1 };
            let way = if b.kind == Kind::Sign {
                Way::Sign
            } else {
                Way::Lines
            };
            let room = f32::from(count) * line;
            out.zones.push(Zone {
                count,
                ..zone(b.field().into(), way, [x, y, width - x, room])
            });
            for i in (1..=count).filter(|_| b.ruled && !bar) {
                let y = y + f32::from(i) * line;
                out.lines.push([x, y, width, y]);
            }
            y += room;
            if b.place == Place::Below && !many {
                y += print(
                    &mut out,
                    &label,
                    [x, y + 0.3, width - x],
                    size,
                    b.bold,
                    Align::Center,
                );
            }
            y + hint(
                &mut out,
                [x, y, width - x],
                if many { Align::Start } else { Align::Center },
            )
        }
        Kind::Cells => {
            let count = f32::from(b.cells);
            let (mut x, mut y) = (0., 0.);
            if !label.is_empty() && b.place != Place::Below {
                if beside((count * line * 0.55).min(width * 0.9)) {
                    x = wide + 1.5;
                    out.words.push(Words {
                        at: [0., line * 0.5 + 0.35 * size],
                        size,
                        bold: b.bold,
                        text: label.clone(),
                    });
                } else {
                    y = print(
                        &mut out,
                        &label,
                        [0., 0., width],
                        size,
                        b.bold,
                        Align::Start,
                    ) + 0.5;
                }
            }
            let side = (line * 0.8).min((width - x) / count);
            let all = side * count;
            out.boxes.push([x, y, all, line]);
            for i in 1..b.cells {
                let x = x + f32::from(i) * side;
                out.lines.push([x, y, x, y + line]);
            }
            out.zones.push(Zone {
                count: b.cells,
                most: b.cells,
                ..zone(b.id.clone(), Way::Cells, [x, y, all, line])
            });
            y += line;
            if b.place == Place::Below {
                y += print(
                    &mut out,
                    &label,
                    [x, y + 0.3, width],
                    size,
                    b.bold,
                    Align::Start,
                );
            }
            y + hint(&mut out, [x, y, width - x], Align::Start)
        }
        Kind::Check => {
            let x = BOX + 1.8;
            let words = print(
                &mut out,
                &label,
                [x, 0., width - x],
                size,
                b.bold,
                Align::Start,
            );
            let y = ((size * LEADING - BOX) / 2.).max(0.);
            out.boxes.push([0., y, BOX, BOX]);
            out.zones
                .push(zone(b.id.clone(), Way::Tick, [0., y, BOX, BOX]));
            let y = words.max(y + BOX);
            y + hint(&mut out, [x, y, width - x], Align::Start)
        }
        Kind::Choice if b.mark == Mark::Underline => {
            // Options stay whole: their spaces are no place to break a row.
            const KEPT: char = '\u{e000}';
            let (mut text, mut from) = (String::new(), 0);
            for [at, to] in b.parts().unwrap_or_default() {
                text += &b.label[from..at];
                text.extend(
                    b.label[at..to]
                        .chars()
                        .map(|c| if c == ' ' { KEPT } else { c }),
                );
                from = to;
            }
            text += &b.label[from..];
            let rows = font::wrap(&text, size, b.bold, width);
            let mut options = b.options.iter().peekable();
            let high = size * LEADING + 0.6;
            let count = rows.len() as f32;
            for (i, row) in rows.into_iter().enumerate() {
                let row = row.replace(KEPT, " ");
                let room = width - font::width(&row, size, b.bold);
                let left = shift(b.align.unwrap_or(Align::Start), room);
                let foot = i as f32 * high + 0.5 * size * LEADING + 0.35 * size;
                let mut from = 0;
                while let Some(option) = options.peek() {
                    let Some(at) = row[from..].find(option.as_str()).map(|at| at + from) else {
                        break;
                    };
                    let x = left + font::width(&row[..at], size, b.bold);
                    let wide = font::width(option, size, b.bold);
                    let rect = [x, foot - 0.75 * size, wide, 0.75 * size + 1.];
                    let mut own = zone(b.field().into(), Way::Underline, rect);
                    if b.label.trim() == option.trim() {
                        (own.label, own.hint) = (b.hint.clone(), String::new());
                    }
                    own.option = options.next().cloned();
                    out.zones.push(own);
                    from = at + b.options[out.zones.len() - 1].len();
                }
                out.words.push(Words {
                    at: [left, foot],
                    size,
                    bold: b.bold,
                    text: row,
                });
            }
            let y = count * high;
            y + hint(&mut out, [0., y, width], Align::Start)
        }
        Kind::Choice => {
            let high = (size * LEADING).max(BOX) + 1.2;
            let foot = high / 2. + 0.35 * size;
            let (mut x, mut y) = (0., 0.);
            if !label.is_empty() && b.place != Place::Below {
                if beside(width * 0.25) {
                    x = wide + 4.;
                    out.words.push(Words {
                        at: [0., foot],
                        size,
                        bold: b.bold,
                        text: label.clone(),
                    });
                } else {
                    y = print(
                        &mut out,
                        &label,
                        [0., 0., width],
                        size,
                        b.bold,
                        Align::Start,
                    ) + 0.5;
                }
            }
            let left = x;
            for option in &b.options {
                let own = BOX + 1.5 + font::width(option, size, false);
                if x > left && x + own > width {
                    x = left;
                    y += high;
                }
                let at = [x, y + (high - BOX) / 2., BOX, BOX];
                out.boxes.push(at);
                out.zones.push(Zone {
                    option: Some(option.clone()),
                    ..zone(b.field().into(), Way::Tick, at)
                });
                let room = (width - x - BOX - 1.5).max(10.);
                let rows = font::wrap(option, size, false, room).len() as f32;
                print(
                    &mut out,
                    option,
                    [x + BOX + 1.5, y + (high - size * LEADING) / 2., room],
                    size,
                    false,
                    Align::Start,
                );
                y += (rows - 1.) * size * LEADING;
                x += own + 5.;
            }
            y += high;
            if b.place == Place::Below {
                y += print(
                    &mut out,
                    &label,
                    [0., y + 0.3, width],
                    size,
                    b.bold,
                    Align::Start,
                );
            }
            y + hint(&mut out, [left, y, width - left], Align::Start)
        }
        Kind::Date => {
            let word = |text: &str| font::width(text, size, false);
            // Of a birthday the century is not known beforehand.
            let (century, digits) = if b.full_year { (" ", 4) } else { (" 20", 2) };
            let signs = ["«", "» ", century, " р."];
            let printed: f32 = signs.iter().map(|s| word(s)).sum();
            let two = (form.letter * 3.6).max(6.5);
            let years = f32::from(digits) / 2.;
            let least = printed + (1. + years) * two + 14.;
            let (mut x, mut y) = (0., 0.);
            if !label.is_empty() && b.place != Place::Below {
                if beside(least) {
                    x = wide + 1.5;
                    out.words.push(Words {
                        at: [0., line - OVER],
                        size,
                        bold: b.bold,
                        text: label.clone(),
                    });
                } else {
                    y = print(
                        &mut out,
                        &label,
                        [0., 0., width],
                        size,
                        b.bold,
                        Align::Start,
                    );
                }
            }
            let (left, foot) = (x, y + line);
            let two = two.min((width - x - printed) / (3. + years));
            let month = (width - x - printed - (1. + years) * two).clamp(4., 34.);
            for (sign, part, wide) in [
                ("«", "day", two),
                ("» ", "month", month),
                (century, "year", years * two),
            ] {
                out.words.push(Words {
                    at: [x, foot - OVER],
                    size,
                    bold: false,
                    text: sign.into(),
                });
                x += word(sign);
                let only = if part == "month" {
                    Only::Any
                } else {
                    Only::Digits
                };
                let most = match part {
                    "day" => 2,
                    "month" => 0,
                    _ => digits,
                };
                out.zones.push(Zone {
                    only,
                    most,
                    align: Align::Center,
                    ..zone(
                        format!("{}.{part}", b.field()),
                        Way::Lines,
                        [x, y, wide, line],
                    )
                });
                out.lines.push([x, foot, x + wide, foot]);
                x += wide;
            }
            out.words.push(Words {
                at: [x, foot - OVER],
                size,
                bold: false,
                text: " р.".into(),
            });
            x += word(" р.");
            y += line;
            if b.place == Place::Below {
                y += print(
                    &mut out,
                    &label,
                    [left, y + 0.3, x - left],
                    size,
                    b.bold,
                    Align::Center,
                );
            }
            y + hint(&mut out, [left, y, width - left], Align::Start)
        }
        Kind::Stamp => {
            let at = [0., 0., width, b.height];
            if b.ruled {
                out.broken.push(at);
            }
            out.zones.push(zone(b.id.clone(), Way::Stamp, at));
            let mut all = Sheet::default();
            let mut high = print(
                &mut all,
                &label,
                [1., 0., width - 2.],
                size,
                b.bold,
                Align::Center,
            );
            high += hint(&mut all, [1., high, width - 2.], Align::Center);
            out.take(all, 0., (b.height - high) / 2.);
            b.height.max(high)
        }
    };
    (out, high)
}
