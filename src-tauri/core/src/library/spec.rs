//! Component spec: what a main component is made of, read from the design so it never drifts from
//! it. The structure follows the idea of a component spec in public design systems (such as the
//! ComponentSpec files of an Apache-2.0 design system): variant axes and values, properties,
//! parts (anatomy), the design values each part is bound to, size and layout, and states. The same
//! spec can be put on the canvas as a spec sheet frame or written as Markdown or YAML.
//!
//! The spec ends with a checklist ([`checklist`]): text contrast in every variant, the size of what
//! is pressed, pressed and disabled states, and how much of it uses design values.
//!
//! A spec sheet keeps `generatedFrom` (the main's id) and `generatedHash` (a hash of the sheet as it
//! was made, without its place on the canvas). When the main or its design values change, [`refresh`]
//! makes the sheet again; a sheet a person changed since (its hash differs) is left alone and named
//! instead, so hand edits are never overwritten.

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

use super::palette::{section, sheet_frame, stack, text, INK, MUTED};
use super::usages::{find, Query};
use super::{free_spot, places};
use crate::check::display_name;
use crate::check::walk::layer_index;
use crate::doc::canvas_pages;
use crate::js;

/// Words in variant values (or property names) that name a state.
const STATES: [(&str, &[&str]); 6] = [
    ("pressed", &["pressed", "press", "active", "눌림", "누름", "누른"]),
    ("disabled", &["disabled", "disable", "inactive", "비활성", "사용 불가"]),
    ("hover", &["hover", "hovered", "호버", "올림"]),
    ("focus", &["focus", "focused", "포커스"]),
    ("selected", &["selected", "checked", "선택", "체크"]),
    ("loading", &["loading", "로딩", "불러오는"]),
];

/// Style keys whose values are worth listing in a spec.
const SPEC_STYLE: [&str; 16] = [
    "background",
    "color",
    "border",
    "borderRadius",
    "boxShadow",
    "opacity",
    "fontSize",
    "fontWeight",
    "fontFamily",
    "lineHeight",
    "letterSpacing",
    "padding",
    "gap",
    "minWidth",
    "minHeight",
    "textAlign",
];

/// Finds a main component by id, or by name when no id matches.
fn find_main<'a>(doc: &'a Value, key: &str) -> Result<(&'a str, &'a Map<String, Value>), String> {
    let index = layer_index(doc);
    if let Some((id, m)) = index.get_key_value(key).filter(|(_, m)| js::truthy(m.get("component"))) {
        return Ok((id, m));
    }
    let lower = key.to_lowercase();
    let mut by_name: Vec<(&str, &Map<String, Value>)> = index
        .iter()
        .filter(|(_, m)| js::truthy(m.get("component")) && m.get("name").and_then(Value::as_str).is_some_and(|n| n.to_lowercase() == lower))
        .map(|(k, m)| (*k, *m))
        .collect();
    by_name.sort_by_key(|(k, _)| *k);
    by_name.first().copied().ok_or_else(|| format!("메인 컴포넌트 \"{key}\"을 찾을 수 없습니다"))
}

fn token_of(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("var(--token-") {
        let after = &rest[i + "var(--token-".len()..];
        let len = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(after.len());
        if len > 0 {
            out.push(after[..len].to_string());
        }
        rest = &after[len..];
    }
    out
}

/// A part's name for a spec: its layer name, else its id (not its copy, which changes per instance).
fn part_name(m: &Map<String, Value>, id: &str) -> String {
    m.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).map_or_else(|| id.to_string(), str::to_string)
}

/// Every layer of the main with its depth and parent, the main first.
fn parts(main: &Map<String, Value>, id: &str) -> Vec<(usize, Option<String>, Map<String, Value>)> {
    fn walk(list: &[Value], depth: usize, parent: &str, out: &mut Vec<(usize, Option<String>, Map<String, Value>)>) {
        for n in list {
            let Some(m) = n.as_object() else { continue };
            out.push((depth, Some(parent.to_string()), m.clone()));
            if m.get("type").is_some_and(|t| t == "frame") {
                if let Some(c) = m.get("children").and_then(Value::as_array) {
                    walk(c, depth + 1, &js::string(m.get("id")), out);
                }
            }
        }
    }
    let mut out = vec![(0, None, main.clone())];
    walk(main.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), 1, id, &mut out);
    out
}

fn style_of(m: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(style) = m.get("style").and_then(Value::as_object) {
        for k in SPEC_STYLE {
            if let Some(v) = style.get(k) {
                out.insert(k.into(), v.clone());
            }
        }
    }
    out
}

fn size_of(m: &Map<String, Value>) -> Value {
    let mut o = Map::new();
    for k in ["width", "height", "widthMode", "heightMode"] {
        if let Some(v) = m.get(k) {
            o.insert(k.into(), v.clone());
        }
    }
    if let Some(style) = m.get("style").and_then(Value::as_object) {
        for k in ["minWidth", "maxWidth", "minHeight", "maxHeight"] {
            if let Some(v) = style.get(k) {
                o.insert(k.into(), v.clone());
            }
        }
    }
    Value::Object(o)
}

