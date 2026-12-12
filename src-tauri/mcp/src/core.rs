//! The tool logic, validation (`parseDoc`) and HTML export are the editor's own TypeScript,
//! bundled from `mcp/core-entry.ts` and run here in QuickJS. Rust only moves text in and out.

use rquickjs::{CatchResultExt, Context, Function, Object, Runtime};
use serde_json::Value;

const CORE_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/core.js"));

/// What one tool call produced, as returned by `runTool` in mcp/core.ts.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub text: String,
    pub is_error: bool,
    /// New, already validated contents of design/page.json.
    pub write: Option<String>,
    /// HTML for the export file.
    pub export_html: Option<String>,
}

/// Calls `globalThis.michelangelo[method](...args)` in a fresh engine and returns its string result.
/// A fresh engine per call keeps calls independent; loading the ~50 KB core takes a few milliseconds.
fn call(method: &str, args: &[&str]) -> Result<String, String> {
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_max_stack_size(4 * 1024 * 1024);
    let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
    ctx.with(|ctx| {
        ctx.eval::<(), _>(CORE_JS).catch(&ctx).map_err(|e| format!("core load failed: {e}"))?;
        let api: Object = ctx.globals().get("michelangelo").catch(&ctx).map_err(|e| e.to_string())?;
        let f: Function = api.get(method).catch(&ctx).map_err(|e| e.to_string())?;
        let result: rquickjs::Result<String> = match args {
            [] => f.call(()),
            [a, b, c, d] => f.call((*a, *b, *c, *d)),
            _ => unreachable!("unsupported arity"),
        };
        result.catch(&ctx).map_err(|e| e.to_string())
    })
}

/// The tool definitions (name, title, description, inputSchema, annotations) as JSON values.
pub fn tools() -> Result<Vec<Value>, String> {
    serde_json::from_str(&call("tools", &[])?).map_err(|e| e.to_string())
}

pub struct ToolContext<'a> {
    pub design_file: &'a str,
    pub guide: &'a str,
    pub export_file: Option<&'a str>,
}

