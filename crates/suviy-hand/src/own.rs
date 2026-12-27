//! A face made from letters someone wrote with a pen, one at a time.
//!
//! The recordings are kept as they came, so a better reading of them needs no new writing.
//! What comes out is an ordinary face: `face.toml` and one file of letters.
use crate::face::{curve, Error, Face, Source};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write};

/// Where the pen went without lifting: `x`, `y` up from the line of writing, both in heights
/// of a small letter, and the pressure, 1 for an ordinary one.
pub type Track = Vec<[f32; 3]>;

/// How often one letter can be written. Each writing is a form of it.
pub const MOST_TAKES: usize = 6;
const MOST_TRACKS: usize = 12;
const MOST_POINTS: usize = 4000;
/// The width of a line under an ordinary pressure, as half of it in heights of a small letter.
const LINE: f32 = 0.08;
/// Between points of an even track.
const STEP: f32 = 0.03;
/// How far the curve may leave the track.
const STRAY: f32 = 0.018;
/// A track shorter than this is a dot.
const DOT: f32 = 0.12;
const NAMES: [&str; MOST_TAKES] = ["first", "second", "third", "fourth", "fifth", "sixth"];
/// The folder and the id of the face.
pub const ID: &str = "own-hand";

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Alphabet {
    letters: BTreeMap<char, Vec<Vec<Track>>>,
}
/// A track made ready for the file: points, and whether the pen turns sharply there.
type Line = Vec<([f32; 3], bool)>;
#[derive(Clone, Copy, PartialEq, Debug)]
enum Exit {
    Lift,
    Base,
    High,
}
struct Form {
    lines: Vec<Line>,
    width: f32,
    exit: Exit,
    entry: Option<[f32; 2]>,
}

impl Alphabet {
    /// Keeps one more writing of a letter. False if there is nothing to keep, or no room.
    pub fn add(&mut self, ch: char, tracks: Vec<Track>) -> bool {
        let sound =
            |p: &[f32; 3]| p.iter().all(|v| v.is_finite()) && p[0].abs().max(p[1].abs()) < 8.;
        let tracks: Vec<_> = tracks.into_iter().filter(|t| !t.is_empty()).collect();
        let points: usize = tracks.iter().map(Vec::len).sum();
        let good = !ch.is_whitespace()
            && !ch.is_control()
            && (1..=MOST_TRACKS).contains(&tracks.len())
            && points <= MOST_POINTS
            && tracks.iter().flatten().all(sound);
        if !good || self.takes(ch) == MOST_TAKES {
            return false;
        }
        // A thousandth of a letter is finer than any glass, and keeps the file small.
        let round = |p: [f32; 3]| p.map(|v| (v * 1000.).round() / 1000.);
        let tracks = tracks
            .into_iter()
            .map(|t| t.into_iter().map(round).collect());
        self.letters.entry(ch).or_default().push(tracks.collect());
        true
    }
    /// Forgets the latest writing of a letter.
    pub fn take_back(&mut self, ch: char) -> bool {
        let Some(takes) = self.letters.get_mut(&ch) else {
            return false;
        };
        takes.pop();
        if takes.is_empty() {
            self.letters.remove(&ch);
        }
        true
    }
    /// How often a letter is written.
    pub fn takes(&self, ch: char) -> usize {
        self.letters.get(&ch).map_or(0, Vec::len)
    }
    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }
    /// Reads recordings that were kept, leaving out what `add` would refuse.
    pub fn read(json: &str) -> Result<Self, String> {
        let raw: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut own = Self::default();
        for (ch, takes) in raw.letters {
            for take in takes {
                own.add(ch, take);
            }
        }
        Ok(own)
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
    /// The text of the face's `face.toml`.
    pub fn passport(&self) -> String {
        format!(
            "# Made by Suviy from letters written with a pen.\nformat = 1\nid = \"{ID}\"\nname = \"Своя рука\"\nversion = \"1\"\nlicense = \"personal\"\n[pen]\nx_height = 0.33\nbaseline = 0.76\nslant = 0.0\nhair = {LINE}\nspace = 0.9\n[variation]\nstray = 0.012\nweight = 0.08\n[hurry]\nslant = 0.12\nlower = 0.06\n[joins]\nsag = 0.3\n[marks]\nsmall = 1.2\ncapital = 2.2\n"
        )
    }
    /// The text of the face's letters.
    pub fn letters(&self) -> String {
        let mut out = String::from(
            "# Made by Suviy from pen.json; write the letters again rather than mend this file.\n",
        );
        for (ch, takes) in &self.letters {
            let forms: Vec<_> = takes.iter().map(|take| form(*ch, take)).collect();
            let mut widths: Vec<_> = forms.iter().map(|f| f.width).collect();
            widths.sort_unstable_by(f32::total_cmp);
            let entry = forms[0].entry;
            let _ = write!(out, "\nletter {ch}  width {:.3}", widths[widths.len() / 2]);
            if let Some([x, y]) = entry {
                let _ = write!(out, "  entry {x:.3},{y:.3}");
            }
            let _ = writeln!(out);
            for (form, name) in forms.iter().zip(NAMES) {
                let exit = match form.exit {
                    Exit::Lift => "lift",
                    Exit::Base => "base",
                    Exit::High => "high",
                };
                let _ = writeln!(out, "  form {name}  exit {exit}");
                // Joins come to one place, whichever form they come to.
                let shift = entry.zip(form.entry).map_or(0., |(a, b)| a[0] - b[0]);
                let point = |([x, y, w], sharp): &([f32; 3], bool)| {
                    let turn = if *sharp { "!" } else { "" };
                    format!("{:.3},{y:.3},{w:.3}{turn}", x + shift)
                };
                let line = |l: &Line| l.iter().map(point).collect::<Vec<_>>().join(" ");
                let lines: Vec<_> = form.lines.iter().map(line).collect();
                let _ = writeln!(out, "    {}", lines.join(" ; "));
            }
        }
        out
    }
    pub fn face(&self) -> Result<Face, Error> {
        Face::read(&Source {
            face: ("face.toml", &self.passport()),
            rules: ("rules.toml", ""),
            letters: &[("pen.txt", &self.letters())],
        })
    }
}

