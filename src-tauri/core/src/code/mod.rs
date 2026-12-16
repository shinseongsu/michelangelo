//! Code connection: a main component can name the real code component it stands for, and a layer
//! or frame can be turned into React (TSX) that uses those components.
//!
//! ```json
//! "code": {
//!   "package": "@acme/ui", "import": "Button", "component": "Button",
//!   "props": {
//!     "Size": { "prop": "size", "map": { "Small": "sm", "Large": "lg" } },
//!     "Label": { "prop": "children" },
//!     "Show icon": { "prop": "withIcon" }
//!   },
//!   "fixed": { "type": "button" }
//! }
//! ```
//!
//! `props` is keyed by the main's property names (variant properties and text, boolean, swap, and
//! slot properties). A variant value goes through `map` when it has one; text becomes a string
//! prop, a boolean a boolean prop, a swap the JSX of the swapped component, and a slot its content
//! as JSX; `"children"` puts it between the tags. `fixed` props are always written. `import` is the
//! named export (`default: true` imports it as the default export instead) and `component` the JSX
//! tag (it may be `Button.Root`), which defaults to `import`.
//!
//! Layers that are not connected are written the way the exported site draws them (a `div` with
//! the same inline style); an instance of a component without `code` gets a TODO comment, and
//! media layers that need a player get a TODO in place.

pub mod build;
pub mod check;
pub mod emit;
pub mod import;
pub mod ir;
pub mod props;
pub mod react;
pub mod tools;
pub mod unit;

use serde_json::{Map, Value};

use crate::js;

pub const FIELD: &str = "code";

fn is_ident_path(s: &str) -> bool {
    !s.is_empty()
        && s.split('.').all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        })
}

fn is_prop_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '-')
}

/// Every object with a `code` field, with its JSON path, anywhere in the layer tree.
fn each_code<'a>(list: &'a [Value], at: &str, out: &mut Vec<(String, &'a Map<String, Value>)>) {
    for (i, n) in list.iter().enumerate() {
        let Some(m) = n.as_object() else { continue };
        let here = format!("{at}[{i}]");
        if m.contains_key(FIELD) {
            out.push((here.clone(), m));
        }
        if let Some(children) = m.get("children").and_then(Value::as_array) {
            each_code(children, &format!("{here}.children"), out);
        }
    }
}

fn connected(doc: &Map<String, Value>) -> Vec<(String, &Map<String, Value>)> {
    let mut out = Vec::new();
    each_code(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), "nodes", &mut out);
    out
}

/// Problems that make a `code` field unusable: it is on a main component, and its names are code names.
pub fn code_errors(doc: &Map<String, Value>) -> Vec<String> {
    let mut out = Vec::new();
    for (at, node) in connected(doc) {
        let at = format!("{at}.{FIELD}");
        if !js::truthy(node.get("component")) {
            out.push(format!("{at}: 코드 연결은 메인 컴포넌트(component: true)에만 쓸 수 있습니다"));
            continue;
        }
        let Some(code) = node.get(FIELD).and_then(Value::as_object) else {
            out.push(format!("{at}: 객체여야 합니다 (예: {{ \"package\": \"@acme/ui\", \"component\": \"Button\" }})"));
            continue;
        };
        let tag = code.get("component").or(code.get("import"));
        if !tag.and_then(Value::as_str).is_some_and(is_ident_path) {
            out.push(format!("{at}.component: 코드 컴포넌트 이름이 필요합니다 (예: \"Button\", \"Dialog.Root\")"));
        }
        if let Some(i) = code.get("import") {
            if !i.as_str().is_some_and(|s| is_ident_path(s) && !s.contains('.')) {
                out.push(format!("{at}.import: 가져올 이름이어야 합니다 (예: \"Button\")"));
            }
        }
        for key in ["package", "source"] {
            if code.get(key).is_some_and(|v| !v.as_str().is_some_and(|s| !s.trim().is_empty())) {
                out.push(format!("{at}.{key}: 문자열이어야 합니다"));
            }
        }
        if let Some(props) = code.get("props") {
            let Some(props) = props.as_object() else {
                out.push(format!("{at}.props: 디자인 속성 이름 → {{ \"prop\": … }} 객체여야 합니다"));
                continue;
            };
            for (name, p) in props {
                if !p.get("prop").and_then(Value::as_str).is_some_and(is_prop_name) {
                    out.push(format!("{at}.props.{name}.prop: 코드 속성 이름이 필요합니다 (예: \"size\", \"children\")"));
                }
                if p.get("map").is_some_and(|m| !m.is_object()) {
                    out.push(format!("{at}.props.{name}.map: 디자인 값 → 코드 값 객체여야 합니다"));
                }
            }
        }
        if code.get("fixed").is_some_and(|f| !f.is_object()) {
            out.push(format!("{at}.fixed: 코드 속성 → 값 객체여야 합니다"));
        }
    }
    out
}

