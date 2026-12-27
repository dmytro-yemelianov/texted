use super::*;

fn live(text: &str, change: impl FnOnce(&mut Options)) -> Live {
    let mut options = Options::default();
    change(&mut options);
    let mut live = Live::new(options).unwrap();
    live.write(text);
    live
}
const LETTER: &str =
    "Мамо, пишу тобі з моря.\nТут тепло, і вночі чути хвилі: шумлять, як ліс удома. \
                      Приїзди в червні, поїдемо на маяк!";

#[test]
fn letters_keep_their_ink_while_others_change() {
    let ink = |live: &mut Live, letter: char| {
        let at = live.text().chars().position(|c| c == letter).unwrap();
        let page = live.page();
        let first = page.strokes.iter().find(|s| s.letter == at).unwrap();
        let [x, y, _] = first.points[0];
        let shape = first.points.iter().map(|p| [p[0] - x, p[1] - y, p[2]]);
        shape.collect::<Vec<_>>()
    };
    let mut live = live("тут море", |o| o.life = 0.);
    let before = (ink(&mut live, 'м'), live.path(f64::INFINITY));
    live.replace(0..3, "там синє");
    let near = |a: &[[f32; 3]], b: &[[f32; 3]]| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a[0] - b[0]).abs() < 1e-3)
    };
    live.replace(0..3, "ось");
    assert!(near(&before.0, &ink(&mut live, 'м')));
    // The whole value of an input field changes only what differs.
    live.set_text("тут море");
    assert!(near(&before.0, &ink(&mut live, 'м')));
    assert_eq!(live.text(), "тут море");
    // The same text and seed give the same page; another seed another.
    let again =
        |seed| self::live("тут море", |o| (o.life, o.seed) = (0., seed)).path(f64::INFINITY);
    assert_eq!(before.1, again(1));
    assert_ne!(before.1, again(2));
}
#[test]
fn a_text_stays_in_its_field() {
    let mut field = live(LETTER, |o| {
        (o.size, o.line, o.width, o.height) = (7., Some(8.), Some(90.), Some(24.));
    });
    let page = field.page().clone();
    assert_eq!(page.rows.len(), 3);
    for (row, i) in page.rows.iter().zip(0..) {
        assert!(row.width <= 90.);
        let gap = row.baseline - page.rows[0].baseline;
        assert!((gap - 8. * i as f32).abs() < 1e-3);
    }
    let rest = page.rest.unwrap();
    assert!(page.strokes.iter().all(|s| s.letter < rest));
    // Every character is in a row, except the gaps where lines wrap.
    let text: Vec<char> = LETTER.chars().collect();
    let gaps = |from: usize, to: usize| text[from..to].iter().all(|c| c.is_whitespace());
    assert!(page.rows.windows(2).all(|r| gaps(r[0].to, r[1].from)));
    assert!(gaps(page.rows[2].to, rest));
    // Smaller letters make it fit.
    field
        .set(Options {
            fit: true,
            ..field.options().clone()
        })
        .unwrap();
    assert_eq!(field.page().rest, None);
    assert!(field.page().size < 7. && field.page().size >= 4.2);
    // A word wider than the field breaks rather than leaves it.
    let mut narrow = live("Нововолинськ", |o| {
        (o.size, o.width) = (10., Some(20.))
    });
    assert!(narrow.page().rows.len() > 1);
    assert!(narrow.page().rows.iter().all(|r| r.width <= 20.));
    let mut end = live("дім", |o| (o.width, o.align) = (Some(200.), Align::End));
    let row = &end.page().rows[0];
    assert!((row.x + row.width - 200.).abs() < 1e-3);
}
#[test]
fn each_box_of_a_form_gets_one_letter() {
    let mut boxes = live("ЄМЕЦЬ 27", |o| (o.size, o.cell) = (6., Some(5.)));
    let page = boxes.page();
    assert!(page.strokes.iter().all(|s| s.part != Part::Join));
    for stroke in &page.strokes {
        let left = 5. * stroke.letter as f32;
        let (low, high) = stroke
            .points
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[0]), b.max(p[0])));
        let middle = (low + high) / 2.;
        assert!(middle > left && middle < left + 5., "{stroke:?}");
    }
}
#[test]
fn the_pen_writes_a_word_and_then_its_dots() {
    let mut live = live("білі діти", |_| {});
    let page = live.page();
    let mut end = 0.;
    for stroke in &page.strokes {
        assert!(stroke.start >= end - 1e-9);
        end = stroke.start + stroke.seconds;
    }
    let first_dot = page.strokes.iter().position(|s| s.part == Part::Mark);
    let last_body = |word: Range<usize>| {
        page.strokes
            .iter()
            .rposition(|s| s.part == Part::Body && word.contains(&s.letter))
    };
    assert!(first_dot > last_body(0..4) && first_dot < last_body(5..9));
    let seconds = page.seconds;
    assert_eq!(live.path(0.), "");
    let half = live.path(seconds / 2.).len();
    let whole = live.path(f64::INFINITY);
    assert!(half > 0 && half < whole.len());
    assert_eq!(live.path(seconds), whole);
}
#[test]
fn typing_moves_the_pen_only_over_new_letters() {
    let mut live = live("ма", |o| o.life = 0.);
    assert_eq!(live.frame(10.), (String::new(), true));
    let whole = live.path(f64::INFINITY);
    assert_eq!(live.frame(20.), (whole.clone(), false));
    live.write("к");
    let (path, moving) = live.frame(20.);
    assert!(moving);
    assert_eq!(
        path, whole,
        "old letters stay and the new one has not begun"
    );
    assert!(!live.frame(21.).1);
    // A fast typist is never far ahead.
    for (letter, i) in "швидко друкую довгий рядок".chars().zip(0..) {
        live.write(&letter.to_string());
        live.frame(30. + 0.05 * f64::from(i));
    }
    assert!(!live.frame(32.5).1);
}
#[test]
fn what_no_hand_has_is_named_and_the_rest_is_borrowed() {
    let mut odd = live("дім 漢 й\u{301}", |o| o.hand = "chancery".into());
    assert!(odd.page().missing.contains('漢'));
    let mut split = live("и\u{306}", |_| {});
    assert_eq!(split.text(), "й");
    assert_eq!(split.page().missing, "");
    for wrong in [
        "{\"size\": 0}",
        "{\"size\": 1e9}",
        "{\"life\": 2}",
        "{\"hand\": \"own\"}",
        "{\"color\": \"red\\\"/>\"}",
        "{\"colour\": \"#000000\"}",
    ] {
        let options = serde_json::from_str::<Options>(wrong).map_err(|e| e.to_string());
        assert!(options.and_then(Live::new).is_err(), "{wrong}");
    }
    let mut empty = live("", |o| o.width = Some(10.));
    assert_eq!(
        (empty.path(1.), empty.page().rows.len()),
        (String::new(), 1)
    );
}
/// Fills the outlines and draws the same strokes with a round pen: the ink must agree.
#[test]
fn outlines_hold_exactly_the_ink_of_the_pen() {
    use tiny_skia::*;
    const SCALE: f32 = 4.;
    for hand in HANDS {
        let mut live = live(
            "Щедрі жнива, буйний вітер & 1890 рік; quick Fox?",
            |o| {
                (o.hand, o.width) = (hand.into(), Some(300.));
            },
        );
        let page = live.page().clone();
        let size = [page.width + 60., page.height + 60.].map(|v| (v * SCALE) as u32);
        let place = Transform::from_translate(30., 30.).post_scale(SCALE, SCALE);
        let paint = Paint::default();
        let mut filled = Pixmap::new(size[0], size[1]).unwrap();
        let mut path = PathBuilder::new();
        for shape in page.shapes(|_| 1.) {
            match shape {
                Shape::Ribbon(points) => {
                    path.move_to(points[0][0], points[0][1]);
                    points[1..].iter().for_each(|p| path.line_to(p[0], p[1]));
                    path.close();
                }
                Shape::Dot([x, y], r) => {
                    // Against the clock, as in the SVG path.
                    let turn = |i: i32| -(i as f32) / 24. * std::f32::consts::TAU;
                    path.move_to(x + r, y);
                    (1..24)
                        .for_each(|i| path.line_to(x + r * turn(i).cos(), y + r * turn(i).sin()));
                    path.close();
                }
            }
        }
        filled.fill_path(
            &path.finish().unwrap(),
            &paint,
            FillRule::Winding,
            place,
            None,
        );
        // How deep in the ink each pixel's middle lies, in pixels.
        let mut deep = vec![f32::MIN; (size[0] * size[1]) as usize];
        let pixel = |p: [f32; 3]| {
            [
                (p[0] + 30.) * SCALE,
                (p[1] + 30.) * SCALE,
                p[2] / 2. * SCALE,
            ]
        };
        for pair in page.strokes.iter().flat_map(|s| s.points.windows(2)) {
            let (a, b) = (pixel(pair[0]), pixel(pair[1]));
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let reach = a[2].max(b[2]) + 2.;
            let span = |i: usize| (a[i].min(b[i]) - reach) as u32..(a[i].max(b[i]) + reach) as u32;
            for (x, y) in span(1).flat_map(|y| span(0).map(move |x| (x, y))) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let t = ((px - a[0]) * dx + (py - a[1]) * dy) / (dx * dx + dy * dy).max(1e-9);
                let t = t.clamp(0., 1.);
                let far = (px - a[0] - dx * t).hypot(py - a[1] - dy * t);
                let own = &mut deep[(y * size[0] + x) as usize];
                *own = own.max(a[2] + (b[2] - a[2]) * t - far);
            }
        }
        let ink = filled.pixels().iter().map(|p| p.alpha());
        let wrong = ink
            .zip(&deep)
            .filter(|(ink, deep)| (*ink < 128 && **deep > 0.6) || (*ink > 128 && **deep < -0.6));
        let all = deep.iter().filter(|d| **d > 0.).count();
        let wrong = wrong.count();
        assert!(all > 5_000 && wrong == 0, "{hand}: {wrong} of {all}");
    }
}
#[test]
fn a_program_in_c_can_write() {
    use crate::abi::*;
    use std::ffi::{c_char, CStr, CString};
    unsafe fn text(at: *mut c_char) -> Option<String> {
        let text = (!at.is_null()).then(|| unsafe { CStr::from_ptr(at) }.to_str().unwrap().into());
        unsafe { live_drop(at) };
        text
    }
    let c = |text: &str| CString::new(text).unwrap();
    unsafe {
        let live = live_new();
        assert_eq!(text(live_set(live, c("{\"size\": 8}").as_ptr())), None);
        assert!(text(live_set(live, c("{").as_ptr())).is_some());
        assert_eq!(text(live_set_text(live, c("Лист").as_ptr())), None);
        assert_eq!(text(live_replace(live, 1, 2, c("і").as_ptr())), None);
        assert_eq!(text(live_text(live)).unwrap(), "Ліст");
        assert!(text(live_page(live)).unwrap().contains("\"strokes\":[{"));
        assert!(text(live_svg(live)).unwrap().starts_with("<svg "));
        let mut moving = false;
        assert_eq!(text(live_frame(live, 0., &mut moving)).unwrap(), "");
        assert!(moving);
        assert!(text(live_set_face(
            live,
            c("{\"face\": \"\", \"letters\": []}").as_ptr()
        ))
        .is_some());
        let mut picture = std::mem::MaybeUninit::<LivePicture>::uninit();
        let real = c("{\"dpi\": 200, \"unit\": 0.5}");
        let out = picture.as_mut_ptr();
        assert_eq!(text(live_picture(live, real.as_ptr(), false, out)), None);
        let picture = picture.assume_init();
        assert_eq!(picture.length as u32, picture.width * picture.height * 4);
        let data = std::slice::from_raw_parts(picture.data, picture.length);
        assert_eq!(data[3], 0);
        assert!(data.chunks_exact(4).any(|p| p[3] > 150));
        assert!((picture.place[2] * 0.5 / 25.4 * 200. - picture.width as f32).abs() <= 1.);
        live_take_back(picture.data, picture.length);
        for wrong in [
            "{\"stock\": \"silk\"}",
            "{\"unit\": 0}",
            "{\"dpi\": 9}",
            "{\"color\": \"é\"}",
        ] {
            assert!(text(live_picture(live, c(wrong).as_ptr(), true, out)).is_some());
        }
        live_free(live);
    }
}
#[test]
fn a_face_of_ones_own() {
    let read = |file: &str| {
        std::fs::read_to_string(format!("../suviy-hand/hands/bastarda/{file}")).unwrap()
    };
    let (face, rules) = (read("face.toml"), read("rules.toml"));
    let files = [
        "ukrainian",
        "ukrainian-capitals",
        "latin",
        "latin-capitals",
        "signs",
    ];
    let letters = files.map(|file| read(&format!("letters/{file}.txt")));
    let letters: Vec<_> = letters
        .iter()
        .map(|text| ("letters", text.as_str()))
        .collect();
    let mut live = live("дім", |_| {});
    live.set_face(
        Face::read(&Source {
            face: ("face.toml", &face),
            rules: ("rules.toml", &rules),
            letters: &letters,
        })
        .unwrap(),
    );
    let own = live.path(f64::INFINITY);
    let mut built_in = self::live("дім", |o| o.hand = "bastarda".into());
    assert_eq!(own, built_in.path(f64::INFINITY));
}
#[test]
fn strokes_lie_over_their_words_and_stay_while_typing() {
    for (style, name, [open, close]) in Style::ALL {
        let text = format!("тут {open}синє море{close} є");
        let mut live = live("", |o| (o.life, o.width) = (0.5, Some(400.)));
        live.set_marked(&text);
        assert_eq!(live.text(), "тут синє море є", "{name}");
        let page = live.page().clone();
        let over: Vec<_> = page
            .strokes
            .iter()
            .filter(|s| s.part == Part::Over)
            .collect();
        let Style::Over(kind) = style else {
            // A heavy hand needs no stroke; a tick stands under words above the line.
            assert_eq!(over.is_empty(), style != Style::Insert);
            let gone = page.strokes.iter().filter(|s| s.erased);
            assert_eq!(gone.count() > 0, style == Style::Erase);
            continue;
        };
        assert!(
            !over.is_empty() && over.iter().all(|s| s.letter == 4),
            "{name}"
        );
        // It covers these two words and leaves the others.
        let ink = |from: usize, to: usize| {
            let own = page.strokes.iter().filter(|s| s.part == Part::Body);
            let own = own.filter(|s| (from..to).contains(&s.letter));
            let xs = own.flat_map(|s| &s.points).map(|p| p[0]);
            xs.fold([f32::MAX, f32::MIN], |r, x| [r[0].min(x), r[1].max(x)])
        };
        let xs = over.iter().flat_map(|s| &s.points).map(|p| p[0]);
        let [a, b] = xs.fold([f32::MAX, f32::MIN], |r, x| [r[0].min(x), r[1].max(x)]);
        let (words, near) = (ink(4, 13), page.size * 0.35);
        assert!(
            (a - words[0]).abs() < near && (b - words[1]).abs() < near,
            "{name}"
        );
        // The pen makes it once the words are done.
        let body = page
            .strokes
            .iter()
            .filter(|s| s.part == Part::Body && s.letter < 13);
        let done = body.map(|s| s.start + s.seconds).fold(0., f64::max);
        assert!(over.iter().all(|s| s.start >= done), "{name}");
        // More text does not move it.
        live.write(" ще");
        let again = live.page().strokes.iter().filter(|s| s.part == Part::Over);
        assert!(
            again.zip(&over).all(|(a, b)| a.points == b.points),
            "{name}"
        );
        live.style(0..100, Style::Over(kind), false);
        assert!(live.page().strokes.iter().all(|s| s.part != Part::Over));
    }
    // A letter typed inside joins the stretch.
    let mut live = live("", |_| {});
    live.set_marked("~~аб~~");
    live.replace(1..1, "в");
    assert!(live.letters.iter().all(|l| l.styles != 0));
}
#[test]
fn a_long_stretch_gets_a_line_in_each_row() {
    let mut live = live("", |o| (o.size, o.width) = (10., Some(60.)));
    live.set_marked("__довга думка про море і вітер над ним__");
    let page = live.page();
    let lines = page.strokes.iter().filter(|s| s.part == Part::Over);
    assert!(page.rows.len() > 1);
    assert_eq!(lines.count(), page.rows.len());
}
#[test]
fn words_are_put_in_above_the_line() {
    let marked = |text: &str| {
        let mut live = live("", |o| (o.life, o.width) = (0., Some(500.)));
        live.set_marked(text);
        live
    };
    let xs = |page: &Page, from: usize, to: usize| {
        let own = page
            .strokes
            .iter()
            .filter(|s| (from..to).contains(&s.letter));
        let body = own.filter(|s| s.part == Part::Body);
        let points = body.flat_map(|s| s.points.clone());
        points.fold([f32::MAX, f32::MIN, f32::MIN], |r, p| {
            [r[0].min(p[0]), r[1].max(p[0]), r[2].max(p[1])]
        })
    };
    let ticks = |page: &Page| page.strokes.iter().filter(|s| s.part == Part::Over).count();
    // The line itself is as if nothing had been put in.
    let mut plain = marked("тут море");
    let mut above = marked("тут {{синє}} море");
    assert_eq!(above.text(), "тут синє море");
    let (plain, page) = (plain.page().clone(), above.page().clone());
    assert_eq!(page.rows.len(), 1);
    assert!((plain.rows[0].width - page.rows[0].width).abs() < 0.01);
    assert_eq!((page.rows[0].from, page.rows[0].to), (0, 13));
    // Small words stand higher than the line, about the gap, over a tick.
    let [from, to, low] = xs(&page, 4, 8);
    assert!(low < page.rows[0].baseline - 0.3 * page.size);
    let gap = (xs(&page, 0, 3)[1] + xs(&page, 9, 13)[0]) / 2.;
    assert!(((from + to) / 2. - gap).abs() < 0.3 * page.size);
    assert_eq!(ticks(&page), 2);
    // Over what is struck out there is no tick.
    let mut gone = marked("тут ~~синє~~ {{тихе}} море");
    let page = gone.page().clone();
    assert_eq!(ticks(&page), 1);
    let (old, new) = (xs(&page, 4, 8), xs(&page, 9, 13));
    assert!(((old[0] + old[1] - new[0] - new[1]) / 2.).abs() < 0.3 * page.size);
    // Above a scribble it can be read, and no gap is left before the full stop.
    let mut page = marked("тут ##синє## {{тихе}}. Ще");
    let page = page.page().clone();
    let scribble = page.strokes.iter().filter(|s| s.part == Part::Over);
    let top = scribble
        .flat_map(|s| &s.points)
        .fold(f32::MAX, |y, p| y.min(p[1]));
    assert!(xs(&page, 9, 13)[2] < top);
    assert!(xs(&page, 13, 14)[0] - xs(&page, 4, 8)[1] < 0.3 * page.size);
    // The pen is the same: its line is as wide above as in the text.
    let wide = |page: &Page, from: usize, to: usize| {
        let own = page.strokes.iter();
        let own = own.filter(|s| (from..to).contains(&s.letter) && s.part == Part::Body);
        let all: Vec<f32> = own.flat_map(|s| &s.points).map(|p| p[2]).collect();
        all.iter().sum::<f32>() / all.len() as f32
    };
    let mut same = marked("мама {{мама}} мама");
    let page = same.page();
    let ratio = wide(page, 5, 9) / wide(page, 10, 14);
    assert!((ratio - 1.).abs() < 0.05, "{ratio}");
    // Between the close rows of a notebook they keep off the letters of the row before.
    let mut ruled = live("", |o| {
        (o.life, o.width) = (0., Some(500.));
        o.paper = Paper::Lines;
    });
    ruled.set_marked("нам\nнам ~~нам~~ {{сам}}");
    let page = ruled.page();
    let top = page.strokes.iter().filter(|s| s.letter >= 12);
    let top = top.flat_map(|s| &s.points);
    let top = top.fold(f32::MAX, |top, p| top.min(p[1]));
    assert!(top > page.rows[0].baseline);
    // Over the last word of a row, although the gap after it is where the row ends.
    let mut wrapped = live("", |o| (o.life, o.width) = (0., Some(95.)));
    wrapped.set_marked("тут ~~синє~~ {{тихе}} море");
    let page = wrapped.page().clone();
    assert_eq!(page.rows.len(), 2);
    assert_eq!(ticks(&page), 1);
    assert!(xs(&page, 9, 13)[2] < page.rows[0].baseline);
    // Alone, first, last, in a box, too low for its field: always a page.
    for text in [
        "{{а}}",
        "{{а}} б",
        "б {{а}}",
        "б{{а}}",
        "{{а}}{{б}}\n{{в}}",
        "~~а~~ {{ ґ 🌻}}",
    ] {
        assert!(!marked(text).page().strokes.is_empty(), "{text}");
        let mut boxed = marked(text);
        let options = Options {
            cell: Some(9.),
            height: Some(1.),
            ..Options::default()
        };
        boxed.set(options).unwrap();
        boxed.page();
    }
    // What is typed later leaves the ink above alone.
    let ink = |live: &mut Live| {
        let own = live
            .page()
            .strokes
            .iter()
            .filter(|s| (9..13).contains(&s.letter));
        own.map(|s| s.points.clone()).collect::<Vec<_>>()
    };
    let before = ink(&mut gone);
    gone.write(" ще");
    assert_eq!(before, ink(&mut gone));
}
#[test]
fn paper_stands_under_the_rows_and_sets_them_apart() {
    for hand in HANDS {
        for (paper, rules) in [(Paper::Lines, 1.), (Paper::Grid, 3.)] {
            let mut field = live(LETTER, |o| {
                (o.hand, o.paper, o.width) = (hand.into(), paper, Some(200.));
            });
            let page = field.page().clone();
            let step = page.rows[1].baseline - page.rows[0].baseline;
            for row in &page.rows {
                let near = |r: &&[f32; 4]| r[1] == r[3] && (r[1] - row.baseline).abs() < 0.01;
                assert_eq!(page.ruling.iter().filter(near).count(), 1);
            }
            let level: Vec<_> = page.ruling.iter().filter(|r| r[1] == r[3]).collect();
            assert!((level[1][1] - level[0][1] - step / rules).abs() < 0.01);
            let upright = page.ruling.iter().any(|r| r[0] == r[2]);
            assert_eq!(upright, paper == Paper::Grid);
        }
    }
    // A form's own lines go first.
    let mut form = live("Мамо", |o| (o.paper, o.line) = (Paper::Lines, Some(9.)));
    let ruling = form.page().ruling.clone();
    assert!((ruling[1][1] - ruling[0][1] - 9.).abs() < 1e-3);
    assert!(live("Мамо", |_| ()).page().ruling.is_empty());
}
#[test]
fn a_tool_changes_the_ink_and_not_the_way() {
    let text = "Мамо, ~~пишу~~ {{іду}} додому";
    let page = |tool| {
        let mut live = live("", |o| o.tool = tool);
        live.set_marked(text);
        (live.page().clone(), live.svg())
    };
    let (pen, plain) = page(Tool::Pen);
    let wide = |page: &Page| {
        let all = page.strokes.iter().flat_map(|s| &s.points);
        all.clone().map(|p| p[2]).sum::<f32>() / all.count() as f32
    };
    assert!(!plain.contains("<pattern"));
    let mut last = 0.;
    for tool in [
        Tool::Pencil2H,
        Tool::PencilHB,
        Tool::Pencil2B,
        Tool::Pencil6B,
    ] {
        let (page, svg) = page(tool);
        assert_eq!(page.strokes.len(), pen.strokes.len());
        for (a, b) in page.strokes.iter().zip(&pen.strokes) {
            let near = |(a, b): (&[f32; 3], &[f32; 3])| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01;
            assert!(a.points.iter().zip(&b.points).all(near));
        }
        assert!(wide(&page) > last);
        last = wide(&page);
        assert!(svg.contains("fill=\"url(#ink)\"") && svg.contains("<pattern id=\"ink\""));
        assert!(svg.len() < 200_000, "{}", svg.len());
    }
}
#[test]
fn words_float_over_the_line_unless_the_hand_is_a_ruler() {
    let foot = |life: f32| -> Vec<f32> {
        let mut live = live("мимо мимо мимо мимо", |o| o.life = life);
        let page = live.page();
        let base = page.rows[0].baseline;
        let words = [0, 5, 10, 15].map(|at| {
            let own = page
                .strokes
                .iter()
                .filter(|s| (at..at + 4).contains(&s.letter));
            base - own.flat_map(|s| &s.points).map(|p| p[1]).fold(0., f32::max)
        });
        words.to_vec()
    };
    let spread = |f: &[f32]| {
        f.iter().copied().fold(f32::MIN, f32::max) - f.iter().copied().fold(f32::MAX, f32::min)
    };
    assert!(
        spread(&foot(1.)) > spread(&foot(0.)) + 0.2,
        "{:?}",
        foot(1.)
    );
}
#[test]
fn a_hand_presses_and_the_table_answers() {
    let mut live = Live::default();
    // As high as people write: a pen parts over a line that is much broader.
    live.set(Options {
        size: 9.,
        ..Options::default()
    })
    .unwrap();
    live.set_text("Мамо");
    let mut ink = |under: &str, press| {
        let real = Real {
            dpi: 300.,
            under: under.into(),
            press,
            ..Real::default()
        };
        let sheet = live.on_paper(&real)?.sheet;
        let dark: u64 = sheet.ink().chunks_exact(4).map(|p| u64::from(p[3])).sum();
        Ok::<_, String>(dark)
    };
    assert!(ink("sheets", 0.6).unwrap() < ink("sheets", 1.7).unwrap());
    assert!(ink("water", 1.).unwrap_err().contains("water"));
    assert!(ink("glass", f32::NAN).is_err());
}
#[test]
fn a_left_hand_smears_a_live_text() {
    let mut live = Live::default();
    live.set(Options {
        size: 9.,
        ..Options::default()
    })
    .unwrap();
    live.set_text("Мамо, чорнило ще мокре");
    let mut inked = |hand: &str| {
        let real = Real {
            dpi: 200.,
            hand: hand.into(),
            ..Real::default()
        };
        let sheet = live.on_paper(&real)?.sheet;
        Ok::<_, String>(sheet.ink().chunks_exact(4).filter(|p| p[3] > 8).count())
    };
    assert!(inked("left_side").unwrap() * 10 > inked("right").unwrap() * 12);
    assert!(inked("third").unwrap_err().contains("third"));
}
#[test]
fn hurry_changes_a_live_text_on_paper() {
    let mut live = Live::default();
    live.set(Options {
        size: 9.,
        ..Options::default()
    })
    .unwrap();
    live.set_text("Мамо");
    let mut at = |pace| {
        let real = Real {
            dpi: 300.,
            pace,
            ..Real::default()
        };
        Ok::<_, String>(live.on_paper(&real)?.sheet.ink())
    };
    let calm = at(1.).unwrap();
    assert!(
        calm == at(1.).unwrap(),
        "the same text is written the same way"
    );
    assert!(calm != at(2.).unwrap());
    assert!(at(9.).unwrap_err().contains("pace"));
}

