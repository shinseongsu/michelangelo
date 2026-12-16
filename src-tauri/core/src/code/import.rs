//! From code to design: a main component made from a code component's props (read by
//! [`super::props`]), or the new props of a code component added to a main that already stands for
//! it. Figma Code Connect goes the other way only (`figma.enum`, `figma.boolean`, `figma.string`,
//! `figma.instance`, `figma.children` map design properties to code); this builds the design
//! properties from the same kinds of code props, and the code connection with them.

use serde_json::{json, Map, Value};

use super::ir::kebab;
use super::props::{self, CodeComponent, CodeProp, Kind};
use super::FIELD;
use crate::doc::{find_by_id, find_by_id_mut};
use crate::js;
use crate::tools::{fail, mutate, Host, Outcome};

/// Booleans that are a state of the whole component rather than a layer to show.
const STATE_WORDS: [&str; 12] =
    ["disabled", "loading", "selected", "checked", "active", "open", "pressed", "expanded", "invalid", "readOnly", "required", "error"];

/// "showIcon" → "Show icon", "size" → "Size".
pub fn design_name(code: &str) -> String {
    let words = kebab(code).replace('-', " ");
    let mut c = words.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => code.to_string(),
    }
}

fn is_state(p: &CodeProp) -> bool {
    matches!(p.kind, Kind::Bool) && STATE_WORDS.iter().any(|w| p.name.eq_ignore_ascii_case(w) || p.name.to_ascii_lowercase().starts_with(&format!("is{w}")))
}

/// What a code prop becomes in the design; `None` for props a design does not set (events, numbers).
enum Plan {
    Variant(Vec<Value>, Value),
    BoolVariant(bool),
    Boolean(bool),
    Text(String),
    Slot,
}

fn plan(p: &CodeProp) -> Option<Plan> {
    let default_str = p.default.clone();
    Some(match &p.kind {
        Kind::Enum(values) if !values.is_empty() => {
            let first = default_str.filter(|d| values.contains(d)).unwrap_or_else(|| values[0].clone());
            Plan::Variant(values.iter().map(|v| json!(v)).collect(), json!(first))
        }
        Kind::Bool if is_state(p) => Plan::BoolVariant(default_str.as_deref() == Some("true")),
        Kind::Bool => Plan::Boolean(default_str.as_deref() != Some("false")),
        Kind::Str => Plan::Text(default_str.unwrap_or_else(|| design_name(&p.name))),
        Kind::Node if p.name == "children" => Plan::Text("Label".into()),
        Kind::Node => Plan::Slot,
        _ => return None,
    })
}

struct Added {
    prop: Value,
    mapping: Value,
    layer: Option<Value>,
    value: Option<(String, Value)>,
}

fn build(p: &CodeProp, base: &str, children_is_text: bool) -> Option<Added> {
    let plan = plan(p)?;
    let name = if p.name == "children" {
        if children_is_text {
            "Label".to_string()
        } else {
            "Content".to_string()
        }
    } else {
        design_name(&p.name)
    };
    let key = kebab(&p.name);
    let key = if key.is_empty() { "prop".to_string() } else { key };
    let pid = format!("{base}-p-{key}");
    let lid = format!("{base}-{key}");
    let text_layer = |text: &str| {
        json!({ "id": lid, "type": "text", "name": name, "x": 0, "y": 0, "width": 80, "height": 20, "widthMode": "hug", "heightMode": "hug",
                "text": text, "style": { "fontSize": 14, "fontWeight": 500, "color": "#101828", "lineHeight": 1.4 } })
    };
    Some(match plan {
        Plan::Variant(values, first) => Added {
            prop: json!({ "id": pid, "name": name, "type": "variant", "values": values }),
            mapping: json!({ "prop": p.name }),
            layer: None,
            value: Some((name, first)),
        },
        Plan::BoolVariant(on) => Added {
            prop: json!({ "id": pid, "name": name, "type": "variant", "values": ["false", "true"] }),
            mapping: json!({ "prop": p.name, "map": { "false": false, "true": true } }),
            layer: None,
            value: Some((name, json!(if on { "true" } else { "false" }))),
        },
        Plan::Boolean(on) => Added {
            prop: json!({ "id": pid, "name": name, "type": "boolean", "layer": lid }),
            mapping: json!({ "prop": p.name }),
            layer: Some(json!({ "id": lid, "type": "frame", "name": name, "x": 0, "y": 0, "width": 16, "height": 16, "hidden": !on,
                                 "style": { "background": "#d0d5dd", "borderRadius": 4 } })),
            value: None,
        },
        Plan::Text(text) => Added {
            prop: json!({ "id": pid, "name": name, "type": "text", "layer": lid }),
            mapping: json!({ "prop": p.name }),
            layer: Some(text_layer(&text)),
            value: None,
        },
        Plan::Slot => Added {
            prop: json!({ "id": pid, "name": name, "type": "slot", "layer": lid }),
            mapping: json!({ "prop": p.name }),
            layer: Some(json!({ "id": lid, "type": "frame", "name": name, "x": 0, "y": 0, "width": 20, "height": 20, "widthMode": "hug", "heightMode": "hug",
                                 "layout": { "direction": "row", "gap": 4, "padding": 0, "align": "center", "justify": "center" },
                                 "style": { "background": "#eef2ff", "borderRadius": 4, "minWidth": 20, "minHeight": 20 } })),
            value: None,
        },
    })
}

