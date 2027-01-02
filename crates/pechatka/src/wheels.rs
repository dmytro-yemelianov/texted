//! Parts that are set anew for each use: the date, the number, and letters put in by hand.
use crate::design::{Design, Kind, Part};

/// How a date is written: the id, and the second of January 2027 as an example.
pub const FORMATS: [(&str, &str); 6] = [
    ("month", "02 СІЧ 2027"),
    ("dots", "02.01.2027"),
    ("short", "02.01.27"),
    ("roman", "02.I.2027"),
    ("words", "2 січня 2027 р."),
    ("iso", "2027-01-02"),
];
const SHORT: [&str; 12] = [
    "СІЧ", "ЛЮТ", "БЕР", "КВІ", "ТРА", "ЧЕР", "ЛИП", "СЕР", "ВЕР", "ЖОВ", "ЛИС", "ГРУ",
];
const WORDS: [&str; 12] = [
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
const ROMAN: [&str; 12] = [
    "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
];
/// The day it is where the computer is.
fn today() -> [u16; 3] {
    // SAFETY: both only write into what they are given.
    let now = unsafe {
        let mut now = std::mem::zeroed::<libc::tm>();
        let time = libc::time(std::ptr::null_mut());
        libc::localtime_r(&time, &mut now);
        now
    };
    [now.tm_year + 1900, now.tm_mon + 1, now.tm_mday].map(|v| v.unsigned_abs() as u16)
}
/// The year, month and day of a text such as 2027-01-02.
pub fn date(text: &str) -> Result<[u16; 3], String> {
    if text.is_empty() {
        return Ok(today());
    }
    let wrong = || format!("{text}: a date looks like 2027-01-02, or is empty for today");
    let parts: Vec<&str> = text.split('-').collect();
    let digits = |p: &&str| p.bytes().all(|b| b.is_ascii_digit());
    let [year, month, day] = parts[..] else {
        return Err(wrong());
    };
    if [year.len(), month.len(), day.len()] != [4, 2, 2] || !parts.iter().all(digits) {
        return Err(wrong());
    }
    let [year, month, day] = [year, month, day].map(|p| p.parse::<u16>().unwrap_or(0));
    let long = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    match (1..=long).contains(&day) && year > 0 {
        true => Ok([year, month, day]),
        false => Err(wrong()),
    }
}
/// What is on the stamp now.
pub fn words(p: &Part) -> String {
    match p.kind {
        Kind::Date => {
            let [year, month, day] = date(&p.date).unwrap_or([2027, 1, 2]);
            let at = usize::from(month.clamp(1, 12)) - 1;
            match p.format.as_str() {
                "month" => format!("{day:02} {} {year}", SHORT[at]),
                "short" => format!("{day:02}.{month:02}.{:02}", year % 100),
                "roman" => format!("{day:02}.{}.{year}", ROMAN[at]),
                "words" => format!("{day} {} {year} р.", WORDS[at]),
                "iso" => format!("{year}-{month:02}-{day:02}"),
                _ => format!("{day:02}.{month:02}.{year}"),
            }
        }
        Kind::Number => format!("{}{:0long$}", p.label, p.next, long = p.digits.into()),
        _ => p.label.clone(),
    }
}
impl Design {
    pub fn counts(&self) -> bool {
        self.parts.iter().any(|p| p.kind == Kind::Number)
    }
    /// The stamp after so many prints: its numbers have gone on, as the wheels do.
    pub fn after(&self, prints: usize) -> Self {
        let mut next = self.clone();
        for p in next.parts.iter_mut().filter(|p| p.kind == Kind::Number) {
            let all = usize::from(p.done) + prints;
            let repeat = usize::from(p.repeat.max(1));
            let end = 10u64.pow(p.digits.into());
            let on = (all / repeat) as u64 * u64::from(p.step);
            p.next = ((u64::from(p.next) + on) % end) as u32;
            p.done = (all % repeat) as u8;
        }
        next
    }
}