fn slipping(options: Options) -> Options {
    Options {
        size: 10.,
        width: Some(160.),
        ..options
    }
}
#[test]
fn slips_change_what_is_written_and_never_the_text() {
    let text = "Сьогодні ранкове сонце розбудило маленьке місто, і люди пішли на площу. ".repeat(6);
    let mut plain = Live::new(slipping(Options::default())).unwrap();
    plain.set_text(&text);
    let wide = |page: &Page| page.strokes.iter().filter(|s| s.part == Part::Over).count();
    assert_eq!(wide(plain.page()), 0);
    let choose: [fn(&mut Options); 3] =
        [|o| o.typos = 0.5, |o| o.mistakes = 0.5, |o| o.doubts = 0.5];
    for set in choose {
        for mend in [Mend::Any, Mend::Strike, Mend::Scribble, Mend::Above] {
            let mut options = slipping(Options {
                mend,
                mended: 1.,
                ..Options::default()
            });
            set(&mut options);
            let mut live = Live::new(options.clone()).unwrap();
            live.set_text(&text);
            assert_eq!(live.text(), text);
            let page = live.page().clone();
            assert!(wide(&page) > 3, "{mend:?}");
            assert_eq!(page.missing, "");
            // Every letter of the text is found, and rows go on from one another.
            assert!(page.rows.windows(2).all(|r| r[0].to <= r[1].from));
            assert!(page.strokes.iter().all(|s| s.letter < text.chars().count()));
            // Every stroke has a key of its own.
            let keys: std::collections::HashSet<_> = page.strokes.iter().map(|s| s.key).collect();
            assert_eq!(keys.len(), page.strokes.len());
            // The same again, and other slips of another writer.
            let mut again = Live::new(options.clone()).unwrap();
            again.set_text(&text);
            assert_eq!(again.svg(), live.svg());
            again.set(Options { seed: 7, ..options }).unwrap();
            assert_ne!(again.svg(), live.svg());
        }
    }
    // Nobody saw them.
    let mut live = Live::new(slipping(Options {
        typos: 0.6,
        mended: 0.,
        ..Options::default()
    }))
    .unwrap();
    live.set_text(&text);
    assert_eq!(wide(live.page()), 0);
    assert_ne!(live.svg(), plain.svg());
}
#[test]
fn slips_spare_numbers_boxes_and_the_word_being_written() {
    let options = slipping(Options {
        typos: 1.,
        ..Options::default()
    });
    let same = |options: &Options, text: &str| {
        let mut slipping = Live::new(options.clone()).unwrap();
        let mut plain = Live::new(Options {
            typos: 0.,
            ..options.clone()
        })
        .unwrap();
        slipping.set_marked(text);
        plain.set_marked(text);
        slipping.svg() == plain.svg()
    };
    assert!(same(&options, "1250 (12а34б) "));
    assert!(same(&options, "Маленький"));
    assert!(!same(&options, "Маленький "));
    assert!(same(&options, "__маленький__ "));
    let boxes = Options {
        cell: Some(8.),
        ..options.clone()
    };
    assert!(same(&boxes, "маленький кіт "));
    assert!(Live::new(Options {
        typos: 1.5,
        ..options
    })
    .is_err());
}

