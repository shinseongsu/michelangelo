//! Review notes (메모): a person leaves "fix this" on a layer or a spot on the canvas, an agent reads
//! the open notes, makes the change, and closes each note with one line saying what it did.
//!
//! Notes live in the document's top-level `notes` list, so a note stays when its layer is deleted.
//! The shape is the one the 11-22 build of the editor wrote (`id`, `layer`, `author`, `text`, `date`,
//! `resolved`, `replies`), so those files keep working; this version adds `resolvedAt`,
//! `resolvedBy`, for a note on an empty spot of the canvas, `page`, `x`, and `y`, and `context`, the
//! breakpoint or variant a note is about (the editor shows the layer in that state).
//!
//! ```json
//! { "id": "note-1", "layer": "signup-title", "author": "민지", "text": "제목을 한 줄로", "date": "2026-12-13T01:02:03Z",
//!   "resolved": true, "resolvedAt": "2026-12-13T01:05:00Z", "resolvedBy": "AI",
//!   "replies": [{ "author": "AI", "text": "제목을 '가입하기'로 줄였어요", "date": "2026-12-13T01:05:00Z" }] }
//! ```

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use super::{page_names, places};
use crate::check::display_name;
use crate::check::walk::layer_index;
use crate::doc::canvas_pages;
use crate::js;
use crate::resolve::SEP;

pub const FIELD: &str = "notes";

/// Which notes to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Open,
    Resolved,
    All,
}

impl Filter {
    pub fn parse(s: Option<&str>) -> Result<Filter, String> {
        match s.unwrap_or("open") {
            "open" => Ok(Filter::Open),
            "resolved" => Ok(Filter::Resolved),
            "all" => Ok(Filter::All),
            other => Err(format!("status는 open, resolved, all 중 하나여야 합니다 (받은 값: {other})")),
        }
    }
}

/// The time now as ISO 8601 in UTC, such as `2026-12-13T01:02:03Z`.
pub fn now_iso() -> String {
    let secs = (crate::clock::now_ms() / 1000.0) as u64;
    iso_from_secs(secs)
}

