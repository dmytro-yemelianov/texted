use super::*;
const INK: [u8; 3] = [38, 58, 150];
fn faulty(faults: f32) -> Refill {
    Refill {
        faults,
        ..Refill::PLAIN
    }
}
fn sheet(seed: u32) -> Sheet {
    Sheet::new(14., 6., 1200., Stock::default(), seed).unwrap()
}
/// A wave of upstrokes and downstrokes.
fn wave(width: f32) -> Vec<[f32; 3]> {
    (0..=600)
        .map(|i| {
            let t = i as f32 / 600.;
            [1. + 12. * t, 3. + 1.8 * (t * 25.).sin(), width]
        })
        .collect()
}
fn total(sheet: &Sheet) -> f32 {
    sheet.layers.iter().flat_map(|l| &l.plane.at).sum()
}
/// The mean and the spread of the ink in the middle of a straight line.
fn line(write: impl FnOnce(&mut Sheet, &Stroke)) -> (f32, f32) {
    let mut sheet = sheet(3);
    write(&mut sheet, &[[1., 3., 0.5], [13., 3., 0.5]]);
    let (scale, plane) = (sheet.scale, &sheet.layers[0].plane);
    let ink: Vec<f32> = (0..(10. * scale) as usize)
        .flat_map(|i| (-4..4).map(move |j| [2. * scale + i as f32, 3. * scale + j as f32]))
        .map(|[x, y]| plane.near(x, y))
        .collect();
    let mean = ink.iter().sum::<f32>() / ink.len() as f32;
    let off = ink.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / ink.len() as f32;
    (mean, off.sqrt())
}
#[test]
fn the_same_seed_gives_the_same_sheet() {
    let write = |seed| {
        let mut sheet = sheet(seed);
        Ballpoint::new(INK, faulty(0.5), seed).write(&mut sheet, [&wave(0.4)[..]]);
        Pencil::new(0.5, 0., Pencil::GRAPHITE).write(&mut sheet, [&wave(0.5)[..]]);
        sheet.picture()
    };
    assert!(write(4) == write(4));
    assert!(write(4) != write(5));
}
#[test]
fn a_softer_pencil_is_darker_and_leaves_hollows_white() {
    let by = |soft| line(|s, l| Pencil::new(soft, 0., Pencil::GRAPHITE).write(s, [l]));
    let [hard, middle, soft] = [0., 0.5, 1.].map(by);
    assert!(
        hard.0 < middle.0 && middle.0 < soft.0,
        "{hard:?} {middle:?} {soft:?}"
    );
    let ball = line(|s, l| Ballpoint::new(INK, faulty(0.), 1).write(s, [l]));
    // Paste is pressed into the hollows, graphite is not.
    assert!(
        ball.1 / ball.0 < middle.1 / middle.0 / 1.5,
        "{ball:?} {middle:?}"
    );
}
#[test]
fn a_second_line_over_the_first_is_darker_but_not_twice() {
    for soft in [0., 1.] {
        let times = |n| {
            line(|s, l| Pencil::new(soft, 0., Pencil::GRAPHITE).write(s, std::iter::repeat_n(l, n)))
                .0
        };
        let (once, twice) = (times(1), times(2));
        assert!(twice > 1.1 * once && twice < 1.95 * once, "{once} {twice}");
    }
}
#[test]
fn a_lead_grows_blunt() {
    let mut pencil = Pencil::new(1., 0., Pencil::GRAPHITE);
    let mut sheet = sheet(1);
    pencil.write(&mut sheet, [&wave(0.6)[..]]);
    let once = pencil.blunt;
    pencil.write(&mut sheet, [&wave(0.6)[..]]);
    assert!(once > 0. && pencil.blunt > once && pencil.blunt < 1.);
}
#[test]
fn a_ball_that_slides_leaves_its_groove_without_ink() {
    let write = |faults| {
        let mut sheet = sheet(2);
        let mut pen = Ballpoint::new(INK, faulty(faults), 2);
        for _ in 0..3 {
            pen.write(&mut sheet, [&wave(0.35)[..]]);
        }
        (pen.slips, total(&sheet), sheet)
    };
    let (none, full, good) = write(0.);
    let (some, less, bad) = write(1.);
    assert!(none == 0 && some > 3, "{none} {some}");
    assert!(less < 0.9 * full, "{less} {full}");
    let grooves = |s: &Sheet| s.pressed.at.iter().sum::<f32>();
    assert!((grooves(&good) / grooves(&bad) - 1.).abs() < 1e-3);
}
#[test]
fn a_line_looks_alike_at_any_number_of_points() {
    let mean = |dpi: f32, ball: bool| {
        let mut sheet = Sheet::new(14., 6., dpi, Stock::default(), 3).unwrap();
        match ball {
            true => Ballpoint::new(INK, faulty(0.), 1).write(&mut sheet, [&wave(0.5)[..]]),
            false => Pencil::new(0.6, 0., Pencil::GRAPHITE).write(&mut sheet, [&wave(0.5)[..]]),
        }
        total(&sheet) / sheet.scale.powi(2)
    };
    for ball in [false, true] {
        let (few, many) = (mean(600., ball), mean(1200., ball));
        assert!((few / many - 1.).abs() < 0.2, "{ball} {few} {many}");
    }
}
#[test]
fn strange_strokes_and_sizes_do_no_harm() {
    let mut sheet = sheet(1);
    let odd: [&Stroke; 5] = [
        &[],
        &[[3., 3., 0.4]],
        &[[3., 3., 0.4], [3., 3., 0.4]],
        &[[-50., -50., 0.4], [90., 40., 0.]],
        &[[f32::NAN, 1., 0.4], [2., 2., 0.4]],
    ];
    Pencil::new(1., 0., INK).write(&mut sheet, odd);
    Ballpoint::new(INK, faulty(1.), 1).write(&mut sheet, odd);
    Nib::new(Ink::WATERY, Point::DYING, 1).write(&mut sheet, odd);
    sheet.print(&[[-5., 2., 99., 2.], [3., -9., 3., 99.]], 0.15, INK);
    let [w, h] = sheet.size();
    assert_eq!(sheet.picture().len(), w * h * 3);
    let new = |w, h, dpi| Sheet::new(w, h, dpi, Stock::default(), 1);
    assert!(new(0., 5., 600.).is_err() && new(5., f32::NAN, 600.).is_err());
    assert!(new(5., 5., 20.).is_err());
    let message = new(210., 297., 1200.).unwrap_err();
    assert!(message.contains("600 dpi"), "{message}");
}
#[test]
fn papers_and_pens_differ() {
    let on = |stock: Stock, soft: f32| {
        let mut sheet = Sheet::new(14., 6., 1200., stock, 3).unwrap();
        Pencil::new(soft, 0., Pencil::GRAPHITE).write(&mut sheet, [&wave(0.5)[..]]);
        let plane = &sheet.layers.last().unwrap().plane;
        let inked = plane.at.iter().filter(|v| **v > 0.05).count();
        (inked, plane.at.iter().sum::<f32>())
    };
    // The coarser the tooth, the more of the line stays bare.
    assert!(on(Stock::DRAWING, 0.3).0 < on(Stock::OFFICE, 0.3).0);
    for (name, stock) in Stock::ALL {
        assert_eq!(Stock::named(name), Some(stock));
        assert!(on(stock, 0.).1 > 0., "{name}");
    }
    let by = |refill| {
        let mut sheet = sheet(2);
        Ballpoint::new(INK, refill, 2).write(&mut sheet, [&wave(0.35)[..]; 2]);
        total(&sheet)
    };
    let pens = [Refill::GOOD, Refill::PLAIN, Refill::CHEAP, Refill::DYING].map(by);
    assert!(pens.is_sorted_by(|a, b| a > b), "{pens:?}");
    let grit = |grit| line(|s, l| Pencil::new(0.5, grit, Pencil::GRAPHITE).write(s, [l]));
    let (good, bad) = (grit(0.), grit(1.));
    assert!(bad.1 / bad.0 > good.1 / good.0, "{good:?} {bad:?}");
}
#[test]
fn broad_hills_of_few_points_are_as_smooth_as_of_many() {
    use crate::plane::Plane;
    // How far neighbours differ, against how far all do: a measure of how broad the hills are.
    let broad = |sigma: f32| {
        let mut plane = Plane::noise(600, 500, sigma, 5);
        plane.level(0., 1.);
        let steps = plane.at.chunks(600).flat_map(|r| r.windows(2));
        let sum: f32 = steps.map(|p| (p[1] - p[0]).powi(2)).sum();
        1. / (sum / (599. * 500.)).sqrt()
    };
    for (a, b) in [(3.9, 7.8), (8., 16.)] {
        let ratio = broad(b) / broad(a);
        assert!((ratio - 2.).abs() < 0.35, "{a} {b} {ratio}");
    }
}
#[test]
fn rows_reach_every_point_once() {
    let mut all = vec![0u32; 1300 * 101];
    crate::plane::rows(&mut all, 1300, |y, row| {
        row.iter_mut()
            .enumerate()
            .for_each(|(x, v)| *v += (y * 1300 + x) as u32 + 1);
    });
    assert!(all.iter().enumerate().all(|(i, v)| *v == i as u32 + 1));
}
/// The line of a nib on a paper: how broad it is in millimetres, and the sheet.
fn nib(ink: Ink, point: Point, stock: Stock, width: f32) -> (f32, usize, Sheet) {
    let mut sheet = Sheet::new(14., 6., 1200., stock, 3).unwrap();
    let mut nib = Nib::new(ink, point, 3);
    nib.write(&mut sheet, [&wave(width)[..]; 1]);
    let inked = sheet
        .layers
        .last()
        .unwrap()
        .plane
        .at
        .iter()
        .filter(|v| **v > 0.1);
    let area = inked.count() as f32 / sheet.scale.powi(2);
    let long: f32 = wave(width)
        .windows(2)
        .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
        .sum();
    (area / long, nib.catches, sheet)
}
#[test]
fn ink_creeps_on_thirsty_paper_and_the_thinner_the_farther() {
    let on = |ink, stock| nib(ink, Point::GOOD, stock, 0.4).0;
    let glossy = on(Ink::SCHOOL, Stock::GLOSSY);
    let news = on(Ink::SCHOOL, Stock::NEWSPRINT);
    assert!((0.36..0.47).contains(&glossy), "{glossy}");
    assert!(news > 1.12 * glossy, "{news} {glossy}");
    let thick = on(Ink::INDIA, Stock::NEWSPRINT);
    assert!(news > 1.05 * thick, "{news} {thick}");
}
#[test]
fn creeping_moves_ink_but_makes_none() {
    use crate::plane::Plane;
    let mut wet = Plane::new(200, 200);
    for (i, v) in wet.at.iter_mut().enumerate() {
        let (x, y) = (i % 200, i / 200);
        *v = f32::from(u8::from((80..120).contains(&x) && (90..110).contains(&y)));
    }
    let ink = Ink {
        edge: 0.,
        dye: 1.,
        thin: 1.,
        ..Ink::SCHOOL
    };
    let relief = Plane::noise(200, 200, 2., 1);
    let mut relief = relief;
    relief.level(0.5, 0.16);
    let few = crate::nib::creep(wet.clone(), &relief, Ink { thin: 0., ..ink }, 0., 47.);
    let many = crate::nib::creep(wet, &relief, ink, 1., 47.);
    // Darkness has a limit, so the dye is counted back from it.
    let dye = |v: &f32| -1.6 * (1. - v / 1.92).ln();
    let sum = |p: &Plane| p.at.iter().map(dye).sum::<f32>();
    let ratio = sum(&many) / sum(&few);
    // What is too thin to be seen is lost at the edge.
    assert!((0.85..1.01).contains(&ratio), "{ratio}");
}
#[test]
fn a_hungry_nib_splits_and_a_scratchy_one_catches() {
    let ink = |p| {
        let (_, catches, sheet) = nib(Ink::SCHOOL, p, Stock::NOTEBOOK, 0.6);
        (catches, total(&sheet))
    };
    let (none, full) = ink(Point {
        supply: 9.,
        sharp: 0.,
        spring: 0.,
    });
    let (_, less) = ink(Point {
        supply: 0.3,
        sharp: 0.,
        spring: 0.,
    });
    let (some, _) = ink(Point {
        supply: 9.,
        sharp: 1.5,
        spring: 0.,
    });
    assert!(none == 0 && some > 0, "{none} {some}");
    assert!(less < 0.75 * full, "{less} {full}");
}
#[test]
fn a_wet_line_has_no_seam_between_bands() {
    // A line across rows 256, 512, … is as dark there as elsewhere.
    let mut sheet = Sheet::new(4., 30., 1200., Stock::OFFICE, 3).unwrap();
    let line = [[2., 1., 0.6], [2., 29., 0.6]];
    Nib::new(Ink::SCHOOL, Point::GEL, 1).write(&mut sheet, [&line[..]]);
    let plane = &sheet.layers[0].plane;
    let row = |y: usize| {
        plane.at[y * plane.width..][..plane.width]
            .iter()
            .sum::<f32>()
    };
    let mean = (300..1200).map(row).sum::<f32>() / 900.;
    for y in [255, 256, 511, 512, 767, 768, 1023, 1024] {
        assert!((row(y) / mean - 1.).abs() < 0.25, "{y} {} {mean}", row(y));
    }
}
#[test]
fn one_core_makes_the_same_as_many() {
    let noise = crate::plane::Plane::noise(700, 400, 1., 8);
    let (mut one, mut many) = (noise.clone(), noise);
    one.smooth(3., false);
    many.smooth(3., true);
    assert!(one.at == many.at);
}
#[test]
fn ink_without_paper_looks_the_same_over_white() {
    let mut white = Stock::NEWSPRINT;
    (white.colour, white.rough) = ([255; 3], 0.);
    let mut sheet = Sheet::new(8., 4., 300., white, 3).unwrap();
    assert!(sheet.ink().iter().all(|v| *v == 0), "splinters are paper");
    let line = [[1., 2., 0.6], [7., 2., 0.6]];
    Nib::new(Ink::GALL, Point::GOOD, 1).write(&mut sheet, [&line[..]]);
    let ink = sheet.ink();
    let all = sheet.size();
    assert_eq!(ink.len(), all[0] * all[1] * 4);
    // Where most of it lies; the middle of a quick line may be left open.
    let middle = ink.chunks_exact(4).max_by_key(|p| p[3]).unwrap();
    assert!(middle[3] > 120, "{middle:?}");
    let over = |i: usize| 255. - f32::from(middle[3]) / 255. * (255. - f32::from(middle[i]));
    // Brown: red comes through best.
    assert!(over(0) > over(2));
    assert_eq!(ink[3], 0);
}

