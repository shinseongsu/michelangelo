//! React (TSX) for a layer: instances of connected components become those components with their
//! props; everything else is written as the exported site draws it.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::FIELD;
use crate::css::node_css;
use crate::doc::find_node;
use crate::js;
use crate::media::is_media;
use crate::resolve::expand_with;

type Node = Map<String, Value>;

struct Writer<'a> {
    mains: Map<String, Value>,
    /// Package → (default import, named imports).
    imports: BTreeMap<String, (Option<String>, Vec<String>)>,
    todos: usize,
    doc: &'a Value,
}

/// A JavaScript string literal.
fn lit(s: &str) -> String {
    let mut out = String::new();
    js::quote(&mut out, s);
    out
}

/// A value as a JSX attribute: strings in quotes when they can be, everything else in braces.
fn attr(name: &str, v: &Value) -> String {
    match v {
        Value::Bool(true) => name.to_string(),
        Value::String(s) if !s.contains(['"', '\n', '{', '}', '\\']) => format!("{name}=\"{s}\""),
        other => format!("{name}={{{}}}", js::stringify(other, 0)),
    }
}

/// Text between tags: plain when safe, else as a string expression.
fn text_child(s: &str) -> String {
    if s.is_empty() || s.contains(['{', '}', '<', '>', '\n', '&']) || s != s.trim() {
        format!("{{{}}}", lit(s))
    } else {
        s.to_string()
    }
}

/// The inline style object for a layer, as the site's CSS has it. `undefined` values are left out.
fn style_object(css: &Map<String, Value>) -> String {
    let parts: Vec<String> = js::entries(css)
        .into_iter()
        .filter(|(_, v)| *v != "undefined" && !v.is_null())
        .map(|(k, v)| {
            let value = match v {
                Value::String(s) if s.starts_with("url(data:") => lit("url(/* TODO: 내장 이미지 */)"),
                Value::String(s) => lit(s),
                other => js::stringify(other, 0),
            };
            let key = if k.chars().all(|c| c.is_ascii_alphanumeric()) { k.clone() } else { lit(k) };
            format!("{key}: {value}")
        })
        .collect();
    format!("{{{{ {} }}}}", parts.join(", "))
}

fn pad(depth: usize) -> String {
    "  ".repeat(depth)
}

/// A component name for a function from a layer name: letters and digits, starting upper case.
pub fn function_name(name: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(if upper { c.to_ascii_uppercase() } else { c });
            upper = false;
        } else {
            upper = true;
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert_str(0, "Screen");
    }
    out
}