/// The spec as JSON, with how many instances use it. See the module docs.
pub fn component_spec(doc: &Value, key: &str) -> Result<Value, String> {
    component_spec_with(doc, key, true)
}

/// The spec; `usage` adds instance counts, which search the whole document.
pub fn component_spec_with(doc: &Value, key: &str, usage: bool) -> Result<Value, String> {
    let (id, main) = find_main(doc, key)?;
    let at = places(doc);
    let pages = canvas_pages(doc);
    let page = at.page.get(id).cloned().unwrap_or_default();
    let all_parts = parts(main, id);
    let name_of = |layer: &str| {
        all_parts.iter().find(|(_, _, m)| m.get("id").is_some_and(|x| x == layer)).map(|(_, _, m)| part_name(m, layer)).unwrap_or_else(|| layer.to_string())
    };
    let props: Vec<&Map<String, Value>> =
        main.get("props").and_then(Value::as_array).map(|p| p.iter().filter_map(Value::as_object).collect()).unwrap_or_default();
    let axes: Vec<Value> = props
        .iter()
        .filter(|p| p.get("type").is_some_and(|t| t == "variant"))
        .map(|p| {
            let name = js::string(p.get("name"));
            let default = main.get("values").and_then(|v| v.get(&name)).cloned().or_else(|| p.get("values").and_then(|v| v.get(0)).cloned());
            json!({ "name": name, "values": p.get("values"), "default": default })
        })
        .collect();
    let mut variants = vec![json!({ "id": id, "values": main.get("values").cloned().unwrap_or(json!({})), "default": true })];
    for v in main.get("variants").and_then(Value::as_array).into_iter().flatten() {
        let mut o = json!({ "id": v.get("id"), "values": v.get("values") });
        if let Some(ov) = v.get("overrides").and_then(Value::as_object).filter(|o| !o.is_empty()) {
            let changes: Map<String, Value> = ov.iter().map(|(layer, change)| (format!("{} ({layer})", name_of(layer)), change.clone())).collect();
            o["changes"] = Value::Object(changes);
        }
        variants.push(o);
    }
    let properties: Vec<Value> = props
        .iter()
        .filter(|p| !p.get("type").is_some_and(|t| t == "variant"))
        .map(|p| {
            let layer = js::string(p.get("layer"));
            let target = all_parts.iter().find(|(_, _, m)| m.get("id").is_some_and(|x| *x == json!(layer))).map(|(_, _, m)| m);
            let kind = js::string(p.get("type"));
            let default = match kind.as_str() {
                "text" => target.and_then(|m| m.get("text")).cloned(),
                "boolean" => Some(json!(!target.is_some_and(|m| js::truthy(m.get("hidden"))))),
                "swap" => target.and_then(|m| m.get("componentId")).cloned(),
                "slot" => Some(json!(target.and_then(|m| m.get("children")).and_then(Value::as_array).map_or(0, Vec::len))),
                _ => None,
            };
            let mut o = json!({ "name": p.get("name"), "type": kind, "layer": layer, "layerName": name_of(&layer), "default": default });
            if let Some(pref) = p.get("preferred") {
                o["preferred"] = pref.clone();
            }
            o
        })
        .collect();
    let slots: Vec<Value> =
        properties.iter().filter(|p| p["type"] == "slot").map(|p| json!({ "name": p["name"], "layer": p["layer"], "preferred": p.get("preferred") })).collect();

    // Design values each part is bound to, in the main and in variant overrides.
    let tokens = doc.get("tokens").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut bound: Vec<(String, Value)> = Vec::new();
    let mut hand: Vec<Value> = Vec::new();
    let mut note = |layer: &str, variant: Option<&str>, style: &Map<String, Value>| {
        for (k, v) in style {
            let found = v.as_str().map(token_of).unwrap_or_default();
            if found.is_empty() && SPEC_STYLE.contains(&k.as_str()) && !v.is_null() {
                let mut o = json!({ "layer": layer, "layerName": name_of(layer), "property": k, "value": v });
                if let Some(vr) = variant {
                    o["variant"] = json!(vr);
                }
                hand.push(o);
            }
            for t in found {
                let mut o = json!({ "layer": layer, "layerName": name_of(layer), "property": k });
                if let Some(vr) = variant {
                    o["variant"] = json!(vr);
                }
                bound.push((t, o));
            }
        }
    };
    let parts_json: Vec<Value> = all_parts
        .iter()
        .map(|(depth, parent, m)| {
            let lid = js::string(m.get("id"));
            let style = m.get("style").and_then(Value::as_object).cloned().unwrap_or_default();
            note(&lid, None, &style);
            let mut o = json!({ "id": lid, "name": part_name(m, &lid), "type": m.get("type"), "depth": depth, "size": size_of(m) });
            if let Some(p) = parent {
                o["parent"] = json!(p);
            }
            if let Some(t) = m.get("text") {
                o["text"] = t.clone();
            }
            if let Some(c) = m.get("componentId") {
                o["componentId"] = c.clone();
            }
            if js::truthy(m.get("hidden")) {
                o["hidden"] = json!(true);
            }
            let s = style_of(m);
            if !s.is_empty() {
                o["style"] = Value::Object(s);
            }
            if *depth > 0 {
                if let Some(l) = m.get("layout") {
                    o["layout"] = l.clone();
                }
            }
            o
        })
        .collect();
    for v in main.get("variants").and_then(Value::as_array).into_iter().flatten() {
        let vid = js::string(v.get("id"));
        for (layer, change) in v.get("overrides").and_then(Value::as_object).into_iter().flatten() {
            if let Some(style) = change.get("style").and_then(Value::as_object) {
                note(layer, Some(&vid), style);
            }
        }
    }
    let mut token_ids: Vec<String> = bound.iter().map(|(t, _)| t.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    token_ids.sort_by_key(|t| tokens.iter().position(|x| x.get("id").is_some_and(|i| i == t.as_str())).unwrap_or(usize::MAX));
    let tokens_json: Vec<Value> = token_ids
        .iter()
        .map(|t| {
            let def = tokens.iter().find(|x| x.get("id").is_some_and(|i| i == t.as_str()));
            let uses: Vec<Value> = bound.iter().filter(|(x, _)| x == t).map(|(_, o)| o.clone()).collect();
            let mut o = json!({ "id": t, "uses": uses });
            match def {
                Some(d) => {
                    for k in ["name", "kind", "collection", "value", "dark", "values"] {
                        if let Some(v) = d.get(k) {
                            o[k] = v.clone();
                        }
                    }
                }
                None => o["missing"] = json!(true),
            }
            o
        })
        .collect();

    // States: variant values (or a variant property named like one) and the main's own behavior.
    let mut states = Map::new();
    for (state, words) in STATES {
        let mut found: Vec<Value> = Vec::new();
        for v in &variants {
            let values = v.get("values").and_then(Value::as_object);
            let hit = values.is_some_and(|vals| {
                vals.iter().any(|(k, x)| {
                    let k = k.to_lowercase();
                    let x = js::string(Some(x)).to_lowercase();
                    words.iter().any(|w| x == *w || x.contains(w))
                        || (words.iter().any(|w| k.contains(w)) && matches!(x.as_str(), "true" | "on" | "yes" | "예"))
                })
            });
            if hit && v.get("default").is_none() {
                found.push(v["id"].clone());
            }
        }
        let mut o = json!({ "variants": found });
        if state == "pressed" && main.get("press").is_some() {
            o["press"] = main["press"].clone();
        }
        if state == "hover" && main.get("hoverVariant").is_some() {
            o["hoverVariant"] = main["hoverVariant"].clone();
        }
        let has = !o["variants"].as_array().is_some_and(Vec::is_empty) || o.get("press").is_some() || o.get("hoverVariant").is_some();
        o["has"] = json!(has);
        states.insert(state.into(), o);
    }
    let usage = if usage { find(doc, &Query::Component { id: id.to_string(), variant: None, values: None, partial: false }, None).ok() } else { None };
    let checklist = checklist(doc, id, main, &Value::Object(states.clone()));
    let page_name = pages.iter().find(|(p, _)| *p == page).map(|(_, n)| n.clone()).unwrap_or(Value::Null);
    Ok(json!({
        "id": id,
        "name": display_name(main, id),
        "description": main.get("description"),
        "page": page,
        "pageName": page_name,
        "size": size_of(main),
        "layout": main.get("layout"),
        "variantAxes": axes,
        "variants": variants,
        "properties": properties,
        "slots": slots,
        "parts": parts_json,
        "tokens": tokens_json,
        "handWritten": hand,
        "states": states,
        "checklist": checklist,
        "behavior": { "hoverVariant": main.get("hoverVariant"), "press": main.get("press"), "interactions": main.get("interactions").and_then(Value::as_array).map_or(0, Vec::len), "transition": main.get("transition") },
        "usage": usage.map(|u| {
            let instances = u["usages"].as_array().map_or(0, |l| l.iter().filter(|x| x["via"] == "instance").count());
            json!({ "instances": instances, "uses": u["count"], "byVariant": u["byVariant"], "throughComponents": u["affected"]["throughComponents"] })
        }),
    }))
}

/// Words in a main's name or id that make it something people press.
const PRESSED_WORDS: [&str; 5] = ["button", "btn", "버튼", "cta", "tab"];

fn taps(m: &Map<String, Value>) -> bool {
    m.get("interactions").and_then(Value::as_array).is_some_and(|l| l.iter().any(|i| matches!(i.get("on").and_then(Value::as_str), Some("tap" | "press"))))
}

/// The main and the variants as a small document of their own, with the design values, so the
/// checks see only this component: the main, an instance of each variant (but those in `skip`), and
/// the components used.
fn component_doc(doc: &Value, id: &str, main: &Map<String, Value>, skip: &[Value]) -> Value {
    let mut nodes = Vec::new();
    let mut own = main.clone();
    own.shift_remove("page");
    let own = Value::Object(own);
    let mut used: Vec<String> = Vec::new();
    let mut found = Vec::new();
    crate::review::components_used(&own, &mut found);
    used.extend(found.iter().map(|s| s.to_string()));
    let all = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let mut i = 0;
    let mut extra = Vec::new();
    while i < used.len() {
        if used[i] != id {
            if let Some(m) = crate::doc::find_node(all, &used[i]) {
                let mut more = Vec::new();
                crate::review::components_used(m, &mut more);
                for c in more {
                    if !used.iter().any(|u| u == c) {
                        used.push(c.to_string());
                    }
                }
                let mut copy = m.as_object().cloned().unwrap_or_default();
                copy.shift_remove("page");
                extra.push(Value::Object(copy));
            }
        }
        i += 1;
    }
    nodes.push(own);
    let (w, h) = (main.get("width").cloned().unwrap_or(json!(0)), main.get("height").cloned().unwrap_or(json!(0)));
    for v in main.get("variants").and_then(Value::as_array).into_iter().flatten().filter(|v| !skip.contains(&v.get("id").cloned().unwrap_or_default())) {
        nodes.push(json!({ "id": format!("checklist-{}", js::string(v.get("id"))), "type": "instance", "componentId": id, "variant": v.get("id"), "x": 0, "y": 0, "width": w, "height": h,
            "widthMode": main.get("widthMode"), "heightMode": main.get("heightMode") }));
    }
    nodes.extend(extra);
    let mut out = Map::new();
    out.insert("version".into(), json!(2));
    for k in ["theme", "tokens", "tokenCollections", "modes"] {
        if let Some(v) = doc.get(k) {
            out.insert(k.into(), v.clone());
        }
    }
    out.insert("nodes".into(), Value::Array(nodes));
    Value::Object(out)
}

fn item(id: &str, label: &str, status: &str, detail: String) -> Value {
    json!({ "id": id, "label": label, "status": status, "detail": detail })
}

/// The component's checklist with the default check rules (WCAG AA contrast, 24px and 44px pressed
/// areas): `[{ id, label, status: ok | warn | fail | unknown | n/a, detail }]`.
pub fn checklist(doc: &Value, id: &str, main: &Map<String, Value>, states: &Value) -> Value {
    use crate::check::{check, Config, Kind, Severity};
    // Disabled controls need no contrast (WCAG 1.4.3), so disabled variants are left out of it.
    let disabled: Vec<Value> = states["disabled"]["variants"].as_array().cloned().unwrap_or_default();
    let own = component_doc(doc, id, main, &disabled);
    let config = Config::default();
    let a11y = check(&own, Kind::Accessibility, &config, None);
    let contrast = a11y.extra.get("contrast").cloned().unwrap_or(json!({}));
    let checked = contrast["checked"].as_u64().unwrap_or(0);
    let unknown = contrast["unknown"].as_u64().unwrap_or(0);
    let failing: Vec<f64> = a11y.findings.iter().filter(|f| f.rule == "contrast").filter_map(|f| f.extra.get("ratio").and_then(Value::as_f64)).collect();
    let views = (1 + main.get("variants").and_then(Value::as_array).map_or(0, Vec::len)).saturating_sub(disabled.len());
    let in_views = match (views > 1, disabled.is_empty()) {
        (true, true) => format!("변형 {views}개에서 "),
        (true, false) => format!("비활성을 뺀 변형 {views}개에서 "),
        (false, _) => String::new(),
    };
    let mut list = vec![if checked + unknown == 0 {
        item("contrast", "글자 대비", "n/a", "글자가 없어요".into())
    } else if let Some(low) = failing.iter().copied().reduce(f64::min) {
        item("contrast", "글자 대비", "fail", format!("{in_views}글자 {}곳이 기준보다 낮아요 (가장 낮은 대비 {}:1)", failing.len(), crate::check::short(low)))
    } else if unknown > 0 {
        item("contrast", "글자 대비", "unknown", format!("배경을 알 수 없는 글자 {unknown}곳은 직접 봐 주세요"))
    } else {
        item("contrast", "글자 대비", "ok", format!("{in_views}글자 {checked}곳 모두 WCAG AA 이상"))
    }];

    let words = format!("{} {id}", js::string(main.get("name"))).to_lowercase();
    let pressed = PRESSED_WORDS.iter().any(|w| words.contains(w)) || taps(main) || js::truthy(main.get("link")) || js::truthy(main.get("press"));
    if pressed {
        let (w, h) = (js::finite(main.get("width")).unwrap_or(0.0), js::finite(main.get("height")).unwrap_or(0.0));
        let hug = |k: &str| main.get(k).is_some_and(|m| m == "hug");
        let side = match (hug("widthMode"), hug("heightMode")) {
            (true, _) => h,
            (false, true) => w,
            _ => w.min(h),
        };
        let shown = crate::check::short(side);
        list.push(if side < 24.0 {
            item("touch-target", "누르는 영역", "fail", format!("짧은 쪽이 {shown}px로 최소 24px보다 작아요"))
        } else if side < 44.0 {
            item("touch-target", "누르는 영역", "warn", format!("짧은 쪽이 {shown}px로 권장 44px보다 작아요"))
        } else {
            item("touch-target", "누르는 영역", "ok", format!("짧은 쪽 {shown}px (권장 44px 이상)"))
        });
        let has = |k: &str| states[k]["has"] == json!(true);
        let missing: Vec<&str> = [("pressed", "눌림"), ("disabled", "비활성")].iter().filter(|(k, _)| !has(k)).map(|(_, l)| *l).collect();
        list.push(if missing.is_empty() {
            item("states", "상태", "ok", "눌림·비활성 상태가 있어요".into())
        } else {
            item("states", "상태", "warn", format!("{} 상태가 없어요", missing.join("·")))
        });
    } else {
        list.push(item("touch-target", "누르는 영역", "n/a", "누르는 컴포넌트가 아니에요".into()));
        let found: Vec<&str> = STATE_LABEL.iter().filter(|(k, _)| states[k]["has"] == json!(true)).map(|(_, l)| *l).collect();
        list.push(item(
            "states",
            "상태",
            "n/a",
            if found.is_empty() { "누르는 컴포넌트가 아니에요".into() } else { format!("있는 상태: {}", found.join("·")) },
        ));
    }

    let mut only_main = own.clone();
    if let Some(nodes) = only_main.get_mut("nodes").and_then(Value::as_array_mut) {
        nodes.retain(|n| n.get("type").is_none_or(|t| t != "instance"));
    }
    let design = check(&only_main, Kind::Design, &config, None);
    let doc_cov = design.extra.get("coverage").map(|c| c["document"].clone()).unwrap_or(json!({}));
    let (mut bound, mut total) = (0, 0);
    for c in doc_cov.as_object().into_iter().flat_map(|m| m.values()) {
        bound += c["tokens"].as_u64().unwrap_or(0);
        total += c["total"].as_u64().unwrap_or(0);
    }
    let same = design.findings.iter().filter(|f| f.rule.starts_with("token-") && f.severity != Severity::Info).count();
    list.push(if total == 0 {
        item("tokens", "토큰 사용", "n/a", "색·모서리·간격·글자 크기 값이 없어요".into())
    } else if bound == total {
        item("tokens", "토큰 사용", "ok", format!("값 {total}곳 모두 토큰이에요"))
    } else {
        let rate = (bound as f64 / total as f64 * 100.0).round();
        let tail = if same > 0 { format!(" (같은 값의 토큰이 있는 곳 {same}곳)") } else { String::new() };
        item("tokens", "토큰 사용", "warn", format!("토큰 사용률 {rate}% · 직접 쓴 값 {}곳{tail}", total - bound))
    });
    Value::Array(list)
}

const CHECK_STATUS: [(&str, &str); 5] = [("ok", "통과"), ("warn", "확인 필요"), ("fail", "고칠 것"), ("unknown", "직접 확인"), ("n/a", "해당 없음")];

/// The hash a spec sheet keeps of itself: the frame without its place on the canvas.
pub fn sheet_hash(frame: &Map<String, Value>) -> String {
    let mut f = frame.clone();
    for k in ["x", "y", "page", GENERATED_HASH] {
        f.shift_remove(k);
    }
    crate::review::fnv(&js::stringify(&Value::Object(f), 0))
}

/// The main a sheet was made from.
pub const GENERATED_FROM: &str = "generatedFrom";
/// [`sheet_hash`] of a sheet when it was made.
pub const GENERATED_HASH: &str = "generatedHash";

/// What [`refresh`] did.
#[derive(Debug, Default)]
pub struct Refresh {
    /// The document with the sheets made again, when any were.
    pub doc: Option<Value>,
    pub refreshed: Vec<String>,
    /// Sheets out of date that a person changed, left as they are.
    pub edited: Vec<String>,
    /// Sheets whose main component is gone.
    pub missing: Vec<String>,
}

impl Refresh {
    pub fn to_json(&self) -> Value {
        let mut o = json!({ "refreshed": self.refreshed, "edited": self.edited, "missing": self.missing });
        if let Some(d) = &self.doc {
            o["doc"] = d.clone();
        }
        o
    }

    /// One line for an MCP answer, or nothing when nothing happened.
    pub fn message(&self) -> Option<String> {
        let mut parts = Vec::new();
        if !self.refreshed.is_empty() {
            parts.push(format!("메인 컴포넌트가 바뀌어 스펙 시트를 다시 만들었습니다: {}", self.refreshed.join(", ")));
        }
        if !self.edited.is_empty() {
            parts.push(format!("사람이 고친 스펙 시트는 덮어쓰지 않았습니다 (make_spec_sheet로 다시 만들 수 있어요): {}", self.edited.join(", ")));
        }
        (!parts.is_empty()).then(|| parts.join("\n"))
    }
}

/// Spec sheets that are out of date: made again in a copy of the document, unless a person edited them.
pub fn refresh(doc: &Value) -> Refresh {
    let mut out = Refresh::default();
    let sheets: Vec<&Map<String, Value>> = doc
        .get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|n| n.get(super::GENERATED).is_some_and(|g| g == "component-spec") && n.get(GENERATED_HASH).is_some_and(Value::is_string))
        .collect();
    if sheets.is_empty() {
        return out;
    }
    let mut next: Option<Value> = None;
    for n in sheets {
        let id = js::string(n.get("id"));
        let stored = js::string(n.get(GENERATED_HASH));
        let from = js::string(n.get(GENERATED_FROM));
        let made = match sheet(next.as_ref().unwrap_or(doc), &from, None) {
            Ok((frame, _)) => frame,
            Err(_) => {
                out.missing.push(id);
                continue;
            }
        };
        if made.get(GENERATED_HASH).and_then(Value::as_str) == Some(stored.as_str()) {
            continue;
        }
        if sheet_hash(n) != stored {
            out.edited.push(id);
            continue;
        }
        let target = next.get_or_insert_with(|| doc.clone());
        super::place_generated(target, made);
        out.refreshed.push(id);
    }
    out.doc = next;
    out
}

