//! Where a token, a main component, or one of its variants is used, and what changing it would
//! touch; and the tokens, components, and variants nothing uses. Generated frames (token palette,
//! spec sheets) do not count.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{json, Map, Value};

use super::{page_names, places, Places};
use crate::check::display_name;
use crate::check::walk::{layer_index, spots, Spot};
use crate::components::{hover_target, reachable_states, shown_variant, states_with, State};
use crate::js;
use crate::resolve::SEP;

/// What to look for.
#[derive(Debug, Clone)]
pub enum Query {
    Token(String),
    /// A main component; `variant` or `values` narrow it to instances showing that variant.
    Component {
        id: String,
        variant: Option<String>,
        values: Option<Map<String, Value>>,
        /// With `values`: any variant whose values include these, instead of filling the properties
        /// left out with the main's values.
        partial: bool,
    },
}

impl Query {
    pub fn from_args(args: &Value) -> Result<Query, String> {
        let s = |k: &str| args.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        match (s("token"), s("component")) {
            (Some(t), None) => Ok(Query::Token(t.strip_prefix("var(--token-").and_then(|t| t.strip_suffix(')')).unwrap_or(&t).to_string())),
            (None, Some(c)) => Ok(Query::Component {
                id: c,
                variant: s("variant"),
                values: args.get("values").and_then(Value::as_object).cloned(),
                partial: args.get("partial").and_then(Value::as_bool).unwrap_or(false),
            }),
            _ => Err("token이나 component 중 하나를 주세요".into()),
        }
    }
}

/// The string values of a token in every mode, with their key below the token (`value`, `dark`, `values.<mode>`).
fn token_strings(t: &Value) -> Vec<(String, &str)> {
    let mut out: Vec<(String, &str)> = ["value", "dark"].iter().filter_map(|k| Some((k.to_string(), t.get(*k)?.as_str()?))).collect();
    for (m, v) in t.get("values").and_then(Value::as_object).into_iter().flatten() {
        if let Some(v) = v.as_str() {
            out.push((format!("values.{m}"), v));
        }
    }
    out
}

/// The spots outside generated frames.
fn real_spots(doc: &Value) -> Vec<Spot<'_>> {
    spots(doc, None)
}

/// Every string in an object, with its path below it; a layer's children and override lists are
/// their own spots, so they are skipped.
fn strings<'a>(obj: &'a Map<String, Value>, layer: bool, out: &mut Vec<(Vec<String>, &'a str)>) {
    fn walk<'a>(v: &'a Value, at: &mut Vec<String>, out: &mut Vec<(Vec<String>, &'a str)>) {
        match v {
            Value::String(s) if !s.starts_with("data:") => out.push((at.clone(), s)),
            Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| {
                at.push(format!("[{i}]"));
                walk(x, at, out);
                at.pop();
            }),
            Value::Object(m) => m.iter().for_each(|(k, x)| {
                at.push(k.clone());
                walk(x, at, out);
                at.pop();
            }),
            _ => {}
        }
    }
    for (k, v) in obj {
        if layer && matches!(k.as_str(), "children" | "overrides" | "breakpoints" | "variants" | "id" | "name" | "text") {
            continue;
        }
        let mut at = vec![k.clone()];
        walk(v, &mut at, out);
    }
}

/// For an override that picks a nested instance's variant (`values`), the component it picks from:
/// the swap in the override, else the nested instance layer's own component.
fn picked_component<'a>(spot: &Spot<'a>) -> Option<&'a str> {
    if !spot.is_override || !spot.obj.get("values").is_some_and(Value::is_object) {
        return None;
    }
    spot.obj
        .get("componentId")
        .and_then(Value::as_str)
        .or_else(|| spot.layer.filter(|l| l.get("type").is_some_and(|t| t == "instance")).and_then(|l| l.get("componentId")).and_then(Value::as_str))
}

fn dotted(parts: &[String]) -> String {
    let mut out = String::new();
    for p in parts {
        if !p.starts_with('[') && !out.is_empty() {
            out.push('.');
        }
        out.push_str(p);
    }
    out
}

/// Whether a string uses the token: `var(--token-<id>)` or `var(--token-<id>, fallback)`.
pub fn uses_token(s: &str, id: &str) -> bool {
    let needle = format!("var(--token-{id}");
    let mut rest = s;
    while let Some(i) = rest.find(&needle) {
        let after = &rest[i + needle.len()..];
        if after.starts_with(')') || after.trim_start().starts_with(',') {
            return true;
        }
        rest = after;
    }
    false
}

/// Every token id a string names.
fn token_ids(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("var(--token-") {
        let after = &rest[i + "var(--token-".len()..];
        let len = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(after.len());
        if len > 0 {
            out.push(&after[..len]);
        }
        rest = &after[len..];
    }
    out
}

