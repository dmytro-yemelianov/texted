use super::*;

/// Loops 3 mm high over `long` millimetres, and a second row.
fn loops(long: f32, rows: usize) -> Vec<Stroke> {
    let word = |row: usize, at: f32| Stroke {
        points: (0..=240)
            .map(|i| {
                let t = i as f32 / 240.;
                let a = t * 40.;
                let (x, y) = (
                    at + 12. * t + 0.6 * a.sin(),
                    10. * row as f32 - 1.5 * a.cos(),
                );
                [x, y, 0.4]
            })
            .collect(),
        ..Stroke::default()
    };
    (0..rows)
        .flat_map(|row| (0..(long / 16.) as usize).map(move |i| word(row, 16. * i as f32)))
        .collect()
}
/// How far the pen strayed from what it was told, on average.
fn off(writer: &Writer) -> f32 {
    let strokes = loops(48., 1);
    let points: Vec<_> = strokes.iter().flat_map(|s| s.points.clone()).collect();
    let motion = write(writer, &strokes);
    let made = motion.strokes.iter().flat_map(|s| &s.points);
    let near = |p: &[f32; 3]| {
        let all = points.windows(2).map(|w| {
            let [x, y] = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let [a, b] = [p[0] - w[0][0], p[1] - w[0][1]];
            let t = ((a * x + b * y) / (x * x + y * y).max(1e-9)).clamp(0., 1.);
            (a - t * x).hypot(b - t * y)
        });
        all.fold(f32::MAX, f32::min)
    };
    let (sum, count) = made.fold((0., 0), |(s, n), p| (s + near(p), n + 1));
    sum / count as f32
}
const CALM: Writer = Writer {
    hold: Hold::Right,
    pace: 1.,
    press: 1.2,
    skill: 1.,
    tremor: 0.,
    tone: 0.2,
    seed: 1,
};
#[test]
fn a_skilled_hand_writes_what_it_wants() {
    for (_, hold) in Hold::ALL {
        let off = off(&Writer { hold, ..CALM });
        assert!(off < 0.12, "{hold:?} {off}");
    }
}
#[test]
fn hurry_and_little_skill_spoil_letters() {
    let of = |pace, skill| {
        off(&Writer {
            pace,
            skill,
            ..CALM
        })
    };
    let (slow, quick) = (of(0.6, 0.5), of(1.8, 0.5));
    assert!(quick > 1.5 * slow, "{slow} {quick}");
    assert!(of(1., 0.2) > 1.5 * of(1., 1.));
    let shaking = off(&Writer { tremor: 1., ..CALM });
    assert!(shaking > of(1., 1.) + 0.02, "{shaking}");
    // Tense muscles follow better.
    let tense = Writer {
        tone: 1.,
        skill: 0.4,
        ..CALM
    };
    assert!(off(&tense) < off(&Writer { tone: 0., ..tense }));
}
#[test]
fn the_pen_is_lifted_between_words_and_pressed_within_them() {
    let strokes = loops(48., 2);
    let motion = write(&CALM, &strokes);
    assert_eq!(motion.strokes.len(), strokes.len());
    for f in &motion.frames {
        assert!(f.force == 0. || f.height == 0.);
        assert!(f.force < 3.);
    }
    let most = motion.frames.iter().map(|f| f.height).fold(0., f32::max);
    assert!((2. ..8.).contains(&most), "{most}");
    assert!(motion.frames.iter().any(|f| f.lifted));
    let middle = &motion.strokes[1].points[100..200];
    assert!(middle.iter().all(|p| (0.25..0.55).contains(&p[2])));
}
#[test]
fn bones_keep_their_length_and_the_hand_its_reach() {
    for (_, hold) in Hold::ALL {
        let motion = write(&Writer { hold, ..CALM }, &loops(96., 2));
        let upper = hold.upper();
        for f in &motion.frames {
            let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!((far(f.elbow, f.wrist) - FOREARM).abs() < 0.5);
            let long = far(f.elbow, motion.shoulder);
            assert!((long - upper[0].hypot(upper[1])).abs() < 0.5, "{long}");
            if f.force > 0. {
                assert!(f.turn.abs() < 2. * TURN, "{hold:?} {}", f.turn);
                assert!(f.reach.abs() < 2. * REACH, "{hold:?} {}", f.reach);
            }
        }
    }
}
#[test]
fn the_zone_lies_around_a_pen_at_ease() {
    let motion = write(&CALM, &loops(16., 1));
    let zone = motion.zone([0., 0.]);
    let ease = place(Hold::Right, [0., 0.], 0., 0.);
    for side in [0, 1] {
        let least = zone.iter().map(|p| p[side]).fold(f32::MAX, f32::min);
        let most = zone.iter().map(|p| p[side]).fold(f32::MIN, f32::max);
        assert!(least < ease[side] - 8. && ease[side] + 8. < most);
    }
}
#[test]
fn place_and_solve_undo_each_other() {
    for (_, hold) in Hold::ALL {
        let [turn, reach] = solve(hold, [3., 4.], place(hold, [3., 4.], 0.1, -5.));
        assert!((turn - 0.1).abs() < 1e-3 && (reach + 5.).abs() < 1e-3);
    }
}
#[test]
fn muscles_take_turns() {
    let motion = write(&CALM, &loops(48., 1));
    let pairs = |f: &Frame| [f.fingers, f.sides, f.grip, f.arm];
    for f in &motion.frames {
        assert!(pairs(f).iter().flatten().all(|v| (0. ..=1.).contains(v)));
    }
    let [out, drawn] = [0, 1].map(|n| {
        let all = motion
            .frames
            .iter()
            .filter(|f| f.fingers[n] > f.fingers[1 - n] + 0.05);
        all.count()
    });
    assert!(out > 100 && drawn > 100, "{out} {drawn}");
}
#[test]
fn strange_strokes_do_no_harm() {
    assert!(write(&CALM, &[]).frames.is_empty());
    let odd = [
        Stroke::default(),
        Stroke {
            points: vec![[f32::NAN; 3]],
            ..Stroke::default()
        },
        Stroke {
            points: vec![[1., 1., 0.4]],
            ..Stroke::default()
        },
        Stroke {
            points: vec![[1., 1., 0.4]; 5],
            ..Stroke::default()
        },
    ];
    let wild = Writer {
        pace: f32::NAN,
        press: -3.,
        skill: 9.,
        ..CALM
    };
    let motion = write(&wild, &odd);
    assert!(motion
        .frames
        .iter()
        .all(|f| f.tip.iter().all(|v| v.is_finite())));
    assert!(!motion.strokes.is_empty());
}
