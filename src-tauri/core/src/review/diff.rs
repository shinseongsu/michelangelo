//! What changed between two versions of a design, layer by layer (by id): layers added, removed,
//! moved to another parent or reordered, and each changed field with its value before and after;
//! the top-level frames that changed; and document-level changes (tokens, collections and modes,
//! pages, notes). Computed only when asked.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use crate::doc::canvas_pages;
use crate::js;

/// Where a layer is: its parent (`None` at the top), position among its siblings, and top-level frame.
struct Place<'a> {
    node: &'a Map<String, Value>,
    parent: Option<&'a str>,
    index: usize,
    top: &'a str,
}

/// Layers by id, in document order, and the ids of each parent's children (`None` for the top level).
type Index<'a> = (HashMap<&'a str, Place<'a>>, Vec<&'a str>, HashMap<Option<&'a str>, Vec<&'a str>>);

fn index_layers(doc: &Value) -> Index<'_> {
    fn walk<'a>(list: &'a [Value], parent: Option<&'a str>, top: Option<&'a str>, out: &mut HashMap<&'a str, Place<'a>>, order: &mut Vec<&'a str>) {
        for (i, n) in list.iter().enumerate() {
            let Some(m) = n.as_object() else { continue };
            let Some(id) = m.get("id").and_then(Value::as_str) else { continue };
            let top = top.unwrap_or(id);
            if out.contains_key(id) {
                continue;
            }
            out.insert(id, Place { node: m, parent, index: i, top });
            order.push(id);
            if let Some(children) = m.get("children").and_then(Value::as_array) {
                walk(children, Some(id), Some(top), out, order);
            }
        }
    }
    let mut out = HashMap::new();
    let mut order = Vec::new();
    walk(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), None, None, &mut out, &mut order);
    let mut kids: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
    for id in &order {
        kids.entry(out[id].parent).or_default().push(id);
    }
    (out, order, kids)
}

/// Equal as JavaScript sees JSON: `168` and `168.0` are the same number.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

/// A value short enough to read: embedded files and long text are cut.
pub fn brief(v: &Value) -> Value {
    match v {
        Value::String(s) if s.starts_with("data:") => json!(format!("{}…({} bytes)", js::slice_utf16(s.split(',').next().unwrap_or_default(), 40), s.len())),
        Value::String(s) if js::len_utf16(s) > 200 => json!(format!("{}…", js::slice_utf16(s, 200))),
        Value::Array(_) | Value::Object(_) => {
            let text = js::stringify(v, 0);
            if js::len_utf16(&text) > 200 {
                json!(format!("{}…", js::slice_utf16(&text, 200)))
            } else {
                v.clone()
            }
        }
        _ => v.clone(),
    }
}

fn differs(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => !same(x, y),
        (None, None) => false,
        _ => true,
    }
}

/// Changed leaves between two values, as `(path, before, after)`, at most `limit`.
fn leaves(path: &str, a: Option<&Value>, b: Option<&Value>, out: &mut Vec<(String, Value, Value)>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    if !differs(a, b) {
        return;
    }
    match (a, b) {
        (Some(Value::Object(x)), Some(Value::Object(y))) => {
            let keys: Vec<&String> = x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))).collect();
            for k in keys {
                let p = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                leaves(&p, x.get(k), y.get(k), out, limit);
            }
        }
        (Some(Value::Array(x)), Some(Value::Array(y))) if x.len() == y.len() && x.len() <= 50 => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                leaves(&format!("{path}[{i}]"), Some(p), Some(q), out, limit);
            }
        }
        _ => out.push((path.to_string(), a.map(brief).unwrap_or(Value::Null), b.map(brief).unwrap_or(Value::Null))),
    }
}

