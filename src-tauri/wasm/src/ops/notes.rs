//! Review notes (메모): `library::notes` of the core, on `{ notes }` only. The editor picked the layer, page,
//! and context on the canvas, so they are not looked up again here.

use michelangelo_core::library::notes::{self, NewNote};
use serde_json::{json, Value};

use super::str_arg;

/// The person writing in the editor when no name is given (the MCP server's default is "AI").
const DESIGNER: &str = "디자이너";

fn author(args: &Value) -> String {
    let a = args.get("author").and_then(Value::as_str).unwrap_or_default().trim();
    if a.is_empty() { DESIGNER } else { a }.to_string()
}

fn opt_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
}

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    let mut list = json!({ "notes": args.get("notes").cloned().unwrap_or_else(|| json!([])) });
    let now = || str_arg(args, "now").map(str::to_string);
    let done = |r: Result<(), String>, list: Value| r.map(|_| list["notes"].clone());
    Some(match op {
        // `{ notes, layer, text, author, page?, x?, y?, context?, now }` → `{ notes, id }`.
        "note_add" => (|| {
            let note = NewNote {
                layer: args.get("layer").and_then(Value::as_str).unwrap_or_default().to_string(),
                text: str_arg(args, "text")?.to_string(),
                author: author(args),
                page: opt_str(args, "page"),
                x: Some(args.get("x").and_then(Value::as_f64).unwrap_or(0.0)),
                y: Some(args.get("y").and_then(Value::as_f64).unwrap_or(0.0)),
                context: opt_str(args, "context"),
            };
            let id = notes::add_unchecked(&mut list, note, &now()?)?;
            Ok(json!({ "notes": list["notes"], "id": id }))
        })(),
        // `{ notes, id, author, reply?, now }` → notes.
        "note_resolve" => (|| {
            let r = notes::resolve(&mut list, str_arg(args, "id")?, args.get("reply").and_then(Value::as_str), &author(args), &now()?);
            done(r, list)
        })(),
        // `{ notes, id, author, text, now }` → notes.
        "note_reply" => (|| {
            let r = notes::reply(&mut list, str_arg(args, "id")?, &author(args), str_arg(args, "text")?, &now()?);
            done(r, list)
        })(),
        "note_reopen" => (|| {
            let r = notes::reopen(&mut list, str_arg(args, "id")?);
            done(r, list)
        })(),
        "note_remove" => (|| {
            let r = notes::remove(&mut list, str_arg(args, "id")?);
            done(r, list)
        })(),
        "now_iso" => Ok(json!(notes::now_iso())),
        _ => return None,
    })
}
