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
