//! A page that shows an arm writing a text.
use crate::Said;
use serde_json::json;
use suviy_arm::{Hold, Stroke, Writer};
use suviy_live::Live;

const PAGE: &str = include_str!("arm.html");
/// Around the text, in millimetres.
const MARGIN: f32 = 8.;
/// Every so many moments are shown.
const EVERY: usize = 5;

/// Takes the options of the writer out of those that were said.
pub fn take(said: &mut Said) -> Result<Writer, String> {
    let mut writer = Writer::default();
    if let Some(side) = said.remove("side") {
        let name = side.as_str().unwrap_or_default();
        writer.hold = Hold::named(name).ok_or_else(|| format!("no hand is held {side}"))?;
    }
    for (name, own) in [
        ("pace", &mut writer.pace),
        ("press", &mut writer.press),
        ("skill", &mut writer.skill),
        ("tremor", &mut writer.tremor),
        ("tone", &mut writer.tone),
    ] {
        if let Some(value) = said.remove(name) {
            let number = value.as_f64().filter(|v| (0. ..=6.).contains(v));
            *own = number.ok_or_else(|| format!("{name} is a number from 0 to 6"))? as f32;
        }
    }
    Ok(writer)
}
/// The page. The text's own lengths are in millimetres.
pub fn show(writer: &Writer, live: &mut Live) -> Result<Vec<u8>, String> {
    let page = live.page();
    let mut strokes: Vec<_> = page.strokes.iter().collect();
    strokes.sort_by(|a, b| a.start.total_cmp(&b.start));
    let place = |p: &[f32; 3]| [p[0] + MARGIN, p[1] + MARGIN, p[2]];
    let strokes: Vec<Stroke> = strokes
        .iter()
        .map(|s| Stroke {
            points: s.points.iter().map(place).collect(),
            ..Stroke::default()
        })
        .collect();
    let widths = || strokes.iter().flat_map(|s| &s.points).map(|p| p[2]);
    let width = widths().sum::<f32>() / widths().count().max(1) as f32;
    let motion = suviy_arm::write(writer, &strokes);
    let round = |v: f32| (f64::from(v) * 1000.).round() / 1000.;
    let frames: Vec<_> = motion
        .frames
        .iter()
        .step_by(EVERY)
        .map(|f| {
            let mut all = vec![
                f.at,
                f.tip[0],
                f.tip[1],
                f.height,
                f.force,
                f.wrist[0],
                f.wrist[1],
                f.elbow[0],
                f.elbow[1],
                f.turn,
                f.reach,
                f32::from(f.lifted),
            ];
            all.extend([f.fingers, f.sides, f.grip, f.arm].iter().flatten());
            all.into_iter().map(round).collect::<Vec<_>>()
        })
        .collect();
    let step = motion.frames.get(EVERY).map_or(0.01, |f| f.at);
    let data = json!({
        "frames": frames,
        "step": round(step),
        "zone": motion.zone([0.; 2]),
        "page": [page.width + 2. * MARGIN, page.height + 2. * MARGIN],
        "width": width,
        "press": writer.press,
        "left": writer.hold != Hold::Right,
        "hook": writer.hold == Hold::LeftHook,
    });
    Ok(PAGE.replace("/*DATA*/null", &data.to_string()).into_bytes())
}
