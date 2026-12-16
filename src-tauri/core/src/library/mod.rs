//! The design system as a whole: review notes on layers ([`notes`]), where tokens, components, and
//! variants are used and what a change would touch ([`usages`]), renaming a token with every
//! reference ([`rename`]), and frames generated from the design system: a token palette
//! ([`palette`]) and a component spec sheet ([`spec`], which also gives the spec as JSON and
//! Markdown or YAML, with a checklist; sheets are made again when their component changes). [`report`]
//! sums up the design system in one answer, and [`external`] finds this design's tokens and components
//! in other design files. [`tools`] holds the MCP tools for all of them; the editor calls [`run`].
//!
//! Everything here is computed when asked, from the document as saved, so a large design costs
//! nothing until a person or an agent asks.

pub mod dtcg;
pub mod external;
pub mod notes;
pub mod palette;
pub mod rename;
pub mod report;
pub mod spec;
pub mod token_modes;
pub mod tools;
pub mod usages;
pub mod yaml;

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use crate::check::walk::page_of;
use crate::doc::canvas_pages;
use crate::js;

/// Marks a top-level frame made from the design system (a token palette or a spec sheet). It is
/// drawn on the canvas but is not a site page, and checks and usages leave it out.
pub const GENERATED: &str = "generated";

/// Whether a top-level node is a generated frame.
pub fn is_generated(node: &Value) -> bool {
    node.get(GENERATED).is_some_and(|g| g.as_str().is_some_and(|s| !s.is_empty()))
}

/// Where each layer is: its canvas page and the main component it belongs to (the innermost one; a
/// main belongs to itself).
pub struct Places<'a> {
    pub page: HashMap<&'a str, String>,
    pub main: HashMap<&'a str, &'a str>,
}

/// Canvas page and owning main component of every layer, generated frames included.
pub fn places(doc: &Value) -> Places<'_> {
    fn walk<'a>(list: &'a [Value], page: &str, main: Option<&'a str>, out: &mut Places<'a>) {
        for n in list {
            let Some(id) = n.get("id").and_then(Value::as_str) else { continue };
            out.page.entry(id).or_insert_with(|| page.to_string());
            let inner = if js::truthy(n.get("component")) { Some(id) } else { main };
            if let Some(m) = inner {
                out.main.entry(id).or_insert(m);
            }
            if let Some(children) = n.get("children").and_then(Value::as_array) {
                walk(children, page, inner, out);
            }
        }
    }
    let pages = canvas_pages(doc);
    let mut out = Places { page: HashMap::new(), main: HashMap::new() };
    for n in doc.get("nodes").and_then(Value::as_array).into_iter().flatten() {
        let page = page_of(&pages, n);
        walk(std::slice::from_ref(n), &page, None, &mut out);
    }
    out
}

/// Canvas page names by id, for results people read.
pub fn page_names(doc: &Value) -> Map<String, Value> {
    canvas_pages(doc).into_iter().collect()
}

/// The right edge of a top-level node as the canvas draws it: a component set shows its variants in
/// columns to the right of the main (one per value of its first variant property), and a page frame
/// shows its breakpoints to its right (the editor's `pageRight`).
fn right_edge(n: &Value) -> f64 {
    let x = js::finite(n.get("x")).unwrap_or(0.0);
    let w = js::finite(n.get("width")).unwrap_or(0.0);
    let first = n.get("props").and_then(Value::as_array).and_then(|p| p.iter().find(|p| p.get("type").is_some_and(|t| t == "variant")));
    if let (true, Some(first)) = (js::truthy(n.get("component")), first) {
        let name = first.get("name");
        let values = first.get("values").and_then(Value::as_array).cloned().unwrap_or_default();
        let col = |v: Option<&Value>| v.and_then(|v| values.iter().position(|x| x == v)).unwrap_or(0);
        let mut cols = col(n.get("values").and_then(|v| name.and_then(|k| k.as_str()).and_then(|k| v.get(k))));
        for v in n.get("variants").and_then(Value::as_array).into_iter().flatten() {
            cols = cols.max(col(v.get("values").and_then(|v| name.and_then(|k| k.as_str()).and_then(|k| v.get(k)))));
        }
        return x + (w + 40.0) * (cols + 1) as f64 - 40.0 + 40.0;
    }
    let bps = n.get("breakpoints").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    x + w + bps.iter().map(|b| js::finite(b.get("width")).unwrap_or(0.0) + 100.0).sum::<f64>()
}

/// The right edge of everything on a canvas page, so a new frame goes next to it.
pub fn free_spot(doc: &Value, page: &str) -> (f64, f64) {
    let pages = canvas_pages(doc);
    let mut right: Option<f64> = None;
    let mut top: Option<f64> = None;
    for n in doc.get("nodes").and_then(Value::as_array).into_iter().flatten() {
        if page_of(&pages, n) != page {
            continue;
        }
        let edge = right_edge(n);
        let y = js::finite(n.get("y")).unwrap_or(0.0);
        right = Some(right.map_or(edge, |r: f64| r.max(edge)));
        top = Some(top.map_or(y, |t: f64| t.min(y)));
    }
    match right {
        Some(r) => ((r + 200.0).round(), top.unwrap_or(0.0)),
        None => (0.0, 0.0),
    }
}

