//! The sheets as the text and the look make them: how many there are, and what they look like.
use crate::press::{jpeg, png, Press};
use rukopys_kernel::{arguments, Command, Effect, Module, Outcome, Picture, Reply, State};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub struct Pages {
    pub press: Arc<Press>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    #[serde(default = "first")]
    page: usize,
    #[serde(default)]
    real: bool,
    dpi: Option<f32>,
}
fn first() -> usize {
    1
}
impl Module for Pages {
    fn name(&self) -> &'static str {
        "pages"
    }
    fn commands(&self) -> Vec<Command> {
        vec![
            Command {
                name: "pages_info",
                about: "How many sheets the text takes, their size in millimetres, the words on each row, how long the pen writes, and characters the hand does not have.",
                input: json!({"type": "object", "properties": {}, "additionalProperties": false}),
                effect: Effect::Read,
            },
            Command {
                name: "pages_look",
                about: "A picture of one sheet. Look at it after a change. The plain drawing is quick; real = true shows ink, paper and smears as they will print, and takes seconds.",
                input: json!({"type": "object", "additionalProperties": false, "properties": {
                    "page": {"type": "integer", "minimum": 1, "default": 1},
                    "real": {"type": "boolean", "default": false},
                    "dpi": {"type": "number", "minimum": 50, "maximum": 600, "description": "100 if left out; a real one has at least 200"}}}),
                effect: Effect::Read,
            },
        ]
    }
    fn call(&mut self, command: &str, args: Value, state: &mut State) -> Result<Outcome, String> {
        let (press, state) = (self.press.clone(), state.clone());
        if command == "pages_info" {
            return Ok(Outcome::Later(Box::new(move || {
                let layout = press.lay(&state)?;
                let mut missing = String::new();
                for ch in layout.sheets.iter().flat_map(|s| s.page.missing.chars()) {
                    if !missing.contains(ch) {
                        missing.push(ch);
                    }
                }
                let sheets = layout.sheets.iter();
                let sheets: Vec<_> = sheets
                    .map(|s| json!({"rows": s.rows(), "seconds": s.page.seconds, "key": layout.key(s)}))
                    .collect();
                Ok(json!({
                    "size": layout.size,
                    "ruling": layout.ruling,
                    "ink": layout.color(),
                    "cover": layout.cover(),
                    "paper": layout.paper(),
                    "missing": missing,
                    "pages": sheets,
                })
                .into())
            })));
        }
        let View { page, real, dpi } = arguments(args)?;
        let dpi = dpi.unwrap_or(if real { 200. } else { 100. });
        let low = if real { 200. } else { 50. };
        if !(low..=600.).contains(&dpi) {
            return Err(format!("dpi goes from {low} to 600"));
        }
        Ok(Outcome::Later(Box::new(move || {
            let layout = press.lay(&state)?;
            let sheet = layout.sheet(page)?;
            let picture = if real {
                Picture {
                    mime: "image/jpeg",
                    data: layout.real(sheet, dpi)?.data,
                }
            } else {
                let (points, width, height) = layout.points(sheet, dpi)?;
                // Large ones go as JPEG, or an agent waits for megabytes.
                match width * height > 2_000_000 {
                    true => Picture {
                        mime: "image/jpeg",
                        data: jpeg(&points, width, height, dpi)?.data,
                    },
                    false => Picture {
                        mime: "image/png",
                        data: png(&points, width, height, dpi)?,
                    },
                }
            };
            Ok(Reply {
                value: json!({"page": page, "pages": layout.sheets.len()}),
                pictures: vec![picture],
            })
        })))
    }
}
