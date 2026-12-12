//! Layer tree helpers on the JSON document: finding, inserting, removing, and moving layers, and
//! the canvas pages a document is split into.

use serde_json::{json, Map, Value};

/// Every layer inside a main component, without descending into instances' slot content. A
/// `children` value that is not a list stops validation (`Err` names it).
pub fn layers_of<'a>(main: &'a Map<String, Value>, where_: &str) -> Result<Vec<&'a Value>, String> {
    fn walk<'a>(list: &'a Value, at: &str, out: &mut Vec<&'a Value>) -> Result<(), String> {
        let Some(items) = list.as_array() else { return Err(format!("{at}: 배열이어야 합니다")) };
        for (i, n) in items.iter().enumerate() {
            out.push(n);
            if n.is_null() {
                return Err(format!("{at}[{i}]: 노드는 객체여야 합니다"));
            }
            if n.get("type").is_some_and(|t| t == "frame") && crate::js::truthy(n.get("children")) {
                walk(&n["children"], &format!("{at}[{i}].children"), out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    match crate::js::nullish(main.get("children")) {
        None => {}
        Some(children) => walk(children, &format!("{where_}.children"), &mut out)?,
    }
    Ok(out)
}

/// The document's canvas pages as (id, name); a document without `pages` has one implicit page.
pub fn canvas_pages(doc: &Value) -> Vec<(String, Value)> {
    match doc.get("pages").and_then(Value::as_array).filter(|p| !p.is_empty()) {
        Some(pages) => pages.iter().map(|p| (crate::js::string(p.get("id")), p.get("name").cloned().unwrap_or(Value::Null))).collect(),
        None => vec![(String::new(), json!("페이지 1"))],
    }
}

/// The top-level nodes on one canvas page: a node's `page` when that page exists, else the first page.
pub fn nodes_on_page<'a>(doc: &'a Value, page_id: &str) -> Vec<&'a Value> {
    let pages = canvas_pages(doc);
    let page_of = |n: &Value| match n.get("page") {
        Some(p) if pages.iter().any(|(id, _)| p == id.as_str()) => p.as_str().unwrap_or_default().to_string(),
        _ => pages[0].0.clone(),
    };
    doc.get("nodes").and_then(Value::as_array).map(|nodes| nodes.iter().filter(|n| page_of(n) == page_id).collect()).unwrap_or_default()
}

fn id_is(n: &Value, id: &str) -> bool {
    n.get("id").is_some_and(|x| x == id)
}

fn children(n: &Value) -> Option<&Vec<Value>> {
    n.get("children").filter(|c| crate::js::truthy(Some(c))).and_then(Value::as_array)
}

/// The layer with this id, searched depth first through `children`.
pub fn find_node<'a>(nodes: &'a [Value], id: &str) -> Option<&'a Value> {
    for node in nodes {
        if id_is(node, id) {
            return Some(node);
        }
        if let Some(hit) = children(node).and_then(|c| find_node(c, id)) {
            return Some(hit);
        }
    }
    None
}

/// Removes the listed layers wherever they are.
pub fn remove_nodes(nodes: &mut Vec<Value>, ids: &[String]) {
    nodes.retain(|n| !ids.iter().any(|id| id_is(n, id)));
    for n in nodes.iter_mut() {
        if let Some(c) = n.get_mut("children").and_then(Value::as_array_mut) {
            remove_nodes(c, ids);
        }
    }
}

fn place(list: &mut Vec<Value>, items: Vec<Value>, index: Option<usize>) {
    let at = index.unwrap_or(list.len()).min(list.len());
    list.splice(at..at, items);
}

/// Inserts `items` into the children of `parent_id` (top level when `None`) at `index`.
pub fn insert_nodes(nodes: &mut Vec<Value>, parent_id: Option<&str>, items: Vec<Value>, index: Option<usize>) {
    let Some(parent_id) = parent_id else { return place(nodes, items, index) };
    fn go(list: &mut [Value], parent_id: &str, items: &mut Option<Vec<Value>>, index: Option<usize>) {
        for n in list.iter_mut() {
            if id_is(n, parent_id) {
                if let (Some(map), Some(new)) = (n.as_object_mut(), items.as_ref()) {
                    let mut kids = map.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
                    place(&mut kids, new.clone(), index);
                    map.insert("children".into(), Value::Array(kids));
                }
            }
            if let Some(c) = n.get_mut("children").and_then(Value::as_array_mut) {
                go(c, parent_id, items, index);
            }
        }
    }
    let mut items = Some(items);
    go(nodes, parent_id, &mut items, index);
}

/// Moves a node to `index` in the parent's children, counted as if the node were already removed.
pub fn move_node(nodes: &mut Vec<Value>, id: &str, parent_id: Option<&str>, index: usize) {
    let Some(node) = find_node(nodes, id).cloned() else { return };
    remove_nodes(nodes, &[id.to_string()]);
    insert_nodes(nodes, parent_id, vec![node], Some(index));
}

enum Step {
    Index(usize),
    Key(String),
}

/// Where the first object with this id is, searched in JavaScript key order.
fn path_to(value: &Value, id: &str, path: &mut Vec<Step>) -> bool {
    match value {
        Value::Array(items) => items.iter().enumerate().any(|(i, v)| {
            path.push(Step::Index(i));
            path_to(v, id, path) || {
                path.pop();
                false
            }
        }),
        Value::Object(map) => {
            map.get("id").is_some_and(|x| x == id)
                || crate::js::entries(map).into_iter().any(|(k, v)| {
                    path.push(Step::Key(k.clone()));
                    path_to(v, id, path) || {
                        path.pop();
                        false
                    }
                })
        }
        _ => false,
    }
}

/// Every object in the document with this id: layers, breakpoints, variants, and so on.
pub fn find_by_id_mut<'a>(value: &'a mut Value, id: &str) -> Option<&'a mut Map<String, Value>> {
    let mut path = Vec::new();
    if !path_to(value, id, &mut path) {
        return None;
    }
    let mut at = value;
    for step in path {
        at = match step {
            Step::Index(i) => at.get_mut(i)?,
            Step::Key(k) => at.get_mut(k.as_str())?,
        };
    }
    at.as_object_mut()
}

pub fn find_by_id<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
    let mut path = Vec::new();
    if !path_to(value, id, &mut path) {
        return None;
    }
    let mut at = value;
    for step in path {
        at = match step {
            Step::Index(i) => at.get(i)?,
            Step::Key(k) => at.get(k.as_str())?,
        };
    }
    Some(at)
}