fn short(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "—".into(),
        other => js::stringify(other, 0),
    }
}

fn values_label(v: &Value) -> String {
    match v.as_object() {
        Some(m) if !m.is_empty() => m.iter().map(|(k, x)| format!("{k}={}", short(x))).collect::<Vec<_>>().join(", "),
        _ => "기본".into(),
    }
}

fn size_label(size: &Value) -> String {
    let dim = |k: &str, m: &str| {
        let mode = size.get(m).and_then(Value::as_str).unwrap_or("fixed");
        match mode {
            "hug" => "내용에 맞춤".to_string(),
            "fill" => "채움".to_string(),
            _ => format!("{}px", short(size.get(k).unwrap_or(&Value::Null))),
        }
    };
    format!("너비 {} · 높이 {}", dim("width", "widthMode"), dim("height", "heightMode"))
}

fn layout_label(layout: &Value) -> Option<String> {
    let l = layout.as_object()?;
    let mut parts = vec![short(l.get("direction").unwrap_or(&json!("column")))];
    for k in ["gap", "padding", "align", "justify"] {
        if let Some(v) = l.get(k) {
            parts.push(format!("{k} {}", short(v)));
        }
    }
    Some(parts.join(", "))
}

const STATE_LABEL: [(&str, &str); 6] =
    [("pressed", "눌림"), ("disabled", "비활성"), ("hover", "올림"), ("focus", "포커스"), ("selected", "선택"), ("loading", "불러오는 중")];

