//! What gets generated for a layer: a screen (the layer and everything in it, with breakpoints as
//! media queries and the interactions of the instances in it) or a component (a main component as a
//! component of its own, with its properties as props, its variants as data attributes, and states
//! such as Pressed or Disabled as the matching CSS pseudo-classes).

use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::build::{Binding, View, Walker};
use super::ir::{camel, kebab, pascal, pretty_css, Action, Attr, El, Event, Expr, Item, Prop, PropKind, Unit, Var, RESERVED};
use super::FIELD;
use crate::components::{match_variant, merged, set_entries};
use crate::doc::find_node;
use crate::js;
use crate::motion::timing;
use crate::resolve::{breakpoint_view, expand_with};
use crate::tokens::site_css;

const VIEW_ID: &str = "__c";

/// An instance takes its size from itself, so one made here takes the main's.
fn sized(mut inst: Value, main: &Map<String, Value>) -> Value {
    for k in ["width", "height", "widthMode", "heightMode"] {
        if let Some(v) = main.get(k) {
            inst[k] = v.clone();
        }
    }
    inst
}

pub fn mains_of(nodes: &[Value]) -> Map<String, Value> {
    fn collect(list: &[Value], out: &mut Map<String, Value>) {
        for n in list {
            if js::truthy(n.get("component")) {
                out.insert(js::string(n.get("id")), n.clone());
            }
            if let Some(c) = n.get("children").and_then(Value::as_array) {
                collect(c, out);
            }
        }
    }
    let mut out = Map::new();
    collect(nodes, &mut out);
    out
}

fn tokens_for(doc: &Value, css: &str) -> String {
    let uses = css.contains("var(--token-");
    match doc.as_object() {
        Some(d) if uses => {
            let t = site_css(d, false);
            if t.is_empty() {
                t
            } else {
                pretty_css(&t)
            }
        }
        _ => String::new(),
    }
}

fn layer_name(node: &Value) -> String {
    js::string(js::nullish(node.get("name")).or(node.get("id")))
}

/// A screen: the layer `id` with what is inside it. A connected main component gives an example of using it.
pub fn screen(doc: &Value, id: &str, draw_connected: bool) -> Result<Unit, String> {
    let nodes = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let node = find_node(nodes, id).ok_or_else(|| format!("레이어 \"{id}\"을 찾을 수 없습니다"))?;
    let mains = mains_of(nodes);
    let connected_main = js::truthy(node.get("component")) && node.get(FIELD).is_some_and(Value::is_object) && !draw_connected;
    let top_level = nodes.iter().any(|n| n.get("id") == node.get("id"));
    let tree = if connected_main {
        expand_with(&sized(json!({ "id": id, "type": "instance", "componentId": id, "x": 0, "y": 0 }), node.as_object().unwrap_or(&Map::new())), &mains)
    } else {
        let mut root = node.clone();
        root["x"] = json!(0);
        root["y"] = json!(0);
        expand_with(&root, &mains)
    };
    // Each breakpoint covers from its own width up to just below the next larger layout, as in the site.
    let mut bps: Vec<&Value> = tree.get("breakpoints").and_then(Value::as_array).map(|b| b.iter().collect()).unwrap_or_default();
    bps.sort_by(|a, b| js::finite(b.get("width")).partial_cmp(&js::finite(a.get("width"))).unwrap_or(std::cmp::Ordering::Equal));
    let mut queries = Vec::new();
    let mut looks = Vec::new();
    for (i, bp) in bps.iter().enumerate() {
        let upper = if i == 0 { js::finite(tree.get("width")) } else { js::finite(bps[i - 1].get("width")) }.unwrap_or(f64::NAN) - 1.0;
        let q = if i == bps.len() - 1 {
            format!("(max-width:{}px)", js::num(upper))
        } else {
            format!("(min-width:{}px) and (max-width:{}px)", js::string(bp.get("width")), js::num(upper))
        };
        queries.push(q);
        looks.push(breakpoint_view(&tree, bp));
    }
    let base = layer_name(node);
    let mut name = pascal(&base);
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        name = format!("Screen{name}");
    }
    if connected_main {
        name.push_str("Example");
    }
    let class = Some(kebab(&base)).filter(|k| !k.is_empty()).unwrap_or_else(|| "screen".into());
    let mut w = Walker::new(&mains, nodes, &class);
    w.draw_connected = draw_connected;
    w.page_root = top_level && !js::truthy(node.get("component")) && node.get("type").is_some_and(|t| t == "frame");
    let views: Vec<View> = queries
        .iter()
        .zip(looks.iter())
        .map(|(q, l)| View {
            media: Some(q.clone()),
            scope: String::new(),
            own: true,
            node: Some(l),
            parent: None,
            from: None,
            from_parent: None,
            timing: None,
            state: None,
        })
        .collect();
    let root = w.walk(&tree, None, &views, false, true, connected_main);
    let css = w.sheet.text();
    Ok(Unit {
        name,
        class: w.prefix.clone(),
        props: vec![],
        vars: w.vars,
        root,
        imports: w.imports,
        tokens: tokens_for(doc, &css),
        sheet: w.sheet,
        todos: w.todos,
        examples: vec![],
        notes: w.notes,
    })
}

