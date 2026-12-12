//! Review: local versions of the design and what changed between them ([`diff`]), and frames
//! marked as reviewed.
//!
//! A top-level frame with `status: "ready"` was reviewed (검토 완료); `readyHash` is [`frame_hash`]
//! of the frame then, and `readyAt` when. When the hash no longer matches, the frame has changed
//! since (변경됨): the editor shows a badge, `get_outline` a tag, and every MCP edit that changes
//! such a frame says so first.
//!
//! The versions live in `design/.history/` next to page.json (the file store is in
//! `michelangelo-shared`); [`History`] is what the MCP tools need of it, so this crate stays free
//! of the file system.

pub mod branch;
pub mod diff;
pub mod flow;
pub mod image;
pub mod requests;
pub mod tools;

use serde_json::{Map, Value};

use crate::js;

pub const READY: &str = "ready";

/// What the MCP tools need of the version store.
pub trait History {
    /// Versions, newest first: `{ id, label, date, automatic, size }`.
    fn list(&self) -> Result<Vec<Value>, String>;
    /// The file text of a version.
    fn read(&self, id: &str) -> Result<String, String>;
    /// Keeps `text` as a version and returns its entry.
    fn save(&self, text: &str, label: &str, automatic: bool) -> Result<Value, String>;
}

