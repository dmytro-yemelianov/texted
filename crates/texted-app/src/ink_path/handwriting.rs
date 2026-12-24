//! Author-designed Ukrainian gesture guides. These rank and orient strokes of
//! the actual font skeleton; they never replace glyph outlines or claim a single
//! prescribed handwriting style. Unmatched/ornamental ink keeps a geometric route.
use std::collections::VecDeque;
type Point = [f32; 2];
type Guide = &'static [Point];
const OVAL: Guide = &[
    [0.85, 0.12],
    [0.4, 0.],
    [0., 0.3],
    [0., 0.75],
    [0.4, 1.],
    [0.9, 0.85],
    [1., 0.4],
    [0.85, 0.12],
];
const STEM: Guide = &[[0.15, 0.], [0., 0.85], [0.25, 1.], [1., 0.8]];
const U: Guide = &[
    [0.05, 0.],
    [0., 0.8],
    [0.2, 1.],
    [0.5, 0.75],
    [0.65, 0.],
    [0.55, 0.85],
    [0.8, 1.],
    [1., 0.75],
];
const ARCH: Guide = &[[0., 1.], [0.1, 0.1], [0.4, 0.], [0.85, 0.1], [1., 1.]];
const CROSS: Guide = &[[0., 0.5], [1., 0.5]];
/// Every Ukrainian base letter has a guide, with case-sensitive structural forms.
pub(super) fn guides(ch: char) -> Vec<Guide> {
    match ch {
        'А' => vec![&[[0., 1.], [0.5, 0.], [1., 1.]], CROSS],
        'Д' => vec![
            &[[0.05, 0.8], [0.25, 0.], [0.75, 0.], [0.95, 0.8]],
            &[[0., 1.], [0., 0.8], [1., 0.8], [1., 1.]],
        ],
        'І' => vec![&[[0.5, 0.], [0.5, 1.]]],
        'Ї' => guides('І'),
        'Т' => vec![&[[0., 0.], [1., 0.]], &[[0.5, 0.], [0.5, 1.]]],
        'Б' => vec![
            &[[1., 0.], [0., 0.], [0., 1.]],
            &[[0., 0.45], [0.75, 0.4], [1., 0.7], [0.8, 1.], [0., 1.]],
        ],
        'Е' => vec![&[[1., 0.], [0., 0.], [0., 1.], [1., 1.]], CROSS],
        'Н' => vec![&[[0., 0.], [0., 1.]], CROSS, &[[1., 0.], [1., 1.]]],
        'М' => vec![&[[0., 1.], [0., 0.], [0.5, 0.8], [1., 0.], [1., 1.]]],
        'а' => vec![OVAL, &[[0.9, 0.1], [0.85, 0.9], [1., 1.]]],
        'б' => vec![
            &[[0.2, 0.55], [0.55, 0.], [1., 0.]],
            &[
                [0.2, 0.5],
                [0., 0.75],
                [0.3, 1.],
                [0.85, 0.85],
                [0.9, 0.55],
                [0.2, 0.5],
            ],
        ],
        'в' | 'В' => vec![&[
            [0., 1.],
            [0.15, 0.],
            [0.7, 0.],
            [1., 0.2],
            [0.65, 0.5],
            [0.15, 0.5],
            [0.8, 0.5],
            [1., 0.8],
            [0.6, 1.],
            [0., 1.],
        ]],
        'Г' => vec![&[[1., 0.], [0.1, 0.], [0., 1.]]],
        'Ґ' => vec![&[[1., 0.], [1., 0.2], [0.1, 0.2], [0., 1.]]],
        'г' => vec![&[[0., 1.], [0.1, 0.], [1., 0.]]],
        'ґ' => vec![&[[0., 1.], [0.1, 0.2], [1., 0.2], [1., 0.]]],
        'д' => vec![OVAL, &[[0.85, 0.1], [1., 1.], [0.55, 1.], [0.3, 0.8]]],
        'е' => vec![&[
            [0., 0.5],
            [1., 0.45],
            [0.8, 0.1],
            [0.3, 0.],
            [0., 0.4],
            [0.1, 0.9],
            [0.6, 1.],
            [1., 0.8],
        ]],
        'є' | 'Є' => vec![
            &[
                [1., 0.1],
                [0.5, 0.],
                [0., 0.3],
                [0., 0.7],
                [0.5, 1.],
                [1., 0.9],
            ],
            CROSS,
        ],
        'ж' | 'Ж' => vec![
            &[[0., 0.], [0.45, 0.5], [0., 1.]],
            &[[0.5, 0.], [0.5, 1.]],
            &[[1., 0.], [0.55, 0.5], [1., 1.]],
        ],
        'з' | 'З' => vec![&[
            [0., 0.15],
            [0.5, 0.],
            [1., 0.2],
            [0.4, 0.5],
            [1., 0.7],
            [0.8, 1.],
            [0., 0.85],
        ]],
        'и' | 'И' | 'й' | 'Й' => vec![U],
        'і' | 'ї' | 'i' | 'j' => vec![STEM],
        'к' | 'К' => vec![STEM, &[[1., 0.], [0.1, 0.5], [0.6, 0.6], [1., 1.]]],
        'л' | 'Л' => vec![&[[0., 1.], [0.15, 0.9], [0.5, 0.], [0.8, 0.95], [1., 1.]]],
        'м' => vec![&[
            [0., 1.],
            [0.2, 0.],
            [0.4, 1.],
            [0.65, 0.],
            [0.85, 0.95],
            [1., 1.],
        ]],
        'н' => vec![STEM, CROSS, &[[1., 0.], [0.9, 0.9], [1., 1.]]],
        'о' | 'О' => vec![OVAL],
        'п' | 'П' => vec![ARCH],
        'р' | 'Р' => vec![
            STEM,
            &[[0.1, 0.1], [0.5, 0.], [1., 0.2], [0.8, 0.55], [0.2, 0.6]],
        ],
        'с' | 'С' => vec![&[
            [1., 0.1],
            [0.5, 0.],
            [0.05, 0.25],
            [0., 0.7],
            [0.4, 1.],
            [1., 0.85],
        ]],
        'т' => vec![&[
            [0., 1.],
            [0.05, 0.],
            [0.3, 0.],
            [0.4, 1.],
            [0.5, 0.],
            [0.8, 0.],
            [1., 1.],
        ]],
        'у' | 'У' => vec![U, &[[0.9, 0.1], [1., 0.75], [0.5, 1.], [0., 0.85]]],
        'ф' | 'Ф' => vec![OVAL, &[[0.5, 0.], [0.5, 1.]]],
        'х' | 'Х' => vec![&[[0., 0.], [1., 1.]], &[[1., 0.], [0., 1.]]],
        'ц' | 'Ц' => vec![U, &[[0.9, 0.8], [1., 1.]]],
        'ч' | 'Ч' => vec![
            &[[0., 0.], [0., 0.45], [0.4, 0.6], [1., 0.4]],
            &[[1., 0.], [0.9, 1.]],
        ],
        'ш' | 'Ш' => vec![&[
            [0., 0.],
            [0., 0.9],
            [0.25, 1.],
            [0.4, 0.],
            [0.35, 0.9],
            [0.65, 1.],
            [0.8, 0.],
            [0.8, 0.9],
            [1., 1.],
        ]],
        'щ' | 'Щ' => {
            let mut g = guides('ш');
            g.push(&[[0.9, 0.8], [1., 1.]]);
            g
        }
        'ь' | 'Ь' => vec![
            STEM,
            &[[0., 0.5], [0.6, 0.4], [1., 0.65], [0.8, 1.], [0., 1.]],
        ],
        'ю' | 'Ю' => vec![STEM, CROSS, OVAL],
        'я' | 'Я' => vec![
            &[
                [0.9, 0.1],
                [0.4, 0.],
                [0., 0.25],
                [0.3, 0.5],
                [0.8, 0.5],
                [0., 1.],
            ],
            &[[0.9, 0.], [0.9, 1.]],
        ],
        _ => Vec::new(),
    }
}
fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// Closest position along a guide, plus its tangent and squared distance.
fn project(p: Point, guide: Guide) -> (f32, Point, f32) {
    let mut best = (0., [1., 0.], f32::INFINITY);
    let mut along = 0.;
    for pair in guide.windows(2) {
        let d = [pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]];
        let length = distance(pair[0], pair[1]);
        if length < 0.0001 {
            continue;
        }
        let t = (((p[0] - pair[0][0]) * d[0] + (p[1] - pair[0][1]) * d[1]) / (length * length))
            .clamp(0., 1.);
        let q = [pair[0][0] + d[0] * t, pair[0][1] + d[1] * t];
        let error = distance(p, q).powi(2);
        if error < best.2 {
            best = (along + t * length, [d[0] / length, d[1] / length], error);
        }
        along += length;
    }
    best
}
pub(super) struct Stroke {
    pub pixels: Vec<usize>,
    pub mark: bool,
}
struct Component {
    pixels: Vec<usize>,
    bounds: [usize; 4],
}
fn components(ink: &[bool], w: usize, h: usize) -> (Vec<Component>, Vec<usize>) {
    let mut labels = vec![usize::MAX; ink.len()];
    let mut parts = Vec::new();
    for start in 0..ink.len() {
        if !ink[start] || labels[start] != usize::MAX {
            continue;
        }
        let id = parts.len();
        let mut part = Component {
            pixels: vec![start],
            bounds: [start % w, start / w, start % w, start / w],
        };
        labels[start] = id;
        let mut queue = VecDeque::from([start]);
        while let Some(i) = queue.pop_front() {
            for j in super::neighbors(i, w, h) {
                if ink[j] && labels[j] == usize::MAX {
                    labels[j] = id;
                    part.pixels.push(j);
                    queue.push_back(j);
                    part.bounds[0] = part.bounds[0].min(j % w);
                    part.bounds[1] = part.bounds[1].min(j / w);
                    part.bounds[2] = part.bounds[2].max(j % w);
                    part.bounds[3] = part.bounds[3].max(j / w);
                }
            }
        }
        parts.push(part);
    }
    (parts, labels)
}
fn mark_ids(ch: Option<char>, parts: &[Component]) -> Vec<usize> {
    let count = match ch {
        Some('ї' | 'Ї') => 2,
        Some('і' | 'i' | 'j' | 'й' | 'Й') => 1,
        _ => 0,
    };
    let Some(body) = parts.iter().max_by_key(|c| c.pixels.len()) else {
        return vec![];
    };
    if count == 0 {
        return vec![];
    }
    let mut candidates: Vec<_> = parts
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            c.pixels.len() * 2 <= body.pixels.len()
                && c.bounds[3] < body.bounds[1] + (body.bounds[3] - body.bounds[1]) / 3
        })
        .map(|(i, _)| i)
        .collect();
    candidates.sort_by_key(|&i| (parts[i].bounds[1], parts[i].bounds[0]));
    candidates.truncate(count);
    candidates.sort_by_key(|&i| parts[i].bounds[0]);
    candidates
}
/// Decompose into connected graph trails, then orient/rank against gesture guides.
/// Unlike a DFS visitation log, a trail never teleports while the nib is down.
pub(super) fn strokes(
    spine: &[bool],
    ink: &[bool],
    w: usize,
    h: usize,
    ch: Option<char>,
) -> Vec<Stroke> {
    let (parts, labels) = components(ink, w, h);
    let marks = mark_ids(ch, &parts);
    let body: Vec<_> = parts
        .iter()
        .enumerate()
        .filter(|(i, _)| !marks.contains(i))
        .flat_map(|(_, c)| c.pixels.iter().copied())
        .collect();
    if body.is_empty() {
        return Vec::new();
    }
    let lo = [
        body.iter().map(|i| i % w).min().unwrap() as f32,
        body.iter().map(|i| i / w).min().unwrap() as f32,
    ];
    let extent = [
        body.iter().map(|i| i % w).max().unwrap() as f32 - lo[0],
        body.iter().map(|i| i / w).max().unwrap() as f32 - lo[1],
    ]
    .map(|v| v.max(1.));
    let normalize = |i: usize| {
        [
            ((i % w) as f32 - lo[0]) / extent[0],
            ((i / w) as f32 - lo[1]) / extent[1],
        ]
    };
    let links: Vec<Vec<usize>> = (0..spine.len())
        .map(|i| {
            if !spine[i] {
                return vec![];
            }
            super::neighbors(i, w, h)
                .filter(|&j| {
                    if !spine[j] {
                        return false;
                    }
                    let diagonal = i % w != j % w && i / w != j / w;
                    !diagonal || !(spine[i / w * w + j % w] || spine[j / w * w + i % w])
                })
                .collect()
        })
        .collect();
    let mut used = vec![0u8; spine.len()];
    let mut paths = Vec::new();
    // Junction-to-junction chains first, closed contours second.
    let starts = (0..spine.len())
        .filter(|&i| spine[i] && links[i].len() != 2)
        .chain((0..spine.len()).filter(|&i| spine[i] && links[i].len() == 2));
    for start in starts {
        if links[start].is_empty() {
            paths.push(vec![start]);
            continue;
        }
        for edge in 0..links[start].len() {
            if used[start] & (1 << edge) != 0 {
                continue;
            }
            let mut path = vec![start];
            let mut at = start;
            let mut next = links[start][edge];
            loop {
                let forward = links[at].iter().position(|&j| j == next).unwrap();
                let backward = links[next].iter().position(|&j| j == at).unwrap();
                used[at] |= 1 << forward;
                used[next] |= 1 << backward;
                path.push(next);
                at = next;
                if links[at].len() != 2 {
                    break;
                }
                let Some(edge) = (0..links[at].len()).find(|&e| used[at] & (1 << e) == 0) else {
                    break;
                };
                next = links[at][edge];
            }
            paths.push(path);
        }
    }
    let guides = ch.map(guides).unwrap_or_default();
    let mut ordered: Vec<_> = paths
        .into_iter()
        .map(|mut path| {
            let component = labels[path[0]];
            let mark = marks.iter().position(|&id| id == component);
            let mut rank = (usize::MAX, 0.);
            if mark.is_none() && !guides.is_empty() {
                let guide = guides
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        let error = |g: Guide| {
                            path.iter()
                                .step_by((path.len() / 24).max(1))
                                .map(|&i| project(normalize(i), g).2)
                                .sum::<f32>()
                        };
                        error(a).total_cmp(&error(b))
                    })
                    .unwrap()
                    .0;
                let g = guides[guide];
                if path.len() > 2 && path.first() == path.last() {
                    path.pop();
                    let start = path
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| {
                            distance(normalize(**a), g[0])
                                .total_cmp(&distance(normalize(**b), g[0]))
                        })
                        .unwrap()
                        .0;
                    path.rotate_left(start);
                    path.push(path[0]);
                }
                let direction: path_direction::Direction =
                    path_direction::measure(&path, &normalize, g);
                if direction == path_direction::Direction::Reverse {
                    path.reverse();
                }
                rank = (guide, project(normalize(path[0]), g).0);
            } else if path.first().is_some_and(|i| path.last().unwrap() < i) {
                path.reverse();
            }
            (
                mark,
                rank,
                Stroke {
                    pixels: path,
                    mark: mark.is_some(),
                },
            )
        })
        .collect();
    ordered.sort_by(|a, b| {
        a.0.is_some()
            .cmp(&b.0.is_some())
            .then(a.0.cmp(&b.0))
            .then(a.1 .0.cmp(&b.1 .0))
            .then(a.1 .1.total_cmp(&b.1 .1))
            .then(a.2.pixels[0].cmp(&b.2.pixels[0]))
    });
    ordered.into_iter().map(|(_, _, s)| s).collect()
}
mod path_direction {
    use super::*;
    #[derive(PartialEq)]
    pub enum Direction {
        Forward,
        Reverse,
    }
    pub fn measure(path: &[usize], normalize: &impl Fn(usize) -> Point, guide: Guide) -> Direction {
        let stride = (path.len() / 16).clamp(1, 4);
        let mut dot = 0.;
        for pair in path.windows(stride + 1) {
            let a = normalize(pair[0]);
            let b = normalize(pair[stride]);
            let (_, tangent, _) = project([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5], guide);
            dot += (b[0] - a[0]) * tangent[0] + (b[1] - a[1]) * tangent[1];
        }
        if dot < 0. {
            Direction::Reverse
        } else {
            Direction::Forward
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_ukrainian_marks_follow_body_and_each_other() {
        use crate::{
            appearance::VectorFontFamily as Family,
            ink_path::{tests::glyph, Plan},
        };
        for family in [Family::Caveat, Family::CormorantGaramond] {
            for ch in ['і', 'ї', 'Ї', 'й', 'Й'] {
                let g = glyph(ch, family, 100.);
                let (w, h) = (g.width as usize, g.height as usize);
                let ink: Vec<_> = g.coverage.iter().map(|&a| a >= 32).collect();
                let (parts, _) = components(&ink, w, h);
                let marks = mark_ids(Some(ch), &parts);
                assert_eq!(
                    marks.len(),
                    if matches!(ch, 'ї' | 'Ї') { 2 } else { 1 },
                    "{family:?} {ch}"
                );
                let p = Plan::for_letter(&[(0, g.clone())], 3, Some(ch));
                let time = |i: usize| p.arrival[(i / w + 1) * (w + 2) + i % w + 1];
                let mut last = parts
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !marks.contains(i))
                    .flat_map(|(_, c)| c.pixels.iter())
                    .map(|&i| time(i))
                    .fold(0., f32::max);
                for id in marks {
                    let first = parts[id]
                        .pixels
                        .iter()
                        .map(|&i| time(i))
                        .fold(f32::INFINITY, f32::min);
                    assert!(
                        first > last,
                        "mark before body/previous mark: {family:?} {ch}"
                    );
                    last = parts[id].pixels.iter().map(|&i| time(i)).fold(0., f32::max);
                }
            }
        }
    }
}