fn variants_for(base: &str, props: &[Value], values: &Map<String, Value>) -> Vec<Value> {
    let mut out = Vec::new();
    for p in props.iter().filter(|p| p.get("type").is_some_and(|t| t == "variant")) {
        let name = js::string(p.get("name"));
        for v in p.get("values").and_then(Value::as_array).into_iter().flatten() {
            if values.get(&name) == Some(v) || out.len() >= 30 {
                continue;
            }
            let id = format!(
                "{base}-{}-{}",
                kebab(&name),
                Some(kebab(&js::string(Some(v)))).filter(|k| !k.is_empty()).unwrap_or_else(|| format!("v{}", out.len() + 1))
            );
            out.push(json!({ "id": id, "values": { name.clone(): v }, "overrides": {} }));
        }
    }
    out
}

fn unique_id(doc: &Value, wanted: &str) -> String {
    let mut id = wanted.to_string();
    let mut n = 2;
    while find_by_id(doc, &id).is_some() {
        id = format!("{wanted}-{n}");
        n += 1;
    }
    id
}

/// A new main component for `code`, placed next to what is on the page.
fn create(doc: &mut Value, code: &CodeComponent, source: &str, package: Option<&str>, page: Option<&str>) -> Result<String, String> {
    let base = unique_id(doc, &format!("code-{}", Some(kebab(&code.name)).filter(|k| !k.is_empty()).unwrap_or_else(|| "component".into())));
    let children_is_text = !code.props.iter().any(|p| matches!(p.kind, Kind::Str));
    let mut props = Vec::new();
    let mut mapping = Map::new();
    let mut layers = Vec::new();
    let mut values = Map::new();
    let mut skipped = Vec::new();
    for p in &code.props {
        match build(p, &base, children_is_text) {
            Some(a) => {
                mapping.insert(js::string(a.prop.get("name")), a.mapping);
                if let Some(l) = a.layer {
                    layers.push(l);
                }
                if let Some((k, v)) = a.value {
                    values.insert(k, v);
                }
                props.push(a.prop);
            }
            None => skipped.push(p.name.clone()),
        }
    }
    if layers.iter().all(|l| l.get("type") != Some(&json!("text"))) {
        layers.insert(0, json!({ "id": format!("{base}-name"), "type": "text", "name": "Name", "x": 0, "y": 0, "width": 80, "height": 20, "widthMode": "hug", "heightMode": "hug",
                                  "text": code.name, "style": { "fontSize": 14, "fontWeight": 500, "color": "#101828" } }));
    }
    let page = page.map(str::to_string).or_else(|| {
        let nodes = doc.get("nodes")?.as_array()?;
        nodes.iter().find(|n| js::truthy(n.get("component")) && n.get("page").is_some()).and_then(|n| n.get("page")).and_then(Value::as_str).map(str::to_string)
    });
    let (x, y) = crate::library::free_spot(doc, page.as_deref().unwrap_or(&crate::doc::canvas_pages(doc)[0].0));
    let mut conn = Map::new();
    if let Some(pkg) = package.filter(|p| !p.trim().is_empty()) {
        conn.insert("package".into(), json!(pkg.trim()));
    }
    conn.insert("import".into(), json!(code.name));
    conn.insert("source".into(), json!(source));
    conn.insert("props".into(), Value::Object(mapping));
    let variants = variants_for(&base, &props, &values);
    let mut node = json!({
        "id": base, "type": "frame", "name": code.name,
        "component": true, "x": x, "y": y, "width": 160, "height": 44, "widthMode": "hug", "heightMode": "hug",
        "layout": { "direction": "row", "gap": 8, "padding": 12, "align": "center", "justify": "center" },
        "style": { "background": "#ffffff", "border": "1px solid #d0d5dd", "borderRadius": 8 },
        "description": format!("코드 컴포넌트 {}에서 가져왔습니다 ({source})", code.name),
        "children": layers,
    });
    if let Some(p) = &page {
        node["page"] = json!(p);
    }
    if !props.is_empty() {
        node["props"] = Value::Array(props);
    }
    if !values.is_empty() {
        node["values"] = Value::Object(values);
    }
    if !variants.is_empty() {
        node["variants"] = Value::Array(variants);
    }
    node[FIELD] = Value::Object(conn);
    let n = node["props"].as_array().map(Vec::len).unwrap_or(0);
    let v = node["variants"].as_array().map(Vec::len).unwrap_or(0);
    doc["nodes"].as_array_mut().ok_or("nodes가 없습니다")?.push(node);
    let mut msg = format!("메인 컴포넌트 \"{}\"({base})를 만들었습니다: 속성 {n}개, 변형 {v}개", code.name);
    if !skipped.is_empty() {
        msg.push_str(&format!("\n디자인에 두지 않은 코드 속성(이벤트·숫자 등): {}", skipped.join(", ")));
    }
    if !code.open.is_empty() {
        msg.push_str(&format!("\n다른 파일의 타입은 읽지 않았습니다: {}", code.open.join(", ")));
    }
    Ok(msg)
}