/// FNV-1a over UTF-16 code units, the same as the editor's `hash` in `src/review.ts`.
pub fn fnv(s: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for unit in s.encode_utf16() {
        h ^= u32::from(unit);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// Fields of a frame that do not change how it looks: where it sits on the canvas and its review marks.
const NOT_CONTENT: [&str; 7] = ["x", "y", "page", "status", "readyHash", "readyAt", "readyBy"];

pub(crate) fn components_used<'a>(node: &'a Value, out: &mut Vec<&'a str>) {
    match node {
        Value::Object(m) => {
            if let Some(c) = m.get("componentId").and_then(Value::as_str) {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
            js::entries(m).into_iter().for_each(|(_, v)| components_used(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| components_used(v, out)),
        _ => {}
    }
}

/// A short hash of what a frame shows: its JSON without canvas position and review marks, then
/// every main component it uses (directly or through other components), in the order first used.
pub fn frame_hash(doc: &Value, frame: &Map<String, Value>) -> String {
    let mut own = frame.clone();
    for k in NOT_CONTENT {
        own.shift_remove(k);
    }
    let own = Value::Object(own);
    let mut text = js::stringify(&own, 0);
    let mut used = Vec::new();
    components_used(&own, &mut used);
    let mut i = 0;
    while i < used.len() {
        if let Some(main) = crate::doc::find_node(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), used[i]) {
            text.push('\n');
            text.push_str(&js::stringify(main, 0));
            components_used(main, &mut used);
        }
        i += 1;
    }
    fnv(&text)
}

/// A reviewed frame and whether it changed since.
#[derive(Debug, Clone, PartialEq)]
pub struct Reviewed {
    pub id: String,
    pub name: String,
    pub changed: bool,
    pub ready_at: Option<String>,
}

/// Every top-level frame marked ready, with whether it changed since.
pub fn reviewed(doc: &Value) -> Vec<Reviewed> {
    doc.get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|n| n.get("status").is_some_and(|s| s == READY))
        .map(|n| Reviewed {
            id: js::string(n.get("id")),
            name: js::string(js::nullish(n.get("name")).or(n.get("id"))),
            changed: n.get("readyHash").and_then(Value::as_str) != Some(frame_hash(doc, n).as_str()),
            ready_at: n.get("readyAt").and_then(Value::as_str).map(str::to_string),
        })
        .collect()
}

/// Marks a top-level frame reviewed (or takes the mark off).
pub fn mark(doc: &mut Value, id: &str, ready: bool, now: &str) -> Result<String, String> {
    let snapshot = doc.clone();
    let nodes = doc.get_mut("nodes").and_then(Value::as_array_mut).ok_or("nodes가 없습니다")?;
    let frame = nodes
        .iter_mut()
        .filter_map(Value::as_object_mut)
        .find(|n| n.get("id").is_some_and(|x| x == id))
        .filter(|n| n.get("type").is_some_and(|t| t == "frame"))
        .ok_or_else(|| format!("맨 위 프레임 \"{id}\"을 찾을 수 없습니다 (검토 표시는 맨 위 프레임에만 합니다)"))?;
    if ready {
        let hash = frame_hash(&snapshot, frame);
        frame.insert("status".into(), Value::String(READY.into()));
        frame.insert("readyHash".into(), Value::String(hash));
        frame.insert("readyAt".into(), Value::String(now.into()));
        Ok(format!("검토 완료로 표시: {id}"))
    } else {
        for k in ["status", "readyHash", "readyAt", "readyBy"] {
            frame.shift_remove(k);
        }
        Ok(format!("검토 표시를 뗌: {id}"))
    }
}

/// Problems with review marks: only top-level frames have them, and `status` is `ready`.
pub fn status_errors(doc: &Map<String, Value>) -> Vec<String> {
    let mut out = Vec::new();
    for (i, n) in doc.get("nodes").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let Some(n) = n.as_object() else { continue };
        if let Some(s) = n.get("status") {
            if s != READY {
                out.push(format!("nodes[{i}].status: \"ready\"만 쓸 수 있습니다 (검토 완료)"));
            }
            if !n.get("readyHash").is_some_and(Value::is_string) {
                out.push(format!("nodes[{i}].readyHash: 검토할 때의 해시 문자열이 필요합니다. mark_ready로 표시하세요"));
            }
        }
    }
    out
}

/// The reviewed frames a change from `before` to `after` touched, for the first line of an MCP answer.
pub fn touched_reviewed(before: &Value, after: &Value) -> Vec<String> {
    let was: Vec<Reviewed> = reviewed(before);
    reviewed(after).into_iter().filter(|r| r.changed && was.iter().any(|w| w.id == r.id && !w.changed)).map(|r| format!("{} ({})", r.name, r.id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hash_follows_content_and_components_not_position() {
        let doc = json!({ "version": 2, "nodes": [
            { "id": "btn", "type": "frame", "component": true, "x": 0, "y": 0, "width": 10, "height": 10, "style": { "background": "#000" } },
            { "id": "home", "type": "frame", "x": 0, "y": 0, "width": 100, "height": 100, "children": [
                { "id": "i", "type": "instance", "componentId": "btn", "x": 0, "y": 0, "width": 10, "height": 10 }] }
        ] });
        let mut d = doc.clone();
        mark(&mut d, "home", true, "2026-12-13T00:00:00Z").unwrap();
        assert!(!reviewed(&d)[0].changed);
        d["nodes"][1]["x"] = json!(500);
        assert!(!reviewed(&d)[0].changed, "moving the frame on the canvas is not a change");
        let mut e = d.clone();
        e["nodes"][0]["style"]["background"] = json!("#fff");
        assert!(reviewed(&e)[0].changed, "a change in a component it uses is");
        assert_eq!(touched_reviewed(&d, &e), ["home (home)"]);
        assert_ne!(fnv("a"), fnv("b"));
    }

    #[test]
    fn hash_matches_the_editor() {
        // The same design and values as test/review.test.ts.
        assert_eq!(fnv("가a"), "64d2e15a");
        let doc = json!({ "version": 2, "nodes": [
            { "id": "btn", "type": "frame", "component": true, "x": 0, "y": 0, "width": 10, "height": 10, "style": { "background": "#000" } },
            { "id": "home", "type": "frame", "name": "홈 화면", "x": 0, "y": 0, "width": 100, "height": 100, "children": [
                { "id": "i", "type": "instance", "componentId": "btn", "x": 0, "y": 0, "width": 10, "height": 10, "overrides": { "2": { "text": "가" } } }] }
        ] });
        assert_eq!(frame_hash(&doc, doc["nodes"][1].as_object().unwrap()), "74a3f0fd");
    }
}