#[test]
fn a_pencil_rubs_out_and_a_pen_cannot() {
    let text = "Ранкове сонце розбудило маленьке містечко, і люди вийшли. ".repeat(2);
    let by = |tool, mend| {
        let mut live = Live::new(slipping(Options {
            tool,
            mend,
            mistakes: 0.6,
            mended: 1.,
            ..Options::default()
        }))
        .unwrap();
        live.set_text(&text);
        live
    };
    let mut clean = Live::new(slipping(Options {
        tool: Tool::PencilHB,
        ..Options::default()
    }))
    .unwrap();
    clean.set_text(&text);
    let mut live = by(Tool::PencilHB, Mend::Erase);
    // The words stand where they would have stood, over a trace of the wrong ones.
    assert_eq!(live.path(f64::INFINITY), clean.path(f64::INFINITY));
    let faint = |live: &mut Live| live.svg().matches("opacity=\".13\"").count();
    assert_eq!((faint(&mut live), faint(&mut clean)), (1, 0));
    let page = live.page().clone();
    assert!(page.strokes.iter().filter(|s| s.erased).count() > 5);
    assert!(page.strokes.iter().all(|s| s.letter < text.chars().count()));
    let keys: std::collections::HashSet<_> = page.strokes.iter().map(|s| s.key).collect();
    assert_eq!(keys.len(), page.strokes.len());
    // Nothing is written over a word before it is gone.
    let last = |own: fn(&Stroke) -> bool| page.strokes.iter().filter(move |s| own(s));
    let first = last(|s| s.erased).map(|s| s.start).fold(f64::MAX, f64::min);
    assert!(last(|s| s.again).all(|s| s.start > first));
    // On paper it is lighter than the same word struck out, darker than one never written.
    let real = Real {
        dpi: 300.,
        ..Real::default()
    };
    let dark =
        |live: &mut Live| -> f32 { live.on_paper(&real).unwrap().sheet.depth().iter().sum() };
    let (rubbed, never) = (dark(&mut live), dark(&mut clean));
    let struck = dark(&mut by(Tool::PencilHB, Mend::Strike));
    assert!(
        never < rubbed && rubbed < struck,
        "{never} {rubbed} {struck}"
    );
    let (mut a, mut b) = (by(Tool::Pen, Mend::Erase), by(Tool::Pen, Mend::Strike));
    assert_eq!(a.svg(), b.svg());
}