/// Adds the code's new props, values, and layers to an existing main; nothing is removed.
fn update(doc: &mut Value, id: &str, code: &CodeComponent, source: &str) -> Result<String, String> {
    let main = find_by_id_mut(doc, id).filter(|m| js::truthy(m.get("component"))).ok_or_else(|| format!("\"{id}\"는 메인 컴포넌트가 아닙니다"))?;
    let base = id.to_string();
    let mut conn = main.get(FIELD).and_then(Value::as_object).cloned().unwrap_or_default();
    let mut mapping = conn.get("props").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut props: Vec<Value> = main.get("props").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut values = main.get("values").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut layers: Vec<Value> = main.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
    let has_text = props.iter().any(|p| p.get("type").is_some_and(|t| t == "text"));
    let mut added = Vec::new();
    let mut new_values = Vec::new();
    for p in &code.props {
        let existing = mapping.iter().find(|(_, m)| m.get("prop").and_then(Value::as_str) == Some(p.name.as_str())).map(|(k, _)| k.clone());
        match existing {
            Some(design) => {
                let Kind::Enum(code_values) = &p.kind else { continue };
                let map = mapping.get(&design).and_then(|m| m.get("map")).and_then(Value::as_object).cloned().unwrap_or_default();
                let Some(dp) = props.iter_mut().find(|d| d.get("name").and_then(Value::as_str) == Some(design.as_str())) else { continue };
                let Some(list) = dp.get_mut("values").and_then(Value::as_array_mut) else { continue };
                for cv in code_values {
                    let reached = list.iter().any(|v| map.get(&js::string(Some(v))).map(|m| js::string(Some(m))).unwrap_or_else(|| js::string(Some(v))) == *cv);
                    if !reached && !list.contains(&json!(cv)) {
                        list.push(json!(cv));
                        new_values.push(format!("{design}={cv}"));
                    }
                }
            }
            None => {
                let Some(a) = build(p, &base, !has_text) else { continue };
                let name = js::string(a.prop.get("name"));
                if props.iter().any(|d| d.get("name").and_then(Value::as_str) == Some(name.as_str())) {
                    continue;
                }
                mapping.insert(name.clone(), a.mapping);
                if let Some(l) = a.layer {
                    layers.push(l);
                }
                if let Some((k, v)) = a.value {
                    values.insert(k, v);
                }
                props.push(a.prop);
                added.push(name);
            }
        }
    }
    let gone: Vec<String> = mapping
        .iter()
        .filter_map(|(design, m)| {
            let prop = js::string(m.get("prop"));
            (code.get(&prop).is_none() && prop != "children" && code.open.is_empty()).then(|| format!("{design}({prop})"))
        })
        .collect();
    conn.insert("props".into(), Value::Object(mapping));
    if !conn.contains_key("import") && !conn.contains_key("component") {
        conn.insert("import".into(), json!(code.name));
    }
    conn.insert("source".into(), json!(source));
    main.insert("props".into(), Value::Array(props));
    if !values.is_empty() {
        main.insert("values".into(), Value::Object(values));
    }
    main.insert("children".into(), Value::Array(layers));
    main.insert(FIELD.into(), Value::Object(conn));
    let mut msg = format!("\"{id}\"를 코드 {}에 맞췄습니다: 새 속성 {}개, 새 값 {}개", code.name, added.len(), new_values.len());
    if !added.is_empty() {
        msg.push_str(&format!("\n더한 속성: {}", added.join(", ")));
    }
    if !new_values.is_empty() {
        msg.push_str(&format!("\n더한 값: {} (변형 모양은 직접 정하세요)", new_values.join(", ")));
    }
    if !gone.is_empty() {
        msg.push_str(&format!("\n코드에 없는 속성(지우지 않음): {}", gone.join(", ")));
    }
    Ok(msg)
}

