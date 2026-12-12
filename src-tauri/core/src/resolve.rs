//! Resolving the document for display: each instance becomes a frame holding a copy of its main
//! component's layers (ids `<instance>::<layer>`), and a page can be viewed at one breakpoint.

use serde_json::{json, Map, Value};

use crate::components::{hover_target, reachable_states, shown_variant, slot_of, State};
use crate::js;

pub const SEP: &str = "::";

/// What an instance takes from its main unless it sets its own.
const INHERITED: [&str; 12] =
    ["link", "hover", "press", "appear", "loop", "scrollTransform", "scrollSpeed", "ticker", "position", "pin", "scrollSection", "transition"];
/// Instance fields that are only on the main, never on the resolved instance.
const MAIN_ONLY: [&str; 8] = ["component", "breakpoints", "variants", "props", "values", "description", "hoverVariant", "interactions"];

type Node = Map<String, Value>;

/// Applies one override object: its fields replace the node's, `style` merges key by key (`null`
/// removes a key), and `layout: null` removes the stack. Swaps and nested variant choices are applied
/// before expansion (see `lift_structural`).
pub fn apply_override(node: &Node, o: Option<&Value>) -> Node {
    let Some(o) = o.and_then(Value::as_object) else { return node.clone() };
    let mut next = node.clone();
    for (k, v) in js::entries(o) {
        if !["style", "layout", "componentId", "values"].contains(&k.as_str()) {
            next.insert(k.clone(), v.clone());
        }
    }
    if let Some(style) = o.get("style").filter(|s| js::truthy(Some(s))) {
        let mut merged = node.get("style").and_then(Value::as_object).cloned().unwrap_or_default();
        if let Some(style) = style.as_object() {
            for (k, v) in js::entries(style) {
                if v.is_null() {
                    merged.shift_remove(k);
                } else {
                    merged.insert(k.clone(), v.clone());
                }
            }
        }
        next.insert("style".into(), Value::Object(merged));
    }
    match o.get("layout") {
        Some(Value::Null) => {
            next.shift_remove("layout");
        }
        Some(layout) if js::truthy(Some(layout)) => {
            next.insert("layout".into(), layout.clone());
        }
        _ => {}
    }
    next
}

/// Every main component by id; a later main with the same id wins.
fn collect_components(nodes: &[Value], into: &mut Map<String, Value>) {
    for node in nodes {
        if js::truthy(node.get("component")) {
            into.insert(js::string(node.get("id")), node.clone());
        }
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            collect_components(children, into);
        }
    }
}

/// Instance swaps and nested variant choices change which layers a nested instance has, so they are
/// moved onto the nested instance nodes of the main before it is expanded. Keys `<nested>::<layer>`
/// are handed down to that nested instance.
fn lift_structural(layers: &[Value], sources: &[&Map<String, Value>]) -> Vec<Value> {
    layers
        .iter()
        .map(|layer| {
            let kind = layer.get("type");
            if kind.is_some_and(|t| t == "frame") {
                return match layer.get("children").filter(|c| js::truthy(Some(c))).and_then(Value::as_array) {
                    Some(children) => {
                        let mut out = layer.clone();
                        out["children"] = Value::Array(lift_structural(children, sources));
                        out
                    }
                    None => layer.clone(),
                };
            }
            if !kind.is_some_and(|t| t == "instance") {
                return layer.clone();
            }
            let mut next = layer.as_object().cloned().unwrap_or_default();
            let layer_id = js::string(layer.get("id"));
            let prefix = format!("{layer_id}{SEP}");
            for source in sources {
                for (key, o) in js::entries(source) {
                    let component = o.get("componentId");
                    let values = o.get("values");
                    if component.is_none() && values.is_none() {
                        continue;
                    }
                    if *key == layer_id {
                        if let Some(c) = component.filter(|c| next.get("componentId") != Some(c)) {
                            next.insert("componentId".into(), c.clone());
                            next.shift_remove("values");
                            next.shift_remove("variant");
                        }
                        if js::truthy(values) {
                            let mut merged = next.get("values").and_then(Value::as_object).cloned().unwrap_or_default();
                            for (k, v) in values.and_then(Value::as_object).map(js::entries).unwrap_or_default() {
                                merged.insert(k.clone(), v.clone());
                            }
                            next.insert("values".into(), Value::Object(merged));
                            next.shift_remove("variant");
                        }
                    } else if let Some(inner) = key.strip_prefix(&prefix) {
                        let own = next.get("overrides").and_then(|o| o.get(inner));
                        let mut lifted = own.and_then(Value::as_object).cloned().unwrap_or_default();
                        if let Some(c) = component {
                            lifted.insert("componentId".into(), c.clone());
                        }
                        if js::truthy(values) {
                            let mut merged = own.and_then(|o| o.get("values")).and_then(Value::as_object).cloned().unwrap_or_default();
                            for (k, v) in values.and_then(Value::as_object).map(js::entries).unwrap_or_default() {
                                merged.insert(k.clone(), v.clone());
                            }
                            lifted.insert("values".into(), Value::Object(merged));
                        }
                        let mut overrides = next.get("overrides").and_then(Value::as_object).cloned().unwrap_or_default();
                        overrides.insert(inner.to_string(), Value::Object(lifted));
                        next.insert("overrides".into(), Value::Object(overrides));
                    }
                }
            }
            Value::Object(next)
        })
        .collect()
}