impl Writer<'_> {
    fn import(&mut self, code: &Node) {
        let package = code.get("package").and_then(Value::as_str).unwrap_or("").to_string();
        let name = code.get("import").or(code.get("component")).and_then(Value::as_str).unwrap_or_default();
        let name = name.split('.').next().unwrap_or_default().to_string();
        if package.is_empty() || name.is_empty() {
            return;
        }
        let entry = self.imports.entry(package).or_default();
        if js::truthy(code.get("default")) {
            entry.0 = Some(name);
        } else if !entry.1.contains(&name) {
            entry.1.push(name);
        }
    }

    fn import_lines(&self) -> Vec<String> {
        self.imports
            .iter()
            .map(|(pkg, (default, named))| {
                let mut parts = Vec::new();
                if let Some(d) = default {
                    parts.push(d.clone());
                }
                if !named.is_empty() {
                    parts.push(format!("{{ {} }}", named.join(", ")));
                }
                format!("import {} from {};", parts.join(", "), lit(pkg))
            })
            .collect()
    }

    fn todo(&mut self, what: &str) -> String {
        self.todos += 1;
        format!("{{/* TODO: {what} */}}")
    }

    /// A layer that is not a connected instance, written as the site draws it.
    fn plain(&mut self, node: &Node, parent: Option<&Node>, depth: usize) -> Vec<String> {
        let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
        let css = node_css(node, parent, true);
        let style = style_object(&css);
        let p = pad(depth);
        let label = js::string(js::nullish(node.get("name")).or(node.get("id")));
        let mut out = Vec::new();
        match kind {
            "text" => {
                let text = node.get("text").and_then(Value::as_str).unwrap_or_default();
                out.push(format!("{p}<p style={style}>{}</p>", text_child(text)));
            }
            "image" => {
                let src = node.get("src").and_then(Value::as_str).unwrap_or_default();
                let src = if src.starts_with("data:") { format!("{} /* TODO: 내장 이미지를 파일로 옮기세요 */", lit("")) } else { lit(src) };
                let alt = node.get("alt").and_then(Value::as_str).unwrap_or_default();
                out.push(format!("{p}<img src={{{src}}} alt={} style={style} />", lit(alt)));
            }
            k if is_media(k) => {
                let todo = self.todo(&format!("{k} 레이어 \"{label}\": 플레이어 컴포넌트를 연결하세요"));
                out.push(format!("{p}{todo}"));
                out.push(format!("{p}<div style={style} />"));
            }
            _ => {
                let children: Vec<&Value> = node.get("children").and_then(Value::as_array).into_iter().flatten().collect();
                if children.is_empty() {
                    out.push(format!("{p}<div style={style} />"));
                } else {
                    out.push(format!("{p}<div style={style}>"));
                    for c in children {
                        if let Some(c) = c.as_object() {
                            out.extend(self.layer(c, Some(node), depth + 1));
                        }
                    }
                    out.push(format!("{p}</div>"));
                }
            }
        }
        out
    }

    /// One layer: a connected instance as its component, anything else as the site draws it.
    fn layer(&mut self, node: &Node, parent: Option<&Node>, depth: usize) -> Vec<String> {
        if node.get("type").is_some_and(|t| t == "instance") {
            let cid = js::string(node.get("componentId"));
            if let Some(main) = self.mains.get(&cid).and_then(Value::as_object).cloned() {
                if main.get(FIELD).is_some_and(Value::is_object) {
                    return self.connected(node, &main, depth);
                }
                let label = js::string(js::nullish(main.get("name")).or(main.get("id")));
                let todo = self.todo(&format!("컴포넌트 \"{label}\"({cid})에 코드 연결이 없어 디자인대로 그렸습니다"));
                let mut out = vec![format!("{}{todo}", pad(depth))];
                if let Some(shown) = expand_with(&Value::Object(node.clone()), &self.mains).as_object() {
                    out.extend(self.plain(shown, parent, depth));
                }
                return out;
            }
        }
        self.plain(node, parent, depth)
    }

    /// The JSX of an instance of a connected component.
    fn connected(&mut self, inst: &Node, main: &Node, depth: usize) -> Vec<String> {
        let code = main.get(FIELD).and_then(Value::as_object).cloned().unwrap_or_default();
        self.import(&code);
        let tag = code.get("component").or(code.get("import")).and_then(Value::as_str).unwrap_or("Component").to_string();
        let mapping = code.get("props").and_then(Value::as_object).cloned().unwrap_or_default();
        let empty = Map::new();
        let overrides = inst.get("overrides").and_then(Value::as_object).unwrap_or(&empty);
        let main_layer = |id: &str| -> Option<Node> {
            find_node(main.get("children").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), id).and_then(Value::as_object).cloned()
        };
        let over = |id: &str, k: &str| overrides.get(id).and_then(|o| o.get(k)).cloned();
        let named = main
            .get("variants")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|v| v.get("id") == inst.get("variant"))
            .and_then(|v| v.get("values"))
            .cloned();
        let mut attrs: Vec<String> = Vec::new();
        let mut children: Vec<String> = Vec::new();
        let mut todos: Vec<String> = Vec::new();
        for (k, v) in code.get("fixed").and_then(Value::as_object).into_iter().flatten() {
            attrs.push(attr(k, v));
        }
        for p in main.get("props").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object) {
            let name = js::string(p.get("name"));
            let Some(m) = mapping.get(&name) else {
                todos.push(format!("속성 \"{name}\"의 코드 대응이 없습니다"));
                continue;
            };
            let prop = js::string(m.get("prop"));
            let layer = js::string(p.get("layer"));
            let value: Option<Value> = match p.get("type").and_then(Value::as_str).unwrap_or_default() {
                "variant" => {
                    let picked = inst
                        .get("values")
                        .and_then(|v| v.get(&name))
                        .or_else(|| named.as_ref().and_then(|v| v.get(&name)))
                        .or_else(|| main.get("values").and_then(|v| v.get(&name)))
                        .or_else(|| p.get("values").and_then(|v| v.get(0)))
                        .cloned();
                    picked.map(|v| m.get("map").and_then(|map| map.get(js::string(Some(&v)))).cloned().unwrap_or(v))
                }
                "text" => over(&layer, "text").or_else(|| main_layer(&layer).and_then(|l| l.get("text").cloned())),
                "boolean" => {
                    Some(Value::Bool(!js::truthy(over(&layer, "hidden").as_ref().or(main_layer(&layer).and_then(|l| l.get("hidden").cloned()).as_ref()))))
                }
                "swap" => {
                    let target = over(&layer, "componentId").or_else(|| main_layer(&layer).and_then(|l| l.get("componentId").cloned()));
                    let jsx = target.map(|t| js::string(Some(&t))).and_then(|t| {
                        let swapped = self.mains.get(&t).and_then(Value::as_object).cloned()?;
                        let fake: Node =
                            [("type".to_string(), Value::String("instance".into())), ("componentId".to_string(), Value::String(t))].into_iter().collect();
                        Some(self.connected_or_todo(&fake, &swapped))
                    });
                    jsx.map(Value::String)
                }
                "slot" => {
                    let content: Vec<Node> = inst
                        .get("children")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter(|c| crate::components::slot_of(main, c).is_some_and(|s| s == layer.as_str()))
                        .filter_map(|c| c.as_object().cloned())
                        .collect();
                    let lines: Vec<String> = content.iter().flat_map(|c| self.layer(c, None, depth + 1)).collect();
                    if prop == "children" {
                        children.extend(lines);
                        continue;
                    }
                    Some(Value::String(format!("<>\n{}\n{}</>", lines.join("\n"), pad(depth))))
                }
                _ => None,
            };
            let Some(value) = value else { continue };
            match (&value, prop.as_str(), p.get("type").and_then(Value::as_str)) {
                (Value::String(s), "children", Some("text")) => children.push(format!("{}{}", pad(depth + 1), text_child(s))),
                (Value::String(s), "children", Some("swap")) => children.push(format!("{}{s}", pad(depth + 1))),
                (Value::String(s), _, Some("swap" | "slot")) => attrs.push(format!("{prop}={{{s}}}")),
                (Value::Bool(false), _, _) => attrs.push(format!("{prop}={{false}}")),
                (v, _, _) => attrs.push(attr(&prop, v)),
            }
        }
        let p = pad(depth);
        let mut out: Vec<String> = todos.iter().map(|t| format!("{p}{}", self.todo(t))).collect();
        let open = if attrs.is_empty() { tag.clone() } else { format!("{tag} {}", attrs.join(" ")) };
        if children.is_empty() {
            out.push(format!("{p}<{open} />"));
        } else {
            out.push(format!("{p}<{open}>"));
            out.extend(children);
            out.push(format!("{p}</{tag}>"));
        }
        out
    }

    /// JSX on one line for a swapped-in component.
    fn connected_or_todo(&mut self, inst: &Node, main: &Node) -> String {
        if main.get(FIELD).is_some_and(Value::is_object) {
            self.connected(inst, main, 0).join(" ")
        } else {
            let label = js::string(js::nullish(main.get("name")).or(main.get("id")));
            self.todos += 1;
            format!("null /* TODO: 컴포넌트 \"{label}\"에 코드 연결이 없습니다 */")
        }
    }
}