/// Seconds since 1970 as ISO 8601 in UTC (the civil-from-days algorithm by Howard Hinnant).
pub fn iso_from_secs(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Problems with `notes`; any of them makes the file invalid, as in the 11-22 build.
pub fn note_errors(doc: &Map<String, Value>) -> Vec<String> {
    let Some(notes) = doc.get(FIELD) else { return vec![] };
    let Some(list) = notes.as_array() else { return vec!["notes: 배열이어야 합니다".into()] };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let text = |o: &Map<String, Value>, k: &str| o.get(k).is_some_and(Value::is_string);
    for (i, n) in list.iter().enumerate() {
        let at = format!("notes[{i}]");
        let Some(o) = n.as_object() else {
            out.push(format!("{at}: id, layer, author, text, date, resolved가 있는 객체여야 합니다"));
            continue;
        };
        for k in ["id", "layer", "author", "text", "date"] {
            if !text(o, k) {
                out.push(format!("{at}.{k}: 문자열이어야 합니다"));
            }
        }
        if let Some(id) = o.get("id").and_then(Value::as_str) {
            if !seen.insert(id) {
                out.push(format!("{at}.id: id 중복 \"{id}\""));
            }
        }
        if !o.get("resolved").is_some_and(Value::is_boolean) {
            out.push(format!("{at}.resolved: true 또는 false여야 합니다"));
        }
        for k in ["resolvedAt", "resolvedBy", "page", "context"] {
            if o.get(k).is_some_and(|v| !v.is_string()) {
                out.push(format!("{at}.{k}: 문자열이어야 합니다"));
            }
        }
        for k in ["x", "y"] {
            if o.contains_key(k) && js::finite(o.get(k)).is_none() {
                out.push(format!("{at}.{k}: 숫자여야 합니다"));
            }
        }
        if let Some(replies) = o.get("replies") {
            match replies.as_array() {
                None => out.push(format!("{at}.replies: 배열이어야 합니다")),
                Some(r) => {
                    for (j, reply) in r.iter().enumerate() {
                        if !reply.as_object().is_some_and(|r| ["author", "text", "date"].iter().all(|k| text(r, k))) {
                            out.push(format!("{at}.replies[{j}]: author, text, date 문자열이 필요합니다"));
                        }
                    }
                }
            }
        }
    }
    out
}

fn notes(doc: &Value) -> &[Value] {
    doc.get(FIELD).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn notes_mut(doc: &mut Value) -> Result<&mut Vec<Value>, String> {
    let map = doc.as_object_mut().ok_or("문서가 객체가 아닙니다")?;
    let list = map.entry(FIELD).or_insert_with(|| json!([]));
    list.as_array_mut().ok_or_else(|| "notes가 배열이 아닙니다".to_string())
}

/// Lists notes as JSON: `{ "open": n, "resolved": n, "notes": [ note + page, pageName, layerName, layerMissing ] }`.
pub fn list(doc: &Value, filter: Filter, page: Option<&str>) -> Value {
    let all = notes(doc);
    let index = layer_index(doc);
    let at = places(doc);
    let names = page_names(doc);
    let first = canvas_pages(doc).first().map(|p| p.0.clone()).unwrap_or_default();
    let open = all.iter().filter(|n| !js::truthy(n.get("resolved"))).count();
    let mut shown = Vec::new();
    for n in all {
        let Some(o) = n.as_object() else { continue };
        let resolved = js::truthy(o.get("resolved"));
        if (filter == Filter::Open && resolved) || (filter == Filter::Resolved && !resolved) {
            continue;
        }
        let layer = o.get("layer").and_then(Value::as_str).unwrap_or_default();
        let base = layer.split(SEP).next().unwrap_or(layer);
        let on = at.page.get(base).cloned().or_else(|| o.get("page").and_then(Value::as_str).map(str::to_string)).unwrap_or_else(|| first.clone());
        if page.is_some_and(|p| p != on) {
            continue;
        }
        let mut out = o.clone();
        out.insert("status".into(), json!(if resolved { "resolved" } else { "open" }));
        out.insert("page".into(), json!(on));
        out.insert("pageName".into(), names.get(&on).cloned().unwrap_or(Value::Null));
        if let Some(c) = o.get("context").and_then(Value::as_str) {
            match context_name(doc, c) {
                Some((kind, name)) => {
                    out.insert("contextKind".into(), json!(kind));
                    out.insert("contextName".into(), json!(name));
                }
                None => {
                    out.insert("contextMissing".into(), json!(true));
                }
            }
        }
        if !layer.is_empty() {
            let leaf = layer.rsplit(SEP).next().unwrap_or(layer);
            match index.get(leaf) {
                Some(l) => {
                    out.insert("layerName".into(), json!(display_name(l, leaf)));
                }
                None => {
                    out.insert("layerMissing".into(), json!(true));
                }
            }
        }
        shown.push(Value::Object(out));
    }
    json!({ "open": open, "resolved": all.len() - open, "notes": shown })
}

/// What a breakpoint or variant id names: `("breakpoint", "Phone 390")` or `("variant", "Button · Size=Large")`.
pub fn context_name(doc: &Value, id: &str) -> Option<(&'static str, String)> {
    fn walk(list: &[Value], id: &str) -> Option<(&'static str, String)> {
        for n in list {
            for b in n.get("breakpoints").and_then(Value::as_array).into_iter().flatten() {
                if b.get("id").is_some_and(|x| x == id) {
                    return Some(("breakpoint", format!("{} {}", js::string(b.get("name")), js::string(b.get("width"))).trim().to_string()));
                }
            }
            for v in n.get("variants").and_then(Value::as_array).into_iter().flatten() {
                if v.get("id").is_some_and(|x| x == id) {
                    let values: Vec<String> =
                        v.get("values").and_then(Value::as_object).into_iter().flatten().map(|(k, x)| format!("{k}={}", js::string(Some(x)))).collect();
                    let owner = n.get("name").and_then(Value::as_str).map_or_else(|| js::string(n.get("id")), str::to_string);
                    let label = if values.is_empty() { js::string(v.get("name")) } else { values.join(", ") };
                    return Some(("variant", format!("{owner} · {label}")));
                }
            }
            if let Some(found) = n.get("children").and_then(Value::as_array).and_then(|c| walk(c, id)) {
                return Some(found);
            }
        }
        None
    }
    walk(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), id)
}

/// A new note. `layer` is a layer id (`<instance>::<layer>` inside an instance) or empty for a spot
/// on the canvas given by `page`, `x`, and `y`.
#[derive(Debug, Default, Clone)]
pub struct NewNote {
    pub layer: String,
    pub text: String,
    pub author: String,
    pub page: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    /// Breakpoint or variant id the note is about.
    pub context: Option<String>,
}

/// `note-<n>` with the next free number.
fn next_id(list: &[Value]) -> String {
    let ids: HashSet<&str> = list.iter().filter_map(|n| n.get("id").and_then(Value::as_str)).collect();
    let mut n = list.len() + 1;
    while ids.contains(format!("note-{n}").as_str()) {
        n += 1;
    }
    format!("note-{n}")
}

/// Adds a note and returns its id.
pub fn add(doc: &mut Value, note: NewNote, now: &str) -> Result<String, String> {
    if note.text.trim().is_empty() {
        return Err("메모 내용이 비어 있습니다".into());
    }
    if note.layer.is_empty() && (note.x.is_none() || note.y.is_none()) {
        return Err("메모를 붙일 레이어(layerId)나 캔버스 위치(x, y)가 필요합니다".into());
    }
    if !note.layer.is_empty() {
        let base = note.layer.split(SEP).next().unwrap_or_default();
        if !layer_index(doc).contains_key(base) {
            return Err(format!("레이어 \"{}\"을 찾을 수 없습니다", note.layer));
        }
    }
    if let Some(p) = &note.page {
        if !canvas_pages(doc).iter().any(|(id, _)| id == p) {
            return Err(format!("캔버스 페이지 \"{p}\"을 찾을 수 없습니다"));
        }
    }
    if let Some(c) = note.context.as_deref().filter(|c| !c.is_empty()) {
        if context_name(doc, c).is_none() {
            return Err(format!("브레이크포인트나 베리언트 \"{c}\"을 찾을 수 없습니다"));
        }
    }
    add_unchecked(doc, note, now)
}

/// Adds a note without looking for its layer, page, or context in the document, so it works on a
/// document that holds only its `notes` (the editor, which picked them on the canvas).
pub fn add_unchecked(doc: &mut Value, note: NewNote, now: &str) -> Result<String, String> {
    let text = note.text.trim();
    if text.is_empty() {
        return Err("메모 내용이 비어 있습니다".into());
    }
    let list = notes_mut(doc)?;
    let id = next_id(list);
    let author = if note.author.trim().is_empty() { "AI" } else { note.author.trim() };
    let mut o = Map::new();
    o.insert("id".into(), json!(id));
    o.insert("layer".into(), json!(note.layer));
    o.insert("author".into(), json!(author));
    o.insert("text".into(), json!(text));
    o.insert("date".into(), json!(now));
    o.insert("resolved".into(), json!(false));
    if let Some(p) = note.page.filter(|_| note.layer.is_empty()) {
        o.insert("page".into(), json!(p));
    }
    if note.layer.is_empty() {
        o.insert("x".into(), json!(js::round(note.x.unwrap_or(0.0), 0)));
        o.insert("y".into(), json!(js::round(note.y.unwrap_or(0.0), 0)));
    }
    if let Some(c) = note.context.filter(|c| !c.is_empty()) {
        o.insert("context".into(), json!(c));
    }
    list.push(Value::Object(o));
    Ok(id)
}

fn find_mut<'a>(doc: &'a mut Value, id: &str) -> Result<&'a mut Map<String, Value>, String> {
    notes_mut(doc)?
        .iter_mut()
        .filter_map(Value::as_object_mut)
        .find(|n| n.get("id").is_some_and(|x| x == id))
        .ok_or_else(|| format!("메모 \"{id}\"을 찾을 수 없습니다"))
}