fn far(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn length(track: &[[f32; 3]]) -> f32 {
    track.windows(2).map(|w| far(w[0], w[1])).sum()
}
/// The same track in even steps. A pen reports by time, so points crowd where it is slow.
fn even(track: &[[f32; 3]]) -> Track {
    let count = (length(track) / STEP).round().max(1.) as usize;
    let step = length(track) / count as f32;
    let mut out = vec![track[0]];
    let mut gone = 0.;
    for pair in track.windows(2) {
        let part = far(pair[0], pair[1]);
        while out.len() < count && gone + part >= out.len() as f32 * step {
            let t = ((out.len() as f32 * step - gone) / part.max(1e-6)).clamp(0., 1.);
            out.push(std::array::from_fn(|i| {
                pair[0][i] + (pair[1][i] - pair[0][i]) * t
            }));
        }
        gone += part;
    }
    out.push(track[track.len() - 1]);
    out
}
/// The points where the pen turns back or round a corner.
fn corners(track: &[[f32; 3]]) -> Vec<usize> {
    const REACH: usize = 4;
    let bend = |at: usize| {
        let (a, b, c) = (track[at - REACH], track[at], track[at + REACH]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let long = (u[0].hypot(u[1]) * v[0].hypot(v[1])).max(1e-6);
        (u[0] * v[0] + u[1] * v[1]) / long
    };
    if track.len() <= 2 * REACH {
        return Vec::new();
    }
    let range = REACH..track.len() - REACH;
    let bends: Vec<_> = range.clone().map(bend).collect();
    let lowest = |i: usize| {
        let near = &bends[i.saturating_sub(REACH)..(i + REACH + 1).min(bends.len())];
        near.iter().all(|b| *b >= bends[i])
    };
    let mut found: Vec<usize> = Vec::new();
    for at in range {
        let i = at - REACH;
        let apart = found.last().is_none_or(|last| at - last > REACH);
        // A small loop turns as fast as this, but not on the spot.
        if bends[i] < -0.35 && lowest(i) && apart {
            found.push(at);
        }
    }
    found
}
/// Takes the shaking of the glass out of a stretch without corners. Its ends stay.
fn calm(part: &[[f32; 3]]) -> Track {
    let mean = |at: usize| {
        let reach = 2.min(at).min(part.len() - 1 - at);
        let near = &part[at - reach..=at + reach];
        std::array::from_fn(|i| near.iter().map(|p| p[i]).sum::<f32>() / near.len() as f32)
    };
    (0..part.len()).map(mean).collect()
}
/// How far a point lies from a line.
fn off(p: [f32; 3], line: &[[f32; 3]]) -> f32 {
    let near = line.windows(2).map(|w| {
        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let along = (p[0] - w[0][0]) * dx + (p[1] - w[0][1]) * dy;
        let t = (along / (dx * dx + dy * dy).max(1e-9)).clamp(0., 1.);
        far(p, [w[0][0] + dx * t, w[0][1] + dy * t, 0.])
    });
    near.fold(f32::MAX, f32::min)
}
/// Fewer points, whose curve keeps to the track.
fn fewer(part: &[[f32; 3]]) -> Track {
    let last = part.len() - 1;
    let mut kept = vec![0, last];
    loop {
        let points: Track = kept.iter().map(|i| part[*i]).collect();
        let line = curve(&points);
        // Between two points that are neighbours already nothing can be added.
        let open = kept.windows(2).filter(|w| w[1] - w[0] > 2);
        let worst = open
            .flat_map(|w| w[0] + 1..w[1])
            .map(|i| (i, off(part[i], &line)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match worst {
            Some((at, off)) if off > STRAY && kept.len() < 40 => {
                // Even stretches make a better curve than the very worst point.
                let slot = kept.partition_point(|k| *k < at);
                let middle = (kept[slot - 1] + kept[slot]) / 2;
                kept.insert(slot, middle);
            }
            _ => return points,
        }
    }
}
fn line(track: &Track) -> Line {
    let width = |p: f32| LINE * (0.45 + 0.55 * p.clamp(0.2, 2.5));
    if length(track) < DOT {
        let count = track.len() as f32;
        let [x, y, p] = std::array::from_fn(|i| track.iter().map(|q| q[i]).sum::<f32>() / count);
        return vec![([x, y, 1.35 * width(p)], false)];
    }
    let track = even(track);
    let mut cuts = vec![0];
    cuts.extend(corners(&track));
    cuts.push(track.len() - 1);
    let mut out = Line::new();
    for (i, cut) in cuts.windows(2).enumerate() {
        let points = fewer(&calm(&track[cut[0]..=cut[1]]));
        if i > 0 {
            out.last_mut().expect("a stretch has points").1 = true;
        }
        let skip = usize::from(i > 0);
        out.extend(
            points
                .iter()
                .skip(skip)
                .map(|[x, y, p]| ([*x, *y, width(*p)], false)),
        );
    }
    out
}
/// Reads one writing of a letter.
fn form(ch: char, take: &[Track]) -> Form {
    let mut lines: Vec<_> = take.iter().map(line).collect();
    let small = ch.is_lowercase();
    let within = |low: f32, high: f32| {
        let all = lines.iter().flatten().map(|(p, _)| *p);
        let body = all.filter(|p| (low..=high).contains(&p[1]));
        body.fold(None, |span: Option<[f32; 2]>, p| {
            let [a, b] = span.unwrap_or([p[0]; 2]);
            Some([a.min(p[0]), b.max(p[0])])
        })
    };
    // Tails under the line and sweeps over it may reach over the neighbours.
    let top = if small { 1.2 } else { 2.4 };
    let [left, right] = within(-0.2, top)
        .or_else(|| within(f32::MIN, f32::MAX))
        .unwrap_or([0., 0.5]);
    // The next letter is a small one more often than not, and moves in under a wide top.
    let right = match within(-0.2, 1.2) {
        Some([_, low]) if !small => low.max(right - 0.35),
        _ => right,
    };
    const SIDE: f32 = 0.06;
    for (p, _) in lines.iter_mut().flatten() {
        p[0] += SIDE - left;
    }
    let wide = right - left;
    let end = |l: &Line| l[l.len() - 1].0;
    let leaving = lines
        .iter()
        .max_by(|a, b| end(a)[0].total_cmp(&end(b)[0]))
        .filter(|l| l.len() > 1);
    let exit = leaving
        .filter(|_| ch.is_alphabetic())
        .map_or(Exit::Lift, |l| {
            let ([x, y, _], [bx, by, _]) = (end(l), l[l.len() - 2].0);
            let on = (x - bx) / (x - bx).hypot(y - by).max(1e-6);
            let outside = x - SIDE > wide - 0.12;
            if outside && on > 0.25 && y < 0.55 {
                Exit::Base
            } else if small && (0.55..1.2).contains(&y) && x - SIDE > 0.45 * wide {
                Exit::High
            } else {
                Exit::Lift
            }
        });
    let body = lines.iter().find(|l| l.len() > 1).filter(|_| small);
    let entry = body.map(|l| {
        let [x, y, _] = l[0].0;
        if x - SIDE < 0.45 * wide {
            return [x, y];
        }
        // An oval begun on its right is joined at its crown, not across the middle.
        let points: Track = l.iter().map(|(p, _)| *p).collect();
        let crown = [SIDE + 0.2 * wide, 0.95, 0.];
        let near = curve(&points).into_iter();
        let near = near.min_by(|a, b| far(*a, crown).total_cmp(&far(*b, crown)));
        near.map_or([x, y], |p| [p[0], p[1]])
    });
    let gap = if exit == Exit::Lift { 0.12 } else { 0.08 };
    Form {
        lines,
        width: (wide + SIDE + gap).max(0.2),
        exit,
        entry,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{hands, noise};

    /// The plain hand's letter as a pen on glass would report it: crowded where it turns, and
    /// shaking a little.
    pub fn written(ch: char, take: u32) -> Vec<Track> {
        let strokes = hands::cursive().strokes(ch).unwrap();
        let shake = |i: usize, salt: u32| 0.008 * noise(take * 977 + i as u32 * 31 + salt);
        let track = |s: Vec<[f32; 3]>| {
            let points = s.iter().enumerate();
            let points = points.map(|(i, [x, y, _])| {
                let lean = 0.25 * y + 0.03 * take as f32 * y;
                [
                    x + lean + shake(i, 1),
                    y + shake(i, 2),
                    1. + 10. * shake(i, 3),
                ]
            });
            points.collect()
        };
        let mut tracks: Vec<Track> = strokes.into_iter().map(track).collect();
        // The plain hand leaves the way out to its joins; people write it with the letter.
        let ends = |t: &Track| t[t.len() - 1][0];
        let last = (0..tracks.len()).max_by(|a, b| ends(&tracks[*a]).total_cmp(&ends(&tracks[*b])));
        let last = &mut tracks[last.unwrap()];
        let [x, y, _] = last[last.len() - 1];
        if ch.is_lowercase() && y < 0.4 {
            last.extend((1..5).map(|i| {
                let i = i as f32;
                [x + 0.05 * i, y + 0.012 * i * i, 1.]
            }));
        }
        match ch {
            'і' => tracks.push(vec![[0.5, 1.5, 1.], [0.51, 1.49, 1.]]),
            'ї' => tracks.extend([0.3, 0.7].map(|x| vec![[x, 1.5, 1.], [x, 1.49, 1.]])),
            _ => {}
        }
        tracks
    }
    pub fn alphabet(chars: &str, takes: u32) -> Alphabet {
        let mut own = Alphabet::default();
        for ch in chars.chars() {
            for take in 0..takes {
                assert!(own.add(ch, written(ch, take)), "{ch}");
            }
        }
        own
    }
    const ALL: &str = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяАБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЮЯ0123456789.,!?abcdefghijklmnopqrstuvwxyz";

    #[test]
    fn a_written_alphabet_is_a_face_without_faults() {
        let face = alphabet(ALL, 3).face().unwrap();
        let report = face.check();
        assert!(report.faults.is_empty(), "{:#?}", report.faults);
        assert_eq!(face.forms('ж').len(), 3);
    }
    #[test]
    fn letters_keep_to_the_pen() {
        for ch in ALL.chars() {
            let take = written(ch, 1);
            let read = form(ch, &take);
            assert_eq!(read.lines.len(), take.len());
            let shift = read.lines[0][0].0[0] - take[0][0][0];
            for (line, track) in read.lines.iter().zip(&take) {
                if line.len() < 2 {
                    continue;
                }
                assert!(line.len() < 60, "{ch}: {} points", line.len());
                let mut path = Track::new();
                let mut part = Track::new();
                for (p, sharp) in line {
                    part.push(*p);
                    if *sharp {
                        path.extend(curve(&part));
                        part = vec![*p];
                    }
                }
                path.extend(curve(&part));
                for p in track {
                    let p = [p[0] + shift, p[1], 0.];
                    let off = off(p, &path);
                    assert!(off < 0.05, "{ch} strays by {off}");
                }
            }
        }
    }
    /// Keeps the face for `hand sheet` and `hand proof`.
    #[test]
    fn own_review() {
        let Some(dir) = std::env::var_os("SUVIY_OWN_REVIEW") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        // Recordings brought from a device are read again instead.
        let kept = std::fs::read_to_string(dir.join("pen.json"));
        let own = kept.map_or_else(|_| alphabet(ALL, 3), |k| Alphabet::read(&k).unwrap());
        std::fs::create_dir_all(dir.join("letters")).unwrap();
        std::fs::write(dir.join("face.toml"), own.passport()).unwrap();
        std::fs::write(dir.join("pen.json"), own.to_json()).unwrap();
        std::fs::write(dir.join("letters/pen.txt"), own.letters()).unwrap();
    }
    #[test]
    fn small_letters_join_and_signs_do_not() {
        let own = alphabet(ALL, 1);
        let exit = |ch| form(ch, &own.letters[&ch][0]).exit;
        for ch in "аилнмтшіуц".chars() {
            assert_eq!(exit(ch), Exit::Base, "{ch}");
        }
        assert_eq!(exit('.'), Exit::Lift);
        assert_eq!(exit('7'), Exit::Lift);
        // A letter that ends straight down on the line is printed, so nothing leaves it.
        let printed = vec![
            vec![[0., 1., 1.], [0., 0., 1.]],
            vec![[0.5, 1., 1.], [0.5, 0., 1.]],
        ];
        assert_eq!(form('п', &printed).exit, Exit::Lift);
    }
    #[test]
    fn dots_wait_for_the_word_to_end() {
        let face = alphabet("ії", 1).face().unwrap();
        for (ch, dots) in [('і', 1), ('ї', 2)] {
            let layers = face.render(ch, Default::default(), 1, 60., Default::default());
            let marks: Vec<_> = layers.iter().filter(|w| w.mark).collect();
            assert_eq!(marks.iter().map(|w| w.strokes.len()).sum::<usize>(), dots);
        }
    }
    #[test]
    fn recordings_come_back_and_broken_ones_do_not() {
        let mut own = alphabet("аб", 2);
        assert_eq!(Alphabet::read(&own.to_json()).unwrap(), own);
        assert!(!own.add('в', vec![]));
        assert!(!own.add('в', vec![vec![[f32::NAN, 0., 1.]]]));
        assert!(!own.add(' ', written('а', 0)));
        for _ in 2..MOST_TAKES {
            assert!(own.add('а', written('а', 0)));
        }
        assert!(!own.add('а', written('а', 0)));
        assert!(own.take_back('б') && own.take_back('б') && !own.take_back('б'));
        assert_eq!((own.takes('а'), own.takes('б')), (MOST_TAKES, 0));
        assert!(Alphabet::read("{").is_err());
    }
}