struct Expander {
    components: Map<String, Value>,
}

/// `{ ...a, [key]: value }` where `None` is `undefined` (the key is dropped).
fn set(node: &mut Node, key: &str, value: Option<Value>) {
    match value {
        Some(v) => {
            node.insert(key.into(), v);
        }
        None => {
            node.shift_remove(key);
        }
    }
}

/// What an instance root takes from itself rather than from its main.
const OWN: [&str; 10] = ["id", "x", "y", "width", "height", "widthMode", "heightMode", "hidden", "locked", "slot"];

impl Expander {
    fn go(&self, list: &[Value], stack: &[String]) -> Vec<Value> {
        list.iter().map(|n| self.expand_one(n, stack)).collect()
    }

    fn expand_one(&self, value: &Value, stack: &[String]) -> Value {
        let Some(node) = value.as_object() else { return value.clone() };
        if !node.get("type").is_some_and(|t| t == "instance") {
            return match node.get("children").filter(|c| js::truthy(Some(c))).and_then(Value::as_array) {
                None => value.clone(),
                Some(children) => {
                    let mut out = node.clone();
                    out.insert("children".into(), Value::Array(self.go(children, stack)));
                    Value::Object(out)
                }
            };
        }
        let main = js::nullish(node.get("componentId"))
            .filter(|c| js::truthy(Some(c)))
            .and_then(|c| self.components.get(&js::string(Some(c))))
            .and_then(Value::as_object);
        let main = match main {
            Some(m) if !stack.contains(&js::string(m.get("id"))) => m,
            _ => {
                let mut out = Node::new();
                for k in OWN {
                    set(&mut out, k, node.get(k).cloned());
                }
                out.insert("type".into(), json!("frame"));
                out.insert("name".into(), js::nullish(node.get("name")).cloned().unwrap_or(json!("Missing component")));
                out.insert("instanceOf".into(), js::nullish(node.get("componentId")).cloned().unwrap_or(json!("")));
                out.insert("style".into(), json!({ "background": "#ff3b6b22", "border": "1px dashed #ff3b6b" }));
                out.insert("children".into(), json!([]));
                return Value::Object(out);
            }
        };
        let variant_id = shown_variant(main, node);
        let shown = self.instance_view(node, main, &variant_id, stack);
        let hover_id = hover_target(main, node).filter(|h| !h.is_empty());
        let mut out = shown.clone();
        if let Some(h) = hover_id.filter(|h| Some(h) != variant_id.as_ref()) {
            out.insert("hoverState".into(), Value::Object(self.instance_view(node, main, &Some(h), stack)));
        }
        let Some((states, moves)) = reachable_states(main, node) else { return Value::Object(out) };
        let views: Vec<Value> =
            states.iter().enumerate().map(|(i, s)| Value::Object(if i == 0 { shown.clone() } else { self.instance_view(node, main, s, stack) })).collect();
        let moves: Vec<Value> = moves
            .into_iter()
            .map(|m| {
                let go: Map<String, Value> = m.go.iter().map(|(i, j)| (i.to_string(), json!(j))).collect();
                json!({ "ix": m.ix, "go": go })
            })
            .collect();
        out.insert("machine".into(), json!({ "views": views, "moves": moves }));
        Value::Object(out)
    }

    /// The instance as it looks in one variant: main, then that variant's changes, then the instance's own.
    fn instance_view(&self, node: &Node, main: &Node, variant_id: &State, stack: &[String]) -> Node {
        let empty = Map::new();
        let variant = main
            .get("variants")
            .and_then(Value::as_array)
            .and_then(|list| list.iter().find(|v| v.get("id").and_then(Value::as_str) == variant_id.as_deref()))
            .and_then(|v| js::nullish(v.get("overrides")))
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let overrides = js::nullish(node.get("overrides")).and_then(Value::as_object).unwrap_or(&empty);
        let main_id = js::string(main.get("id"));
        let root = apply_override(main, variant.get(&main_id));
        let mut inner = stack.to_vec();
        inner.push(main_id);
        // Slot content is the instance's own layers, so it keeps its ids and is edited like any other layer.
        let mut slots: Vec<(Value, Vec<Value>)> = Vec::new();
        for child in node.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(slot) = slot_of(main, child).filter(|s| js::truthy(Some(s))) {
                match slots.iter_mut().find(|(s, _)| *s == slot) {
                    Some((_, list)) => list.push(child.clone()),
                    None => slots.push((slot, vec![child.clone()])),
                }
            }
        }
        let instance_id = js::string(node.get("id"));
        let prefix = |layer: &Value| self.prefix(layer, variant, overrides, &slots, &instance_id, &inner);

