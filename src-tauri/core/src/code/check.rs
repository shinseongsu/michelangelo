//! Comparing a connected main component with the props its code component really has (read by
//! [`super::props`]). Problems are things that would break or mislead: a prop or value the code does
//! not have, a type that does not fit, a required prop the design never sets. Notes are what the
//! design does not cover yet: code props without a design property, and code values no design value
//! maps to.

use serde_json::{json, Map, Value};

use super::props::{self, CodeComponent, Kind};
use super::FIELD;
use crate::js;
use crate::tools::Host;

/// Props a design never sets on purpose: styling hooks, events, refs, and attributes.
fn plumbing(name: &str) -> bool {
    ["className", "class", "style", "ref", "key", "id", "as", "asChild", "sx", "css", "testId", "tabIndex", "role", "slot"].contains(&name)
        || name.starts_with("aria-")
        || name.starts_with("data-")
        || (name.len() > 2 && name.starts_with("on") && name[2..].starts_with(|c: char| c.is_ascii_uppercase()))
}

fn issue(kind: &str, prop: &str, message: String) -> Value {
    json!({ "kind": kind, "prop": prop, "message": message })
}

/// Problems and notes for one main component against its code component.
pub fn compare(main: &Map<String, Value>, code: &CodeComponent) -> (Vec<Value>, Vec<Value>) {
    let mut problems = Vec::new();
    let mut notes = Vec::new();
    let conn = main.get(FIELD).and_then(Value::as_object).cloned().unwrap_or_default();
    let mapping = conn.get("props").and_then(Value::as_object).cloned().unwrap_or_default();
    let fixed = conn.get("fixed").and_then(Value::as_object).cloned().unwrap_or_default();
    let open = !code.open.is_empty();
    let design_props: Vec<&Map<String, Value>> = main.get("props").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
    let mut used: Vec<String> = Vec::new();
    for d in &design_props {
        let design = js::string(d.get("name"));
        let kind = d.get("type").and_then(Value::as_str).unwrap_or_default();
        let Some(m) = mapping.get(&design) else {
            problems.push(issue("unmapped", "", format!("디자인 속성 \"{design}\"의 코드 대응이 없습니다")));
            continue;
        };
        let prop = js::string(m.get("prop"));
        used.push(prop.clone());
        let Some(cp) = code.get(&prop) else {
            if prop == "children" {
                continue;
            }
            let (k, why) = if open {
                ("unknown", format!(" ({}에 있을 수 있어 확인하지 못했습니다)", code.open.join(", ")))
            } else {
                ("missing", String::new())
            };
            problems.push(issue(k, &prop, format!("코드 {}에 \"{prop}\" 속성이 없습니다{why} — 디자인 \"{design}\"", code.name)));
            continue;
        };
        let fits = match kind {
            "variant" => matches!(cp.kind, Kind::Enum(_) | Kind::Str | Kind::Bool | Kind::Num | Kind::Other),
            "text" => matches!(cp.kind, Kind::Str | Kind::Node | Kind::Other | Kind::Enum(_)),
            "boolean" => matches!(cp.kind, Kind::Bool | Kind::Other),
            "swap" | "slot" => matches!(cp.kind, Kind::Node | Kind::Other),
            _ => true,
        };
        if !fits {
            problems.push(issue(
                "type",
                &prop,
                format!("디자인 \"{design}\"({kind})를 코드 \"{prop}\"({})에 연결했습니다 — 종류가 맞지 않습니다", cp.kind.label()),
            ));
        }
        if kind == "variant" {
            let map = m.get("map").and_then(Value::as_object);
            let values: Vec<Value> = d.get("values").and_then(Value::as_array).cloned().unwrap_or_default();
            let coded: Vec<(String, Value)> =
                values.iter().map(|v| (js::string(Some(v)), map.and_then(|m| m.get(&js::string(Some(v)))).cloned().unwrap_or_else(|| v.clone()))).collect();
            match &cp.kind {
                Kind::Enum(allowed) => {
                    for (dv, cv) in &coded {
                        let s = js::string(Some(cv));
                        if !cv.is_string() || !allowed.contains(&s) {
                            problems.push(issue(
                                "value",
                                &prop,
                                format!("디자인 \"{design}\"의 \"{dv}\" → 코드 값 \"{s}\"가 {}에 없습니다 (있는 값: {})", prop, allowed.join(", ")),
                            ));
                        }
                    }
                    let reached: Vec<String> = coded.iter().map(|(_, v)| js::string(Some(v))).collect();
                    let missing: Vec<&String> = allowed.iter().filter(|a| !reached.contains(a)).collect();
                    if !missing.is_empty() {
                        notes.push(issue(
                            "code-values",
                            &prop,
                            format!(
                                "코드 \"{prop}\"의 값 {}는 디자인 \"{design}\"에 없습니다",
                                missing.iter().map(|m| format!("\"{m}\"")).collect::<Vec<_>>().join(", ")
                            ),
                        ));
                    }
                }
                Kind::Bool => {
                    for (dv, cv) in &coded {
                        if !cv.is_boolean() {
                            problems.push(issue(
                                "value",
                                &prop,
                                format!("코드 \"{prop}\"는 boolean인데 디자인 \"{design}\"의 \"{dv}\"가 true/false로 바뀌지 않습니다 (map을 쓰세요)"),
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for k in fixed.keys() {
        used.push(k.clone());
        if code.get(k).is_none() && !open {
            problems.push(issue("missing", k, format!("fixed의 \"{k}\"가 코드 {}에 없습니다", code.name)));
        }
    }
    for cp in &code.props {
        if used.contains(&cp.name) {
            continue;
        }
        if cp.required && cp.default.is_none() && !matches!(cp.kind, Kind::Func) {
            problems.push(issue(
                "required",
                &cp.name,
                format!("코드의 필수 속성 \"{}\"({})를 디자인이 정하지 않습니다 — 속성을 더하거나 fixed에 적으세요", cp.name, cp.kind.label()),
            ));
        } else if !plumbing(&cp.name) && !matches!(cp.kind, Kind::Func) {
            notes.push(issue("code-only", &cp.name, format!("코드 속성 \"{}\"({})에 맞는 디자인 속성이 없습니다", cp.name, cp.kind.label())));
        }
    }
    (problems, notes)
}

fn source_files(host: &dyn Host, dir: &str, name: &str) -> Vec<String> {
    let files = host.list_files(dir).unwrap_or_default();
    let lower = name.to_ascii_lowercase();
    let stem_of = |p: &str| {
        let file = p.rsplit('/').next().unwrap_or(p);
        file.split('.').next().unwrap_or(file).to_ascii_lowercase()
    };
    let dir_of = |p: &str| p.rsplit('/').nth(1).unwrap_or("").to_ascii_lowercase();
    let mut hits: Vec<String> = files.iter().filter(|p| stem_of(p) == lower).cloned().collect();
    hits.extend(files.iter().filter(|p| stem_of(p) == "index" && dir_of(p) == lower).cloned());
    hits.truncate(3);
    hits
}

/// The MCP tool: every connected main (or `nodeId`), checked against its source.
pub fn run_tool(doc: &Value, a: &Value, host: Option<&dyn Host>) -> Result<Value, String> {
    let host = host.ok_or("이 환경에서는 코드 파일을 읽을 수 없습니다")?;
    let nodes = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let mains = super::unit::mains_of(nodes);
    let wanted = a.get("nodeId").and_then(Value::as_str);
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    let mut total = 0;
    for (id, main) in &mains {
        if wanted.is_some_and(|w| w != id) {
            continue;
        }
        let Some(main) = main.as_object() else { continue };
        let name = js::string(js::nullish(main.get("name")).or(main.get("id")));
        let Some(conn) = main.get(FIELD).and_then(Value::as_object) else {
            if wanted.is_some() {
                return Err(format!("\"{name}\"({id})에 코드 연결이 없습니다"));
            }
            continue;
        };
        let import = conn.get("import").or(conn.get("component")).and_then(Value::as_str).unwrap_or_default().split('.').next().unwrap_or_default().to_string();
        let mut sources: Vec<String> = a.get("source").or(conn.get("source")).and_then(Value::as_str).map(|s| vec![s.to_string()]).unwrap_or_default();
        if sources.is_empty() {
            if let Some(dir) = a.get("dir").and_then(Value::as_str) {
                sources = source_files(host, dir, &import);
            }
        }
        let Some(path) = sources.first().cloned() else {
            skipped.push(json!({ "id": id, "name": name, "reason": "code.source도 dir도 없어 코드 파일을 찾지 못했습니다" }));
            continue;
        };
        let text = match host.read_text(&path) {
            Ok(t) => t,
            Err(e) => {
                skipped.push(json!({ "id": id, "name": name, "reason": e }));
                continue;
            }
        };
        let code = match props::parse(&text, &path, Some(&import).filter(|i| !i.is_empty()).map(String::as_str)) {
            Ok(c) => c,
            Err(e) => {
                skipped.push(json!({ "id": id, "name": name, "reason": e }));
                continue;
            }
        };
        let (problems, notes) = compare(main, &code);
        total += problems.len();
        out.push(json!({ "id": id, "name": name, "source": path, "code": code.to_json(), "problems": problems, "notes": notes }));
    }
    if out.is_empty() && skipped.is_empty() {
        return Err("코드 연결이 있는 메인 컴포넌트가 없습니다".into());
    }
    Ok(json!({ "summary": format!("컴포넌트 {}개, 문제 {total}개", out.len()), "components": out, "skipped": skipped }))
}

/// The editor's request: one main against a source text it read.
pub fn check_text(doc: &Value, id: &str, text: &str, path: &str) -> Result<Value, String> {
    let nodes = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let main = crate::doc::find_node(nodes, id).and_then(Value::as_object).ok_or_else(|| format!("레이어 \"{id}\"을 찾을 수 없습니다"))?;
    let conn = main.get(FIELD).and_then(Value::as_object).ok_or("코드 연결이 없습니다")?;
    let import = conn.get("import").or(conn.get("component")).and_then(Value::as_str).unwrap_or_default().split('.').next().unwrap_or_default().to_string();
    let code = props::parse(text, path, Some(&import).filter(|i| !i.is_empty()).map(String::as_str))?;
    let (problems, notes) = compare(main, &code);
    Ok(json!({ "source": path, "code": code.to_json(), "problems": problems, "notes": notes }))
}
