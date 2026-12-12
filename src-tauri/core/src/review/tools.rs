//! MCP tools for versions and review marks. [`crate::tools`] lists them and sends calls here.

use serde_json::{json, Map, Value};

use super::{diff, mark, reviewed, History};
use crate::js;
use crate::tools::{fail, mutate, ok, Outcome};
use crate::validate::parse_doc;

fn obj(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn tool(name: &str, title: &str, description: &str, schema: Value, read_only: bool) -> Value {
    let mut t = Map::new();
    t.insert("name".into(), json!(name));
    t.insert("title".into(), json!(title));
    t.insert("description".into(), json!(description));
    t.insert("inputSchema".into(), schema);
    if read_only {
        t.insert("annotations".into(), json!({ "readOnlyHint": true }));
    }
    Value::Object(t)
}

pub fn defs() -> Vec<Value> {
    let str_ = json!({ "type": "string" });
    vec![
        tool(
            "list_versions",
            "버전 목록",
            "Lists the saved versions of the design (design/.history), newest first: id, label, date (ms since 1970), whether it was saved automatically, and size. The app keeps a version every 5 minutes while it saves (the newest 8 automatic ones) and every named version; this server keeps one before its first edit in 5 minutes.",
            obj(json!({}), &[]),
            true,
        ),
        tool(
            "save_version",
            "버전 저장",
            "Saves the current design as a named version (kept until someone deletes it), for example before a large change or when a person approves a screen.",
            obj(json!({ "label": str_ }), &["label"]),
            false,
        ),
        tool(
            "compare_versions",
            "버전 비교",
            "Compares two versions by layer id: layers added, removed, moved (another parent or a new place among siblings), and changed fields with values before and after; the top-level frames that changed; and token, mode, page, and note changes. from and to are version ids from list_versions or \"current\" (to defaults to current). nodeId limits it to one layer and what is inside it. format text gives short lines instead of JSON.",
            obj(
                json!({ "from": str_, "to": str_, "nodeId": str_, "limit": { "type": "integer", "minimum": 1, "description": "How many layers to list; default 100" }, "format": { "type": "string", "enum": ["json", "text"] } }),
                &["from"],
            ),
            true,
        ),
        tool(
            "restore_version",
            "버전으로 되돌리기",
            "Replaces the design with a saved version, byte for byte. The current design is saved first as a named version (되돌리기 전), so this can be undone; the open app can also undo it with Cmd+Z.",
            obj(json!({ "id": str_ }), &["id"]),
            false,
        ),
        tool(
            "mark_ready",
            "검토 완료 표시",
            "Marks a top-level frame as reviewed (status ready) or takes the mark off (ready: false). The frame then shows 변경됨 when anything in it, or in a component it uses, changes. Only a person's approval should mark a frame ready; tell the person when your edit changes a reviewed frame.",
            obj(json!({ "id": str_, "ready": { "type": "boolean", "description": "Default true" } }), &["id"]),
            false,
        ),
    ]
}

/// A version as a document: `current` is the design now.
fn version(history: &dyn History, doc: &Value, id: &str) -> Result<(Value, Value), String> {
    if id == "current" {
        return Ok((doc.clone(), json!({ "id": "current", "label": "지금" })));
    }
    let entry = history
        .list()?
        .into_iter()
        .find(|e| e.get("id").is_some_and(|x| x == id))
        .ok_or_else(|| format!("버전 \"{id}\"이 없습니다. list_versions로 id를 확인하세요"))?;
    let parsed = parse_doc(&history.read(id)?);
    let doc = parsed.doc.ok_or_else(|| format!("버전 {id}을 읽을 수 없습니다: {}", parsed.errors.join("\n")))?;
    Ok((doc, entry))
}

/// Runs one of these tools, or `None` when the name is not one of them.
pub fn run(name: &str, a: &Value, doc: Option<&Value>, errors: &[String], file_text: &str, history: Option<&dyn History>) -> Option<Outcome> {
    let s = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
    let need = || history.ok_or("버전 기록을 쓸 수 없습니다 (작업 폴더가 없습니다)".to_string());
    Some(match name {
        "list_versions" => match need().and_then(|h| h.list()) {
            Ok(list) => ok(js::stringify(&json!({ "versions": list }), 2)),
            Err(e) => fail(e),
        },
        "save_version" => {
            if doc.is_none() {
                return Some(fail(errors.join("\n")));
            }
            match need().and_then(|h| h.save(file_text, s("label").unwrap_or_default().trim(), false)) {
                Ok(entry) => ok(format!("버전을 저장함: {} ({})", js::string(entry.get("label")), js::string(entry.get("id")))),
                Err(e) => fail(e),
            }
        }
        "compare_versions" => {
            let Some(current) = doc else { return Some(fail(errors.join("\n"))) };
            let h = match need() {
                Ok(h) => h,
                Err(e) => return Some(fail(e)),
            };
            let run = || -> Result<String, String> {
                let (from, from_entry) = version(h, current, &s("from").unwrap_or_default())?;
                let (to, to_entry) = version(h, current, &s("to").unwrap_or_else(|| "current".into()))?;
                let limit = a.get("limit").and_then(Value::as_u64).map_or(100, |l| l as usize);
                let mut report = diff::compare(&from, &to, s("nodeId").as_deref(), limit);
                if a.get("format").and_then(Value::as_str) == Some("text") {
                    return Ok(diff::lines(&report));
                }
                report["from"] = from_entry;
                report["to"] = to_entry;
                Ok(js::stringify(&report, 2))
            };
            match run() {
                Ok(t) => ok(t),
                Err(e) => fail(e),
            }
        }
        "restore_version" => {
            let h = match need() {
                Ok(h) => h,
                Err(e) => return Some(fail(e)),
            };
            let id = s("id").unwrap_or_default();
            let text = match h.read(&id) {
                Ok(t) => t,
                Err(e) => return Some(fail(e)),
            };
            let parsed = parse_doc(&text);
            if parsed.doc.is_none() {
                return Some(fail(format!("버전 {id}을 읽을 수 없습니다: {}", parsed.errors.join("\n"))));
            }
            if doc.is_some() {
                if let Err(e) = h.save(file_text, "되돌리기 전", false) {
                    return Some(fail(format!("지금 디자인을 먼저 저장하지 못해 되돌리지 않았습니다: {e}")));
                }
            }
            Outcome {
                text: format!("버전 {id}으로 되돌림 (되돌리기 전 디자인은 버전 목록에 있습니다)"), write: Some(text), ..Default::default()
            }
        }
        "mark_ready" => {
            let id = s("id").unwrap_or_default();
            let ready = a.get("ready").and_then(Value::as_bool).unwrap_or(true);
            let now = crate::library::notes::now_iso();
            mutate(doc, errors, |d| mark(d, &id, ready, &now))
        }
        _ => return None,
    })
}

/// Tags for `get_outline`: reviewed frames, and whether they changed since.
pub fn outline_tags(doc: &Value) -> std::collections::HashMap<String, &'static str> {
    reviewed(doc).into_iter().map(|r| (r.id, if r.changed { "검토 완료 후 변경됨" } else { "검토 완료" })).collect()
}
