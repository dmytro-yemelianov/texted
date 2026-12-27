//! How a hand moves a tool along a stroke.
use crate::Stroke;

/// The tool at one place, in points of the sheet.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub x: f32,
    pub y: f32,
    /// Half the width of the line.
    pub half: f32,
    /// Where it goes.
    pub to: [f32; 2],
    /// How hard it is pressed; 1 is ordinary.
    pub press: f32,
    /// How far its way turned since the last place, in radians.
    pub turn: f32,
    /// How fast it goes; 1 is in the middle of a long straight line.
    pub speed: f32,
}
/// Places a point apart along a stroke, for a sheet with `scale` points to a millimetre.
pub fn along(stroke: &Stroke, scale: f32) -> Vec<Touch> {
    /// How far around a place its direction is taken, in millimetres.
    const REACH: f32 = 0.12;
    let points: Vec<_> = stroke
        .iter()
        .filter(|p| p.iter().all(|v| v.is_finite()))
        .map(|p| p.map(|v| v * scale))
        .collect();
    let mut places: Vec<[f32; 3]> = Vec::new();
    let mut left = 0.;
    for pair in points.windows(2) {
        let long = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        let mut at = left;
        while at < long {
            let t = at / long;
            places.push([0, 1, 2].map(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t));
            at += 1.;
        }
        left = at - long;
    }
    // A dot, too, is pressed for a while.
    if places.len() < 2 {
        places = points.last().map_or(vec![], |&p| vec![p; 4]);
    }
    let reach = ((REACH * scale) as usize).max(1);
    let mut before: Option<[f32; 2]> = None;
    (0..places.len())
        .map(|i| {
            let from = places[i.saturating_sub(reach)];
            let next = places[(i + reach).min(places.len() - 1)];
            let way = [next[0] - from[0], next[1] - from[1]];
            let long = way[0].hypot(way[1]);
            let to = if long > 1e-3 {
                [way[0] / long, way[1] / long]
            } else {
                before.unwrap_or([0., 1.])
            };
            let old = before.replace(to).unwrap_or(to);
            let turn = (old[0] * to[1] - old[1] * to[0]).atan2(old[0] * to[0] + old[1] * to[1]);
            let [x, y, width] = places[i];
            // A hand slows down in a bend, and where it begins and ends.
            let bend = (turn.abs() * scale / 47.).cbrt();
            let end = i.min(places.len() - 1 - i) as f32 / (0.5 * scale);
            Touch {
                x,
                y,
                half: (width / 2.).max(0.5),
                to,
                // The fingers pull down harder than they push up.
                press: 1. + 0.28 * to[1],
                turn: turn.abs(),
                speed: (0.45 + 0.55 * end.min(1.)) / (1. + 5. * bend),
            }
        })
        .collect()
}