#[test]
fn words_are_rubbed_out_where_they_stand() {
    let real = Real {
        dpi: 300.,
        ..Real::default()
    };
    for tool in [Tool::Pencil2B, Tool::Pen, Tool::Ballpoint, Tool::Gel] {
        let dark = |text: &str| -> (f32, Page) {
            let mut live = live("", |o| (o.tool, o.size, o.width) = (tool, 10., Some(60.)));
            live.set_marked(text);
            let sum = live.on_paper(&real).unwrap().sheet.depth().iter().sum();
            (sum, live.page().clone())
        };
        let (plain, whole) = dark("Чекай у вівторок уранці біля річки");
        let (less, page) = dark("Чекай ||у вівторок уранці біля|| річки");
        assert!(
            less < 0.75 * plain && less > 0.1 * plain,
            "{tool:?} {less} {plain}"
        );
        // The other words stay where they were, and more than one row was rubbed.
        assert_eq!(page.strokes.len(), whole.strokes.len());
        assert!(page.rows.len() > 1);
        assert!(page
            .strokes
            .iter()
            .all(|s| s.erased == (6..28).contains(&s.letter)));
    }
    // What replaces them stands above them, without a tick.
    let mut live = live("", |o| o.size = 10.);
    live.set_marked("Чекай ||у вівторок|| {{у суботу}}");
    let page = live.page();
    assert!(page.strokes.iter().all(|s| s.part != Part::Over));
    let high = |from: usize, to: usize| {
        let own = page
            .strokes
            .iter()
            .filter(|s| (from..to).contains(&s.letter));
        let all: Vec<_> = own.flat_map(|s| &s.points).map(|p| p[1]).collect();
        all.iter().sum::<f32>() / all.len() as f32
    };
    assert!(high(17, 25) < high(6, 16) - 2.);
}
