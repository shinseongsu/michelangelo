//! Branches of a design (as in Figma: a copy to try changes on, merged back into main later) and
//! the three-way merge that brings one back.
//!
//! The merge compares the branch and main with the design both started from (the base), one unit
//! at a time: a top-level layer (a frame or component, with everything in it), a token, a token
//! collection, a canvas page, a note, a review request, and each other top-level field. A unit only
//! the branch changed takes the branch's version; one only main changed keeps main's; one both changed
//! in different ways is a conflict, and the person picks main or the branch for it (Figma's "keep
//! main / keep branch"). New units keep their place next to the units before them in the branch.
//!
//! The files (`design/.branches/`) are kept by `michelangelo-shared`; [`Branches`] is what the MCP
//! tools need of them.

use serde_json::{json, Map, Value};

use crate::js;

/// What the MCP tools need of the branch store.
pub trait Branches {
    /// `{ current, branches: [{ id, name, createdAt, createdBy, status, … }] }`.
    fn state(&self) -> Result<Value, String>;
    /// Makes a branch from main as it is now and switches to it.
    fn create(&self, name: &str, by: &str) -> Result<Value, String>;
    /// Puts away what is open and opens `id` (`main` for main).
    fn switch(&self, id: &str) -> Result<String, String>;
    /// The base, main, and branch texts of a branch.
    fn texts(&self, id: &str) -> Result<(String, String, String), String>;
    /// Writes the merged main, marks the branch merged, and opens main.
    fn finish_merge(&self, id: &str, merged: &str, by: &str) -> Result<(), String>;
    /// Writes the branch brought up to date with main, with main as its new base.
    fn finish_update(&self, id: &str, branch: &str, base: &str) -> Result<(), String>;
}

/// Arrays merged item by item (by `id`), and the unit name of their items.
const LISTS: [(&str, &str); 6] =
    [("nodes", "layer"), ("tokens", "token"), ("tokenCollections", "collection"), ("pages", "page"), ("notes", "note"), ("reviews", "review")];

fn units(doc: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let Some(map) = doc.as_object() else { return out };
    for (k, v) in map {
        match LISTS.iter().find(|(l, _)| l == k) {
            Some((_, unit)) => {
                for item in v.as_array().into_iter().flatten() {
                    out.push((format!("{unit}:{}", js::string(item.get("id"))), item.clone()));
                }
            }
            None => out.push((format!("field:{k}"), v.clone())),
        }
    }
    out
}

fn get<'a>(list: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    list.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// A conflict: a unit main and the branch both changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub key: String,
    pub name: String,
    pub main: Option<Value>,
    pub branch: Option<Value>,
    /// What each side changed in it since the base, in short lines (for a layer: its changed layers and fields).
    pub main_changes: Vec<String>,
    pub branch_changes: Vec<String>,
}

/// What one side changed in a unit since the base, in a few short lines.
fn changes(base: Option<&Value>, side: Option<&Value>) -> Vec<String> {
    match (base, side) {
        (_, None) => vec!["지움".into()],
        (None, Some(_)) => vec!["새로 만듦".into()],
        (Some(b), Some(s)) if b.get("type").is_some() && s.get("type").is_some() => {
            let report = super::diff::compare(&json!({ "version": 2, "nodes": [b] }), &json!({ "version": 2, "nodes": [s] }), None, 4);
            let mut out = Vec::new();
            for l in report["layers"].as_array().into_iter().flatten() {
                let first = l["changes"]
                    .as_array()
                    .and_then(|c| c.first())
                    .map(|c| format!(" {}: {}", js::string(c.get("key")), js::slice_utf16(&js::stringify(&super::diff::brief(&c["after"]), 0), 40)))
                    .unwrap_or_default();
                out.push(format!(
                    "{} {}{first}",
                    js::string(l.get("id")),
                    match js::string(l.get("kind")).as_str() {
                        "added" => "추가",
                        "removed" => "삭제",
                        "moved" => "이동",
                        _ => "바뀜",
                    }
                ));
            }
            out
        }
        (Some(_), Some(s)) => vec![js::slice_utf16(&js::stringify(&super::diff::brief(s), 0), 60)],
    }
}

#[derive(Debug, Default)]
pub struct Merged {
    pub doc: Value,
    /// Units taken from the branch.
    pub from_branch: Vec<String>,
    pub conflicts: Vec<Conflict>,
    /// Conflicts without a choice: the merge cannot finish.
    pub unresolved: Vec<String>,
}

fn name_of(v: Option<&Value>, key: &str) -> String {
    v.and_then(|v| js::nullish(v.get("name")).or(v.get("title")).or(v.get("text")))
        .map(|n| js::slice_utf16(&js::string(Some(n)), 40))
        .unwrap_or_else(|| key.split_once(':').map_or(key, |(_, id)| id).to_string())
}

