//! Suviy's authored, parametric cursive prototype. Curves are the source of both
//! permanent ink and pen motion. Coordinates and variants contain no frame clock.
use crate::{
    graphics::{CachedGlyph, GlyphKey},
    ink_path::Plan,
};
use std::sync::Arc;
type Point = [f32; 2];
mod alphabet;
mod copybook;
pub(crate) struct WrittenStroke {
    pub plan: Arc<Plan>,
    pub mark: bool,
    /// This layer belongs to the following character, though painted in the
    /// preceding cell. Its owner is one unclipped cell width to the right.
    pub connection: bool,
}
pub(crate) fn advance(ch: char) -> Option<f32> {
    if ch == 'У' {
        return Some(0.55);
    }
    let lower = ch.to_lowercase().next()?;
    let width = match lower {
        'і' | 'ї' => 0.23,
        'г' | 'ґ' => 0.32,
        'а' | 'и' | 'й' | 'н' | 'п' | 'с' | 'я' | 'е' | 'є' | 'л' | 'о' | 'ь' => 0.39,
        'к' | 'р' | 'у' | 'б' | 'в' | 'д' | 'з' | 'х' | 'ц' | 'ч' => 0.44,
        'м' | 'т' | 'ш' | 'ю' => 0.53,
        'щ' | 'ф' | 'ж' => 0.59,
        _ => return None,
    };
    Some(width * if ch.is_uppercase() { 1.15 } else { 1. })
}
fn route(ch: char) -> &'static [Point] {
    match ch {
        'а' => &[
            [0., 1.],
            [0.25, 0.55],
            [0.76, 0.12],
            [0.49, 0.02],
            [0.2, 0.22],
            [0.16, 0.7],
            [0.35, 1.],
            [0.65, 0.8],
            [0.79, 0.1],
            [0.7, 0.82],
            [0.82, 1.],
            [1., 1.],
        ],
        'м' => &[
            [0., 1.],
            [0.17, 0.09],
            [0.36, 0.95],
            [0.59, 0.06],
            [0.78, 0.93],
            [1., 1.],
        ],
        'п' => &[
            [0., 1.],
            [0.19, 0.08],
            [0.13, 0.91],
            [0.39, 0.14],
            [0.62, 0.08],
            [0.79, 0.3],
            [0.73, 0.87],
            [0.83, 1.],
            [1., 1.],
        ],
        'и' | 'й' => &[
            [0., 1.],
            [0.2, 0.07],
            [0.12, 0.77],
            [0.27, 1.],
            [0.55, 0.71],
            [0.73, 0.08],
            [0.65, 0.83],
            [0.81, 1.],
            [1., 1.],
        ],
        'н' => &[
            [0., 1.],
            [0.22, 0.07],
            [0.13, 0.94],
            [0.24, 0.56],
            [0.68, 0.48],
            [0.79, 0.08],
            [0.7, 0.85],
            [0.83, 1.],
            [1., 1.],
        ],
        'ш' => &[
            [0., 1.],
            [0.15, 0.06],
            [0.08, 0.81],
            [0.23, 1.],
            [0.37, 0.78],
            [0.46, 0.06],
            [0.38, 0.82],
            [0.52, 1.],
            [0.68, 0.76],
            [0.77, 0.07],
            [0.7, 0.85],
            [0.85, 1.],
            [1., 1.],
        ],
        'щ' => &[
            [0., 1.],
            [0.14, 0.06],
            [0.08, 0.8],
            [0.21, 1.],
            [0.34, 0.76],
            [0.42, 0.07],
            [0.35, 0.83],
            [0.48, 1.],
            [0.6, 0.72],
            [0.69, 0.07],
            [0.63, 0.84],
            [0.77, 1.],
            [0.84, 0.92],
            [0.79, 1.53],
            [0.66, 1.63],
            [0.7, 1.28],
            [1., 1.],
        ],
        'у' => &[
            [0., 1.],
            [0.19, 0.08],
            [0.12, 0.8],
            [0.29, 1.],
            [0.58, 0.67],
            [0.73, 0.08],
            [0.63, 1.27],
            [0.43, 1.67],
            [0.22, 1.62],
            [0.3, 1.35],
            [0.7, 1.08],
            [1., 1.],
        ],
        'У' => &[
            [0., 1.],
            [0.2, -0.55],
            [0.18, 0.33],
            [0.4, 0.62],
            [0.7, 0.15],
            [0.82, -0.52],
            [0.68, 0.86],
            [0.45, 1.56],
            [0.18, 1.67],
            [0.22, 1.35],
            [0.66, 1.07],
            [1., 1.],
        ],
        'к' => &[
            [0., 1.],
            [0.23, 0.08],
            [0.14, 0.96],
            [0.29, 0.48],
            [0.7, 0.05],
            [0.78, 0.18],
            [0.52, 0.5],
            [0.27, 0.55],
            [0.52, 0.6],
            [0.7, 0.93],
            [0.84, 1.],
            [1., 1.],
        ],
        'р' => &[
            [0., 1.],
            [0.25, 0.08],
            [0.13, 1.65],
            [0.23, 0.48],
            [0.43, 0.1],
            [0.69, 0.09],
            [0.83, 0.39],
            [0.69, 0.82],
            [0.44, 0.97],
            [0.61, 1.],
            [1., 1.],
        ],
        'і' | 'ї' => &[[0., 1.], [0.53, 0.08], [0.38, 0.8], [0.57, 1.], [1., 1.]],
        'с' => &[
            [0., 1.],
            [0.17, 0.59],
            [0.3, 0.18],
            [0.59, 0.04],
            [0.76, 0.15],
            [0.59, 0.04],
            [0.3, 0.18],
            [0.17, 0.59],
            [0.29, 0.94],
            [0.61, 1.],
            [1., 1.],
        ],
        'т' => &[
            [0., 1.],
            [0.13, 0.08],
            [0.08, 0.91],
            [0.27, 0.12],
            [0.4, 0.1],
            [0.42, 0.42],
            [0.36, 0.92],
            [0.58, 0.11],
            [0.73, 0.09],
            [0.83, 0.36],
            [0.76, 0.87],
            [0.87, 1.],
            [1., 1.],
        ],
        'я' => &[
            [0., 1.],
            [0.72, 0.13],
            [0.52, 0.04],
            [0.25, 0.17],
            [0.17, 0.41],
            [0.37, 0.59],
            [0.68, 0.49],
            [0.24, 0.99],
            [0.73, 0.09],
            [0.65, 0.85],
            [0.8, 1.],
            [1., 1.],
        ],
        _ => alphabet::lower(ch),
    }
}
fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
fn noise(seed: u32) -> f32 {
    hash(seed) as f32 / u32::MAX as f32 * 2. - 1.
}
fn spline(points: &[Point]) -> Vec<Point> {
    sample_curve(points, false)
}
fn sample_curve(points: &[Point], natural: bool) -> Vec<Point> {
    let mut out = Vec::new();
    for i in 0..points.len() - 1 {
        let b = points[i];
        let c = points[i + 1];
        // Horizontal endpoint tangents make adjacent cells meet smoothly.
        let a = if i == 0 && natural && points.first() == points.last() {
            points[points.len() - 2]
        } else if i == 0 && natural && b[0] > 0.001 && b[0] < 0.999 {
            [2. * b[0] - c[0], 2. * b[1] - c[1]]
        } else if i == 0 {
            [b[0] - 0.15, c[1]]
        } else {
            points[i - 1]
        };
        let d = if i + 2 == points.len() && natural && points.first() == points.last() {
            points[1]
        } else if i + 2 == points.len() && natural && c[0] > 0.001 && c[0] < 0.999 {
            [2. * c[0] - b[0], 2. * c[1] - b[1]]
        } else if i + 2 == points.len() {
            [c[0] + 0.15, b[1]]
        } else {
            points[i + 2]
        };
        for step in 0..12 {
            let t = step as f32 / 12.;
            out.push(std::array::from_fn(|k| {
                0.5 * ((2. * b[k])
                    + (-a[k] + c[k]) * t
                    + (2. * a[k] - 5. * b[k] + 4. * c[k] - d[k]) * t * t
                    + (-a[k] + 3. * b[k] - 3. * c[k] + d[k]) * t * t * t)
            }));
        }
    }
    out.push(*points.last().unwrap());
    out
}
pub(crate) fn entry_class(previous: Option<char>, next: char) -> Option<char> {
    previous
        .filter(|&c| advance(c).is_some())
        .map(|c| match copybook::level(c, next) {
            h if h < 0.3 => 'о',
            h if h < 0.8 => 'в',
            _ => 'а',
        })
}
pub(crate) fn render(
    ch: char,
    previous: Option<char>,
    seed: u32,
    em: f32,
) -> Vec<Arc<CachedGlyph>> {
    let Some(advance) = advance(ch) else {
        return vec![];
    };
    let width = (advance * em).ceil().max(1.) as u32;
    let height = (em * 1.12).ceil().max(1.) as u32;
    if width > 2048 || height > 2048 {
        return vec![];
    }
    let authored = copybook::body(ch);
    let natural = authored.is_some();
    let strokes = if let Some(mut strokes) = authored {
        if let Some(previous) = previous.filter(|&c| advance_of(c).is_some()) {
            copybook::enter(ch, &mut strokes, copybook::level(previous, ch));
        }
        strokes
    } else {
        let base = if let Some(cap) = alphabet::capital(ch) {
            cap.to_vec()
        } else if ch.is_uppercase() && ch != 'У' {
            route(ch.to_lowercase().next().unwrap())
                .iter()
                .map(|&[x, y]| [x, if y < 1. { 1. + (y - 1.) * 1.5 } else { y }])
                .collect()
        } else {
            route(ch).to_vec()
        };
        if base.is_empty() {
            return vec![];
        }
        let mut base = base;
        if let Some(previous) = previous.filter(|&c| advance_of(c).is_some()) {
            base[0][1] = copybook::level(previous, ch);
        } else {
            base[0][0] = 0.05;
        }
        vec![base]
    };
    let upper_join = natural || previous.is_some_and(|c| copybook::level(c, ch) != 1.);
    let metrics = Metrics {
        width,
        height,
        em,
        seed,
        upper_join,
        natural,
    };
    let body: Vec<_> = strokes.into_iter().map(|s| metrics.stroke(&s)).collect();
    let mut groups = vec![(false, body)];
    let dots: &[f32] = match ch {
        'і' => &[0.53],
        'ї' | 'Ї' => &[0.32, 0.78],
        _ => &[],
    };
    if !dots.is_empty() {
        let marks = dots
            .iter()
            .map(|&x| {
                (0..=12)
                    .map(|i| {
                        let angle = i as f32 * std::f32::consts::TAU / 12.;
                        let mut p =
                            metrics.convert([x, if ch.is_uppercase() { -0.85 } else { -0.3 }]);
                        p[0] += angle.cos() * em * 0.006;
                        p[1] += angle.sin() * em * 0.006;
                        (p, 1.1)
                    })
                    .collect()
            })
            .collect();
        groups.push((true, marks));
    } else if matches!(ch, 'й' | 'Й') {
        groups.push((
            true,
            vec![
                spline(&[[0.35, -0.35], [0.46, -0.18], [0.63, -0.19], [0.78, -0.37]])
                    .into_iter()
                    .map(|mut p| {
                        if ch == 'Й' {
                            p[1] -= 0.55;
                        }
                        (metrics.convert(p), 0.85)
                    })
                    .collect(),
            ],
        ));
    }
    groups
        .into_iter()
        .map(|(mark, strokes)| metrics.paint(strokes, mark, false))
        .collect()
}
/// Outgoing ink is added only when a next letter exists. The body cache key and
/// source masks do not change on append, even while its pen is still writing.
pub(crate) fn has_connection(ch: char) -> bool {
    copybook::has_exit(ch)
}
pub(crate) fn connection(ch: char, next: char, seed: u32, em: f32) -> Option<Arc<CachedGlyph>> {
    advance(next)?;
    let routes = copybook::exit(ch, next)?;
    let width = (advance(ch)? * em).ceil().max(1.) as u32;
    let height = (em * 1.12).ceil().max(1.) as u32;
    if width > 2048 || height > 2048 {
        return None;
    }
    let metrics = Metrics {
        width,
        height,
        em,
        seed,
        upper_join: true,
        natural: true,
    };
    let strokes = routes.iter().map(|r| metrics.stroke(r)).collect();
    Some(metrics.paint(strokes, false, true))
}
#[derive(Clone, Copy)]
struct Metrics {
    width: u32,
    height: u32,
    em: f32,
    seed: u32,
    upper_join: bool,
    natural: bool,
}
impl Metrics {
    fn convert(&self, p: Point) -> Point {
        let Self {
            width,
            em,
            seed,
            upper_join,
            ..
        } = *self;
        let lean = noise(seed ^ 19) * 0.035 + if self.natural { 0.16 } else { 0. };
        let height_variation = 1. + noise(seed ^ 31) * 0.045;
        let drift = noise(seed ^ 47) * 0.012;
        let taper = (std::f32::consts::PI * p[0].clamp(0., 1.)).sin().powi(2);
        let height_scale = if upper_join {
            1. + (height_variation - 1.) * taper
        } else {
            height_variation
        };
        [
            ((p[0] + (lean * (1. - p[1]) + noise(seed ^ 57) * 0.045 * (p[0] - 0.5)) * taper)
                .clamp(0., 1.))
                * width as f32,
            (0.76 + (p[1] - 1.) * 0.37 * height_scale + drift * taper) * em,
        ]
    }
    fn stroke(&self, points: &[Point]) -> Vec<(Point, f32)> {
        let points = if points.len() == 1 {
            points.to_vec()
        } else {
            sample_curve(points, self.natural)
        };
        points
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let edge = (std::f32::consts::PI * p[0].clamp(0., 1.)).sin().powi(2);
                let pressure =
                    0.85 + edge * (0.13 * (i as f32 * 0.07).sin() + noise(self.seed ^ 71) * 0.08);
                (self.convert(p), pressure)
            })
            .collect()
    }
    fn paint(
        &self,
        strokes: Vec<Vec<(Point, f32)>>,
        mark: bool,
        connection: bool,
    ) -> Arc<CachedGlyph> {
        let Self {
            width, height, em, ..
        } = *self;
        let radius = em * 0.014;
        let mut pixmap = tiny_skia::Pixmap::new(width, height).unwrap();
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(255, 255, 255, 255);
        for stroke in &strokes {
            for pair in stroke.windows(2) {
                let mut path = tiny_skia::PathBuilder::new();
                path.move_to(pair[0].0[0], pair[0].0[1]);
                path.line_to(pair[1].0[0], pair[1].0[1]);
                pixmap.stroke_path(
                    &path.finish().unwrap(),
                    &paint,
                    &tiny_skia::Stroke {
                        width: radius * 2. * (pair[0].1 + pair[1].1) * 0.5,
                        line_cap: tiny_skia::LineCap::Round,
                        ..Default::default()
                    },
                    tiny_skia::Transform::identity(),
                    None,
                );
            }
        }
        let plan = Plan::traced(width, height, &strokes, radius);
        Arc::new(CachedGlyph {
            key: GlyphKey(crate::graphics::next_font_id(), 0),
            smooth: true,
            width,
            height,
            coverage: pixmap.data().chunks_exact(4).map(|p| p[3]).collect(),
            pen: Some(Arc::new(WrittenStroke {
                plan: Arc::new(plan),
                mark,
                connection,
            })),
        })
    }
}