        let mut out = root.clone();
        for k in OWN {
            set(&mut out, k, node.get(k).cloned());
        }
        out.insert("type".into(), json!("frame"));
        set(&mut out, "name", js::nullish(node.get("name")).or(main.get("name")).cloned());
        for k in MAIN_ONLY {
            out.shift_remove(k);
        }
        out.insert("instanceOf".into(), main.get("id").cloned().unwrap_or(Value::Null));
        let mut style = root.get("style").and_then(Value::as_object).cloned().unwrap_or_default();
        for (k, v) in node.get("style").and_then(Value::as_object).map(js::entries).unwrap_or_default() {
            style.insert(k.clone(), v.clone());
        }
        out.insert("style".into(), Value::Object(style));
        set(&mut out, "layout", js::nullish(node.get("layout")).or(root.get("layout")).cloned());
        for k in INHERITED {
            set(&mut out, k, js::nullish(node.get(k)).or(root.get(k)).cloned());
        }
        let children = root.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
        let lifted = lift_structural(children, &[variant, overrides]);
        let expanded: Vec<Value> = self.go(&lifted, &inner).iter().map(prefix).collect();
        out.insert("children".into(), Value::Array(expanded));
        out
    }

    fn prefix(
        &self,
        layer: &Value,
        variant: &Map<String, Value>,
        overrides: &Map<String, Value>,
        slots: &[(Value, Vec<Value>)],
        instance_id: &str,
        inner: &[String],
    ) -> Value {
        let Some(layer_map) = layer.as_object() else { return layer.clone() };
        let id = js::string(layer.get("id"));
        let o = apply_override(&apply_override(layer_map, variant.get(&id)), overrides.get(&id));
        let again = |v: &Value| self.prefix(v, variant, overrides, slots, instance_id, inner);
        let mut out = o.clone();
        out.insert("id".into(), json!(format!("{instance_id}{SEP}{id}")));
        out.shift_remove("component");
        out.shift_remove("expose");
        let content = layer.get("id").and_then(|lid| slots.iter().find(|(s, _)| s == lid)).map(|(_, c)| c);
        let children = match content {
            Some(content) => Some(Value::Array(self.go(content, inner))),
            None => o.get("children").map(|c| match c.as_array() {
                Some(list) => Value::Array(list.iter().map(again).collect()),
                None => c.clone(),
            }),
        };
        set(&mut out, "children", children);
        if let Some(h) = o.get("hoverState").filter(|h| js::truthy(Some(h))) {
            out.insert("hoverState".into(), again(h));
        }
        if let Some(m) = o.get("machine").filter(|m| js::truthy(Some(m))) {
            let mut machine = m.clone();
            if let Some(views) = m.get("views").and_then(Value::as_array) {
                machine["views"] = Value::Array(views.iter().map(again).collect());
            }
            out.insert("machine".into(), machine);
        }
        Value::Object(out)
    }
}

/// Replaces each instance with a frame that holds a copy of its main component's layers.
pub fn expand(nodes: &[Value]) -> Vec<Value> {
    let mut components = Map::new();
    collect_components(nodes, &mut components);
    Expander { components }.go(nodes, &[])
}

/// One instance (or any layer) expanded with the given main components, by id.
pub fn expand_with(node: &Value, components: &Map<String, Value>) -> Value {
    Expander { components: components.clone() }.expand_one(node, &[])
}

fn apply_overrides_deep(node: &Value, overrides: &Map<String, Value>) -> Value {
    let Some(map) = node.as_object() else { return node.clone() };
    let mut o = apply_override(map, overrides.get(&js::string(map.get("id"))));
    if let Some(children) = o.get("children").filter(|c| js::truthy(Some(c))).and_then(Value::as_array) {
        let next: Vec<Value> = children.iter().map(|c| apply_overrides_deep(c, overrides)).collect();
        o.insert("children".into(), Value::Array(next));
    }
    Value::Object(o)
}

/// A page as it looks at one breakpoint.
pub fn breakpoint_view(page: &Value, bp: &Value) -> Value {
    let empty = Map::new();
    let overrides = js::nullish(bp.get("overrides")).and_then(Value::as_object).unwrap_or(&empty);
    let mut out = apply_overrides_deep(page, overrides);
    if let Some(map) = out.as_object_mut() {
        set(map, "width", bp.get("width").cloned());
        map.insert("widthMode".into(), json!("fixed"));
    }
    out
}
