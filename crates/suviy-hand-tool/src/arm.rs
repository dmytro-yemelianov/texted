//! A page that shows an arm writing a text.
use crate::Said;
use serde_json::json;
use suviy_arm::{Hold, Stroke, Writer, V};
use suviy_live::Live;

const PAGE: &str = include_str!("arm.html");
/// Around the text, in millimetres.
const MARGIN: f32 = 8.;
/// Every so many moments are shown.
const EVERY: usize = 8;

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
        ("uneven", &mut writer.uneven),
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
        })
        .collect();
    let widths = || strokes.iter().flat_map(|s| &s.points).map(|p| p[2]);
    let width = widths().sum::<f32>() / widths().count().max(1) as f32;
    let motion = suviy_arm::write(writer, &strokes);
    let round = |v: f32, part: f64| (f64::from(v) * part).round() / part;
    let shown = || motion.frames.iter().step_by(EVERY);
    let frames: Vec<_> = shown()
        .map(|f| {
            let mut all: Vec<f64> = [f.at, f.tip[0], f.tip[1], f.height, f.force]
                .into_iter()
                .chain([f.steep().to_degrees(), f32::from(f.lifted)])
                .chain(f.muscles.into_iter().flatten())
                .map(|v| round(v, 100.))
                .collect();
            let pose = motion.pose(f);
            let bones = [pose.elbow, pose.wrist, pose.tip, pose.tail];
            let bones = bones.into_iter().chain(pose.knuckles);
            let bones = bones.chain(pose.fingers.into_iter().flatten());
            all.extend(bones.flat_map(|p: V| p.map(|v| round(v, 10.))));
            all
        })
        .collect();
    let step = motion.frames.get(EVERY).map_or(0.01, |f| f.at);
    let middle = motion.frames.iter().find(|f| f.force > 0.);
    let zone = middle.map(|f| {
        let wrist = motion.pose(f).wrist;
        let zone = motion.zone(f).into_iter();
        let zone = zone.map(|p| [p[0] - wrist[0], p[1] - wrist[1]].map(|v| round(v, 10.)));
        zone.collect::<Vec<_>>()
    });
    let data = json!({
        "frames": frames,
        "step": round(step, 1000.),
        "zone": zone.unwrap_or_default(),
        "page": [page.width + 2. * MARGIN, page.height + 2. * MARGIN],
        "width": width,
        "press": writer.press,
        "shoulder": motion.shoulder(),
        "left": writer.hold != Hold::Right,
        "hook": writer.hold == Hold::LeftHook,
    });
    Ok(PAGE.replace("/*DATA*/null", &data.to_string()).into_bytes())
}