/// React (TSX) for the layer `id`: a function component returning it. A main component gives an
/// example of using its code component with the main's own values.
pub fn react_code(doc: &Value, id: &str) -> Result<String, String> {
    let nodes = doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let node = find_node(nodes, id).and_then(Value::as_object).ok_or_else(|| format!("레이어 \"{id}\"을 찾을 수 없습니다"))?;
    let mut mains = Map::new();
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
    collect(nodes, &mut mains);
    let mut w = Writer { mains, imports: BTreeMap::new(), todos: 0, doc };
    let name = function_name(&js::string(js::nullish(node.get("name")).or(node.get("id"))));
    let body = if js::truthy(node.get("component")) && node.get(FIELD).is_some_and(Value::is_object) {
        let example: Node =
            [("type".to_string(), Value::String("instance".into())), ("componentId".to_string(), Value::String(id.into()))].into_iter().collect();
        w.connected(&example, node, 2)
    } else {
        // The layer is drawn where its parent would put it; on its own it starts at the corner.
        let mut root = node.clone();
        root.insert("x".into(), Value::from(0));
        root.insert("y".into(), Value::from(0));
        w.layer(&root, None, 2)
    };
    let mut out = w.import_lines();
    if !out.is_empty() {
        out.push(String::new());
    }
    let uses_tokens = js::stringify(&Value::Array(body.iter().map(|l| Value::String(l.clone())).collect()), 0).contains("var(--token-");
    if uses_tokens && w.doc.get("tokens").is_some() {
        out.push("// 디자인 값은 CSS 변수(--token-*)입니다. 내보낸 HTML의 :root 규칙을 함께 쓰세요.".into());
    }
    if w.todos > 0 {
        out.push(format!("// TODO {}곳: 코드 연결이 없거나 직접 옮겨야 하는 부분입니다.", w.todos));
    }
    out.push(format!("export function {name}() {{"));
    out.push("  return (".into());
    out.extend(body);
    out.push("  );".into());
    out.push("}".into());
    Ok(out.join("\n") + "\n")
}