/// Ids not in the longest run of `ids` that keeps the order of `before` (the ones that moved).
fn reordered<'a>(before: &[&'a str], after: &[&'a str]) -> HashSet<&'a str> {
    let pos: HashMap<&str, usize> = before.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let seq: Vec<(usize, &str)> = after.iter().filter_map(|id| pos.get(id).map(|p| (*p, *id))).collect();
    // Longest increasing subsequence by position in `before`.
    let mut tails: Vec<usize> = Vec::new();
    let mut prev: Vec<Option<usize>> = vec![None; seq.len()];
    for (i, (p, _)) in seq.iter().enumerate() {
        let at = tails.partition_point(|&t| seq[t].0 < *p);
        if at > 0 {
            prev[i] = Some(tails[at - 1]);
        }
        if at == tails.len() {
            tails.push(i);
        } else {
            tails[at] = i;
        }
    }
    let mut keep = HashSet::new();
    let mut cur = tails.last().copied();
    while let Some(i) = cur {
        keep.insert(seq[i].1);
        cur = prev[i];
    }
    seq.iter().map(|(_, id)| *id).filter(|id| !keep.contains(id)).collect()
}

fn name_of(m: &Map<String, Value>, id: &str) -> String {
    js::string(js::nullish(m.get("name")).or(m.get("text")).filter(|v| v.is_string()).or(Some(&json!(id))))
}

fn by_id(list: Option<&Value>) -> Vec<(String, &Value)> {
    list.and_then(Value::as_array).into_iter().flatten().map(|v| (js::string(v.get("id")), v)).collect()
}

/// Document-level changes: tokens by id, collections, chosen modes and theme, pages, open notes.
fn document_changes(a: &Value, b: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let (ta, tb) = (by_id(a.get("tokens")), by_id(b.get("tokens")));
    for (id, t) in &tb {
        match ta.iter().find(|(x, _)| x == id) {
            None => out.push(json!({ "what": "token", "id": id, "kind": "added", "after": brief(t) })),
            Some((_, old)) if !same(old, t) => {
                let mut changes = Vec::new();
                leaves("", Some(old), Some(t), &mut changes, 20);
                let list: Vec<Value> = changes.into_iter().map(|(p, x, y)| json!({ "key": p, "before": x, "after": y })).collect();
                out.push(json!({ "what": "token", "id": id, "kind": "changed", "changes": list }));
            }
            _ => {}
        }
    }
    for (id, t) in &ta {
        if !tb.iter().any(|(x, _)| x == id) {
            out.push(json!({ "what": "token", "id": id, "kind": "removed", "before": brief(t) }));
        }
    }
    for key in ["theme", "modes", crate::modes::COLLECTIONS, "pages", "reducedMotion", "pageTransition"] {
        if differs(a.get(key), b.get(key)) {
            out.push(json!({ "what": key, "kind": "changed", "before": a.get(key).map(brief), "after": b.get(key).map(brief) }));
        }
    }
    let open = |d: &Value| d.get("notes").and_then(Value::as_array).map_or(0, |n| n.iter().filter(|n| !js::truthy(n.get("resolved"))).count());
    if open(a) != open(b) {
        out.push(json!({ "what": "notes", "kind": "changed", "before": open(a), "after": open(b) }));
    }
    out
}

/// What changed from `a` to `b`. With `scope` (a layer id), only that layer and what is inside it.
/// Lists at most `limit` layers; the summary counts all.
pub fn compare(a: &Value, b: &Value, scope: Option<&str>, limit: usize) -> Value {
    let (pa, oa, ka) = index_layers(a);
    let (pb, ob, kb) = index_layers(b);
    let inside = |places: &HashMap<&str, Place>, id: &str| -> bool {
        let Some(scope) = scope else { return true };
        let mut cur = Some(id);
        while let Some(c) = cur {
            if c == scope {
                return true;
            }
            cur = places.get(c).and_then(|p| p.parent);
        }
        false
    };
    let mut moved: HashSet<&str> = HashSet::new();
    let parents: HashSet<Option<&str>> = pa.values().map(|p| p.parent).collect();
    for parent in parents {
        if parent.is_some_and(|p| !pb.contains_key(p)) {
            continue;
        }
        let none = Vec::new();
        moved.extend(reordered(ka.get(&parent).unwrap_or(&none), kb.get(&parent).unwrap_or(&none)));
    }
    let mut layers = Vec::new();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut frames: Vec<(String, Value)> = Vec::new();
    let mut touch = |top: &str, doc: &Value, places: &HashMap<&str, Place>, kind: &str| {
        let entry = frames.iter_mut().find(|(id, _)| id == top);
        match entry {
            Some((_, f)) => f["changes"] = json!(f["changes"].as_u64().unwrap_or(0) + 1),
            None => {
                let node = places.get(top).map(|p| p.node);
                let page = node.map(|n| crate::check::walk::page_of(&canvas_pages(doc), &Value::Object(n.clone()))).unwrap_or_default();
                frames.push((
                    top.to_string(),
                    json!({ "id": top, "name": node.map(|n| name_of(n, top)), "page": page, "kind": kind, "changes": 1,
                        "component": node.is_some_and(|n| js::truthy(n.get("component"))) }),
                ));
            }
        }
    };
    for id in &ob {
        if !inside(&pb, id) {
            continue;
        }
        let after = &pb[id];
        let Some(before) = pa.get(id) else {
            *counts.entry("added").or_default() += 1;
            touch(after.top, b, &pb, if after.parent.is_none() { "added" } else { "changed" });
            layers.push(json!({ "id": id, "name": name_of(after.node, id), "frame": after.top, "kind": "added", "type": after.node.get("type") }));
            continue;
        };
        let mut changes = Vec::new();
        for k in before.node.keys().chain(after.node.keys().filter(|k| !before.node.contains_key(*k))) {
            if k == "children" {
                continue;
            }
            leaves(k, before.node.get(k), after.node.get(k), &mut changes, 30);
        }
        let reparented = before.parent != after.parent;
        let is_moved = reparented || moved.contains(id);
        if changes.is_empty() && !is_moved {
            continue;
        }
        let kind = if changes.is_empty() { "moved" } else { "changed" };
        *counts.entry(kind).or_default() += 1;
        if is_moved && !changes.is_empty() {
            *counts.entry("moved").or_default() += 1;
        }
        touch(after.top, b, &pb, "changed");
        let mut e = json!({ "id": id, "name": name_of(after.node, id), "frame": after.top, "kind": kind, "type": after.node.get("type") });
        if !changes.is_empty() {
            e["changes"] = Value::Array(changes.into_iter().map(|(p, x, y)| json!({ "key": p, "before": x, "after": y })).collect());
        }
        if is_moved {
            e["move"] = json!({ "from": { "parent": before.parent, "index": before.index }, "to": { "parent": after.parent, "index": after.index } });
        }
        layers.push(e);
    }
    for id in &oa {
        if pb.contains_key(id) || !inside(&pa, id) {
            continue;
        }
        let before = &pa[id];
        // Only the outermost removed layer is listed; what was inside it went with it.
        if before.parent.is_some_and(|p| !pb.contains_key(p) && inside(&pa, p)) {
            *counts.entry("removed").or_default() += 1;
            continue;
        }
        *counts.entry("removed").or_default() += 1;
        if pb.contains_key(before.top) {
            touch(before.top, b, &pb, "changed");
        } else {
            touch(before.top, a, &pa, "removed");
        }
        layers.push(json!({ "id": id, "name": name_of(before.node, id), "frame": before.top, "kind": "removed", "type": before.node.get("type") }));
    }
    let total = layers.len();
    layers.truncate(limit);
    let mut out = json!({
        "summary": { "added": counts.get("added").copied().unwrap_or(0), "removed": counts.get("removed").copied().unwrap_or(0),
            "changed": counts.get("changed").copied().unwrap_or(0), "moved": counts.get("moved").copied().unwrap_or(0), "frames": frames.len() },
        "frames": frames.into_iter().map(|(_, f)| f).collect::<Vec<_>>(),
        "layers": layers,
    });
    if scope.is_none() {
        out["document"] = Value::Array(document_changes(a, b));
    }
    if total > limit {
        out["truncated"] = json!(total - limit);
    }
    out
}

/// The same report as short lines people and agents read.
pub fn lines(report: &Value) -> String {
    let s = &report["summary"];
    let mut out = vec![format!("레이어 추가 {} · 삭제 {} · 바뀜 {} · 이동 {} (프레임 {}개)", s["added"], s["removed"], s["changed"], s["moved"], s["frames"])];
    for l in report["layers"].as_array().into_iter().flatten() {
        let head = format!("- [{}] {} ({})", js::string(l.get("kind")), js::string(l.get("name")), js::string(l.get("id")));
        out.push(head);
        for c in l["changes"].as_array().into_iter().flatten().take(8) {
            out.push(format!("    {}: {} → {}", js::string(c.get("key")), js::stringify(&c["before"], 0), js::stringify(&c["after"], 0)));
        }
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_added_removed_changed_and_moved_layers() {
        let a = json!({ "version": 2, "tokens": [{ "id": "t", "kind": "color", "value": "#000" }], "nodes": [
            { "id": "home", "type": "frame", "name": "Home", "x": 0, "y": 0, "width": 10, "height": 10, "children": [
                { "id": "a", "type": "text", "text": "A", "x": 0, "y": 0, "width": 1, "height": 1, "style": { "color": "#000" } },
                { "id": "b", "type": "text", "text": "B", "x": 0, "y": 0, "width": 1, "height": 1 },
                { "id": "c", "type": "frame", "x": 0, "y": 0, "width": 1, "height": 1, "children": [
                    { "id": "c1", "type": "text", "text": "C1", "x": 0, "y": 0, "width": 1, "height": 1 }] }] }] });
        let mut b = a.clone();
        b["nodes"][0]["children"][0]["style"]["color"] = json!("#fff");
        b["nodes"][0]["children"].as_array_mut().unwrap().swap(0, 1);
        b["nodes"][0]["children"].as_array_mut().unwrap().remove(2);
        b["nodes"][0]["children"].as_array_mut().unwrap().push(json!({ "id": "d", "type": "rectangle", "x": 0, "y": 0, "width": 1, "height": 1 }));
        b["tokens"][0]["value"] = json!("#111");
        let r = compare(&a, &b, None, 100);
        assert_eq!(r["summary"], json!({ "added": 1, "removed": 2, "changed": 1, "moved": 1, "frames": 1 }));
        let kinds: Vec<String> =
            r["layers"].as_array().unwrap().iter().map(|l| format!("{} {}", l["id"].as_str().unwrap(), l["kind"].as_str().unwrap())).collect();
        assert_eq!(kinds, ["b moved", "a changed", "d added", "c removed"]);
        assert_eq!(r["layers"][1]["changes"], json!([{ "key": "style.color", "before": "#000", "after": "#fff" }]));
        assert_eq!(r["document"][0]["changes"], json!([{ "key": "value", "before": "#000", "after": "#111" }]));
        let scoped = compare(&a, &b, Some("a"), 100);
        assert_eq!(scoped["summary"]["changed"], 1);
        assert!(scoped.get("document").is_none());
        assert!(lines(&r).starts_with("레이어 추가 1 · 삭제 2 · 바뀜 1 · 이동 1"));
    }
}