/// Lines as a hand draws them, on something.
fn on(backing: Backing, hand: Hand) -> Sheet {
    let mut sheet = sheet(7);
    sheet.lay_on(backing).unwrap();
    let mut pen = Ballpoint::new([20, 40, 120], faulty(0.), 3);
    pen.hand = hand;
    pen.write(&mut sheet, [&wave(0.5)[..]]);
    sheet
}
fn dented(sheet: &Sheet) -> f32 {
    sheet.pressed.at.iter().sum()
}
#[test]
fn a_heavy_hand_leaves_more_ink_and_a_deeper_groove() {
    let by = |press| on(Backing::SHEETS, Hand { press, uneven: 0. });
    let [light, usual, heavy] = [0.6, 1., 1.7].map(by);
    assert!(total(&light) < total(&usual) && total(&usual) < total(&heavy));
    assert!(dented(&light) * 1.5 < dented(&usual));
    assert!(dented(&usual) * 1.5 < dented(&heavy));
}
#[test]
fn an_uneven_hand_presses_now_more_and_now_less() {
    let stroke: Vec<[f32; 3]> = (0..=60).map(|i| [i as f32, 5., 0.5]).collect();
    let spread = |uneven| {
        let hand = Hand { press: 1., uneven };
        let all = crate::path::Arm::new(hand, 5, [&stroke[..]], vec![]).stroke(0, 10.);
        let middle = &all[50..all.len() - 50];
        let leans = || middle.iter().map(|t| t.lean);
        leans().fold(0f32, f32::max) - leans().fold(9f32, f32::min)
    };
    assert!(spread(0.) < 0.02);
    assert!(spread(0.) < spread(0.5) && spread(0.5) < spread(1.));
    assert!(spread(0.5) > 0.15, "{}", spread(0.5));
}
#[test]
fn a_joined_stroke_goes_on_without_a_lift() {
    let whole: Vec<[f32; 3]> = (0..=20).map(|i| [i as f32, 5., 0.5]).collect();
    let parts = [&whole[..11], &whole[10..]];
    let mut arm = crate::path::Arm::new(
        Hand {
            press: 1.,
            uneven: 0.,
        },
        5,
        parts,
        vec![],
    );
    assert!(!arm.stays(0) && arm.stays(1) && !arm.stays(2));
    let [a, b] = [0, 1].map(|i| arm.stroke(i, 10.));
    assert!(a[0].speed < 0.6 && a.last().unwrap().speed > 0.9);
    assert!(b[0].speed > 0.9 && b.last().unwrap().speed < 0.6);
}
#[test]
fn what_lies_under_the_sheet_shapes_the_line() {
    let still = Hand {
        press: 1.2,
        uneven: 0.,
    };
    let [glass, sheets, cloth, table] = [
        Backing::GLASS,
        Backing::SHEETS,
        Backing::CLOTH,
        Backing::TABLE,
    ]
    .map(|b| on(b, still));
    assert!(total(&glass) < total(&sheets) && total(&sheets) < total(&cloth));
    assert!(glass.give() * 5. < sheets.give());
    assert!(glass.under.is_none() && table.under.is_some() && cloth.under.is_some());
    let mut bad = sheet(1);
    let wrong = Backing {
        give: f32::NAN,
        ..Backing::GLASS
    };
    assert!(bad.lay_on(wrong).is_err());
}
#[test]
fn the_next_page_keeps_the_dents() {
    let heavy = Hand {
        press: 1.8,
        uneven: 0.,
    };
    let deep = |backing| {
        let mut next = sheet(8);
        next.take_dents(&on(backing, heavy)).unwrap();
        assert_eq!(total(&next), 0.);
        dented(&next)
    };
    assert!(deep(Backing::GLASS) * 4. < deep(Backing::PAD));
    // A pencil finds them.
    let mut plain = sheet(8);
    let mut marked = sheet(8);
    marked.take_dents(&on(Backing::PAD, heavy)).unwrap();
    for s in [&mut plain, &mut marked] {
        Pencil::new(0.5, 0., Pencil::GRAPHITE).write(s, [&wave(3.)[..]]);
    }
    assert!(total(&marked) < total(&plain));
    let small = Sheet::new(3., 3., 300., Stock::NOTEBOOK, 1).unwrap();
    assert!(marked.take_dents(&small).is_err());
}
/// Two rows of waves, written at 8 mm a second.
fn page_of_waves() -> Vec<Timed> {
    let mut clock = 0.;
    (0..12)
        .map(|i| {
            let (word, row) = ((i % 6) as f32, (i / 6) as f32);
            let points = (0..=100).map(|p| {
                let t = p as f32 / 100.;
                [
                    4. + word * 14. + 11. * t,
                    5. + 9. * row + 1.4 * (t * 30.).sin(),
                    0.4,
                ]
            });
            clock += 1.5;
            Timed {
                points: points.collect(),
                start: clock - 1.5,
                seconds: 1.4,
            }
        })
        .collect()
}
/// A hand that goes with the pen, and is lifted for another row.
fn places(strokes: &[Timed]) -> Vec<(f32, [f32; 2], bool)> {
    let mut all: Vec<(f32, [f32; 2], bool)> = Vec::new();
    for stroke in strokes {
        let new = all
            .last()
            .is_some_and(|(_, [_, y], _)| (stroke.points[0][1] - y).abs() > 6.);
        all.extend(stroke.points.iter().enumerate().map(|(i, p)| {
            let at = stroke.start + stroke.seconds * i as f32 / stroke.points.len() as f32;
            (at, [p[0] + 7., stroke.points[0][1]], new && i == 0)
        }));
    }
    all
}
/// How much ink a hand moved, and how much there was.
fn smeared(grip: Grip, loose: Loose) -> (f32, f32) {
    let strokes = page_of_waves();
    let palm = Palm::new(grip, places(&strokes));
    let mut sheet = Sheet::new(90., 20., 300., Stock::NOTEBOOK, 3).unwrap();
    Pencil::new(0.6, 0., Pencil::GRAPHITE).write(&mut sheet, strokes.iter().map(|s| &s.points[..]));
    let before = sheet.clone();
    palm.smear(&mut sheet, &strokes, loose);
    let (new, old) = (&sheet.layers[0].plane.at, &before.layers[0].plane.at);
    let moved = new.iter().zip(old).map(|(a, b)| (a - b).abs()).sum::<f32>();
    assert!(total(&sheet) <= total(&before) * 1.001);
    assert!(total(&sheet) > total(&before) * 0.95);
    (moved, total(&before))
}
#[test]
fn a_left_hand_smears_what_a_right_one_does_not_touch() {
    let of = |grip| {
        let (moved, all) = smeared(grip, Loose::INK);
        moved / all
    };
    assert_eq!(of(Grip::Right), 0.);
    assert!(of(Grip::Left) < 0.02, "{}", of(Grip::Left));
    assert!(of(Grip::LeftSide) > 0.1, "{}", of(Grip::LeftSide));
    // A hand bent from above finds dry ink, but graphite stays loose.
    let pencil = |grip| smeared(grip, Loose::graphite(0.6)).0;
    assert!(pencil(Grip::LeftHook) > 0.);
    let (side, paste) = (
        smeared(Grip::LeftSide, Loose::INK).0,
        smeared(Grip::LeftSide, Loose::PASTE).0,
    );
    assert!(paste < 0.3 * side, "{paste} {side}");
}
#[test]
fn a_lifted_hand_does_not_slide() {
    let strokes = page_of_waves();
    let slid = Palm::new(Grip::Right, places(&strokes)).slid();
    // Two rows of 81 mm, and nothing for the way back.
    assert!((155. ..165.).contains(&slid), "{slid}");
    assert_eq!(Palm::new(Grip::Left, []).slid(), 0.);
    let odd = [
        (0., [f32::NAN, 0.], false),
        (1., [0., 0.], false),
        (2., [9., 0.], true),
    ];
    assert_eq!(Palm::new(Grip::LeftHook, odd).slid(), 0.);
}
#[test]
fn a_tool_does_what_the_hand_says() {
    let line = wave(3.);
    let drawn = |press, slant| {
        let mut sheet = Sheet::new(24., 8., 600., Stock::NOTEBOOK, 1).unwrap();
        let mut pencil = Pencil::new(0.5, 0., Pencil::GRAPHITE);
        let felt = Felt {
            press,
            speed: 0.6,
            slant,
        };
        pencil.felt = vec![vec![felt; line.len()]];
        pencil.write(&mut sheet, [&line[..]]);
        assert!(pencil.felt.is_empty());
        total(&sheet)
    };
    let usual = drawn(1., [0.4, 0.46]);
    assert!(drawn(0.5, [0.4, 0.46]) < 0.85 * usual);
    // Laid lower, the lead covers more.
    assert!(drawn(1., [0.6, 0.6]) > 1.1 * usual);
}