/// The pseudo-class a state value stands for.
fn pseudo(value: &str) -> Option<&'static str> {
    match value.to_ascii_lowercase().as_str() {
        "hover" | "hovered" => Some(":hover"),
        "pressed" | "active" | "press" => Some(":active"),
        "focus" | "focused" => Some(":focus-visible"),
        _ => None,
    }
}

fn attr_value(v: &Value) -> String {
    js::string(Some(v)).replace('\\', "\\\\").replace('"', "\\\"")
}

/// A main component as its own component.
pub fn component(doc: &Value, id: &str, draw_connected: bool) -> Result<Unit, String> {
    let nodes = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let raw = find_node(nodes, id).ok_or_else(|| format!("레이어 \"{id}\"을 찾을 수 없습니다"))?;
    let main = raw.as_object().filter(|m| js::truthy(m.get("component"))).ok_or_else(|| format!("\"{id}\"는 메인 컴포넌트가 아닙니다 (component: true)"))?;
    let mains = mains_of(nodes);
    let code = main.get(FIELD).and_then(Value::as_object);
    let mapping = code.and_then(|c| c.get("props")).and_then(Value::as_object);
    let base = layer_name(raw);
    let mut name = pascal(&base);
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        name = format!("Component{name}");
    }
    let class = Some(kebab(&base)).filter(|k| !k.is_empty()).unwrap_or_else(|| "component".into());

    // Props: the code connection's names when there is one, else the design names in camelCase.
    let mut props: Vec<Prop> = Vec::new();
    let mut bindings: HashMap<String, Vec<Binding>> = HashMap::new();
    let mut maps: HashMap<String, Map<String, Value>> = HashMap::new();
    let children_of = main.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    for (i, p) in main.get("props").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).enumerate() {
        let design = js::string(p.get("name"));
        let m = mapping.and_then(|m| m.get(&design));
        let mut code_name = m.and_then(|m| m.get("prop")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| camel(&design));
        if code_name.is_empty() {
            code_name = format!("prop{}", i + 1);
        }
        if RESERVED.contains(&code_name.as_str()) {
            code_name.push_str("Prop");
        }
        while props.iter().any(|x| x.name == code_name) {
            code_name.push('2');
        }
        let map = m.and_then(|m| m.get("map")).and_then(Value::as_object).cloned().unwrap_or_default();
        let to_code = |v: &Value| map.get(&js::string(Some(v))).cloned().unwrap_or_else(|| v.clone());
        let layer = js::string(p.get("layer"));
        let layer_node = find_node(children_of, &layer);
        let kind_of = p.get("type").and_then(Value::as_str).unwrap_or_default();
        let (kind, default) = match kind_of {
            "variant" => {
                let values: Vec<Value> = p.get("values").and_then(Value::as_array).into_iter().flatten().map(&to_code).collect();
                let own = main.get("values").and_then(|v| v.get(&design)).or_else(|| p.get("values").and_then(|v| v.get(0)));
                (PropKind::Enum(values), own.map(to_code).unwrap_or(Value::Null))
            }
            "text" => (PropKind::Text, Value::String(js::string(layer_node.and_then(|l| l.get("text"))))),
            "boolean" => (PropKind::Bool, Value::Bool(!js::truthy(layer_node.and_then(|l| l.get("hidden"))))),
            "swap" | "slot" => (PropKind::Node, Value::Null),
            _ => continue,
        };
        let binding = match kind_of {
            "text" => Some(Binding::Text(code_name.clone())),
            "boolean" => Some(Binding::Bool(code_name.clone())),
            "swap" => Some(Binding::Swap(code_name.clone())),
            "slot" => Some(Binding::Slot(code_name.clone())),
            _ => None,
        };
        if let Some(b) = binding {
            bindings.entry(layer).or_default().push(b);
        }
        maps.insert(design.clone(), map);
        props.push(Prop { name: code_name, kind, default, design });
    }
    let code_of = |design: &str, v: &Value| maps.get(design).and_then(|m| m.get(&js::string(Some(v)))).cloned().unwrap_or_else(|| v.clone());
    let prop_of = |design: &str| props.iter().find(|p| p.design == design).map(|p| p.name.clone());

    // Every variant drawn as an instance would show it.
    let entries = set_entries(main);
    let trees: Vec<Value> = entries
        .iter()
        .map(|(vid, _)| {
            let mut inst = sized(json!({ "id": VIEW_ID, "type": "instance", "componentId": id, "x": 0, "y": 0 }), main);
            if let Some(v) = vid {
                inst["variant"] = json!(v);
            }
            // The component's own interactions and hover variant are written below as props, state, and CSS.
            let mut tree = expand_with(&inst, &mains);
            if let Some(t) = tree.as_object_mut() {
                t.shift_remove("machine");
                t.shift_remove("hoverState");
            }
            tree
        })
        .collect();
    let variant_props: Vec<(String, String)> =
        props.iter().filter(|p| matches!(p.kind, PropKind::Enum(_))).map(|p| (p.design.clone(), p.name.clone())).collect();

    // Interactions that change a variant property keep it in a state variable that starts at the prop.
    let mut vars: Vec<Var> = Vec::new();
    let mut events: Vec<(Event, Action)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let held = |vars: &mut Vec<Var>, design: &str| -> Option<String> {
        let prop = prop_of(design)?;
        let var = format!("cur{}", pascal(&prop));
        if !vars.iter().any(|v| v.name == var) {
            vars.push(Var { name: var.clone(), init: Value::Null, from_prop: Some(prop) });
        }
        Some(var)
    };
    let main_values: Map<String, Value> = entries.first().map(|(_, v)| v.clone()).unwrap_or_default();
    for ix in main.get("interactions").and_then(Value::as_array).into_iter().flatten() {
        let on = ix.get("on").and_then(Value::as_str).unwrap_or("tap");
        let Some(to) = ix.get("to").and_then(Value::as_object) else {
            notes.push(format!("\"{on}\" 상호작용(오버레이나 변형 id)은 코드로 옮기지 않았습니다"));
            continue;
        };
        if !["tap", "press", "mouseEnter", "mouseLeave"].contains(&on) {
            notes.push(format!("\"{on}\" 상호작용은 코드로 옮기지 않았습니다"));
            continue;
        }
        for (design, target) in to {
            let Some(var) = held(&mut vars, design) else { continue };
            let values: Vec<Value> = main
                .get("props")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|p| p.get("name").and_then(Value::as_str) == Some(design.as_str()))
                .and_then(|p| p.get("values"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let target_code = code_of(design, target);
            let from = ix.get("from").and_then(|f| f.get(design));
            let start = main_values.get(design).map(|v| code_of(design, v)).unwrap_or(Value::Null);
            let sources: Vec<Value> = match from {
                Some(f) => vec![code_of(design, f)],
                None => values.iter().map(|v| code_of(design, v)).filter(|v| *v != target_code).collect(),
            };
            let forward: Vec<(Value, Value)> = sources.iter().map(|s| (s.clone(), target_code.clone())).collect();
            let back_to = from.map(|f| code_of(design, f)).unwrap_or(start);
            let back = vec![(target_code.clone(), back_to)];
            let act = |table: Vec<(Value, Value)>| Action { var: var.clone(), table };
            match on {
                "tap" => {
                    let mut t = forward.clone();
                    if ix.get("toggle") != Some(&Value::Bool(false)) {
                        t.extend(back.clone());
                    }
                    events.push((Event::Click, act(t)));
                }
                "press" => {
                    events.push((Event::Down, act(forward.clone())));
                    events.push((Event::Up, act(back.clone())));
                }
                "mouseEnter" => events.push((Event::Enter, act(forward.clone()))),
                _ => events.push((Event::Leave, act(forward.clone()))),
            }
        }
    }
    let value_expr = |design: &str, vars: &[Var]| -> Option<Expr> {
        let prop = prop_of(design)?;
        let var = format!("cur{}", pascal(&prop));
        Some(if vars.iter().any(|v| v.name == var) { Expr::Var(var) } else { Expr::Prop(prop) })
    };

    // The state property: a variant property with values such as Pressed or Disabled.
    let state_prop = variant_props.iter().find(|(design, _)| {
        main.get("props").and_then(Value::as_array).into_iter().flatten().any(|p| {
            p.get("name").and_then(Value::as_str) == Some(design.as_str())
                && p.get("values").and_then(Value::as_array).into_iter().flatten().any(|v| v.as_str().and_then(pseudo).is_some())
        })
    });
    let lower = base.to_ascii_lowercase();
    let pressable = state_prop.is_some() || lower.contains("button") || main.get("interactions").is_some_and(|i| js::truthy(Some(i)));
    let is_button = pressable && !lower.contains("field") && !lower.contains("card");

    let sel = |values: &Map<String, Value>| -> String {
        let mut s = format!(".{class}");
        for (design, prop) in &variant_props {
            if let Some(v) = values.get(design) {
                s.push_str(&format!("[data-{}=\"{}\"]", kebab(prop), attr_value(&code_of(design, v))));
            }
        }
        s
    };
    let own_timing = js::truthy(main.get("transition")).then(|| timing(main.get("transition"), None));
    let mut views: Vec<View> = Vec::new();
    for (k, (_, values)) in entries.iter().enumerate().skip(1) {
        let mut v = View::scoped(sel(values), true, &trees[k]);
        v.timing = own_timing.clone();
        views.push(v);
    }
    // A state such as Pressed also shows while the component is pressed in its default state.
    if let Some((design, _)) = state_prop {
        let first = main
            .get("props")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|p| p.get("name").and_then(Value::as_str) == Some(design.as_str()))
            .and_then(|p| p.get("values"))
            .and_then(|v| v.get(0))
            .cloned()
            .unwrap_or(Value::Null);
        for (k, (_, values)) in entries.iter().enumerate() {
            let Some(p) = values.get(design).and_then(Value::as_str).and_then(pseudo) else { continue };
            let mut start = values.clone();
            start.insert(design.clone(), first.clone());
            let Some(j) = entries.iter().position(|(_, v)| *v == start) else { continue };
            if j == k {
                continue;
            }
            let mut v = View::scoped(format!("{}{p}", sel(&start)), true, &trees[k]);
            v.from = Some(&trees[j]);
            v.timing = own_timing.clone();
            views.push(v);
        }
    }
    if let Some(hover) = main.get("hoverVariant").filter(|h| js::truthy(Some(h))) {
        for (k, (_, values)) in entries.iter().enumerate() {
            let target = match hover.as_str() {
                Some(vid) => entries.iter().position(|(id, _)| id.as_deref() == Some(vid)),
                None => {
                    let (t, exact) = match_variant(main, &merged(values.clone(), Some(hover)));
                    exact.then(|| entries.iter().position(|(id, _)| *id == t)).flatten()
                }
            };
            let Some(j) = target.filter(|j| *j != k) else { continue };
            let mut v = View::scoped(format!("{}:hover", sel(values)), true, &trees[j]);
            v.from = Some(&trees[k]);
            v.timing = Some(own_timing.clone().unwrap_or_else(crate::motion::legacy_hover));
            views.push(v);
        }
    }

    let mut w = Walker::new(&mains, nodes, &class);
    w.bindings = bindings;
    w.draw_connected = draw_connected;
    w.strip = format!("{VIEW_ID}{}", crate::resolve::SEP);
    let mut root = w.walk(&trees[0], None, &views, false, true, false);
    // A button cannot hold links or other buttons.
    let is_button = is_button && !root.iter().any(|r| matches!(r, Item::El(e) if e.children.iter().any(super::build::holds_control)));
    if let Some(Item::El(el)) = root.iter_mut().find(|i| matches!(i, Item::El(_))) {
        decorate_root(el, is_button, &variant_props, &vars, &value_expr, state_prop.map(|s| s.0.as_str()), main, &code_of);
        el.on.extend(events);
        super::build::make_pressable(el, &base, super::build::has_text(main));
    }
    notes.append(&mut w.notes);
    vars.append(&mut w.vars);
    let examples = entries
        .iter()
        .map(|(_, values)| variant_props.iter().filter_map(|(design, prop)| Some((prop.clone(), code_of(design, values.get(design)?)))).collect())
        .collect();
    let css = w.sheet.text();
    Ok(Unit {
        name,
        class: w.prefix.clone(),
        props,
        vars,
        root,
        imports: w.imports,
        tokens: tokens_for(doc, &css),
        sheet: w.sheet,
        todos: w.todos,
        examples,
        notes,
    })
}