/// Lines of the spec for people, shared by the Markdown and the sheet: (section title, lines).
fn sections(spec: &Value) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let list = |k: &str| spec.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let axes = list("variantAxes");
    if !axes.is_empty() {
        let mut lines: Vec<String> = axes
            .iter()
            .map(|a| {
                let values: Vec<String> = a["values"].as_array().into_iter().flatten().map(short).collect();
                format!("{}: {} (기본 {})", short(&a["name"]), values.join(" / "), short(&a["default"]))
            })
            .collect();
        lines.push(format!("조합 {}개", list("variants").len()));
        out.push(("변형".to_string(), lines));
    }
    let props = list("properties");
    if !props.is_empty() {
        out.push((
            "속성".into(),
            props
                .iter()
                .map(|p| {
                    let kind = match p["type"].as_str().unwrap_or_default() {
                        "text" => "글자",
                        "boolean" => "보이기",
                        "swap" => "바꾸기",
                        "slot" => "슬롯",
                        other => other,
                    };
                    format!("{} · {kind} · 레이어 {} · 기본값 {}", short(&p["name"]), short(&p["layerName"]), short(&p["default"]))
                })
                .collect(),
        ));
    }
    let mut size = vec![size_label(&spec["size"])];
    if let Some(l) = layout_label(&spec["layout"]) {
        size.push(format!("레이아웃: {l}"));
    }
    out.push(("크기·레이아웃".into(), size));
    let tokens = list("tokens");
    out.push((
        "디자인 값".into(),
        if tokens.is_empty() {
            vec!["연결된 토큰이 없어요".into()]
        } else {
            tokens
                .iter()
                .map(|t| {
                    let uses: Vec<String> = t["uses"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|u| {
                            format!(
                                "{}.{}{}",
                                short(&u["layerName"]),
                                short(&u["property"]),
                                u.get("variant").map(|v| format!(" ({})", short(v))).unwrap_or_default()
                            )
                        })
                        .collect();
                    let value = match (t.get("missing"), t["kind"].as_str()) {
                        (Some(_), _) => "없는 토큰".to_string(),
                        (None, Some("number")) => format!("{}px", short(&t["value"])),
                        _ => short(&t["value"]),
                    };
                    format!("--token-{} ({value}) → {}", short(&t["id"]), uses.join(", "))
                })
                .collect()
        },
    ));
    let hand = list("handWritten");
    if !hand.is_empty() {
        let mut lines: Vec<String> = hand
            .iter()
            .take(12)
            .map(|h| {
                format!(
                    "{}.{} = {}{}",
                    short(&h["layerName"]),
                    short(&h["property"]),
                    short(&h["value"]),
                    h.get("variant").map(|v| format!(" ({})", short(v))).unwrap_or_default()
                )
            })
            .collect();
        if hand.len() > 12 {
            lines.push(format!("… 외 {}개", hand.len() - 12));
        }
        out.push(("직접 쓴 값".into(), lines));
    }
    let states: Vec<String> = STATE_LABEL
        .iter()
        .map(|(k, label)| {
            let s = &spec["states"][k];
            let ids: Vec<String> = s["variants"].as_array().into_iter().flatten().map(short).collect();
            let extra = if s.get("press").is_some() {
                " (press 효과)".to_string()
            } else if s.get("hoverVariant").is_some() {
                " (hoverVariant)".to_string()
            } else {
                String::new()
            };
            if s["has"] == json!(true) {
                format!("{label}: 있음{}{extra}", if ids.is_empty() { String::new() } else { format!(" — {}", ids.join(", ")) })
            } else {
                format!("{label}: 없음")
            }
        })
        .collect();
    out.push(("상태".into(), states));
    let checks = list("checklist");
    if !checks.is_empty() {
        out.push((
            "체크리스트".into(),
            checks
                .iter()
                .map(|c| {
                    let status = CHECK_STATUS.iter().find(|(k, _)| c["status"] == json!(k)).map_or("", |(_, l)| l);
                    format!("[{status}] {}: {}", short(&c["label"]), short(&c["detail"]))
                })
                .collect(),
        ));
    }
    let parts = list("parts");
    out.push((
        "구성".into(),
        parts
            .iter()
            .take(40)
            .map(|p| format!("{}{} ({})", "  ".repeat(p["depth"].as_u64().unwrap_or(0) as usize), short(&p["name"]), short(&p["type"])))
            .collect(),
    ));
    out
}