fn main_of<'a>(at: &Places<'a>, spot: &Spot) -> Option<&'a str> {
    at.main.get(spot.id.split(SEP).next().unwrap_or(&spot.id)).copied()
}

fn entry(spot: &Spot, at: &Places, via: Option<&str>, path: &str) -> Map<String, Value> {
    let mut o = Map::new();
    let leaf = spot.id.rsplit(SEP).next().unwrap_or(&spot.id);
    o.insert("nodeId".into(), json!(spot.id));
    if let Some(l) = spot.layer {
        o.insert("name".into(), json!(display_name(l, leaf)));
    }
    o.insert("page".into(), json!(spot.page));
    o.insert("path".into(), json!(path));
    if let Some(v) = via {
        o.insert("via".into(), json!(v));
    }
    if let Some(c) = &spot.context {
        o.insert("context".into(), json!(c));
    }
    if let Some(m) = main_of(at, spot) {
        o.insert("inComponent".into(), json!(m));
    }
    o
}

/// Instances of each main, direct and through swaps, counted per main id (for impact).
fn instance_counts(doc: &Value) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for s in real_spots(doc) {
        if !s.is_override && s.obj.get("type").is_some_and(|t| t == "instance") {
            *out.entry(js::string(s.obj.get("componentId"))).or_insert(0) += 1;
        }
        if s.is_override {
            if let Some(c) = s.obj.get("componentId").and_then(Value::as_str) {
                *out.entry(c.to_string()).or_insert(0) += 1;
            }
        }
    }
    out
}

/// Mains that contain the given ones (directly or further out), with how many instances each has.
fn through_components(doc: &Value, start: &[String], counts: &HashMap<String, usize>) -> Vec<Value> {
    let at = places(doc);
    let mut parents: HashMap<String, HashSet<String>> = HashMap::new();
    for s in real_spots(doc) {
        let used = if s.is_override || s.obj.get("type").is_some_and(|t| t == "instance") { s.obj.get("componentId").and_then(Value::as_str) } else { None };
        if let (Some(used), Some(owner)) = (used, main_of(&at, &s)) {
            if used != owner {
                parents.entry(used.to_string()).or_default().insert(owner.to_string());
            }
        }
    }
    let index = layer_index(doc);
    let mut seen: HashSet<String> = start.iter().cloned().collect();
    let mut queue: Vec<String> = start.to_vec();
    let mut out = Vec::new();
    while let Some(id) = queue.pop() {
        let mut next: Vec<&String> = parents.get(&id).into_iter().flatten().collect();
        next.sort();
        for p in next {
            if seen.insert(p.clone()) {
                let name = index.get(p.as_str()).map(|m| display_name(m, p)).unwrap_or_else(|| p.clone());
                out.push(json!({ "id": p, "name": name, "instances": counts.get(p).copied().unwrap_or(0) }));
                queue.push(p.clone());
            }
        }
    }
    out
}