fn push_reply(note: &mut Map<String, Value>, author: &str, text: &str, now: &str) {
    let replies = note.entry("replies").or_insert_with(|| json!([]));
    if let Some(list) = replies.as_array_mut() {
        list.push(json!({ "author": author, "text": text, "date": now }));
    }
}

/// Closes a note; `reply` (what was changed, one line) is kept as a reply.
pub fn resolve(doc: &mut Value, id: &str, reply: Option<&str>, author: &str, now: &str) -> Result<(), String> {
    let note = find_mut(doc, id)?;
    if js::truthy(note.get("resolved")) {
        return Err(format!("메모 \"{id}\"은 이미 닫혀 있습니다"));
    }
    let author = if author.trim().is_empty() { "AI" } else { author.trim() };
    if let Some(r) = reply.map(|r| r.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|r| !r.is_empty()) {
        push_reply(note, author, &r, now);
    }
    note.insert("resolved".into(), json!(true));
    note.insert("resolvedAt".into(), json!(now));
    note.insert("resolvedBy".into(), json!(author));
    Ok(())
}

/// Opens a closed note again.
pub fn reopen(doc: &mut Value, id: &str) -> Result<(), String> {
    let note = find_mut(doc, id)?;
    note.insert("resolved".into(), json!(false));
    note.shift_remove("resolvedAt");
    note.shift_remove("resolvedBy");
    Ok(())
}

