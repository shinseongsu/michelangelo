//! 떨어져 나온 레이어 (`component-detached`): a plain frame with the same structure as a main
//! component, which usually means someone copied an instance's layers instead of using the
//! component, so changes to the component never reach it. The fix turns it back into an instance of
//! that component (with the variant it looks most like), keeping its place and size and carrying
//! its different copy and styles over as overrides.
//!
//! Two layers have the same structure when their layer types and nesting match (a nested instance
//! counts as the layers it draws). Because many small frames share a structure ("a frame with one
//! text"), a match also needs evidence: the same name as the component, or styles that mostly match
//! (at least 80% of the style values compared, with at least three compared) and the same size.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use serde_json::{json, Map, Value};

use super::walk::{spots, Spot};
use super::{display_name, josa, Config, Finding, Fix, Severity};
use crate::js;
use crate::library::places;

pub const RULE: &str = "component-detached";

/// A layer of the main and the layer in the same place of the copy.
type Pair<'a> = (&'a Map<String, Value>, &'a Map<String, Value>);

/// Layout and look keys an instance keeps from the frame it replaces.
const PLACEMENT: [&str; 12] = ["name", "page", "x", "y", "width", "height", "widthMode", "heightMode", "hidden", "locked", "position", "pin"];
const BEHAVIOR: [&str; 7] = ["link", "interactions", "hover", "press", "appear", "scrollSection", "ariaLabel"];

/// Layer structures, hashed: a layer's type and its children's structures in order. A nested
/// instance counts as the frame it draws (its main's layers), so a copy that was detached with its
/// nested instances turned into frames still matches, and so does one that kept them.
struct Shapes<'a> {
    index: HashMap<&'a str, &'a Map<String, Value>>,
    memo: HashMap<*const Map<String, Value>, (u64, usize)>,
}

impl<'a> Shapes<'a> {
    fn of(&mut self, node: &'a Map<String, Value>, depth: usize) -> (u64, usize) {
        if let Some(hit) = self.memo.get(&(node as *const _)) {
            return *hit;
        }
        let mut h = DefaultHasher::new();
        let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
        let main = (kind == "instance").then(|| node.get("componentId").and_then(Value::as_str).and_then(|c| self.index.get(c).copied())).flatten();
        let drawn = match main {
            Some(m) if depth < 32 => m,
            _ => node,
        };
        if main.is_some() { "frame" } else { kind }.hash(&mut h);
        let mut count = 1;
        let children: Vec<&'a Map<String, Value>> =
            drawn.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
        for child in children {
            let (c, n) = self.of(child, depth + 1);
            c.hash(&mut h);
            count += n;
        }
        let out = (h.finish(), count);
        self.memo.insert(node as *const _, out);
        out
    }
}

/// The layers of a tree in document order, paired by position with another tree of the same shape.
fn pairs<'a>(a: &'a Map<String, Value>, b: &'a Map<String, Value>, out: &mut Vec<Pair<'a>>) {
    out.push((a, b));
    let kids = |m: &'a Map<String, Value>| {
        m.get("children").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_object).collect::<Vec<_>>()).unwrap_or_default()
    };
    for (x, y) in kids(a).into_iter().zip(kids(b)) {
        if x.get("type") == Some(&json!("instance")) {
            out.push((x, y));
        } else {
            pairs(x, y, out);
        }
    }
}

fn style(m: &Map<String, Value>) -> Map<String, Value> {
    m.get("style").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// The main's layer styles in one variant: the main's own, with the variant's overrides laid over.
fn variant_style(layer: &Map<String, Value>, variant: Option<&Value>) -> Map<String, Value> {
    let mut s = style(layer);
    let id = js::string(layer.get("id"));
    if let Some(change) = variant.and_then(|v| v.get("overrides")).and_then(|o| o.get(&id)).and_then(|o| o.get("style")).and_then(Value::as_object) {
        for (k, v) in change {
            if v.is_null() {
                s.shift_remove(k);
            } else {
                s.insert(k.clone(), v.clone());
            }
        }
    }
    s
}

/// How many style values are the same, out of how many were compared.
fn likeness(list: &[Pair], variant: Option<&Value>) -> (usize, usize) {
    let (mut same, mut total) = (0, 0);
    for (main, copy) in list {
        let (m, c) = (variant_style(main, variant), style(copy));
        let keys: HashSet<&String> = m.keys().chain(c.keys()).collect();
        for k in keys {
            total += 1;
            if m.get(k) == c.get(k) {
                same += 1;
            }
        }
    }
    (same, total)
}

fn base_name(s: &str) -> String {
    let lower = s.trim().to_lowercase();
    let lower = lower.trim_end_matches(" copy").trim_end_matches(" 복사본");
    lower.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ' || c == '-' || c == '_').to_string()
}

struct Main<'a> {
    id: &'a str,
    node: &'a Map<String, Value>,
}

