//! What is written: a text with signs such as `~~struck out~~`, and a number for each of its
//! characters. The number decides the shape of a letter, so what is written stays as it is
//! while the text around it changes, and looks the same when the file is opened again.
use rukopys_kernel::{arguments, Command, Effect, Module, Outcome, State};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use suviy_hand::signs::{self, Style};
use suviy_live::Known;

pub const SLICE: &str = "text";
/// About sixty pages.
pub const LONGEST: usize = 100_000;

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    /// The numbers of its characters, in runs: the first one and how many follow on.
    pub ids: Vec<[u32; 2]>,
    /// The number for the next new character.
    pub next: u32,
}
impl Text {
    fn numbers(&self) -> Vec<u32> {
        let runs = self.ids.iter();
        runs.flat_map(|&[first, count]| (0..count).map(move |i| first.wrapping_add(i)))
            .collect()
    }
    /// Makes the text `new`. What it shares with the old one at both ends stays as written.
    pub fn set(&mut self, new: &str) -> Result<(), String> {
        let new = tidy(new);
        if new.len() > LONGEST {
            return Err(format!(
                "the text has {} characters, and {LONGEST} is the most",
                new.len()
            ));
        }
        let old: Vec<char> = self.text.chars().collect();
        let same = |a: &mut dyn Iterator<Item = &char>, b: &mut dyn Iterator<Item = &char>| {
            a.zip(b).take_while(|(a, b)| a == b).count()
        };
        let head = same(&mut old.iter(), &mut new.iter());
        let left = old.len().min(new.len()) - head;
        let tail = same(&mut old.iter().rev(), &mut new.iter().rev()).min(left);
        let mut numbers = self.numbers();
        let fresh = new.len() - head - tail;
        let next = self.next;
        let own = (0..fresh as u32).map(|i| next.wrapping_add(i));
        numbers.splice(head..old.len() - tail, own);
        self.next = next.wrapping_add(fresh as u32);
        self.text = new.into_iter().collect();
        self.ids.clear();
        for number in numbers {
            match self.ids.last_mut() {
                Some([first, count]) if first.wrapping_add(*count) == number => *count += 1,
                _ => self.ids.push([number, 1]),
            }
        }
        Ok(())
    }
    /// The characters for the pen, without the signs. Another `seed`, another writing.
    pub fn letters(&self, seed: u32) -> Vec<Known> {
        let chars: Vec<char> = self.text.chars().collect();
        let marked = signs::read(&chars);
        let all = chars.iter().zip(&marked).zip(self.numbers());
        all.filter(|((_, marked), _)| !marked.sign)
            .map(|((&ch, marked), number)| Known {
                ch,
                seed: mix(number ^ seed.wrapping_mul(0x9e37_79b9)),
                styles: marked.styles,
                hurry: 0.,
            })
            .collect()
    }
}
fn mix(mut n: u32) -> u32 {
    n = (n ^ (n >> 16)).wrapping_mul(0x85eb_ca6b);
    n = (n ^ (n >> 13)).wrapping_mul(0xc2b2_ae35);
    n ^ (n >> 16)
}
/// One character for each letter: some systems give «й» as «и» and a breve apart.
fn tidy(text: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::new();
    for ch in text.chars() {
        let whole = match (out.last(), ch) {
            (Some('и'), '\u{306}') => Some('й'),
            (Some('И'), '\u{306}') => Some('Й'),
            (Some('і'), '\u{308}') => Some('ї'),
            (Some('І'), '\u{308}') => Some('Ї'),
            _ => None,
        };
        match (whole, ch) {
            (Some(whole), _) => *out.last_mut().expect("just seen") = whole,
            (_, '\r') => {}
            (_, '\t') => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

pub struct Texts;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Set {
    text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replace {
    find: String,
    with: String,
    #[serde(default)]
    all: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Styled {
    find: String,
    style: String,
    #[serde(default)]
    all: bool,
}
/// Puts `with` in place of `find`, which must be there once unless `all` is set.
fn replaced(text: &str, find: &str, with: &str, all: bool) -> Result<String, String> {
    if find.is_empty() {
        return Err("find is empty".into());
    }
    match text.matches(find).count() {
        0 => Err(format!("\"{find}\" is not in the text")),
        n if n > 1 && !all => Err(format!(
            "\"{find}\" is there {n} times: give more of the text around it, or set all"
        )),
        _ => Ok(text.replace(find, with)),
    }
}
impl Module for Texts {
    fn name(&self) -> &'static str {
        SLICE
    }
    fn clean(&self) -> Option<Value> {
        serde_json::to_value(Text::default()).ok()
    }
    fn check(&self, slice: &Value) -> Result<(), String> {
        let text = Text::deserialize(slice).map_err(|e| format!("text: {e}"))?;
        let length = text.text.chars().count();
        // Before the numbers are written out: a file may claim any count.
        let numbers: u64 = text.ids.iter().map(|r| u64::from(r[1])).sum();
        if length > LONGEST || numbers != length as u64 {
            return Err("text: its letters and their numbers do not match".into());
        }
        Ok(())
    }
    fn panel(&self) -> Value {
        let styles = Style::ALL.iter().zip(TITLES);
        let styles: Vec<_> = styles
            .map(|((_, id, [open, close]), title)| json!({"id": id, "title": title, "open": open, "close": close}))
            .collect();
        json!({ "styles": styles })
    }
    fn commands(&self) -> Vec<Command> {
        let styles: Vec<_> = Style::ALL.iter().map(|s| s.1).collect();
        let text = |about: &str| json!({"type": "string", "description": about});
        vec![
            Command {
                name: "text_get",
                about: "The text with its signs. Signs: __underline__ ==double== ^^wavy^^ ~~strike~~ ##scribble over## %%crosses%% ((ring)) [[frame]] **heavy hand** {{small words put in above the line}} ||rubbed out||. A pair must be inside one paragraph and close to the words.",
                input: json!({"type": "object", "properties": {}, "additionalProperties": false}),
                effect: Effect::Read,
            },
            Command {
                name: "text_set",
                about: "Puts a whole new text in place of the old one. Letters both share at the start and the end keep their shape. For a small change use text_replace.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["text"], "properties": {
                    "text": text("Plain text with line breaks; signs as in text_get")}}),
                effect: Effect::Change,
            },
            Command {
                name: "text_replace",
                about: "Replaces a part of the text; the rest stays as it is written.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["find", "with"], "properties": {
                    "find": text("Exactly as it is in the text, signs included"),
                    "with": text("What to write there; empty to take it out"),
                    "all": {"type": "boolean", "default": false, "description": "Every place, not only one"}}}),
                effect: Effect::Change,
            },
            Command {
                name: "text_style",
                about: "Marks words with the pen: underlines, strikes out, circles them and so on.",
                input: json!({"type": "object", "additionalProperties": false, "required": ["find", "style"], "properties": {
                    "find": text("The words, exactly as they are in the text"),
                    "style": {"type": "string", "enum": styles},
                    "all": {"type": "boolean", "default": false}}}),
                effect: Effect::Change,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let mut text: Text = state.read(SLICE)?;
        match command {
            "text_get" => return Ok(json!({ "text": text.text }).into()),
            "text_set" => text.set(&arguments::<Set>(args)?.text)?,
            "text_replace" => {
                let Replace { find, with, all } = arguments(args)?;
                let [find, with] = [find, with].map(|t| tidy(&t).into_iter().collect::<String>());
                let new = replaced(&text.text, &find, &with, all)?;
                text.set(&new)?;
            }
            _ => {
                let Styled { find, style, all } = arguments(args)?;
                let known = Style::ALL.iter().find(|s| s.1 == style);
                let [open, close] = known.ok_or(format!("there is no style \"{style}\""))?.2;
                let find: String = tidy(&find).into_iter().collect();
                if find.trim() != find || find.contains('\n') {
                    return Err(
                        "a style goes around words of one paragraph, without spaces at the ends"
                            .into(),
                    );
                }
                let new = replaced(&text.text, &find, &format!("{open}{find}{close}"), all)?;
                text.set(&new)?;
            }
        }
        let length = text.text.chars().count();
        state.put(SLICE, text)?;
        Ok(json!({ "characters": length }).into())
    }
}
/// What the styles are called in the window, in the order of [`Style::ALL`].
const TITLES: [&str; 11] = [
    "Підкреслити",
    "Підкреслити двічі",
    "Підкреслити хвилею",
    "Закреслити",
    "Вичеркати",
    "Закрити хрестиками",
    "Обвести",
    "Узяти в рамку",
    "Натиснути",
    "Вставити зверху",
    "Стерти",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_around_a_change_keep_their_shape() {
        let mut text = Text::default();
        text.set("Люба Маріє").unwrap();
        let old = text.letters(1);
        text.set("Люба моя Маріє").unwrap();
        let new = text.letters(1);
        assert_eq!(old[..5], new[..5]);
        assert_eq!(old[5..], new[9..]);
        assert_ne!(text.letters(2)[0].seed, new[0].seed);
        // Signs take no place and change no shape.
        text.set("Люба ~~моя~~ Маріє").unwrap();
        let struck = text.letters(1);
        assert_eq!(struck.len(), new.len());
        assert_eq!(struck[0], new[0]);
        assert!(struck[5].styles != 0);
    }
    #[test]
    fn letters_given_in_two_parts_become_whole() {
        let mut text = Text::default();
        text.set("и\u{306}і\u{308}\r\n\t").unwrap();
        assert_eq!(text.text, "йї\n ");
        assert!(Texts.check(&serde_json::to_value(&text).unwrap()).is_ok());
    }
    #[test]
    fn a_file_may_not_claim_more_numbers_than_letters() {
        let bad = json!({"text": "а", "ids": [[0, 4_000_000_000u32]], "next": 1});
        assert!(Texts.check(&bad).is_err());
    }
}