/// The spec as Markdown, for handing to a developer or saving next to the code.
pub fn markdown(spec: &Value) -> String {
    let mut md = format!("# {}\n\n", short(&spec["name"]));
    if let Some(d) = spec["description"].as_str() {
        md.push_str(&format!("{d}\n\n"));
    }
    md.push_str(&format!("- 메인 컴포넌트: `{}`\n", short(&spec["id"])));
    if let Some(u) = spec.get("usage").filter(|u| !u.is_null()) {
        md.push_str(&format!("- 인스턴스: {}개 (다른 컴포넌트 안을 거쳐 {}개)\n", short(&u["instances"]), short(&u["throughComponents"])));
    }
    md.push('\n');
    for (title, lines) in sections(spec) {
        md.push_str(&format!("## {title}\n\n"));
        if title == "변형" {
            md.push_str("| 변형 id | 값 |\n| --- | --- |\n");
            for v in spec["variants"].as_array().into_iter().flatten() {
                md.push_str(&format!("| `{}` | {} |\n", short(&v["id"]), values_label(&v["values"])));
            }
            md.push('\n');
        }
        for l in lines {
            if title == "구성" {
                let depth = l.len() - l.trim_start().len();
                md.push_str(&format!("{}- {}\n", " ".repeat(depth), l.trim_start()));
            } else {
                md.push_str(&format!("- {l}\n"));
            }
        }
        md.push('\n');
    }
    md.push_str("이 문서는 Michelangelo가 디자인 파일에서 만들었어요. 디자인을 바꾸면 다시 만드세요.\n");
    md
}