/// The instance that replaces `copy`: the same place, size, and behavior, the variant it looks like,
/// and its different copy and styles as overrides.
/// What a layer shows, leaf by leaf (copy and pictures), to tell which component a nested copy came from.
fn leaves(node: &Map<String, Value>, out: &mut Vec<String>) {
    let kids: Vec<&Map<String, Value>> = node.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
    if kids.is_empty() {
        out.push(format!("{}|{}|{}", js::string(node.get("type")), js::string(node.get("text")), js::string(node.get("src"))));
    }
    for k in kids {
        leaves(k, out);
    }
}

/// The main component a frame in the copy was drawn from, when a nested instance was detached with it:
/// a main whose layers show the same copy and pictures.
fn drawn_from<'a>(copy: &Map<String, Value>, mains: &[(&'a str, &'a Map<String, Value>)]) -> Option<&'a str> {
    let mut want = Vec::new();
    leaves(copy, &mut want);
    mains
        .iter()
        .find(|(_, m)| {
            let mut got = Vec::new();
            leaves(m, &mut got);
            got == want
        })
        .map(|(id, _)| *id)
}

fn instance_for(copy: &Map<String, Value>, main: &Main, variant: Option<&Value>, list: &[Pair], mains: &[(&str, &Map<String, Value>)]) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), copy.get("id").cloned().unwrap_or(Value::Null));
    out.insert("type".into(), json!("instance"));
    out.insert("componentId".into(), json!(main.id));
    for k in PLACEMENT {
        if let Some(v) = copy.get(k) {
            out.insert(k.into(), v.clone());
        }
    }
    // Behavior the copy took from the component stays with the component.
    for k in BEHAVIOR {
        if let Some(v) = copy.get(k).filter(|v| main.node.get(k) != Some(*v)) {
            out.insert(k.into(), v.clone());
        }
    }
    if let Some(values) = variant.and_then(|v| v.get("values")).filter(|v| js::truthy(Some(v))) {
        out.insert("values".into(), values.clone());
    }
    let mut overrides = Map::new();
    for (i, (m, c)) in list.iter().enumerate() {
        let wanted = style(c);
        let shown = variant_style(m, variant);
        let mut changed = Map::new();
        for (k, v) in &wanted {
            if shown.get(k) != Some(v) {
                changed.insert(k.clone(), v.clone());
            }
        }
        for k in shown.keys().filter(|k| !wanted.contains_key(*k)) {
            changed.insert(k.clone(), Value::Null);
        }
        if i == 0 {
            if !changed.is_empty() {
                out.insert("style".into(), Value::Object(changed));
            }
            continue;
        }
        let mut o = Map::new();
        // A nested instance the copy turned into a frame: keep the component it showed (a swap), not its frame's style.
        if m.get("type").is_some_and(|t| t == "instance") && c.get("type").is_some_and(|t| t != "instance") {
            if let Some(found) = drawn_from(c, mains).filter(|f| m.get("componentId").and_then(Value::as_str) != Some(*f)) {
                o.insert("componentId".into(), json!(found));
            }
            if !o.is_empty() {
                overrides.insert(js::string(m.get("id")), Value::Object(o));
            }
            continue;
        }
        if c.get("text").is_some() && c.get("text") != m.get("text") {
            o.insert("text".into(), c["text"].clone());
        }
        if c.get("src").is_some() && c.get("src") != m.get("src") {
            o.insert("src".into(), c["src"].clone());
        }
        if js::truthy(c.get("hidden")) != js::truthy(m.get("hidden")) {
            o.insert("hidden".into(), json!(js::truthy(c.get("hidden"))));
        }
        if !changed.is_empty() {
            o.insert("style".into(), Value::Object(changed));
        }
        if !o.is_empty() {
            overrides.insert(js::string(m.get("id")), Value::Object(o));
        }
    }
    if !overrides.is_empty() {
        out.insert("overrides".into(), Value::Object(overrides));
    }
    Value::Object(out)
}