/// The ink left in the middle of a rubbed line, its haze beside it, and the groove.
fn rubbed(eraser: Eraser, write: impl FnOnce(&mut Sheet, &Stroke)) -> [f32; 3] {
    let mut sheet = sheet(3);
    write(&mut sheet, &[[1., 3., 0.5], [13., 3., 0.5]]);
    let mean = |sheet: &Sheet, off: f32| {
        let (scale, plane) = (sheet.scale, &sheet.layers[0].plane);
        let ink = (0..(5. * scale) as usize).flat_map(|i| {
            (-4..4).map(move |j| (7. * scale + i as f32, (3. + off) * scale + j as f32))
        });
        ink.map(|(x, y)| plane.near(x, y)).sum::<f32>() / (5. * scale) / 8.
    };
    let (before, left) = (mean(&sheet, 0.), mean(&sheet, 0.).max(1e-6));
    let there: Vec<_> = (0..8).map(|i| [6. + 6. * (i % 2) as f32, 3., 3.]).collect();
    let far = |s: &Sheet| {
        (0..(4. * s.scale) as usize)
            .map(|i| {
                s.layers[0]
                    .plane
                    .near((1.2 * s.scale) + i as f32 / 2., 3. * s.scale)
            })
            .sum::<f32>()
    };
    let (kept, dent) = (far(&sheet), dented(&sheet));
    eraser.rub(&mut sheet, [&there[..]]);
    assert_eq!(far(&sheet), kept, "it only rubs where it goes");
    assert_eq!(dented(&sheet), dent, "grooves stay");
    [mean(&sheet, 0.) / left, mean(&sheet, 0.7) / left, before]
}
#[test]
fn a_rubber_takes_graphite_and_leaves_its_trace() {
    let pencil = |soft: f32| {
        move |s: &mut Sheet, l: &Stroke| Pencil::new(soft, 0., Pencil::GRAPHITE).write(s, [l])
    };
    let [hb, haze, _] = rubbed(Eraser::CLEAN, pencil(0.3));
    assert!((0.02..0.2).contains(&hb), "{hb}");
    assert!(haze > 0. && haze < 0.1, "{haze}");
    let [soft, ..] = rubbed(Eraser::CLEAN, pencil(1.));
    let [old, dirty, _] = rubbed(Eraser::OLD, pencil(0.3));
    assert!(
        soft > hb && old > hb && dirty > haze,
        "{soft} {old} {dirty}"
    );
    let ball = rubbed(Eraser::CLEAN, |s, l| {
        Ballpoint::new(INK, faulty(0.), 1).write(s, [l]);
    });
    assert!(ball[0] > 0.7, "{}", ball[0]);
    let sand = rubbed(Eraser::INK, |s, l| {
        Ballpoint::new(INK, faulty(0.), 1).write(s, [l]);
    });
    assert!((0.05..0.5).contains(&sand[0]), "{}", sand[0]);
}
#[test]
fn a_rubber_does_no_harm() {
    let mut clean = sheet(2);
    let old = clean.picture();
    for odd in [f32::NAN, f32::INFINITY, 1e9] {
        Eraser::CLEAN.rub(&mut clean, [&[[odd, 1., 1.], [2., 1., 1.]][..], &[]]);
    }
    Eraser::CLEAN.rub(&mut clean, [&[[-40., -40., 2.], [-50., -40., 2.]][..]]);
    assert_eq!(clean.picture().len(), old.len());
}