/// The main already standing for this code component, if any.
fn connected_to(doc: &Value, name: &str) -> Option<String> {
    let nodes = doc.get("nodes")?.as_array()?;
    super::unit::mains_of(nodes).iter().find_map(|(id, m)| {
        let c = m.get(FIELD)?;
        let import = c.get("import").or(c.get("component")).and_then(Value::as_str)?;
        (import.split('.').next() == Some(name)).then(|| id.clone())
    })
}

/// Creates or updates a main component from a source text; returns the message.
pub fn apply(doc: &mut Value, text: &str, path: &str, a: &Value) -> Result<String, String> {
    let s = |k: &str| a.get(k).and_then(Value::as_str).filter(|v| !v.trim().is_empty());
    let code = props::parse(text, path, s("component"))?;
    let target = s("nodeId").map(str::to_string).or_else(|| connected_to(doc, &code.name));
    match target {
        Some(id) => update(doc, &id, &code, path),
        None => create(doc, &code, path, s("package"), s("page")),
    }
}

pub fn run_tool(doc: &Value, a: &Value, host: Option<&dyn Host>) -> Outcome {
    let Some(host) = host else { return fail("이 환경에서는 코드 파일을 읽을 수 없습니다") };
    let path = a.get("source").and_then(Value::as_str).unwrap_or_default().to_string();
    let text = match host.read_text(&path) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    mutate(Some(doc), &[], |d| apply(d, &text, &path, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "export type ButtonProps = { size?: 'sm' | 'md' | 'lg'; variant?: 'primary' | 'ghost'; disabled?: boolean; withIcon?: boolean; icon?: React.ReactNode; children: React.ReactNode; onClick?: () => void };\nexport function Button({ size = 'md', variant = 'primary', withIcon = false, ...rest }: ButtonProps) { return null; }";

    #[test]
    fn creates_a_component_set_with_a_code_connection() {
        let mut doc = json!({ "version": 2, "nodes": [] });
        let msg = apply(&mut doc, SRC, "src/Button.tsx", &json!({ "package": "@acme/ui" })).unwrap();
        assert!(msg.contains("속성 6개"), "{msg}");
        let main = &doc["nodes"][0];
        assert_eq!(main["id"], json!("code-button"));
        assert_eq!(main["values"], json!({ "Size": "md", "Variant": "primary", "Disabled": "false" }));
        assert_eq!(main["code"]["props"]["Disabled"], json!({ "prop": "disabled", "map": { "false": false, "true": true } }));
        assert_eq!(main["code"]["props"]["Label"], json!({ "prop": "children" }));
        assert_eq!(main["code"]["source"], json!("src/Button.tsx"));
        assert_eq!(main["variants"].as_array().unwrap().len(), 4, "sm, lg, ghost, true");
        let text = js::file_text(&doc);
        let parsed = crate::parse_doc(&text);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert!(crate::doc_warnings(parsed.doc.as_ref().unwrap()).is_empty(), "{:?}", crate::doc_warnings(parsed.doc.as_ref().unwrap()));
        // Importing a newer version adds only what is new.
        let newer =
            SRC.replace("'sm' | 'md' | 'lg'", "'sm' | 'md' | 'lg' | 'xl'").replace("withIcon?: boolean;", "withIcon?: boolean; tone?: 'neutral' | 'brand';");
        let msg = apply(&mut doc, &newer, "src/Button.tsx", &json!({})).unwrap();
        assert!(msg.contains("새 속성 1개, 새 값 1개"), "{msg}");
        assert_eq!(doc["nodes"].as_array().unwrap().len(), 1);
        assert_eq!(doc["nodes"][0]["props"][0]["values"], json!(["sm", "md", "lg", "xl"]));
    }
}