/// Frames that look like a main component but are not instances of it.
pub fn check(doc: &Value, config: &Config, page: Option<&str>, out: &mut Vec<Finding>) {
    let severity = config.severity(RULE);
    if severity == Severity::Off {
        return;
    }
    let all = spots(doc, None);
    let mut shapes = Shapes { index: super::walk::layer_index(doc), memo: HashMap::new() };
    // Mains with at least one layer inside, by structure.
    let mut mains: HashMap<u64, Vec<Main>> = HashMap::new();
    for s in all.iter().filter(|s| !s.is_override && js::truthy(s.obj.get("component"))) {
        let (h, count) = shapes.of(s.obj, 0);
        if count >= 2 {
            mains.entry(h).or_default().push(Main { id: s.id.as_str(), node: s.obj });
        }
    }
    if mains.is_empty() {
        return;
    }
    let all_mains: Vec<(&str, &Map<String, Value>)> =
        all.iter().filter(|s| !s.is_override && js::truthy(s.obj.get("component"))).map(|s| (s.id.as_str(), s.obj)).collect();
    let at = places(doc);
    let candidates: Vec<&Spot> = all
        .iter()
        .filter(|s| !s.is_override && page.is_none_or(|p| p == s.page) && !config.skips(&s.page))
        .filter(|s| s.obj.get("type").is_some_and(|t| t == "frame") && !js::truthy(s.obj.get("component")))
        .filter(|s| !at.main.contains_key(s.id.as_str()))
        .collect();
    for s in candidates {
        let (h, _) = shapes.of(s.obj, 0);
        let Some(list) = mains.get(&h) else { continue };
        let name = base_name(&js::string(s.obj.get("name")));
        let mut best: Option<(&Main, Option<&Value>, f64, &str)> = None;
        for main in list {
            let mut paired = Vec::new();
            pairs(main.node, s.obj, &mut paired);
            let same_name = !name.is_empty() && (name == base_name(&js::string(main.node.get("name"))) || name == main.id.to_lowercase());
            // A side that fills or hugs takes its size from where it sits, so only fixed sides are compared.
            let size = |k: &str| {
                let mode = if k == "width" { "widthMode" } else { "heightMode" };
                let fixed = |m: &Map<String, Value>| m.get(mode).and_then(Value::as_str).is_none_or(|v| v == "fixed");
                let (a, b) = (js::finite(main.node.get(k)).unwrap_or(0.0), js::finite(s.obj.get(k)).unwrap_or(0.0));
                !(fixed(main.node) && fixed(s.obj)) || (a - b).abs() <= (a.abs() * 0.05).max(2.0)
            };
            let mut views: Vec<Option<&Value>> = vec![None];
            views.extend(main.node.get("variants").and_then(Value::as_array).into_iter().flatten().map(Some));
            for v in views {
                let (same, total) = likeness(&paired, v);
                let ratio = if total == 0 { 0.0 } else { same as f64 / total as f64 };
                let by_style = total >= 3 && ratio >= 0.8 && size("width") && size("height");
                if !(same_name || by_style) {
                    continue;
                }
                if best.as_ref().is_none_or(|b| ratio > b.2) {
                    best = Some((main, v, ratio, if same_name { "name" } else { "style" }));
                }
            }
        }
        let Some((main, variant, ratio, by)) = best else { continue };
        let mut paired = Vec::new();
        pairs(main.node, s.obj, &mut paired);
        let layer = display_name(s.obj, &s.id);
        let comp = display_name(main.node, main.id);
        let message = format!(
            "'{layer}'{} 메인 컴포넌트 '{comp}'{} 모양이 같은데 인스턴스가 아니에요. 인스턴스로 되돌리면 컴포넌트를 고칠 때 함께 바뀌어요.",
            josa(&layer, "은", "는"),
            josa(&comp, "과", "와")
        );
        let mut f = Finding::new(RULE, severity, s.id.clone(), &s.page, s.loc.clone(), message);
        f.suggestion = Some(format!("{} 인스턴스", main.id));
        f.fix = Some(Fix::set(s.loc.clone(), instance_for(s.obj, main, variant, &paired, &all_mains)));
        f.extra.insert("component".into(), json!(main.id));
        if let Some(v) = variant {
            f.extra.insert("variant".into(), v.get("id").cloned().unwrap_or(Value::Null));
        }
        f.extra.insert("matchedBy".into(), json!(by));
        f.extra.insert("likeness".into(), json!(js::round(ratio, 2)));
        out.push(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{check, read_config, Kind};

    fn doc() -> Value {
        json!({ "version": 2, "nodes": [
            { "id": "btn", "type": "frame", "component": true, "name": "Button", "x": 0, "y": 0, "width": 120, "height": 44,
              "props": [{ "id": "p", "name": "Tone", "type": "variant", "values": ["Primary", "Ghost"] }], "values": { "Tone": "Primary" },
              "variants": [{ "id": "btn-ghost", "values": { "Tone": "Ghost" }, "overrides": { "btn": { "style": { "background": "#ffffff" } } } }],
              "style": { "background": "#3355ff", "borderRadius": 12, "padding": 12 },
              "children": [{ "id": "btn-label", "type": "text", "name": "Label", "x": 0, "y": 0, "width": 96, "height": 20, "text": "확인", "style": { "color": "#ffffff", "fontSize": 16 } }] },
            { "id": "home", "type": "frame", "x": 0, "y": 200, "width": 390, "height": 800, "children": [
                { "id": "copy", "type": "frame", "name": "Frame 12", "x": 20, "y": 20, "width": 120, "height": 44, "link": { "frame": "home" },
                  "style": { "background": "#ffffff", "borderRadius": 12, "padding": 12 },
                  "children": [{ "id": "copy-label", "type": "text", "x": 0, "y": 0, "width": 96, "height": 20, "text": "다음", "style": { "color": "#ffffff", "fontSize": 16 } }] },
                { "id": "named", "type": "frame", "name": "button 2", "x": 20, "y": 80, "width": 300, "height": 60,
                  "children": [{ "id": "named-label", "type": "text", "x": 0, "y": 0, "width": 96, "height": 20, "text": "확인" }] },
                { "id": "box", "type": "frame", "name": "Card", "x": 20, "y": 160, "width": 300, "height": 60, "style": { "background": "#eeeeee" },
                  "children": [{ "id": "box-label", "type": "text", "x": 0, "y": 0, "width": 96, "height": 20, "text": "글", "style": { "fontSize": 13 } }] },
                { "id": "real", "type": "instance", "componentId": "btn", "x": 20, "y": 240, "width": 120, "height": 44 }
            ] }
        ] })
    }

    #[test]
    fn finds_copies_by_style_or_name_and_suggests_the_instance() {
        let report = check(&doc(), Kind::Design, &read_config(None), None);
        let found: Vec<&Finding> = report.findings.iter().filter(|f| f.rule == RULE).collect();
        assert_eq!(found.iter().map(|f| f.node_id.as_str()).collect::<Vec<_>>(), ["copy", "named"]);
        let copy = found[0];
        assert_eq!(copy.extra["variant"], json!("btn-ghost"));
        assert_eq!(copy.extra["matchedBy"], json!("style"));
        let Some(Fix { op: crate::check::FixOp::Set(inst), .. }) = &copy.fix else { panic!() };
        assert_eq!(
            inst,
            &json!({ "id": "copy", "type": "instance", "componentId": "btn", "name": "Frame 12", "x": 20, "y": 20, "width": 120, "height": 44,
                     "link": { "frame": "home" }, "values": { "Tone": "Ghost" }, "overrides": { "btn-label": { "text": "다음" } } })
        );
        assert!(!copy.safe);
        assert_eq!(found[1].extra["matchedBy"], json!("name"));
    }

    #[test]
    fn a_layer_setting_turns_it_off() {
        let mut d = doc();
        d["nodes"][1]["children"][0]["lint"] = json!({ "component-detached": "off" });
        let report = check(&d, Kind::Design, &read_config(None), None);
        assert_eq!(report.findings.iter().filter(|f| f.rule == RULE).count(), 1);
        assert_eq!(report.extra["ignoredByLayer"], json!(1));
    }
}
