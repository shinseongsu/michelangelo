//! Walking the document as it is saved: every layer and every override object (instance,
//! breakpoint, and variant overrides), each with its JSON location, canvas page, and the layer it
//! changes. Checks that suggest an edit use this, so the edit lands where the value is written.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::doc::canvas_pages;
use crate::resolve::SEP;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seg {
    Key(String),
    Index(usize),
}

/// A place in the JSON document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loc(pub Vec<Seg>);

impl Loc {
    pub fn key(&self, k: &str) -> Loc {
        let mut segs = self.0.clone();
        segs.push(Seg::Key(k.to_string()));
        Loc(segs)
    }

    pub fn index(&self, i: usize) -> Loc {
        let mut segs = self.0.clone();
        segs.push(Seg::Index(i));
        Loc(segs)
    }

    /// The path as `validate` writes it: `nodes[0].children[2].style.color`.
    pub fn dotted(&self) -> String {
        let mut out = String::new();
        for seg in &self.0 {
            match seg {
                Seg::Key(k) if out.is_empty() => out.push_str(k),
                Seg::Key(k) => {
                    out.push('.');
                    out.push_str(k);
                }
                Seg::Index(i) => out.push_str(&format!("[{i}]")),
            }
        }
        out
    }

    /// RFC 6901 JSON Pointer: `/nodes/0/children/2/style/color`.
    pub fn pointer(&self) -> String {
        self.0
            .iter()
            .map(|seg| match seg {
                Seg::Key(k) => format!("/{}", k.replace('~', "~0").replace('/', "~1")),
                Seg::Index(i) => format!("/{i}"),
            })
            .collect()
    }

    /// Reads a pointer back; `None` when it is not one.
    pub fn from_pointer(p: &str) -> Option<Loc> {
        if p.is_empty() {
            return Some(Loc::default());
        }
        let rest = p.strip_prefix('/')?;
        Some(Loc(rest.split('/').map(|s| Seg::Key(s.replace("~1", "/").replace("~0", "~"))).collect()))
    }
}

/// A layer or an override object as saved.
pub struct Spot<'a> {
    /// The layer as the canvas names it (`<instance>::<layer>` inside an instance).
    pub id: String,
    /// Breakpoint or variant id for their overrides.
    pub context: Option<String>,
    pub page: String,
    pub loc: Loc,
    /// The layer itself, or the override object.
    pub obj: &'a Map<String, Value>,
    /// The layer the values belong to: the layer itself, or the one an override changes.
    pub layer: Option<&'a Map<String, Value>>,
    pub is_override: bool,
}

/// Every layer by id (the first one wins), main components included.
pub fn layer_index(doc: &Value) -> HashMap<&str, &Map<String, Value>> {
    fn walk<'a>(list: &'a [Value], out: &mut HashMap<&'a str, &'a Map<String, Value>>) {
        for n in list {
            let Some(map) = n.as_object() else { continue };
            if let Some(id) = map.get("id").and_then(Value::as_str) {
                out.entry(id).or_insert(map);
            }
            if let Some(children) = map.get("children").and_then(Value::as_array) {
                walk(children, out);
            }
        }
    }
    let mut out = HashMap::new();
    walk(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), &mut out);
    out
}

/// The canvas page a top-level node is on: its `page` when that page exists, else the first page.
pub fn page_of(pages: &[(String, Value)], node: &Value) -> String {
    let first = pages.first().map(|p| p.0.clone()).unwrap_or_default();
    match node.get("page").and_then(Value::as_str) {
        Some(p) if pages.iter().any(|(id, _)| id == p) => p.to_string(),
        _ => first,
    }
}

/// Every layer and override object, in document order. `page` limits it to one canvas page.
/// Generated frames (token palette, spec sheets) are left out.
pub fn spots<'a>(doc: &'a Value, page: Option<&str>) -> Vec<Spot<'a>> {
    let index = layer_index(doc);
    let pages = canvas_pages(doc);
    let mut out = Vec::new();
    let root = Loc::default().key("nodes");
    for (i, node) in doc.get("nodes").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let on = page_of(&pages, node);
        if page.is_some_and(|p| p != on) || crate::library::is_generated(node) {
            continue;
        }
        visit(node, root.index(i), &on, &index, &mut out);
    }
    out
}

fn visit<'a>(node: &'a Value, loc: Loc, page: &str, index: &HashMap<&str, &'a Map<String, Value>>, out: &mut Vec<Spot<'a>>) {
    let Some(map) = node.as_object() else { return };
    let id = map.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    out.push(Spot { id: id.clone(), context: None, page: page.to_string(), loc: loc.clone(), obj: map, layer: Some(map), is_override: false });
    let layer = |key: &str| index.get(key.rsplit(SEP).next().unwrap_or(key)).copied();
    let overrides = |owner: &'a Value, at: Loc, prefix: Option<&str>, context: Option<&str>, out: &mut Vec<Spot<'a>>| {
        for (key, o) in owner.get("overrides").and_then(Value::as_object).into_iter().flatten() {
            let Some(obj) = o.as_object() else { continue };
            let shown = prefix.map_or_else(|| key.clone(), |p| format!("{p}{SEP}{key}"));
            out.push(Spot {
                id: shown,
                context: context.map(str::to_string),
                page: page.to_string(),
                loc: at.key("overrides").key(key),
                obj,
                layer: layer(key),
                is_override: true,
            });
        }
    };
    overrides(node, loc.clone(), Some(&id), None, out);
    for list in ["breakpoints", "variants"] {
        for (i, entry) in map.get(list).and_then(Value::as_array).into_iter().flatten().enumerate() {
            let context = entry.get("id").and_then(Value::as_str);
            overrides(entry, loc.key(list).index(i), None, context, out);
        }
    }
    for (i, child) in map.get("children").and_then(Value::as_array).into_iter().flatten().enumerate() {
        visit(child, loc.key("children").index(i), page, index, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lists_layers_and_overrides_with_their_paths() {
        let doc = json!({ "version": 2, "nodes": [
            { "id": "home", "type": "frame", "breakpoints": [{ "id": "home-phone", "overrides": { "title": { "style": { "color": "#000" } } } }],
              "children": [{ "id": "title", "type": "text" }, { "id": "cta", "type": "instance", "componentId": "btn", "overrides": { "btn-label": { "text": "Go" } } }] },
            { "id": "btn", "type": "frame", "component": true, "children": [{ "id": "btn-label", "type": "text", "name": "Label" }] }
        ] });
        let found: Vec<(String, Option<String>, String)> = spots(&doc, None).iter().map(|s| (s.id.clone(), s.context.clone(), s.loc.dotted())).collect();
        assert_eq!(
            found,
            [
                ("home".into(), None, "nodes[0]".into()),
                ("title".into(), Some("home-phone".into()), "nodes[0].breakpoints[0].overrides.title".into()),
                ("title".into(), None, "nodes[0].children[0]".into()),
                ("cta".into(), None, "nodes[0].children[1]".into()),
                ("cta::btn-label".into(), None, "nodes[0].children[1].overrides.btn-label".into()),
                ("btn".into(), None, "nodes[1]".into()),
                ("btn-label".into(), None, "nodes[1].children[0]".into()),
            ]
        );
        let s = spots(&doc, None);
        assert_eq!(s[4].layer.and_then(|l| l.get("name")), Some(&json!("Label")));
        let loc = Loc::default().key("nodes").index(0).key("a/b~c");
        assert_eq!(loc.pointer(), "/nodes/0/a~1b~0c");
        assert_eq!(Loc::from_pointer(&loc.pointer()).map(|l| l.0.len()), Some(3));
    }
}
