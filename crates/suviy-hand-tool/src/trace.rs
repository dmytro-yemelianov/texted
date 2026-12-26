//! Reads letters off scanned pages. The author says where a letter stands and names a few
//! points the pen went through; the ink gives the rest.
mod ink;
mod route;
mod skeleton;
use ink::{Page, Patch};
use skeleton::{far, Lost};
use std::{collections::HashMap, path::Path, str::SplitWhitespace};

/// Pixels to an x-height that lines are looked for at.
const DETAIL: f32 = 36.;
/// How far a point may stray when a line is made of fewer, in x-heights.
const STRAY: f32 = 0.025;
const NAMES: [&str; 12] = [
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    "eleventh", "twelfth",
];

/// One letter on a page. Places are in pixels of the page, `y` down.
struct Mark {
    /// The line of the index it begins at.
    line: usize,
    page: String,
    unit: f32,
    letter: char,
    /// The corners of the part of the page with its ink.
    area: [f32; 4],
    base: f32,
    /// Where the letter's cell begins and ends.
    cell: [f32; 2],
    exit: Option<String>,
    fresh: bool,
    /// The hints are the letter itself: its ink has run together.
    exact: bool,
    strokes: Vec<Vec<[f32; 2]>>,
}
struct Form {
    width: f32,
    exit: Option<String>,
    fresh: bool,
    /// Place, width and whether the pen turns sharply, in x-heights with `y` up.
    strokes: Vec<Vec<([f32; 3], bool)>>,
}
pub struct Read {
    /// A file of letters.
    pub letters: String,
    pub forms: usize,
    /// What could not be read and why.
    pub lost: Vec<String>,
}

fn number(word: &str) -> Result<f32, String> {
    let number = word.parse().ok().filter(|n: &f32| n.is_finite());
    number.ok_or(format!("«{word}» is no number"))
}
fn pair(word: &str) -> Result<[f32; 2], String> {
    let (a, b) = word.split_once(',').ok_or(format!("«{word}» is no x,y"))?;
    Ok([number(a)?, number(b)?])
}
fn value<'a>(name: &str, words: &mut SplitWhitespace<'a>) -> Result<&'a str, String> {
    words.next().ok_or(format!("{name} needs a value"))
}
/// Reads an index. Errors name its line.
fn marks(text: &str) -> Result<Vec<Mark>, (usize, String)> {
    let mut marks: Vec<Mark> = Vec::new();
    let mut page: Option<(String, Option<f32>)> = None;
    for (at, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default();
        let mut words = line.split_whitespace();
        let mut read = || -> Result<(), String> {
            let Some(first) = words.next() else {
                return Ok(());
            };
            match first {
                "page" => {
                    let file = value("page", &mut words)?.to_owned();
                    let unit = match words.next() {
                        Some("unit") => Some(number(value("unit", &mut words)?)?),
                        Some(word) => return Err(format!("«{word}» is not known here")),
                        None => None,
                    };
                    page = Some((file, unit));
                }
                "letter" => {
                    let (page, usual) = page.clone().ok_or("a letter before any page")?;
                    let letter = value("letter", &mut words)?;
                    let mut chars = letter.chars();
                    let (Some(letter), None) = (chars.next(), chars.next()) else {
                        return Err(format!("«{letter}» is not one character"));
                    };
                    let (mut unit, mut area, mut base, mut cell) = (usual, None, None, None);
                    let (mut exit, mut fresh, mut exact) = (None, false, false);
                    while let Some(word) = words.next() {
                        match word {
                            "box" => {
                                let [a, b] = pair(value(word, &mut words)?)?;
                                let [c, d] = pair(value(word, &mut words)?)?;
                                area = Some([a.min(c), b.min(d), a.max(c), b.max(d)]);
                            }
                            "base" => base = Some(number(value(word, &mut words)?)?),
                            "cell" => cell = Some(pair(value(word, &mut words)?)?),
                            "unit" => unit = Some(number(value(word, &mut words)?)?),
                            "exit" => {
                                let way = value(word, &mut words)?;
                                if !["base", "high", "lift"].contains(&way) {
                                    return Err(format!("«{way}» is no exit"));
                                }
                                exit = Some(way.to_owned()).filter(|way| way != "lift");
                            }
                            "fresh" => fresh = true,
                            "exact" => exact = true,
                            _ => return Err(format!("«{word}» is not known here")),
                        }
                    }
                    let area = area.ok_or("the letter has no box")?;
                    let unit = unit.ok_or("neither the page nor the letter has a unit")?;
                    let [w, h] = [area[2] - area[0], area[3] - area[1]].map(|d| d / unit);
                    if !(unit >= 4. && w > 0. && h > 0. && w < 12. && h < 12.) {
                        return Err("the box and the unit do not fit a letter".into());
                    }
                    marks.push(Mark {
                        line: at + 1,
                        page,
                        unit,
                        letter,
                        area,
                        base: base.ok_or("the letter has no base")?,
                        cell: cell.unwrap_or([area[0], area[2]]),
                        exit,
                        fresh,
                        exact,
                        strokes: vec![Vec::new()],
                    });
                }
                _ => {
                    let mark = marks.last_mut().ok_or("points before any letter")?;
                    for word in std::iter::once(first).chain(words.by_ref()) {
                        match word {
                            ";" => mark.strokes.push(Vec::new()),
                            _ => mark.strokes.last_mut().unwrap().push(pair(word)?),
                        }
                    }
                }
            }
            Ok(())
        };
        read().map_err(|e| (at + 1, e))?;
    }
    for mark in &mut marks {
        mark.strokes.retain(|s| !s.is_empty());
        if mark.strokes.is_empty() {
            return Err((mark.line, format!("«{}» has no points", mark.letter)));
        }
    }
    Ok(marks)
}

