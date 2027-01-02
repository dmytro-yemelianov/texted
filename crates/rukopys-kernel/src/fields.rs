//! Settings described once: windows build their panels from it, agents get it as a JSON Schema.
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// A setting. `how` says what it holds: `{"kind": "switch"}`, or [`number`], or [`choice`].
pub fn field(id: &str, icon: &str, group: &str, title: &str, about: &str, how: Value) -> Value {
    let mut field = json!({"id": id, "icon": icon, "group": group, "title": title, "about": about});
    if let (Some(field), Value::Object(how)) = (field.as_object_mut(), how) {
        field.extend(how);
    }
    field
}
pub fn number(low: f64, high: f64, step: f64, unit: &str) -> Value {
    json!({"kind": "number", "min": low, "max": high, "step": step, "unit": unit})
}
/// One of a list of ids with their titles.
pub fn choice(list: &[(&str, &str)]) -> Value {
    let all = list
        .iter()
        .map(|(id, title)| json!({"id": id, "title": title}));
    json!({"kind": "choice", "choices": all.collect::<Vec<_>>()})
}
/// Lays `patch` over what `old` is. An unknown name is an error.
pub fn patched<T: Serialize + for<'a> Deserialize<'a>>(
    old: &T,
    patch: Map<String, Value>,
) -> Result<T, String> {
    let mut all = serde_json::to_value(old).map_err(|e| e.to_string())?;
    if let Some(all) = all.as_object_mut() {
        all.extend(patch);
    }
    T::deserialize(all).map_err(|e| e.to_string())
}

/// What something is as JSON, with 2.4 and not 2.4000000953674316 for a number of 32 bits.
pub fn tidy(all: &impl Serialize) -> Result<Value, String> {
    fn round(v: &mut Value) {
        match v {
            Value::Number(n) if n.is_f64() => {
                let short = n.as_f64().map(|n| (n * 1e4).round() / 1e4);
                *v = short.map_or(Value::Null, Value::from);
            }
            Value::Array(all) => all.iter_mut().for_each(round),
            Value::Object(all) => all.values_mut().for_each(round),
            _ => {}
        }
    }
    let mut all = serde_json::to_value(all).map_err(|e| e.to_string())?;
    round(&mut all);
    Ok(all)
}
/// The JSON Schema of settings.
pub fn schema(fields: &[Value]) -> Map<String, Value> {
    let mut all = Map::new();
    for f in fields {
        let choices = || -> Vec<&Value> {
            f["choices"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| &c["id"])
                .collect()
        };
        let mut about = f["about"].as_str().unwrap_or("").to_owned();
        if let Some(kinds) = f["for"].as_array().filter(|k| k.len() < 10) {
            let kinds: Vec<_> = kinds.iter().filter_map(Value::as_str).collect();
            about += &format!(". For: {}", kinds.join(", "));
        }
        let mut one = match f["kind"].as_str() {
            Some("switch") => json!({"type": "boolean"}),
            Some("count" | "digits") => {
                json!({"type": "integer", "minimum": f["min"], "maximum": f["max"]})
            }
            Some("number") if f["own"] == true => {
                json!({"type": ["number", "null"], "minimum": f["min"], "maximum": f["max"]})
            }
            Some("number") => json!({"type": "number", "minimum": f["min"], "maximum": f["max"]}),
            Some("choice") => json!({"type": "string", "enum": choices()}),
            Some("list") => json!({"type": "array", "items": {"type": "string"}}),
            _ => json!({"type": "string"}),
        };
        one["description"] = about.into();
        all.insert(f["id"].as_str().unwrap_or("").into(), one);
    }
    all
}