#[allow(clippy::too_many_arguments)]
fn decorate_root(
    el: &mut El,
    is_button: bool,
    variant_props: &[(String, String)],
    vars: &[Var],
    value_expr: &dyn Fn(&str, &[Var]) -> Option<Expr>,
    state: Option<&str>,
    main: &Map<String, Value>,
    code_of: &dyn Fn(&str, &Value) -> Value,
) {
    if is_button && el.tag == "div" {
        el.tag = "button".into();
        el.attrs.insert(0, ("type".into(), Attr::Static("button".into())));
    }
    for (design, prop) in variant_props {
        if let Some(e) = value_expr(design, vars) {
            el.attrs.push((format!("data-{}", kebab(prop)), Attr::Dynamic(e)));
        }
    }
    if el.tag != "button" {
        return;
    }
    let Some(state) = state else { return };
    let disabled = main
        .get("props")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|p| p.get("name").and_then(Value::as_str) == Some(state))
        .and_then(|p| p.get("values"))
        .and_then(Value::as_array)
        .and_then(|vals| vals.iter().find(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case("disabled"))).cloned());
    if let (Some(d), Some(Expr::Prop(p) | Expr::Var(p))) = (disabled, value_expr(state, vars)) {
        el.attrs.push(("disabled".into(), Attr::Dynamic(Expr::Is(p, code_of(state, &d)))));
    }
}
