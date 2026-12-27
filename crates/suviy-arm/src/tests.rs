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
    };
    (0..rows)
        .flat_map(|row| (0..(long / 16.) as usize).map(move |i| word(row, 16. * i as f32)))
        .collect()
}
/// How far the pen strayed from what it was told, on average.
fn off(writer: &Writer) -> f32 {
    strayed(writer, &loops(48., 1))
}
fn strayed(writer: &Writer, strokes: &[Stroke]) -> f32 {
    let points: Vec<_> = strokes.iter().flat_map(|s| s.points.clone()).collect();
    let motion = write(writer, strokes);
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
    uneven: 0.,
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
fn far(a: V, b: V) -> f32 {
    space::long(space::sub(a, b))
}
#[test]
fn bones_keep_their_length_and_joints_their_limits() {
    for (_, hold) in Hold::ALL {
        let motion = write(&Writer { hold, ..CALM }, &loops(96., 2));
        let upper = far(motion.pose(&motion.frames[0]).elbow, motion.shoulder());
        for f in motion.frames.iter().step_by(7) {
            let pose = motion.pose(f);
            assert!((far(pose.elbow, pose.wrist) - FOREARM).abs() < 0.1);
            assert!((far(pose.elbow, motion.shoulder()) - upper).abs() < 0.1);
            assert!((far(pose.tip, pose.tail) - PEN).abs() < 0.1);
            let bones =
                |i: usize| [0, 1, 2].map(|n| far(pose.fingers[i][n], pose.fingers[i][n + 1]));
            for (got, own) in bones(1).into_iter().zip([42., 24., 18.]) {
                assert!((got - own).abs() < 0.1);
            }
            assert!(!f.joints.iter().any(|v| !v.is_finite()));
            assert!(pose.wrist[2] > 15., "{hold:?} {:?}", pose.wrist);
            // A pen in the air may lie lower.
            let least = if f.force > 0. { 0.7 } else { 0.6 };
            assert!((least..1.2).contains(&f.steep()), "{hold:?} {}", f.steep());
        }
    }
}
#[test]
fn three_fingers_hold_the_pen() {
    for (_, hold) in Hold::ALL {
        let motion = write(&Writer { hold, ..CALM }, &loops(48., 1));
        for f in motion.frames.iter().step_by(7).filter(|f| f.force > 0.) {
            let pose = motion.pose(f);
            for finger in pose.fingers {
                let to = space::sub(finger[3], pose.tip);
                let along = space::dot(to, f.pen);
                let off = space::long(space::sub(to, space::by(f.pen, along)));
                assert!((14. ..40.).contains(&along), "{hold:?} {along}");
                assert!((off - 9.5).abs() < 1., "{hold:?} {off}");
            }
        }
    }
}
#[test]
fn joints_and_the_pen_agree() {
    for (_, hold) in Hold::ALL {
        let [way, fore] = hold.ways();
        let body = Body::new([10., 20.], way, fore);
        for tip in [
            [10., 20., 0.],
            [16., 17., 0.],
            [3., 24., 2.],
            [10., 28., -1.],
        ] {
            let mut all = [0.; JOINTS];
            all[..CARRY].copy_from_slice(&body.reach(body.wrist([10., 20.], 0.)));
            body.hold(&mut all, tip);
            let made = body.pen(&all).tip;
            assert!(far(made, tip) < 0.03, "{hold:?} {tip:?} {made:?}");
        }
    }
}
#[test]
fn the_zone_lies_around_a_pen_at_ease() {
    for (_, hold) in Hold::ALL {
        let motion = write(&Writer { hold, ..CALM }, &loops(16., 1));
        let frame = &motion.frames[motion.frames.len() / 2];
        let zone = motion.zone(frame);
        for side in [0, 1] {
            let least = zone.iter().map(|p| p[side]).fold(f32::MAX, f32::min);
            let most = zone.iter().map(|p| p[side]).fold(f32::MIN, f32::max);
            assert!(
                (12. ..70.).contains(&(most - least)),
                "{hold:?} {least} {most}"
            );
        }
    }
}
#[test]
fn muscles_take_turns() {
    let motion = write(&CALM, &loops(48., 1));
    for f in &motion.frames {
        assert!(f.muscles.iter().flatten().all(|v| (0. ..=1.).contains(v)));
    }
    let [out, drawn] = [0, 1].map(|n| {
        let all = motion
            .frames
            .iter()
            .filter(|f| f.muscles[6][n] > f.muscles[6][1 - n] + 0.05);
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
        },
        Stroke {
            points: vec![[1., 1., 0.4]],
        },
        Stroke {
            points: vec![[1., 1., 0.4]; 5],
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
#[test]
fn lines_tell_how_the_pen_touched() {
    let of = |uneven, hold| {
        let writer = Writer {
            uneven,
            hold,
            ..CALM
        };
        write(&writer, &loops(96., 1))
    };
    let spread = |motion: &Motion| {
        let lines = motion.strokes.iter();
        // The middle of each line, where the pen neither lands nor leaves.
        let all: Vec<f32> = lines
            .flat_map(|l| &l.marks[l.marks.len() / 5..l.marks.len() * 4 / 5])
            .map(|m| m.force)
            .collect();
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        (all.iter().map(|f| (f - mean).powi(2)).sum::<f32>() / all.len() as f32).sqrt()
    };
    let (even, uneven) = (of(0., Hold::Right), of(1., Hold::Right));
    assert!(
        spread(&uneven) > 1.5 * spread(&even),
        "{} {}",
        spread(&uneven),
        spread(&even)
    );
    for line in &even.strokes {
        assert_eq!(line.points.len(), line.marks.len());
        assert!(line.marks.iter().all(|m| m.speed < 300. && m.force > 0.));
        assert!(line.marks.iter().all(|m| m.pen[0] > 0.1 && m.pen[2] > 0.5));
    }
    // A left hand leans the pen to the other side.
    let left = of(0., Hold::LeftSide);
    assert!(left
        .strokes
        .iter()
        .flat_map(|l| &l.marks)
        .all(|m| m.pen[0] < -0.1));
}
#[test]
fn the_ease_follows_the_pen() {
    for (_, hold) in Hold::ALL {
        let motion = write(&Writer { hold, ..CALM }, &loops(96., 2));
        for f in motion.frames.iter().filter(|f| f.force > 0.) {
            let [x, y] = motion.ease(f);
            assert!(
                (x - f.tip[0]).hypot(y - f.tip[1]) < 32.,
                "{hold:?} {x} {y} {:?}",
                f.tip
            );
        }
    }
}
#[test]
fn the_hand_goes_along_with_a_long_sweep() {
    // An arc 70 mm high and 50 wide.
    let points = (0..=400).map(|i| {
        let (sin, cos) = (i as f32 / 400. * 4.5).sin_cos();
        [25. * cos, 35. * sin, 0.4]
    });
    let sweep = [Stroke {
        points: points.collect(),
    }];
    for (_, hold) in Hold::ALL {
        let off = strayed(&Writer { hold, ..CALM }, &sweep);
        assert!(off < 0.3, "{hold:?} {off}");
    }
}
