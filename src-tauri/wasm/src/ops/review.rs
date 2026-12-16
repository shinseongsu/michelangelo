//! Review marks (검토 완료) on top-level frames: `review::*` of the core.

use michelangelo_core::review;
use serde_json::{json, Value};

use super::{arg, str_arg};

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match op {
        // `{ doc }` → `{ "<frame id>": "ready" | "changed" }` for every reviewed top-level frame.
        "review_states" => arg(args, "doc").map(|doc| {
            let frames = doc.get("nodes").and_then(Value::as_array).into_iter().flatten();
            let is_frame = |id: &str| frames.clone().any(|n| n.get("id").is_some_and(|x| x == id) && n.get("type").is_some_and(|t| t == "frame"));
            let mut out = serde_json::Map::new();
            for r in review::reviewed(doc).into_iter().filter(|r| is_frame(&r.id)) {
                out.insert(r.id, json!(if r.changed { "changed" } else { review::READY }));
            }
            Value::Object(out)
        }),
        // `{ doc, id, ready, now }` → the frame with the mark put on (now) or taken off.
        "mark_ready" => (|| {
            let mut doc = arg(args, "doc")?.clone();
            let id = str_arg(args, "id")?;
            let ready = args.get("ready").and_then(Value::as_bool).unwrap_or(true);
            review::mark(&mut doc, id, ready, str_arg(args, "now")?)?;
            let frame = doc["nodes"].as_array().and_then(|n| n.iter().find(|n| n.get("id").is_some_and(|x| x == id))).cloned();
            frame.ok_or_else(|| format!("{id}가 없습니다"))
        })(),
        // `{ doc, id }` → the hash of what a frame shows.
        "frame_hash" => (|| {
            let doc = arg(args, "doc")?;
            let id = str_arg(args, "id")?;
            let frame = michelangelo_core::doc::find_node(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), id)
                .and_then(Value::as_object)
                .ok_or_else(|| format!("{id}가 없습니다"))?;
            Ok(json!(review::frame_hash(doc, frame)))
        })(),
        "fnv" => str_arg(args, "text").map(|t| json!(review::fnv(t))),
        _ => return None,
    })
}