/// Fewer points that keep to the line (Douglas and Peucker, 1973).
fn fewer(path: &[[f32; 2]], stray: f32) -> Vec<[f32; 2]> {
    let (&[ax, ay], &[bx, by]) = (&path[0], &path[path.len() - 1]);
    let (dx, dy) = (bx - ax, by - ay);
    let long = dx * dx + dy * dy;
    let off = |&[x, y]: &[f32; 2]| {
        let along = ((x - ax) * dx + (y - ay) * dy) / long.max(1e-9);
        let along = along.clamp(0., 1.);
        far([x, y], [ax + dx * along, ay + dy * along])
    };
    let farthest = path
        .iter()
        .map(off)
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1));
    match farthest {
        Some((at, off)) if off > stray && at > 0 && at + 1 < path.len() => {
            let mut left = fewer(&path[..=at], stray);
            left.pop();
            left.extend(fewer(&path[at..], stray));
            left
        }
        _ if path.len() > 1 => vec![path[0], path[path.len() - 1]],
        _ => path.to_vec(),
    }
}
/// Takes the steps of single pixels out of a line. Its ends and sharp turns stay.
fn smooth(path: &[[f32; 2]], reach: usize) -> Vec<[f32; 2]> {
    let mean = |at: usize| {
        let near = reach.min(at).min(path.len() - 1 - at);
        let part = &path[at - near..=at + near];
        let sum = part.iter().fold([0.; 2], |s, p| [s[0] + p[0], s[1] + p[1]]);
        let mean = sum.map(|v| v / part.len() as f32);
        // At a point the pen turns back from, the middle lies well inside.
        if far(mean, path[at]) > reach as f32 * 0.3 {
            path[at]
        } else {
            mean
        }
    };
    (0..path.len()).map(mean).collect()
}
fn sharp(before: [f32; 2], at: [f32; 2], after: [f32; 2]) -> bool {
    let (a, b) = (
        [at[0] - before[0], at[1] - before[1]],
        [after[0] - at[0], after[1] - at[1]],
    );
    a[0] * b[0] + a[1] * b[1] < 0.
}