/// Merges `branch` into `main`; `choose` gives "main" or "branch" for a conflict key.
pub fn merge(base: &Value, main: &Value, branch: &Value, choose: &dyn Fn(&str) -> Option<String>) -> Merged {
    let (b, m, r) = (units(base), units(main), units(branch));
    let mut keys: Vec<String> = m.iter().map(|(k, _)| k.clone()).collect();
    for (k, _) in &r {
        if !keys.contains(k) {
            keys.push(k.clone());
        }
    }
    for (k, _) in &b {
        if !keys.contains(k) {
            keys.push(k.clone());
        }
    }
    let mut out = Merged::default();
    // What each unit ends as: None removes it.
    let mut result: Vec<(String, Option<Value>)> = Vec::new();
    for k in keys {
        let (bv, mv, rv) = (get(&b, &k), get(&m, &k), get(&r, &k));
        let pick = if rv == bv || mv == rv {
            mv.cloned()
        } else if mv == bv {
            out.from_branch.push(k.clone());
            rv.cloned()
        } else {
            let name = name_of(rv.or(mv).or(bv), &k);
            out.conflicts.push(Conflict {
                key: k.clone(),
                name,
                main: mv.cloned(),
                branch: rv.cloned(),
                main_changes: changes(bv, mv),
                branch_changes: changes(bv, rv),
            });
            match choose(&k).as_deref() {
                Some("branch") => {
                    out.from_branch.push(k.clone());
                    rv.cloned()
                }
                Some("main") => mv.cloned(),
                _ => {
                    out.unresolved.push(k.clone());
                    mv.cloned()
                }
            }
        };
        result.push((k, pick));
    }
    out.doc = build(main, branch, &result);
    out
}

/// The merged document: main's order, with units from the branch placed after the unit before them there.
fn build(main: &Value, branch: &Value, result: &[(String, Option<Value>)]) -> Value {
    let value_of = |k: &str| result.iter().find(|(x, _)| x == k).and_then(|(_, v)| v.clone());
    let mut out = Map::new();
    let mut fields: Vec<String> = main.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    for k in branch.as_object().into_iter().flat_map(|m| m.keys()) {
        if !fields.contains(k) {
            fields.push(k.clone());
        }
    }
    for f in fields {
        if let Some((_, unit)) = LISTS.iter().find(|(l, _)| *l == f) {
            let ids = |doc: &Value| -> Vec<String> {
                doc.get(&f).and_then(Value::as_array).into_iter().flatten().map(|i| format!("{unit}:{}", js::string(i.get("id")))).collect()
            };
            let mut order: Vec<String> = ids(main);
            let in_branch = ids(branch);
            for (i, k) in in_branch.iter().enumerate() {
                if order.contains(k) {
                    continue;
                }
                let at = in_branch[..i].iter().rev().find_map(|p| order.iter().position(|x| x == p)).map_or(0, |p| p + 1);
                order.insert(at, k.clone());
            }
            let items: Vec<Value> = order.iter().filter_map(|k| value_of(k)).collect();
            if !items.is_empty() || main.get(&f).is_some_and(|v| v.as_array().is_some_and(Vec::is_empty)) {
                out.insert(f.clone(), Value::Array(items));
            }
        } else if let Some(v) = value_of(&format!("field:{f}")) {
            out.insert(f, v);
        }
    }
    Value::Object(out)
}

impl Merged {
    pub fn report(&self) -> Value {
        json!({
            "fromBranch": self.from_branch,
            "conflicts": self.conflicts.iter().map(|c| json!({ "key": c.key, "name": c.name, "main": c.main_changes, "branch": c.branch_changes, "resolved": !self.unresolved.contains(&c.key) })).collect::<Vec<_>>(),
            "unresolved": self.unresolved,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_way_merge_by_unit() {
        let base = json!({ "version": 2, "nodes": [{ "id": "a", "name": "A" }, { "id": "b", "name": "B" }], "tokens": [{ "id": "t", "value": 1 }] });
        let main = json!({ "version": 2, "nodes": [{ "id": "a", "name": "A main" }, { "id": "b", "name": "B" }], "tokens": [{ "id": "t", "value": 2 }] });
        let branch = json!({ "version": 2, "nodes": [{ "id": "a", "name": "A" }, { "id": "new", "name": "N" }, { "id": "b", "name": "B branch" }], "tokens": [{ "id": "t", "value": 3 }], "theme": "dark" });
        let m = merge(&base, &main, &branch, &|_| None);
        assert_eq!(m.unresolved, ["token:t"]);
        assert_eq!(m.doc["nodes"], json!([{ "id": "a", "name": "A main" }, { "id": "new", "name": "N" }, { "id": "b", "name": "B branch" }]));
        assert_eq!(m.doc["theme"], "dark");
        let m = merge(&base, &main, &branch, &|k| (k == "token:t").then(|| "branch".to_string()));
        assert!(m.unresolved.is_empty());
        assert_eq!(m.doc["tokens"][0]["value"], 3);
        // Deleting on the branch deletes on main when main did not touch it.
        let gone = json!({ "version": 2, "nodes": [{ "id": "a", "name": "A" }], "tokens": [{ "id": "t", "value": 1 }] });
        assert_eq!(merge(&base, &main, &gone, &|_| None).doc["nodes"], json!([{ "id": "a", "name": "A main" }]));
    }
}
