//! A page that shows an arm writing a text.
use crate::Said;
use suviy_arm::{Hold, Writer};
use suviy_live::Live;

const PAGE: &str = include_str!("../../suviy-live/web/arm.html");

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
    let data = suviy_live::movement(writer, live);
    Ok(PAGE.replace("/*DATA*/null", &data).into_bytes())
}