/// The spec as YAML, the same fields as the JSON.
pub fn yaml(spec: &Value) -> String {
    format!("# {} — Michelangelo가 디자인 파일에서 만든 컴포넌트 스펙\n{}", short(&spec["name"]), super::yaml::to_yaml(spec))
}

/// The spec sheet frame for a main component: its variants as real instances, then the spec.
pub fn sheet(doc: &Value, key: &str, page: Option<&str>) -> Result<(Value, bool), String> {
    let spec = component_spec_with(doc, key, false)?;
    let (cid, main) = find_main(doc, key)?;
    let frame_id = format!("spec-{cid}");
    let existing = doc.get("nodes").and_then(Value::as_array).into_iter().flatten().find(|n| n.get("id").is_some_and(|x| *x == json!(frame_id)));
    let pages = canvas_pages(doc);
    let page = match (existing.and_then(|n| n.get("page")).and_then(Value::as_str), page.filter(|p| !p.is_empty())) {
        (Some(p), _) => p.to_string(),
        (None, Some(p)) if pages.iter().any(|(id, _)| id == p) => p.to_string(),
        (None, Some(p)) => return Err(format!("캔버스 페이지 \"{p}\"을 찾을 수 없습니다")),
        (None, None) => spec["page"]
            .as_str()
            .map(str::to_string)
            .filter(|p| pages.iter().any(|(id, _)| id == p))
            .unwrap_or_else(|| pages.first().map(|p| p.0.clone()).unwrap_or_default()),
    };
    let at = match existing {
        Some(n) => (js::finite(n.get("x")).unwrap_or(0.0), js::finite(n.get("y")).unwrap_or(0.0)),
        None => free_spot(doc, &page),
    };
    let id = |s: &str| format!("{frame_id}-{s}");
    let variants = spec["variants"].as_array().cloned().unwrap_or_default();
    let shown = variants.len().min(24);
    let width = js::finite(main.get("width")).unwrap_or(100.0);
    let columns = if width > 320.0 {
        2
    } else if width > 160.0 {
        3
    } else {
        4
    }
    .min(shown.max(1));
    let cells: Vec<Value> = variants
        .iter()
        .take(shown)
        .enumerate()
        .map(|(i, v)| {
            let mut inst = Map::new();
            for (k, x) in
                [("id", json!(id(&format!("v{i}")))), ("type", json!("instance")), ("componentId", json!(cid)), ("name", json!(values_label(&v["values"])))]
            {
                inst.insert(k.into(), x);
            }
            if v.get("default").is_none() {
                inst.insert("variant".into(), v["id"].clone());
            }
            for k in ["x", "y", "width", "height", "widthMode", "heightMode"] {
                inst.insert(k.into(), main.get(k).cloned().unwrap_or(json!(0)));
            }
            if inst.get("widthMode").is_some_and(|m| m == "fill") {
                inst.insert("widthMode".into(), json!("fixed"));
            }
            inst.insert("x".into(), json!(0));
            inst.insert("y".into(), json!(0));
            Value::Object(stack(
                id(&format!("v{i}-cell")),
                "Variant",
                "column",
                10.0,
                0.0,
                vec![Value::Object(inst), text(id(&format!("v{i}-label")), "Values", &values_label(&v["values"]), 12.0, 400, MUTED)],
            ))
        })
        .collect();
    let mut grid = stack(id("variants-grid"), "Variants", "grid", 24.0, 24.0, cells);
    grid["layout"]["columns"] = json!(columns);
    grid["layout"]["rowGap"] = json!(28);
    grid.insert("style".into(), json!({ "background": "#f9fafb", "borderRadius": 16 }));
    let mut body = vec![Value::Object(grid)];
    if variants.len() > shown {
        body.push(text(id("variants-more"), "More", &format!("변형 {}개 중 {shown}개만 보여요", variants.len()), 12.0, 400, MUTED));
    }
    let mut children = vec![text(id("title"), "Title", &short(&spec["name"]), 32.0, 700, INK)];
    let about = match spec["description"].as_str() {
        Some(d) => format!("{d}\n컴포넌트 스펙 · 메인 {cid} · 디자인에서 자동으로 만들었고, 메인이 바뀌면 다시 만들어져요."),
        None => format!("컴포넌트 스펙 · 메인 {cid} · 디자인에서 자동으로 만들었고, 메인이 바뀌면 다시 만들어져요."),
    };
    children.push(text(id("about"), "About", &about, 14.0, 400, MUTED));
    children.push(section(id("variants"), &format!("변형 {}개", variants.len()), body));
    for (i, (title, lines)) in sections(&spec).into_iter().enumerate() {
        if title == "구성" && lines.len() > 20 {
            continue;
        }
        let copy = lines.join("\n");
        let mut t = text(id(&format!("s{i}-text")), "Spec", &copy, 14.0, 400, INK);
        t["widthMode"] = json!("fill");
        children.push(section(id(&format!("s{i}")), &title, vec![t]));
    }
    let mut frame = sheet_frame(&frame_id, "component-spec", &format!("Spec · {}", short(&spec["name"])), &page, at, 1040.0, children);
    if let Some(f) = frame.as_object_mut() {
        f.insert(GENERATED_FROM.into(), json!(cid));
        let hash = sheet_hash(f);
        f.insert(GENERATED_HASH.into(), json!(hash));
    }
    Ok((frame, existing.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(values_label(&json!({ "Size": "Large", "On": true })), "Size=Large, On=true");
        assert_eq!(values_label(&json!({})), "기본");
        assert_eq!(size_label(&json!({ "width": 140, "height": 44, "widthMode": "hug" })), "너비 내용에 맞춤 · 높이 44px");
    }
}
