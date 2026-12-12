//! Component spec: what a main component is made of, read from the design so it never drifts from
//! it. The structure follows the idea of a component spec in public design systems (such as the
//! ComponentSpec files of an Apache-2.0 design system): variant axes and values, properties,
//! parts (anatomy), the design values each part is bound to, size and layout, and states. The same
//! spec can be put on the canvas as a spec sheet frame or written as Markdown.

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

/// The spec as JSON. See the module docs.
pub fn component_spec(doc: &Value, key: &str) -> Result<Value, String> {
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
    let usage = find(doc, &Query::Component { id: id.to_string(), variant: None, values: None, partial: false }, None).ok();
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
        "behavior": { "hoverVariant": main.get("hoverVariant"), "press": main.get("press"), "interactions": main.get("interactions").and_then(Value::as_array).map_or(0, Vec::len), "transition": main.get("transition") },
        "usage": usage.map(|u| {
            let instances = u["usages"].as_array().map_or(0, |l| l.iter().filter(|x| x["via"] == "instance").count());
            json!({ "instances": instances, "uses": u["count"], "byVariant": u["byVariant"], "throughComponents": u["affected"]["throughComponents"] })
        }),
    }))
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

/// The spec sheet frame for a main component: its variants as real instances, then the spec.
pub fn sheet(doc: &Value, key: &str, page: Option<&str>) -> Result<(Value, bool), String> {
    let spec = component_spec(doc, key)?;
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
        Some(d) => format!("{d}\n컴포넌트 스펙 · 메인 {cid} · 디자인에서 자동으로 만들었어요. 바꾸면 다시 만드세요."),
        None => format!("컴포넌트 스펙 · 메인 {cid} · 디자인에서 자동으로 만들었어요. 바꾸면 다시 만드세요."),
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
    Ok((sheet_frame(&frame_id, "component-spec", &format!("Spec · {}", short(&spec["name"])), &page, at, 1040.0, children), existing.is_some()))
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
