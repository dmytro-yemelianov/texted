//! The middle line of ink, as lines between the points where the pen may turn off.
use super::ink::Patch;
use std::collections::{BTreeMap, BTreeSet};

type Pixel = (i32, i32);
const AROUND: [Pixel; 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

pub struct Line {
    pub ends: [usize; 2],
    pub path: Vec<[f32; 2]>,
}
impl Line {
    pub fn length(&self) -> f32 {
        length(&self.path)
    }
}
pub fn length(path: &[[f32; 2]]) -> f32 {
    path.windows(2).map(|w| far(w[0], w[1])).sum()
}
pub fn far(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Why no line leads through the hints.
#[derive(Debug, PartialEq)]
pub enum Lost {
    /// No ink near the hint with this number.
    NoInk(usize),
    /// The ink breaks for too long before the hint with this number.
    Broken(usize),
}

/// Thins ink to lines one pixel wide (Zhang and Suen, 1984).
fn thin(patch: &Patch) -> BTreeSet<Pixel> {
    let (w, h) = (patch.width, patch.height);
    let mut ink = patch.ink.clone();
    loop {
        let mut changed = false;
        for step in 0..2 {
            let mut gone = Vec::new();
            for at in (w..w * (h - 1)).filter(|&at| ink[at]) {
                let p = AROUND.map(|(x, y)| ink[(at as i32 + y * w as i32 + x) as usize]);
                let count = p.iter().filter(|p| **p).count();
                let turns = (0..8).filter(|&i| !p[i] && p[(i + 1) % 8]).count();
                let [n, _, e, _, s, _, west, _] = p;
                let open = if step == 0 {
                    !(e && s) || !(n || west)
                } else {
                    !(n && west) || !(e || s)
                };
                if (2..=6).contains(&count) && turns == 1 && open {
                    gone.push(at);
                }
            }
            changed |= !gone.is_empty();
            for at in gone {
                ink[at] = false;
            }
        }
        if !changed {
            break;
        }
    }
    let line = (0..ink.len()).filter(|&at| ink[at]);
    line.map(|at| ((at % w) as i32, (at / w) as i32)).collect()
}
/// The pixels a line goes on to. A corner cut by a diagonal is no fork.
fn next(line: &BTreeSet<Pixel>, (x, y): Pixel) -> Vec<Pixel> {
    let on = |&(dx, dy): &Pixel| line.contains(&(x + dx, y + dy));
    let straight = |(dx, dy): Pixel| dx == 0 || dy == 0;
    let near = AROUND.iter().copied().filter(on);
    near.filter(|&(dx, dy)| straight((dx, dy)) || !(on(&(dx, 0)) || on(&(0, dy))))
        .map(|(dx, dy)| (x + dx, y + dy))
        .collect()
}
fn point((x, y): Pixel) -> [f32; 2] {
    [x as f32, y as f32]
}
fn parts(line: &BTreeSet<Pixel>) -> BTreeMap<Pixel, usize> {
    let mut part = BTreeMap::new();
    for (number, &start) in line.iter().enumerate() {
        let mut open = vec![start];
        while let Some(p) = open.pop() {
            if let std::collections::btree_map::Entry::Vacant(v) = part.entry(p) {
                v.insert(number);
                open.extend(next(line, p));
            }
        }
    }
    part
}
/// Leads the line over gaps in the ink until it reaches every hint.
fn bridge(line: &mut BTreeSet<Pixel>, hints: &[Pixel], widest: f32) -> Result<(), Lost> {
    loop {
        let part = parts(line);
        let own = part[&hints[0]];
        let Some(lost) = hints.iter().position(|h| part[h] != own) else {
            return Ok(());
        };
        let (here, there): (Vec<_>, Vec<_>) = line.iter().partition(|p| part[p] == own);
        let links = here
            .iter()
            .flat_map(|&a| there.iter().map(move |&b| (a, b)));
        let gap = |&(a, b): &(Pixel, Pixel)| far(point(a), point(b));
        let link = links.min_by(|a, b| gap(a).total_cmp(&gap(b)));
        let (a, b) = link
            .filter(|link| gap(link) <= widest)
            .ok_or(Lost::Broken(lost))?;
        let steps = (a.0 - b.0).abs().max((a.1 - b.1).abs());
        for i in 1..steps {
            let mix =
                |a: i32, b: i32| a + ((b - a) as f32 * i as f32 / steps as f32).round() as i32;
            line.insert((mix(a.0, b.0), mix(a.1, b.1)));
        }
    }
}

/// Lines and the ends the hints fall on. `unit` is the x-height in pixels of the patch.
pub fn lines(
    patch: &Patch,
    hints: &[[f32; 2]],
    unit: f32,
) -> Result<(Vec<Line>, Vec<usize>), Lost> {
    let mut line = thin(patch);
    let nearest = |(number, hint): (usize, &[f32; 2])| {
        let gap = |p: &Pixel| far(point(*p), *hint);
        let near = line.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)));
        near.copied()
            .filter(|p| gap(p) <= 0.5 * unit)
            .ok_or(Lost::NoInk(number))
    };
    let hints: Vec<_> = hints
        .iter()
        .enumerate()
        .map(nearest)
        .collect::<Result<_, _>>()?;
    bridge(&mut line, &hints, unit)?;
    let part = parts(&line);
    line.retain(|p| part[p] == part[&hints[0]]);

    // Forks, loose ends and hints are where lines meet. Forks lie several pixels together.
    let mut meet: BTreeMap<Pixel, usize> = BTreeMap::new();
    let ends = |p: &Pixel| next(&line, *p).len() != 2 || hints.contains(p);
    let mut count = 0;
    for &p in line.iter().filter(|p| ends(p)) {
        if meet.contains_key(&p) {
            continue;
        }
        let mut open = vec![p];
        while let Some(p) = open.pop() {
            if meet.insert(p, count).is_none() && next(&line, p).len() > 2 {
                let forks = next(&line, p).into_iter();
                open.extend(forks.filter(|q| next(&line, *q).len() > 2 && !meet.contains_key(q)));
            }
        }
        count += 1;
    }
    let mut lines = Vec::new();
    let mut walked = BTreeSet::new();
    for (&start, &from) in &meet {
        for step in next(&line, start) {
            if walked.contains(&(start, step)) || meet.get(&step) == Some(&from) {
                continue;
            }
            let mut path = vec![start, step];
            while !meet.contains_key(&path[path.len() - 1]) {
                let [before, here] = [path[path.len() - 2], path[path.len() - 1]];
                match next(&line, here).into_iter().find(|p| *p != before) {
                    Some(p) => path.push(p),
                    None => break,
                }
            }
            let [before, last] = [path[path.len() - 2], path[path.len() - 1]];
            walked.insert((last, before));
            if let Some(&to) = meet.get(&last) {
                lines.push(Line {
                    ends: [from, to],
                    path: path.into_iter().map(point).collect(),
                });
            }
        }
    }
    let mut hints: Vec<_> = hints.iter().map(|h| meet[h]).collect();
    tidy(&mut lines, &hints, 0.18 * unit);
    join_forks(patch, &mut lines, &mut hints);
    Ok((lines, hints))
}
/// Takes off spurs shorter than `shortest` and joins what they kept apart.
fn tidy(lines: &mut Vec<Line>, hints: &[usize], shortest: f32) {
    loop {
        let mut meets: BTreeMap<usize, usize> = BTreeMap::new();
        for end in lines.iter().flat_map(|l| l.ends) {
            *meets.entry(end).or_default() += 1;
        }
        let spur = |l: &Line| {
            let loose = |end| meets[&end] == 1 && !hints.contains(&end);
            l.ends[0] != l.ends[1]
                && (loose(l.ends[0]) || loose(l.ends[1]))
                && l.length() < shortest
        };
        let spurs = lines.iter().enumerate().filter(|(_, l)| spur(l));
        let least = spurs.min_by(|a, b| a.1.length().total_cmp(&b.1.length()));
        if let Some((at, _)) = least {
            lines.remove(at);
            continue;
        }
        let through = meets.iter().find(|(end, n)| {
            let own = |l: &Line| l.ends == [**end; 2];
            **n == 2 && !hints.contains(end) && !lines.iter().any(own)
        });
        let Some((&end, _)) = through else {
            return;
        };
        let mut take = || {
            let at = lines.iter().position(|l| l.ends.contains(&end))?;
            Some(lines.remove(at))
        };
        let (Some(mut a), Some(mut b)) = (take(), take()) else {
            return;
        };
        if a.ends[1] != end {
            a.ends.reverse();
            a.path.reverse();
        }
        if b.ends[0] != end {
            b.ends.reverse();
            b.path.reverse();
        }
        a.path.extend(b.path);
        a.ends[1] = b.ends[1];
        lines.push(a);
    }
}
/// Where two strokes cross aslant, thinning leaves two forks with a short line between. No
/// longer than the pen is wide, give or take, it is one crossing.
fn join_forks(patch: &Patch, lines: &mut Vec<Line>, hints: &mut [usize]) {
    loop {
        let forks = |end| {
            lines
                .iter()
                .flat_map(|l| l.ends)
                .filter(|e| *e == end)
                .count()
                > 2
        };
        let short = lines.iter().position(|l| {
            let [a, b] = l.ends;
            let wide = patch.thickness(l.path[l.path.len() / 2]) * patch.scale;
            a != b && forks(a) && forks(b) && l.length() < 1.3 * wide
        });
        let Some(short) = short else {
            return;
        };
        let line = lines.remove(short);
        let middle = line.path[line.path.len() / 2];
        let [kept, gone] = line.ends;
        for line in lines.iter_mut() {
            if [kept, gone].contains(&line.ends[0]) {
                line.ends[0] = kept;
                line.path.insert(0, middle);
            }
            if [kept, gone].contains(&line.ends[1]) {
                line.ends[1] = kept;
                line.path.push(middle);
            }
        }
        for hint in hints.iter_mut().filter(|h| **h == gone) {
            *hint = kept;
        }
    }
}