fn by_page(doc: &Value, list: &[Map<String, Value>]) -> Value {
    let names = page_names(doc);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for u in list {
        *counts.entry(js::string(u.get("page"))).or_insert(0) += 1;
    }
    let order: Vec<String> = names.keys().cloned().collect();
    let mut rows: Vec<(usize, Value)> = counts
        .into_iter()
        .map(|(p, n)| {
            (order.iter().position(|x| *x == p).unwrap_or(usize::MAX), json!({ "page": p, "name": names.get(&p).cloned().unwrap_or(Value::Null), "count": n }))
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    Value::Array(rows.into_iter().map(|r| r.1).collect())
}

fn listed(list: Vec<Map<String, Value>>, limit: Option<usize>) -> (Value, Option<usize>) {
    let shown = limit.unwrap_or(usize::MAX).min(list.len());
    let more = (shown < list.len()).then(|| list.len() - shown);
    (Value::Array(list.into_iter().take(shown).map(Value::Object).collect()), more)
}

/// Finds the usages. The result has `usages` (at most `limit`, default all), `count`, `byPage`,
/// and `affected`: what a change would reach, including instances of components that contain it.
pub fn find(doc: &Value, query: &Query, limit: Option<usize>) -> Result<Value, String> {
    let at = places(doc);
    let index = layer_index(doc);
    let counts = instance_counts(doc);
    match query {
        Query::Token(id) => {
            let token = doc.get("tokens").and_then(Value::as_array).into_iter().flatten().find(|t| t.get("id").is_some_and(|x| x == id.as_str()));
            let Some(token) = token else { return Err(format!("토큰 \"{id}\"을 찾을 수 없습니다")) };
            let mut list = Vec::new();
            for s in real_spots(doc) {
                let mut found = Vec::new();
                strings(s.obj, !s.is_override, &mut found);
                for (parts, value) in found {
                    if uses_token(value, id) {
                        let via = dotted(&parts);
                        let path = format!("{}.{via}", s.loc.dotted());
                        let mut e = entry(&s, &at, Some(&via), &path);
                        e.insert("value".into(), json!(value));
                        list.push(e);
                    }
                }
            }
            let mut tokens = Vec::new();
            for (i, t) in doc.get("tokens").and_then(Value::as_array).into_iter().flatten().enumerate() {
                for (k, v) in token_strings(t) {
                    if uses_token(v, id) {
                        tokens.push(json!({ "token": t.get("id"), "path": format!("tokens[{i}].{k}") }));
                    }
                }
            }
            let mut mains: Vec<String> = list.iter().filter_map(|u| u.get("inComponent").and_then(Value::as_str).map(str::to_string)).collect();
            mains.sort();
            mains.dedup();
            let mut components: Vec<Value> = mains
                .iter()
                .map(|m| json!({ "id": m, "name": index.get(m.as_str()).map(|l| display_name(l, m)).unwrap_or_else(|| m.clone()), "instances": counts.get(m).copied().unwrap_or(0) }))
                .collect();
            components.extend(through_components(doc, &mains, &counts));
            let instances: usize = components.iter().filter_map(|c| c["instances"].as_u64()).sum::<u64>() as usize;
            let (usages, more) = listed(list.clone(), limit);
            let mut out = json!({
                "token": { "id": id, "name": token.get("name"), "kind": token.get("kind"), "value": token.get("value"), "dark": token.get("dark") },
                "count": list.len(), "byPage": by_page(doc, &list), "usages": usages,
                "affected": { "layers": list.len(), "components": components, "instances": instances, "tokens": tokens },
            });
            if let Some(m) = more {
                out["truncated"] = json!(m);
            }
            Ok(out)
        }
        Query::Component { id, variant, values, partial } => {
            let Some(main) = index.get(id.as_str()).copied().filter(|m| js::truthy(m.get("component"))) else {
                return Err(format!("메인 컴포넌트 \"{id}\"을 찾을 수 없습니다"));
            };
            let wanted: Option<Vec<State>> = match (variant, values) {
                (Some(v), _)
                    if main.get("variants").and_then(Value::as_array).is_some_and(|l| l.iter().any(|x| x.get("id").is_some_and(|i| i == v.as_str()))) =>
                {
                    Some(vec![Some(v.clone())])
                }
                (Some(v), _) if v == id => Some(vec![None]),
                (Some(v), _) => return Err(format!("\"{id}\"에 변형 \"{v}\"이 없습니다")),
                (None, Some(values)) if *partial => Some(states_with(main, values)),
                (None, Some(values)) => Some(vec![shown_variant(main, &json!({ "values": values }).as_object().cloned().unwrap_or_default())]),
                (None, None) => None,
            };
            let label = |state: &State| -> Value { state.as_ref().map_or(Value::Null, |s| json!(s)) };
            let mut list = Vec::new();
            for s in real_spots(doc) {
                if !s.is_override && s.obj.get("type").is_some_and(|t| t == "instance") && s.obj.get("componentId").is_some_and(|c| c == id.as_str()) {
                    let shown = shown_variant(main, s.obj);
                    if wanted.as_ref().is_some_and(|w| !w.contains(&shown)) {
                        continue;
                    }
                    let mut e = entry(&s, &at, Some("instance"), &s.loc.dotted());
                    e.insert("variant".into(), label(&shown));
                    if let Some(v) = s.obj.get("values") {
                        e.insert("values".into(), v.clone());
                    }
                    if let Some(slot) = s.obj.get("slot") {
                        e.insert("slot".into(), slot.clone());
                    }
                    list.push(e);
                } else if s.is_override && s.obj.get("componentId").is_some_and(|c| c == id.as_str()) && wanted.is_none() {
                    list.push(entry(&s, &at, Some("swap"), &format!("{}.componentId", s.loc.dotted())));
                } else if picked_component(&s) == Some(id.as_str()) {
                    // An outer instance picks this nested instance's variant.
                    let shown = shown_variant(main, s.obj);
                    if wanted.as_ref().is_some_and(|w| !w.contains(&shown)) {
                        continue;
                    }
                    let mut e = entry(&s, &at, Some("values"), &format!("{}.values", s.loc.dotted()));
                    e.insert("variant".into(), label(&shown));
                    e.insert("values".into(), s.obj["values"].clone());
                    list.push(e);
                }
            }
            let preferred: Vec<Value> = index
                .iter()
                .filter(|(_, m)| js::truthy(m.get("component")))
                .flat_map(|(mid, m)| {
                    m.get("props")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter(|p| p.get("preferred").and_then(Value::as_array).is_some_and(|l| l.iter().any(|x| x == id.as_str())))
                        .map(move |p| json!({ "component": mid, "prop": p.get("name") }))
                })
                .collect();
            let start = vec![id.clone()];
            let components = through_components(doc, &start, &counts);
            let indirect: usize = components.iter().filter_map(|c| c["instances"].as_u64()).sum::<u64>() as usize;
            let mut variants = Map::new();
            for u in &list {
                if let Some(v) = u.get("variant") {
                    let key = v.as_str().unwrap_or(id).to_string();
                    let n = variants.get(&key).and_then(Value::as_u64).unwrap_or(0);
                    variants.insert(key, json!(n + 1));
                }
            }
            let (usages, more) = listed(list.clone(), limit);
            let mut out = json!({
                "component": { "id": id, "name": display_name(main, id) },
                "count": list.len(), "byPage": by_page(doc, &list), "byVariant": variants, "usages": usages,
                "affected": { "direct": list.len(), "components": components, "throughComponents": indirect, "preferredIn": preferred },
            });
            match wanted.as_deref() {
                Some([one]) if !partial => out["variant"] = label(one),
                Some(many) => out["variants"] = Value::Array(many.iter().map(label).collect()),
                None => {}
            }
            if let Some(m) = more {
                out["truncated"] = json!(m);
            }
            Ok(out)
        }
    }
}

/// Tokens no layer or token uses, main components without instances, and variants no instance
/// shows, hovers to, or reaches through its interactions.
pub fn unused(doc: &Value) -> Value {
    let mut used_tokens: HashSet<String> = HashSet::new();
    let mut used_components: HashSet<String> = HashSet::new();
    let mut shown: HashMap<String, HashSet<State>> = HashMap::new();
    let index = layer_index(doc);
    let spots = real_spots(doc);
    for s in &spots {
        let mut found = Vec::new();
        strings(s.obj, !s.is_override, &mut found);
        for (_, v) in found {
            used_tokens.extend(token_ids(v).into_iter().map(str::to_string));
        }
        let is_instance = !s.is_override && s.obj.get("type").is_some_and(|t| t == "instance");
        if let Some(c) = s.obj.get("componentId").and_then(Value::as_str).filter(|_| is_instance || s.is_override) {
            used_components.insert(c.to_string());
        }
        if let Some(main) = picked_component(s).and_then(|c| index.get(c)) {
            shown.entry(picked_component(s).unwrap_or_default().to_string()).or_default().insert(shown_variant(main, s.obj));
        }
        if is_instance {
            let cid = js::string(s.obj.get("componentId"));
            if let Some(main) = index.get(cid.as_str()) {
                let set = shown.entry(cid.clone()).or_default();
                set.insert(shown_variant(main, s.obj));
                set.insert(hover_target(main, s.obj));
                if let Some((states, _)) = reachable_states(main, s.obj) {
                    set.extend(states);
                }
            }
        }
    }
    for t in doc.get("tokens").and_then(Value::as_array).into_iter().flatten() {
        for (_, v) in token_strings(t) {
            used_tokens.extend(token_ids(v).into_iter().map(str::to_string));
        }
    }
    let tokens: Vec<Value> = doc
        .get("tokens")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| !t.get("id").and_then(Value::as_str).is_some_and(|id| used_tokens.contains(id)))
        .map(|t| json!({ "id": t.get("id"), "name": t.get("name"), "kind": t.get("kind") }))
        .collect();
    let at = places(doc);
    let mut mains: Vec<(&str, &Map<String, Value>)> = Vec::new();
    for s in &spots {
        if !s.is_override && js::truthy(s.obj.get("component")) {
            mains.push((s.id.as_str(), s.obj));
        }
    }
    let mut components = Vec::new();
    let mut variants = Vec::new();
    for (id, main) in mains {
        let page = at.page.get(id).cloned().unwrap_or_default();
        if !used_components.contains(id) {
            components.push(json!({ "id": id, "name": display_name(main, id), "page": page }));
            continue;
        }
        let set = shown.get(id);
        for v in main.get("variants").and_then(Value::as_array).into_iter().flatten() {
            let vid = js::string(v.get("id"));
            if !set.is_some_and(|s| s.contains(&Some(vid.clone()))) {
                variants.push(json!({ "component": id, "id": vid, "values": v.get("values"), "page": page }));
            }
        }
    }
    json!({ "tokens": tokens, "components": components, "variants": variants })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_references() {
        assert!(uses_token("var(--token-brand)", "brand"));
        assert!(uses_token("0 1px var(--token-brand , #fff)", "brand"));
        assert!(!uses_token("var(--token-brand-2)", "brand"));
        assert_eq!(token_ids("var(--token-a) var(--token-b-2, x)"), ["a", "b-2"]);
    }
}
