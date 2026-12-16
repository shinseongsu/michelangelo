//! MCP tools for code connection. [`crate::tools`] lists them and sends calls here.

use serde_json::{json, Map, Value};

use super::{files_text, generate, TARGETS};
use crate::tools::{fail, ok, Host, Outcome};

fn tool(name: &str, title: &str, description: &str, schema: Value, read_only: bool) -> Value {
    let mut t = Map::new();
    t.insert("name".into(), json!(name));
    t.insert("title".into(), json!(title));
    t.insert("description".into(), json!(description));
    t.insert("inputSchema".into(), schema);
    if read_only {
        t.insert("annotations".into(), json!({ "readOnlyHint": true }));
    }
    Value::Object(t)
}

pub fn defs() -> Vec<Value> {
    vec![
        tool(
            "get_code",
            "코드로 보기",
            "Returns a layer or frame as code. Default: React (TSX) with inline styles, where instances of main components with a `code` connection become those code components (imports, props mapped from variant values, text, booleans, swaps, and slots) and other layers are written as the exported site draws them; an instance of a component without `code` gets a TODO comment. target vue, svelte, or html, or styles \"css\", writes files instead: a CSS file of classes (design values stay var(--token-*), with tokens.css holding the :root and mode rules), breakpoints of a page as media queries, hover and press effects and hover variants as :hover/:active rules, links as <a>, and variant interactions (tap, press, mouse enter/leave) as a state variable with event handlers. component: true writes a main component as its own component: its properties become typed props (variant values as a union, text, boolean, swap and slot content as ReactNode / Vue slots / Svelte snippets / <slot>), variants become data attributes with one rule per variant, and a State property's Hover, Pressed, Focused, and Disabled values also follow :hover, :active, :focus-visible, and :disabled. For html, a component becomes a custom element (Web Component) with a demo page. dir writes the files into that folder of the project. Connect a main component by setting its `code` field with update_layer: { \"package\": \"@acme/ui\", \"import\": \"Button\", \"component\": \"Button\", \"props\": { \"Size\": { \"prop\": \"size\", \"map\": { \"Large\": \"lg\" } }, \"Label\": { \"prop\": \"children\" } } }.",
            json!({ "type": "object", "properties": {
                "nodeId": { "type": "string" },
                "target": { "type": "string", "enum": TARGETS, "description": "Default react" },
                "styles": { "type": "string", "enum": ["inline", "css"], "description": "React only; default inline. Other targets always use CSS" },
                "component": { "type": "boolean", "description": "Write a main component as its own component (props, variants, states)" },
                "dir": { "type": "string", "description": "Folder in the project to write the files to, such as \"generated/button\"" }
            }, "required": ["nodeId"], "additionalProperties": false }),
            false,
        ),
        tool(
            "check_code_props",
            "코드 속성 맞춰 보기",
            "Reads the source of connected code components (TypeScript/TSX, Vue, or Svelte: props from an interface or type, defineProps, or $props) and compares them with the design: props the connection names that the code does not have, variant values that are not in the code's union of string literals, booleans or text mapped to props of another type, required code props the design never sets, and code props or values the design does not cover. The source is `code.source` of the main component (a path in the project), or `source` here, or the file under `dir` named like the component. Without nodeId every connected main is checked. Returns JSON.",
            json!({ "type": "object", "properties": {
                "nodeId": { "type": "string", "description": "A main component; default every connected main" },
                "source": { "type": "string", "description": "Source file to read instead of code.source" },
                "dir": { "type": "string", "description": "Folder of the code repository to look in for <Component>.tsx/.vue/.svelte" }
            }, "additionalProperties": false }),
            true,
        ),
        tool(
            "import_code_component",
            "코드에서 컴포넌트 가져오기",
            "Creates a main component from a code component's props, or adds what is new to an existing one: string-literal unions become variant properties (one variant per value), booleans become boolean properties on a placeholder layer (or a false/true variant property for state-like names such as disabled), string props and text children become text layers with text properties, and ReactNode/Snippet/slot props become slot frames. The new component gets a code connection (package, import, props, source). With nodeId (or a main already connected to the same import) only new properties, values, and layers are added; nothing is removed, and props the code no longer has are listed. The open app can undo it with Cmd+Z.",
            json!({ "type": "object", "properties": {
                "source": { "type": "string", "description": "Source file (.tsx, .ts, .jsx, .vue, .svelte), relative to the project or absolute" },
                "component": { "type": "string", "description": "Component name in the file; default the file's main component" },
                "package": { "type": "string", "description": "Package to import from, such as \"@acme/ui\"" },
                "nodeId": { "type": "string", "description": "Main component to update instead of creating one" },
                "page": { "type": "string", "description": "Canvas page id for a new component" }
            }, "required": ["source"], "additionalProperties": false }),
            false,
        ),
    ]
}

/// Runs a tool, or `None` when the name is not one of these.
pub fn run(name: &str, a: &Value, doc: Option<&Value>, errors: &[String], host: Option<&dyn Host>) -> Option<Outcome> {
    if !["get_code", "check_code_props", "import_code_component"].contains(&name) {
        return None;
    }
    let Some(doc) = doc else { return Some(fail(errors.join("\n"))) };
    let s = |k: &str| a.get(k).and_then(Value::as_str);
    Some(match name {
        "get_code" => {
            let id = s("nodeId").unwrap_or_default();
            let target = s("target").unwrap_or("react");
            let css = s("styles") == Some("css");
            let component = a.get("component").is_some_and(|c| c == true);
            match generate(doc, id, target, css, component) {
                Err(e) => fail(e),
                Ok(files) => match s("dir").map(str::trim).filter(|d| !d.is_empty()) {
                    None => ok(files_text(&files)),
                    Some(dir) => {
                        let list: Vec<String> = files.iter().map(|f| format!("{}/{}", dir.trim_end_matches('/'), f.path)).collect();
                        Outcome {
                            text: format!("파일 {}개를 썼습니다: {}\n\n{}", list.len(), list.join(", "), files_text(&files)),
                            files: list.into_iter().zip(files.into_iter().map(|f| f.text)).collect(),
                            ..Default::default()
                        }
                    }
                },
            }
        }
        "check_code_props" => match super::check::run_tool(doc, a, host) {
            Ok(v) => ok(crate::js::stringify(&v, 2)),
            Err(e) => fail(e),
        },
        _ => super::import::run_tool(doc, a, host),
    })
}