fn form(page: &Page, mark: &Mark) -> Result<Form, String> {
    let unit = mark.unit;
    let scale = (DETAIL / unit).round().max(1.);
    let patch = Patch::cut(page, mark.area, scale);
    let mut strokes = Vec::new();
    for hints in &mark.strokes {
        let points: Vec<_> = hints.iter().map(|p| patch.here(*p)).collect();
        let span: f32 = hints.windows(2).map(|w| far(w[0], w[1])).sum();
        // A dot has no middle line to follow.
        let path = if mark.exact || span < 0.35 * unit {
            points
        } else {
            let whole = unit * scale;
            let lost = |lost| {
                let (at, why) = match lost {
                    Lost::NoInk(at) => (at, "no ink near"),
                    Lost::Broken(at) => (at, "the ink breaks before"),
                };
                let [x, y] = hints[at];
                format!("{why} {x},{y}")
            };
            let (lines, ends) = skeleton::lines(&patch, &points, whole).map_err(lost)?;
            let path = route::route(&lines, &ends, whole, mark.strokes.len() == 1);
            let path = path.ok_or("the ink is too tangled, add `exact` and all its points")?;
            fewer(&smooth(&path, (whole * 0.08) as usize), STRAY * whole)
        };
        let widths: Vec<_> = path.iter().map(|p| patch.thickness(*p) / unit).collect();
        let mut order = widths.clone();
        order.sort_unstable_by(f32::total_cmp);
        let usual = order[order.len() / 2].max(0.04);
        let stroke = path.iter().enumerate().map(|(i, p)| {
            let turn = i > 0 && i + 1 < path.len() && sharp(path[i - 1], *p, path[i + 1]);
            // Where lines meet the ink is wider than the pen, and it runs out at the ends.
            let width = widths[i].clamp(0.6 * usual, 1.5 * usual);
            let [x, y] = patch.on_page(*p);
            let place = [(x - mark.cell[0]) / unit, (mark.base - y) / unit, width];
            (place, turn)
        });
        strokes.push(stroke.collect());
    }
    Ok(Form {
        width: (mark.cell[1] - mark.cell[0]) / unit,
        exit: mark.exit.clone(),
        fresh: mark.fresh,
        strokes,
    })
}
fn write(letters: &[(char, Vec<Form>)]) -> String {
    use std::fmt::Write;
    let mut out = String::from("# Read by `hand trace`; mend the index, not this file.\n");
    for (letter, forms) in letters {
        let mut widths: Vec<_> = forms.iter().map(|f| f.width).collect();
        widths.sort_unstable_by(f32::total_cmp);
        let first = &forms[0];
        let _ = write!(
            out,
            "\nletter {letter}  width {:.3}",
            widths[widths.len() / 2]
        );
        let entry = first.strokes[0][0].0;
        let joins = letter.is_lowercase() && !first.fresh;
        if joins {
            let _ = write!(out, "  entry {:.3},{:.3}", entry[0], entry[1]);
        }
        let way = |exit: &Option<String>| exit.clone().unwrap_or("lift".into());
        let _ = writeln!(out, "  exit {}", way(&first.exit));
        for (number, form) in forms.iter().enumerate() {
            let name = NAMES.get(number).map(|n| n.to_string());
            let name = name.unwrap_or_else(|| format!("form-{}", number + 1));
            let _ = write!(out, "  form {name}");
            if form.exit != first.exit {
                let _ = write!(out, "  exit {}", way(&form.exit));
            }
            // Joins come to one place, whichever form they come to.
            let shift = if joins {
                entry[0] - form.strokes[0][0].0[0]
            } else {
                0.
            };
            let point = |([x, y, w], turn): &([f32; 3], bool)| {
                let turn = if *turn { "!" } else { "" };
                format!("{:.3},{y:.3},{w:.3}{turn}", x + shift)
            };
            let stroke = |s: &Vec<_>| s.iter().map(point).collect::<Vec<_>>().join(" ");
            let strokes: Vec<_> = form.strokes.iter().map(stroke).collect();
            let _ = writeln!(out, "\n    {}", strokes.join(" ; "));
        }
    }
    out
}
/// Reads every letter of an index. Pages are looked for next to it.
pub fn read(index: &Path) -> Result<Read, String> {
    let name = index.display();
    let text = std::fs::read_to_string(index).map_err(|e| format!("{name}: {e}"))?;
    let marks = marks(&text).map_err(|(line, e)| format!("{name}:{line}: {e}"))?;
    let folder = index.parent().unwrap_or(Path::new("."));
    let mut pages: HashMap<&str, Page> = HashMap::new();
    let mut letters: Vec<(char, Vec<Form>)> = Vec::new();
    let mut lost = Vec::new();
    for mark in &marks {
        if !pages.contains_key(&mark.page[..]) {
            let page = Page::open(&folder.join(&mark.page));
            let page = page.map_err(|e| format!("{name}:{}: {e}", mark.line))?;
            pages.insert(&mark.page, page);
        }
        match form(&pages[&mark.page[..]], mark) {
            Ok(form) => match letters.iter_mut().find(|(c, _)| *c == mark.letter) {
                Some((_, forms)) => forms.push(form),
                None => letters.push((mark.letter, vec![form])),
            },
            Err(why) => lost.push(format!("{name}:{}: «{}»: {why}", mark.line, mark.letter)),
        }
    }
    Ok(Read {
        letters: write(&letters),
        forms: marks.len() - lost.len(),
        lost,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{Color, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

    /// A page with lines drawn on it. An x-height is 20 pixels.
    fn page(lines: &[&[[f32; 2]]]) -> Page {
        let mut map = Pixmap::new(120, 80).unwrap();
        map.fill(Color::from_rgba8(230, 220, 200, 255));
        let mut paint = Paint::default();
        paint.set_color_rgba8(40, 40, 50, 255);
        let stroke = Stroke {
            width: 3.,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        for line in lines {
            let mut path = PathBuilder::new();
            path.move_to(line[0][0], line[0][1]);
            line[1..].iter().for_each(|p| path.line_to(p[0], p[1]));
            let path = path.finish().unwrap();
            map.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
        Page::new(&map)
    }
    fn trace(page: &Page, points: &str) -> Result<Form, String> {
        let index = format!("page p\nletter о  box 5,5 115,75  base 60  unit 20\n {points}");
        form(page, &marks(&index).unwrap()[0])
    }
    /// The traced points on the page again.
    fn places(form: &Form, stroke: usize) -> Vec<[f32; 2]> {
        let back = |&([x, y, _], _): &([f32; 3], bool)| [x * 20. + 5., 60. - y * 20.];
        form.strokes[stroke].iter().map(back).collect()
    }
    fn passes(path: &[[f32; 2]], points: &[[f32; 2]]) {
        let mut from = 0;
        for &p in points {
            let near = path[from..].iter().position(|q| far(*q, p) < 3.5);
            from += near.unwrap_or_else(|| panic!("{p:?} not in order in {path:?}"));
        }
    }

    #[test]
    fn a_loop_is_followed_the_way_a_pen_goes() {
        // Up to the right, round the top and down across itself, as in «в».
        let line: &[[f32; 2]] = &[
            [20., 60.],
            [60., 30.],
            [60., 14.],
            [44., 14.],
            [44., 60.],
            [80., 60.],
        ];
        let form = trace(&page(&[line]), "20,60 80,60").unwrap();
        passes(&places(&form, 0), line);
        // Wider at the crossing, so not every point tells the pen.
        let mut widths: Vec<_> = form.strokes[0].iter().map(|p| p.0[2]).collect();
        widths.sort_unstable_by(f32::total_cmp);
        let width = widths[widths.len() / 2];
        assert!((0.1..0.2).contains(&width), "{width}");
    }
    #[test]
    fn a_line_is_led_over_a_gap_but_not_over_a_space() {
        let near = page(&[&[[20., 40.], [50., 40.]], &[[60., 40.], [90., 40.]]]);
        let form = trace(&near, "20,40 90,40").unwrap();
        passes(&places(&form, 0), &[[20., 40.], [90., 40.]]);
        let wide = page(&[&[[20., 40.], [40., 40.]], &[[80., 40.], [100., 40.]]]);
        let why = trace(&wide, "20,40 100,40").err().unwrap();
        assert_eq!(why, "the ink breaks before 100,40");
        let why = trace(&wide, "20,40 60,70").err().unwrap();
        assert_eq!(why, "no ink near 60,70");
    }
    #[test]
    fn hints_turn_the_pen_round_a_ring() {
        let ring: &[[f32; 2]] = &[[40., 20.], [20., 40.], [40., 60.], [60., 40.], [40., 20.]];
        let page = page(&[ring]);
        let form = trace(&page, "40,20 20,40 60,40 40,20").unwrap();
        passes(&places(&form, 0), ring);
        let form = trace(&page, "40,20 60,40 20,40 40,20").unwrap();
        let back: Vec<_> = ring.iter().rev().copied().collect();
        passes(&places(&form, 0), &back);
    }
    #[test]
    fn a_stroke_leaves_the_others_alone() {
        let (post, bar) = ([[40., 20.], [40., 60.]], [[20., 20.], [70., 20.]]);
        let form = trace(&page(&[&post, &bar]), "40,20 40,60 ; 20,20 70,20").unwrap();
        assert!(places(&form, 0).iter().all(|p| (p[0] - 40.).abs() < 3.));
        assert!(places(&form, 1).iter().all(|p| (p[1] - 20.).abs() < 3.));
    }
    #[test]
    fn the_index_names_its_mistakes() {
        let wrong = |text| marks(text).err().unwrap();
        assert_eq!(wrong("letter а").1, "a letter before any page");
        let (line, why) = wrong("page p  unit 20\n\nletter а  base 1");
        assert_eq!((line, &why[..]), (3, "the letter has no box"));
        let (line, why) = wrong("page p\nletter а box 0,0 9,9 base 9 unit 9\n 1,1 2;2");
        assert_eq!((line, &why[..]), (3, "«2;2» is no x,y"));
        let (line, why) = wrong("page p\nletter а box 0,0 9,9 base 9 unit 9");
        assert_eq!((line, &why[..]), (2, "«а» has no points"));
        assert!(marks("page p\nletter а box 0,0 9,9 base 9 unit nan\n 1,1").is_err());
    }
    #[test]
    fn traced_letters_are_a_face() {
        let page = page(&[&[[20., 40.], [40., 20.], [40., 60.], [70., 50.]]]);
        let form = || trace(&page, "20,40 70,50").unwrap();
        let letters = write(&[('а', vec![form(), form()])]);
        let face = "format = 1\nid = \"t\"\nname = \"T\"\nversion = \"1\"\nlicense = \"MIT\"\n[pen]\nx_height = 0.3\nbaseline = 0.76\nslant = 0.0\nhair = 0.03\n";
        let face = suviy_hand::Face::read(&suviy_hand::Source {
            face: ("face.toml", face),
            rules: ("rules.toml", ""),
            letters: &[("letters.txt", &letters)],
        });
        assert_eq!(face.unwrap().forms('а'), ["first", "second"]);
    }
}
