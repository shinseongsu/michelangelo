//! Motion: springs, easing curves, and appear presets (`motion` of the core, which the exported site also uses).

use michelangelo_core::motion;
use serde_json::{json, Map, Value};

use super::arg;

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match op {
        // `{ transition, count? }` → `{ seconds, values }`.
        "spring_samples" => arg(args, "transition").map(|t| {
            let count = args.get("count").and_then(Value::as_u64).unwrap_or(48) as usize;
            let (seconds, values) = motion::spring_samples_n(t.as_object().unwrap_or(&Map::new()), count);
            json!({ "seconds": seconds, "values": values })
        }),
        "ease_points" => Ok(json!(motion::ease_points(args.get("ease")))),
        "curve_preview" => Ok(json!(motion::curve_preview(args.get("transition")))),
        "clean_values" => Ok(Value::Object(motion::clean_values(args.get("values")))),
        "appear_from" => arg(args, "appear").map(motion::appear_from),
        "default_transition" => Ok(motion::default_transition()),
        "preset_values" => Ok(Value::Object(motion::APPEAR_PRESETS.iter().filter_map(|p| Some((p.to_string(), motion::preset_values(p)?))).collect())),
        _ => return None,
    })
}
