//! Walking the layer tree of a document (`nodes`, each with `children`).

use serde_json::{Map, Value};

/// The top-level layer list of a document.
pub fn nodes(doc: &Value) -> &[Value] {
    doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// The first layer with this id, depth first.
pub fn find<'a>(doc: &'a Value, id: &str) -> Option<&'a Map<String, Value>> {
    michelangelo_core::doc::find_node(nodes(doc), id).and_then(Value::as_object)
}

/// Calls `f` on every layer, parents before their children.
pub fn each_mut(doc: &mut Value, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    fn walk(list: &mut [Value], f: &mut dyn FnMut(&mut Map<String, Value>)) {
        for n in list.iter_mut() {
            let Some(o) = n.as_object_mut() else { continue };
            f(o);
            if let Some(children) = o.get_mut("children").and_then(Value::as_array_mut) {
                walk(children, f);
            }
        }
    }
    if let Some(list) = doc.get_mut("nodes").and_then(Value::as_array_mut) {
        walk(list, f);
    }
}

/// Calls `f` on every layer, read only.
pub fn each(doc: &Value, f: &mut dyn FnMut(&Map<String, Value>)) {
    fn walk(list: &[Value], f: &mut dyn FnMut(&Map<String, Value>)) {
        for n in list.iter().filter_map(Value::as_object) {
            f(n);
            if let Some(children) = n.get("children").and_then(Value::as_array) {
                walk(children, f);
            }
        }
    }
    walk(nodes(doc), f);
}

/// Changes every layer with one of these ids.
pub fn update(doc: &mut Value, ids: &[&str], f: &mut dyn FnMut(&mut Map<String, Value>)) {
    each_mut(doc, &mut |n| {
        if n.get("id").and_then(Value::as_str).is_some_and(|id| ids.contains(&id)) {
            f(n);
        }
    });
}

/// Ids of every instance of a main component.
pub fn instances_of(doc: &Value, main_id: &str) -> Vec<String> {
    let mut out = Vec::new();
    each(doc, &mut |n| {
        if n.get("type").is_some_and(|t| t == "instance") && n.get("componentId").is_some_and(|c| c == main_id) {
            out.push(n.get("id").and_then(Value::as_str).unwrap_or_default().to_string());
        }
    });
    out
}

/// Every layer inside a main component, descending into frames only.
pub fn layers_of(main: &Map<String, Value>) -> Vec<&Map<String, Value>> {
    fn walk<'a>(list: &'a [Value], out: &mut Vec<&'a Map<String, Value>>) {
        for n in list.iter().filter_map(Value::as_object) {
            out.push(n);
            if n.get("type").is_some_and(|t| t == "frame") {
                if let Some(children) = n.get("children").and_then(Value::as_array) {
                    walk(children, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    if let Some(children) = main.get("children").and_then(Value::as_array) {
        walk(children, &mut out);
    }
    out
}