pub fn run_tool(name: &str, args: &Value, file_text: &str, ctx: &ToolContext) -> Outcome {
    let ctx_json = serde_json::json!({ "designFile": ctx.design_file, "guide": ctx.guide, "exportFile": ctx.export_file }).to_string();
    let args_json = if args.is_null() { "{}".to_string() } else { args.to_string() };
    match call("run", &[name, &args_json, file_text, &ctx_json]).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string())) {
        Ok(v) => Outcome {
            text: v["text"].as_str().unwrap_or_default().to_string(),
            is_error: v["isError"].as_bool().unwrap_or(false),
            write: v["write"].as_str().map(str::to_string),
            export_html: v["exportHtml"].as_str().map(str::to_string),
        },
        Err(e) => Outcome { text: format!("내부 오류: {e}"), is_error: true, ..Default::default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CTX: ToolContext = ToolContext { design_file: "/ws/design/page.json", guide: "GUIDE", export_file: Some("/ws/site.html") };

    #[test]
    fn lists_the_eleven_tools() {
        let names: Vec<String> = tools().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(
            names,
            [
                "get_guide",
                "get_outline",
                "get_layers",
                "add_layers",
                "update_layer",
                "set_override",
                "move_layer",
                "delete_layers",
                "replace_document",
                "validate",
                "export_html"
            ]
        );
    }

    #[test]
    fn edits_go_through_parse_doc() {
        let text = michelangelo_shared::TEMPLATE;
        let ok = run_tool("update_layer", &json!({ "id": "home", "changes": { "name": "Start" } }), text, &CTX);
        assert!(!ok.is_error, "{}", ok.text);
        assert_eq!(ok.text, "수정함: home");
        assert!(ok.write.unwrap().contains("\"name\": \"Start\""));

        let bad = run_tool("update_layer", &json!({ "id": "home", "changes": { "width": "wide" } }), text, &CTX);
        assert!(bad.is_error && bad.write.is_none());
        assert!(bad.text.starts_with("저장하지 않았습니다"), "{}", bad.text);

        let broken = run_tool("validate", &json!({}), "{", &CTX);
        assert!(broken.is_error);
    }

    #[test]
    fn checks_arguments_and_exports() {
        let text = michelangelo_shared::TEMPLATE;
        let bad = run_tool("delete_layers", &json!({ "ids": [] }), text, &CTX);
        assert!(bad.is_error && bad.text.contains("ids"));
        let out = run_tool("export_html", &json!({}), text, &CTX);
        assert_eq!(out.text, "내보냄: /ws/site.html");
        assert!(out.export_html.unwrap().contains("@media"));
        assert_eq!(run_tool("get_guide", &Value::Null, text, &CTX).text, "GUIDE");
        assert!(run_tool("nope", &Value::Null, text, &CTX).is_error);
    }

    #[test]
    fn number_tokens_stay_numbers() {
        let doc =
            |value: Value| json!({ "version": 2, "tokens": [{ "id": "space", "name": "Space", "kind": "number", "value": value }], "nodes": [] }).to_string();
        let ok = run_tool("validate", &json!({}), &doc(json!(4)), &CTX);
        assert_eq!((ok.is_error, ok.text.as_str()), (false, "문제 없음"));
        let legacy = run_tool("validate", &json!({}), &doc(json!("4")), &CTX);
        assert!(!legacy.is_error && legacy.text.contains("tokens[0].value: 숫자를 문자열"), "{}", legacy.text);
        let bad = run_tool("validate", &json!({}), &doc(json!("4px")), &CTX);
        assert!(bad.is_error && bad.text.starts_with("tokens[0].value:"), "{}", bad.text);

        let added = run_tool(
            "add_layers",
            &json!({ "parentId": null, "layers": [{ "type": "frame", "x": 0, "y": 0, "width": 10, "height": 10, "style": { "borderRadius": "var(--token-space)" } }] }),
            &doc(json!(4)),
            &CTX,
        );
        let saved: Value = serde_json::from_str(&added.write.unwrap()).unwrap();
        assert_eq!(saved["tokens"][0]["value"], json!(4));
        let html = run_tool("export_html", &json!({}), &doc(json!(4)), &CTX).export_html.unwrap();
        assert!(html.contains(":root{--token-space:4px}"));
    }

    #[test]
    fn grid_wrap_and_side_padding_validate_and_export() {
        let doc = |layout: Value| {
            json!({ "version": 2, "nodes": [{ "id": "home", "type": "frame", "x": 0, "y": 0, "width": 400, "height": 300, "layout": layout,
            "children": [{ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 10, "height": 10, "widthMode": "fill" }] }] })
            .to_string()
        };
        let grid =
            doc(json!({ "direction": "grid", "columns": 4, "gap": 8, "padding": 16, "rowGap": 24, "paddingTop": 4, "align": "start", "justify": "start" }));
        let ok = run_tool("validate", &json!({}), &grid, &CTX);
        assert_eq!((ok.is_error, ok.text.as_str()), (false, "문제 없음"));
        let html = run_tool("export_html", &json!({}), &grid, &CTX).export_html.unwrap();
        assert!(html.contains("display:grid;grid-template-columns:repeat(4, minmax(0, 1fr))"), "{html}");
        assert!(html.contains("row-gap:24px;column-gap:8px;padding-top:4px;padding-right:16px"), "{html}");
        let wrap = doc(json!({ "direction": "row", "wrap": true, "gap": 8, "padding": 16, "align": "start", "justify": "start" }));
        assert!(run_tool("export_html", &json!({}), &wrap, &CTX).export_html.unwrap().contains("flex-direction:row;flex-wrap:wrap"));
        let bad = run_tool("validate", &json!({}), &doc(json!({ "direction": "grid", "columns": 0, "gap": 8, "padding": 16 })), &CTX);
        assert!(bad.is_error && bad.text.starts_with("nodes[0].layout.columns: 1–100"), "{}", bad.text);
    }
}