/// Puts a generated frame on the canvas: replaces the one with the same id, or adds it on top.
pub fn place_generated(doc: &mut Value, frame: Value) -> bool {
    let Some(nodes) = doc.get_mut("nodes").and_then(Value::as_array_mut) else { return false };
    let id = frame.get("id").cloned();
    match nodes.iter().position(|n| n.get("id") == id.as_ref()) {
        Some(i) => {
            nodes[i] = frame;
            true
        }
        None => {
            nodes.push(frame);
            false
        }
    }
}

/// What the editor asks for, as `{ "op": …, … }`, answered from the document it sends: see each
/// module. Edits return the new document as `doc`; the editor commits it, so they can be undone.
pub fn run(doc: &Value, op: &str, args: &Value) -> Result<Value, String> {
    let s = |k: &str| args.get(k).and_then(Value::as_str);
    match op {
        "usages" => usages::find(doc, &usages::Query::from_args(args)?, args.get("limit").and_then(Value::as_u64).map(|l| l as usize)),
        "unused" => Ok(usages::unused(doc)),
        "rename_token" => {
            let r = rename::rename_token(doc, s("from").unwrap_or_default(), s("to").unwrap_or_default(), s("name"))?;
            Ok(json!({ "changes": r.changes_json(), "doc": r.doc }))
        }
        "palette" => {
            let (frame, replaced) = palette::make(doc, s("page"))?;
            Ok(json!({ "frame": frame, "replaced": replaced }))
        }
        "spec" => spec::component_spec(doc, s("id").unwrap_or_default()),
        "spec_markdown" => Ok(json!({ "markdown": spec::markdown(&spec::component_spec(doc, s("id").unwrap_or_default())?) })),
        "spec_yaml" => Ok(json!({ "yaml": spec::yaml(&spec::component_spec(doc, s("id").unwrap_or_default())?) })),
        "refresh_specs" => Ok(spec::refresh(doc).to_json()),
        "report" => Ok(report::report(doc, s("rules"))),
        "spec_sheet" => {
            let (frame, replaced) = spec::sheet(doc, s("id").unwrap_or_default(), s("page"))?;
            Ok(json!({ "frame": frame, "replaced": replaced }))
        }
        "code" => {
            let id = s("id").unwrap_or_default();
            let target = s("target").unwrap_or("react");
            let css = s("styles") == Some("css");
            let component = args.get("component").is_some_and(|c| c == true);
            let files = crate::code::generate(doc, id, target, css, component)?;
            let list: Vec<Value> = files.iter().map(|f| json!({ "path": f.path, "text": f.text })).collect();
            Ok(json!({ "code": crate::code::files_text(&files), "files": list }))
        }
        "code_check" => crate::code::check::check_text(doc, s("id").unwrap_or_default(), s("text").unwrap_or_default(), s("path").unwrap_or_default()),
        "code_import" => {
            let mut d = doc.clone();
            let message = crate::code::import::apply(&mut d, s("text").unwrap_or_default(), s("path").unwrap_or_default(), args)?;
            Ok(json!({ "doc": d, "message": message }))
        }
        "dtcg_export" => Ok(json!({ "text": format!("{}\n", js::stringify(&dtcg::export(doc), 2)) })),
        "dtcg_import" => {
            let file = crate::validate::parse_json(s("text").unwrap_or_default())?;
            let r = dtcg::import(doc, &file, args.get("replace").is_some_and(|v| v == true))?;
            Ok(
                json!({ "doc": r.doc, "summary": r.summary(), "added": r.added.len(), "changed": r.changed.len(), "unchanged": r.unchanged, "skipped": r.skipped }),
            )
        }
        "reviews" => Ok(crate::review::requests::overview(doc, None)),
        "review_request" => {
            let mut d = doc.clone();
            let line = crate::review::requests::request(&mut d, args, &notes::now_iso())?;
            Ok(json!({ "doc": d, "message": line }))
        }
        "review_decide" => {
            let mut d = doc.clone();
            let line = crate::review::requests::decide(
                &mut d,
                s("id").unwrap_or_default(),
                s("decision").unwrap_or_default(),
                s("by").unwrap_or_default(),
                s("comment"),
                &notes::now_iso(),
            )?;
            Ok(json!({ "doc": d, "message": line }))
        }
        "viewport_from_breakpoints" => {
            let modes: Vec<String> = args.get("modes").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect();
            Ok(Value::Object(crate::modes::viewport_from_breakpoints(doc.as_object().unwrap_or(&Map::new()), &modes)?))
        }
        other => Err(format!("알 수 없는 요청: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_frames_go_right_of_variants_and_breakpoints() {
        let doc = json!({ "version": 2, "nodes": [
            { "id": "set", "type": "frame", "component": true, "x": 0, "y": 50, "width": 100, "height": 40,
              "props": [{ "id": "p", "name": "Size", "type": "variant", "values": ["S", "M", "L"] }], "values": { "Size": "S" },
              "variants": [{ "id": "l", "values": { "Size": "L" } }] },
            { "id": "home", "type": "frame", "x": 0, "y": 200, "width": 300, "height": 40, "breakpoints": [{ "id": "b", "name": "Phone", "width": 200 }] }
        ] });
        // The set shows three columns (S, M, L): 0 + 3 × 140 = 420; the page 300 + 200 + 100 = 600.
        assert_eq!(free_spot(&doc, ""), (800.0, 50.0));
    }
}