/// Removes a note.
pub fn remove(doc: &mut Value, id: &str) -> Result<(), String> {
    let list = notes_mut(doc)?;
    let before = list.len();
    list.retain(|n| n.get("id").is_none_or(|x| x != id));
    if list.len() == before {
        return Err(format!("메모 \"{id}\"을 찾을 수 없습니다"));
    }
    Ok(())
}

/// Adds a reply without closing the note.
pub fn reply(doc: &mut Value, id: &str, author: &str, text: &str, now: &str) -> Result<(), String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("답글 내용이 비어 있습니다".into());
    }
    push_reply(find_mut(doc, id)?, if author.trim().is_empty() { "AI" } else { author.trim() }, text, now);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_iso_in_utc() {
        assert_eq!(iso_from_secs(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_secs(1_796_000_000), "2026-11-30T00:53:20Z");
        assert_eq!(iso_from_secs(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn add_resolve_and_list() {
        let mut doc = json!({ "version": 2, "pages": [{ "id": "p1", "name": "One" }, { "id": "p2", "name": "Two" }], "nodes": [
            { "id": "home", "type": "frame", "page": "p2", "x": 0, "y": 0, "width": 10, "height": 10, "children": [{ "id": "title", "type": "text", "name": "Title", "x": 0, "y": 0, "width": 1, "height": 1, "text": "Hi" }] }
        ] });
        let id =
            add(&mut doc, NewNote { layer: "title".into(), text: "  제목을 키워 주세요 ".into(), author: "민지".into(), ..Default::default() }, "T1").unwrap();
        assert_eq!(id, "note-1");
        let spot =
            add(&mut doc, NewNote { text: "여기 비어 보여요".into(), page: Some("p1".into()), x: Some(10.4), y: Some(20.0), ..Default::default() }, "T2")
                .unwrap();
        assert_eq!(spot, "note-2");
        assert!(add(&mut doc, NewNote { layer: "nope".into(), text: "x".into(), ..Default::default() }, "T").is_err());
        assert!(note_errors(doc.as_object().unwrap()).is_empty());
        let open = list(&doc, Filter::Open, Some("p2"));
        assert_eq!(open["notes"].as_array().unwrap().len(), 1);
        assert_eq!(open["notes"][0]["layerName"], json!("Title"));
        assert_eq!(open["notes"][0]["pageName"], json!("Two"));
        resolve(&mut doc, "note-1", Some("제목을 24px로\n키웠어요"), "", "T3").unwrap();
        assert!(resolve(&mut doc, "note-1", None, "", "T4").is_err());
        let n = &doc["notes"][0];
        assert_eq!(n["resolved"], json!(true));
        assert_eq!(n["resolvedAt"], json!("T3"));
        assert_eq!(n["replies"][0], json!({ "author": "AI", "text": "제목을 24px로 키웠어요", "date": "T3" }));
        assert_eq!(list(&doc, Filter::Open, None)["open"], json!(1));
        assert_eq!(list(&doc, Filter::Resolved, None)["notes"].as_array().unwrap().len(), 1);
        reopen(&mut doc, "note-1").unwrap();
        assert!(doc["notes"][0].get("resolvedAt").is_none());
        assert!(note_errors(doc.as_object().unwrap()).is_empty());
    }

    #[test]
    fn replies_and_contexts() {
        let mut doc = json!({ "version": 2, "nodes": [
            { "id": "home", "type": "frame", "x": 0, "y": 0, "width": 10, "height": 10, "breakpoints": [{ "id": "home-phone", "name": "Phone", "width": 390 }],
              "children": [{ "id": "title", "type": "text", "x": 0, "y": 0, "width": 1, "height": 1, "text": "Hi" }] },
            { "id": "btn", "type": "frame", "name": "Button", "component": true, "x": 0, "y": 0, "width": 10, "height": 10,
              "props": [{ "id": "p", "name": "Size", "type": "variant", "values": ["S", "L"] }], "values": { "Size": "S" }, "variants": [{ "id": "btn-l", "values": { "Size": "L" } }] }
        ] });
        let id = add(&mut doc, NewNote { layer: "title".into(), text: "폰에서 줄바꿈".into(), context: Some("home-phone".into()), ..Default::default() }, "T1")
            .unwrap();
        add(&mut doc, NewNote { layer: "btn".into(), text: "큰 버튼 글자".into(), context: Some("btn-l".into()), ..Default::default() }, "T1").unwrap();
        assert!(add(&mut doc, NewNote { layer: "title".into(), text: "x".into(), context: Some("nope".into()), ..Default::default() }, "T").is_err());
        reply(&mut doc, &id, "민지", "  어디요? ", "T2").unwrap();
        assert!(reply(&mut doc, &id, "", " ", "T2").is_err());
        assert_eq!(doc["notes"][0]["replies"], json!([{ "author": "민지", "text": "어디요?", "date": "T2" }]));
        assert_eq!(doc["notes"][0]["resolved"], json!(false));
        let listed = list(&doc, Filter::All, None);
        assert_eq!(listed["notes"][0]["contextName"], json!("Phone 390"));
        assert_eq!(listed["notes"][1]["contextKind"], json!("variant"));
        assert_eq!(listed["notes"][1]["contextName"], json!("Button · Size=L"));
        assert!(note_errors(doc.as_object().unwrap()).is_empty());
    }

    #[test]
    fn checks_the_11_22_shape() {
        let doc = json!({ "notes": [{ "id": "a", "layer": "x", "author": "k", "text": "t", "date": "d", "resolved": false, "replies": [{ "author": "k", "text": "t", "date": "d" }] },
            { "id": "a", "layer": 1, "author": "k", "text": "t", "date": "d", "resolved": "no", "x": "1" }] });
        assert_eq!(
            note_errors(doc.as_object().unwrap()),
            [
                "notes[1].layer: 문자열이어야 합니다",
                "notes[1].id: id 중복 \"a\"",
                "notes[1].resolved: true 또는 false여야 합니다",
                "notes[1].x: 숫자여야 합니다"
            ]
        );
    }
}