fn advance_of(ch: char) -> Option<f32> {
    advance(ch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        appearance::{VectorFontFamily, VectorTypography},
        editor_typography::VectorFont,
        graphics::DrawList,
    };
    #[test]
    fn routes_join_exactly_and_variants_are_stable() {
        for word in ["мама", "пишу", "Україна", "щастя"] {
            let mut previous = None;
            for (i, ch) in word.chars().enumerate() {
                let a = render(ch, previous, i as u32, 72.);
                let b = render(ch, previous, i as u32, 72.);
                assert!(!a.is_empty());
                assert_eq!(a[0].coverage, b[0].coverage);
                let p = &a[0].pen.as_ref().unwrap().plan;
                let start = p.tip(0.).unwrap().0;
                let end = p.tip(1.).unwrap().0;
                if previous.is_some() {
                    assert!(start[0].abs() < 0.0001);
                }
                assert!((end[0] - 1.).abs() < 0.0001);
                if previous.is_some() {
                    assert!((start[1] - end[1]).abs() < 0.0001);
                }
                for step in 0..100 {
                    assert!(p.tip(step as f32 / 100.).is_some(), "lift inside {ch}");
                }
                assert_eq!(p.coverage(&a[0], 1.), a[0].coverage);
                previous = Some(ch);
            }
        }
        assert_ne!(
            render('а', Some('м'), 1, 72.)[0].coverage,
            render('а', Some('м'), 2, 72.)[0].coverage
        );
    }
    #[test]
    fn full_ukrainian_alphabet_has_connected_routes_and_correct_marks() {
        for (i, ch) in "абвгґдеєжзиіїйклмнопрстуфхцчшщьюяАБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯ"
            .chars()
            .enumerate()
        {
            let layers = render(ch, Some('а'), i as u32, 64.);
            assert!(!layers.is_empty(), "missing {ch}");
            assert!(layers[0].coverage.iter().any(|&a| a > 128), "empty {ch}");
            let plan = &layers[0].pen.as_ref().unwrap().plan;
            let a = plan.tip(0.).unwrap().0;
            let b = plan.tip(1.).unwrap().0;
            assert!(
                a[0].abs() < 0.0001 && (has_connection(ch) || (b[0] - 1.).abs() < 0.0001),
                "broken join {ch}"
            );
            for step in 0..100 {
                if let Some((p, _)) = plan.tip(step as f32 / 100.) {
                    assert!((0.0..=1.0).contains(&p[1]), "clipped {ch}");
                }
            }
            assert_eq!(
                layers.len(),
                if matches!(ch, 'і' | 'ї' | 'й' | 'Ї' | 'Й') {
                    2
                } else {
                    1
                },
                "marks {ch}"
            );
        }
    }
    #[test]
    fn contextual_connections_meet_every_lowercase_without_seed_dependent_gaps() {
        for previous in ['о', 'О', 'в', 'ь', 'б'] {
            for ch in "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя".chars() {
                let link = connection(previous, ch, 91, 72.).unwrap();
                let end = link.pen.as_ref().unwrap().plan.tip(1.).unwrap().0;
                for seed in [0, 37, 912] {
                    let right = render(ch, Some(previous), seed, 72.);
                    let start = right[0].pen.as_ref().unwrap().plan.tip(0.).unwrap().0;
                    assert!(
                        (end[1] - start[1]).abs() < 0.0001,
                        "gap in {previous}{ch} seed {seed}"
                    );
                    assert!(start[0].abs() < 0.0001 && (end[0] - 1.).abs() < 0.0001);
                }
                assert_eq!(
                    link.pen.as_ref().unwrap().plan.coverage(&link, 1.),
                    link.coverage
                );
            }
        }
        let high = connection('о', 'о', 0, 72.).unwrap();
        let low = connection('о', 'я', 0, 72.).unwrap();
        assert!(
            high.pen.as_ref().unwrap().plan.tip(1.).unwrap().0[1]
                < low.pen.as_ref().unwrap().plan.tip(1.).unwrap().0[1] - 0.2
        );
        assert!(connection('о', ' ', 0, 72.).is_none());
    }
    #[test]
    fn oval_motion_is_counterclockwise_and_separate_strokes_lift_the_nib() {
        for ch in ['о', 'О'] {
            let ink = render(ch, None, 17, 96.);
            let plan = &ink[0].pen.as_ref().unwrap().plan;
            let points: Vec<_> = (0..=300)
                .map(|i| plan.tip(i as f32 / 300.).unwrap().0)
                .collect();
            let signed_area: f32 = points
                .windows(2)
                .map(|p| p[0][0] * p[1][1] - p[1][0] * p[0][1])
                .sum();
            assert!(signed_area < -0.05, "oval motion reversed: {ch}");
            assert!((points[0][0] - points[300][0]).abs() < 0.0001);
            assert!((points[0][1] - points[300][1]).abs() < 0.0001);
        }
        for ch in ['Н', 'П', 'Т'] {
            let ink = render(ch, None, 17, 96.);
            let plan = &ink[0].pen.as_ref().unwrap().plan;
            assert!(
                (0..1000).any(|i| plan.tip(i as f32 / 1000.).is_none()),
                "missing pen lift in {ch}"
            );
        }
        let link = connection('б', 'а', 17, 96.).unwrap();
        assert!((0..1000).any(|i| link
            .pen
            .as_ref()
            .unwrap()
            .plan
            .tip(i as f32 / 1000.)
            .is_none()));
        let ink = render('б', None, 17, 96.);
        let plan = &ink[0].pen.as_ref().unwrap().plan;
        let start = plan.tip(0.).unwrap().0;
        let end = plan.tip(1.).unwrap().0;
        assert!(
            end[1] < start[1] - 0.2,
            "б must finish with the rising flag"
        );
    }
    #[test]
    fn alphabet_review() {
        review(
            "alphabet",
            &[
                "а б в г ґ д е є ж з и і ї й к л м",
                "н о п р с т у ф х ц ч ш щ ь ю я",
                "А Б В Г Ґ Д Е Є Ж З И І Ї Й К Л М",
                "Н О П Р С Т У Ф Х Ц Ч Ш Щ Ь Ю Я",
                "Їжак щойно з’їв яблуко. Єдність і любов.",
                "Ґанок біля хати. Дніпро, Київ, Львів.",
            ],
        );
    }
    #[test]
    fn oval_review() {
        review(
            "pairs",
            &[
                "о а оо аа оа ао Оо Аа Оа Ао",
                "об ов ог од ое оє ож оз ои оі ої ой",
                "ок ол ом он оп ор ос от оу оф ох",
                "оц оч ош ощ оь ою оя Оо Оі Ом Он",
                "Око коло молоко слово основа",
                "Аа Бб Вв Гг Ґґ Дд Ее Єє Жж Зз",
            ],
        );
    }
    #[test]
    fn words_review() {
        review(
            "words",
            &[
                "Щоденник записую щовечора удома",
                "Сьогодні добре працював, їжа смачна",
                "вікно жовте, хліб, цукор, буква Ґ",
                "аааааааа  нннннннн  оооооооо",
                "дддддддд  кккккккк  рррррррр",
                "тепле літо, зелений ліс, глибока ріка",
            ],
        );
    }
    #[test]
    fn copybook_review() {
        review(
            "copybook",
            &[
                "о О оо оя оа ао ом он ол ор",
                "р ри ра ро ру ря мир море",
                "б би бо об уб дуб баба боби",
                "в ви во вв ь ьи ьо нь льон",
                "Ее Не Ні На Пп Па По Тт Та Ти",
                "Емма Ніна Полтава Тарас Дніпро",
            ],
        );
    }
    fn review(name: &str, rows: &[&str]) {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        let mut draws = DrawList::default();
        draws.reset(0x23201b);
        let mut font = VectorFont::new(VectorTypography {
            family: VectorFontFamily::Cursive,
            size_px: 64,
            ..Default::default()
        });
        for (row, &text) in rows.iter().enumerate() {
            font.draw_at(
                &mut draws,
                text,
                [24., 12. + row as f32 * 105.],
                [0., 0., 1200., 660.],
                0xf2e5cd,
                row,
                0,
            );
        }
        let mut raster = crate::raster::Rasterizer::default();
        let pixels = raster
            .render(
                &draws,
                1200,
                660,
                crate::framebuffer::ScreenMapping::new((1200, 660), None),
            )
            .unwrap();
        let mut ppm = b"P6\n1200 660\n255\n".to_vec();
        ppm.extend(pixels);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::PathBuf::from(dir).join(format!("{name}.ppm")),
            ppm,
        )
        .unwrap();
    }
    #[test]
    fn prototype_review() {
        let Some(dir) = std::env::var_os("SUVIY_CURSIVE_REVIEW") else {
            return;
        };
        let mut draws = DrawList::default();
        draws.reset(0x23201b);
        for (row, (family, text)) in [
            (VectorFontFamily::Caveat, "мама   пишу   Україна   щастя"),
            (VectorFontFamily::Cursive, "мама   пишу   Україна   щастя"),
            (VectorFontFamily::Cursive, "мама мама мама   пишу пишу"),
            (VectorFontFamily::Cursive, "Україна   щастя   і ї й"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut font = VectorFont::new(VectorTypography {
                family,
                size_px: 72,
                ..Default::default()
            });
            font.draw_at(
                &mut draws,
                text,
                [24., 15. + row as f32 * 120.],
                [0., 0., 1100., 520.],
                0xf2e5cd,
                row,
                0,
            );
        }
        let mut raster = crate::raster::Rasterizer::default();
        let pixels = raster
            .render(
                &draws,
                1100,
                520,
                crate::framebuffer::ScreenMapping::new((1100, 520), None),
            )
            .unwrap();
        let mut ppm = b"P6\n1100 520\n255\n".to_vec();
        ppm.extend(pixels);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(std::path::PathBuf::from(dir).join("cursive.ppm"), ppm).unwrap();
    }
}