/// Code connections that name a property or value the component does not have: only a warning,
/// since the design may be ahead of the code (or the other way round).
pub fn code_warnings(doc: &Map<String, Value>) -> Vec<String> {
    let mut out = Vec::new();
    for (at, node) in connected(doc) {
        let Some(props) = node.get(FIELD).and_then(|c| c.get("props")).and_then(Value::as_object) else { continue };
        let design: Vec<&Map<String, Value>> = node.get("props").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
        for (name, p) in props {
            let Some(d) = design.iter().find(|d| d.get("name").is_some_and(|n| n == name.as_str())) else {
                out.push(format!("{at}.code.props.{name}: 컴포넌트에 \"{name}\" 속성이 없습니다"));
                continue;
            };
            let values: Vec<&str> = d.get("values").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
            for k in p.get("map").and_then(Value::as_object).map(|m| m.keys().collect::<Vec<_>>()).unwrap_or_default() {
                if !values.contains(&k.as_str()) {
                    out.push(format!("{at}.code.props.{name}.map.{k}: \"{name}\"에 없는 값입니다"));
                }
            }
        }
        for d in design {
            let name = js::string(d.get("name"));
            if !props.contains_key(&name) {
                out.push(format!("{at}.code.props: 디자인 속성 \"{name}\"의 코드 대응이 없습니다"));
            }
        }
    }
    out
}

/// Frameworks `get_code` writes.
pub const TARGETS: [&str; 4] = ["react", "vue", "svelte", "html"];

/// Code for the layer `id`. React with inline styles is the first form (one TSX text, as before);
/// every other form is a set of files with the styles in CSS classes, breakpoints as media queries,
/// and hover, press, links, and variant interactions as CSS and event handlers. `component` writes
/// a main component as a component of its own (props, variants, states) instead of a use of it.
pub fn generate(doc: &Value, id: &str, target: &str, css: bool, component: bool) -> Result<Vec<ir::File>, String> {
    if !TARGETS.contains(&target) {
        return Err(format!("target은 {} 중 하나여야 합니다", TARGETS.join(", ")));
    }
    if target == "react" && !css && !component {
        return Ok(vec![ir::File { path: format!("{}.tsx", react::function_name(&layer_label(doc, id)?)), text: react::react_code(doc, id)? }]);
    }
    let html = target == "html";
    let unit = if component { unit::component(doc, id, html)? } else { unit::screen(doc, id, html)? };
    Ok(match target {
        "vue" => emit::vue(&unit),
        "svelte" => emit::svelte(&unit),
        "html" => emit::html(&unit, component),
        _ => emit::react(&unit),
    })
}

fn layer_label(doc: &Value, id: &str) -> Result<String, String> {
    let nodes = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let node = crate::doc::find_node(nodes, id).ok_or_else(|| format!("레이어 \"{id}\"을 찾을 수 없습니다"))?;
    Ok(js::string(js::nullish(node.get("name")).or(node.get("id"))))
}

/// Files as one text: each starts with a `// 파일: <path>` line (`<!-- … -->` for markup).
pub fn files_text(files: &[ir::File]) -> String {
    if let [one] = files {
        return one.text.clone();
    }
    files
        .iter()
        .map(|f| {
            let line = if f.path.ends_with(".vue") || f.path.ends_with(".svelte") || f.path.ends_with(".html") {
                format!("<!-- 파일: {} -->", f.path)
            } else if f.path.ends_with(".css") {
                format!("/* 파일: {} */", f.path)
            } else {
                format!("// 파일: {}", f.path)
            };
            format!("{line}\n{}", f.text)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
