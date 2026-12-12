//! Versions, review marks, and code connection through the MCP tools, with an in-memory version store.

use std::sync::Mutex;

use michelangelo_core::code::react::react_code;
use michelangelo_core::review::History;
use michelangelo_core::tools::{run_tool, ToolContext};
use michelangelo_core::{doc_warnings, js, parse_doc};
use serde_json::{json, Value};

#[derive(Default)]
struct Memory(Mutex<Vec<(Value, String)>>);

impl History for Memory {
    fn list(&self) -> Result<Vec<Value>, String> {
        Ok(self.0.lock().unwrap().iter().rev().map(|(e, _)| e.clone()).collect())
    }
    fn read(&self, id: &str) -> Result<String, String> {
        self.0.lock().unwrap().iter().find(|(e, _)| e["id"] == id).map(|(_, t)| t.clone()).ok_or_else(|| "없음".into())
    }
    fn save(&self, text: &str, label: &str, automatic: bool) -> Result<Value, String> {
        let id = format!("v{}", self.0.lock().unwrap().len() + 1);
        let entry = json!({ "id": id, "label": label, "date": "0", "automatic": automatic, "size": text.len() });
        self.0.lock().unwrap().push((entry.clone(), text.to_string()));
        Ok(entry)
    }
}

fn design() -> Value {
    json!({ "version": 2, "nodes": [
        { "id": "button", "type": "frame", "name": "Button", "component": true, "x": 0, "y": 0, "width": 120, "height": 44,
          "layout": { "direction": "row", "gap": 8, "padding": 12, "align": "center", "justify": "center" },
          "props": [
            { "id": "p-size", "name": "Size", "type": "variant", "values": ["Small", "Large"] },
            { "id": "p-label", "name": "Label", "type": "text", "layer": "label" },
            { "id": "p-icon", "name": "Show icon", "type": "boolean", "layer": "icon" }
          ],
          "values": { "Size": "Small" },
          "variants": [{ "id": "button-large", "values": { "Size": "Large" }, "overrides": { "button": { "height": 56 } } }],
          "code": { "package": "@acme/ui", "import": "Button", "props": { "Size": { "prop": "size", "map": { "Small": "sm", "Large": "lg" } }, "Label": { "prop": "children" }, "Show icon": { "prop": "withIcon" } } },
          "children": [
            { "id": "icon", "type": "rectangle", "x": 0, "y": 0, "width": 16, "height": 16, "hidden": true },
            { "id": "label", "type": "text", "x": 0, "y": 0, "width": 60, "height": 20, "text": "Button" }
          ] },
        { "id": "card", "type": "frame", "name": "Card", "component": true, "x": 0, "y": 100, "width": 200, "height": 100, "style": { "background": "#fff" } },
        { "id": "home", "type": "frame", "name": "Home screen", "x": 400, "y": 0, "width": 390, "height": 600,
          "layout": { "direction": "column", "gap": 16, "padding": 24, "align": "start", "justify": "start" },
          "children": [
            { "id": "title", "type": "text", "name": "Title", "x": 0, "y": 0, "width": 300, "height": 30, "text": "안녕하세요 {이름}", "style": { "fontSize": 24 } },
            { "id": "cta", "type": "instance", "componentId": "button", "x": 0, "y": 0, "width": 120, "height": 56, "values": { "Size": "Large" },
              "overrides": { "label": { "text": "시작하기" }, "icon": { "hidden": false } } },
            { "id": "promo", "type": "instance", "componentId": "card", "x": 0, "y": 0, "width": 200, "height": 100 }
          ] }
    ] })
}

#[test]
fn get_code_uses_connected_components_and_marks_the_rest() {
    let code = react_code(&design(), "home").unwrap();
    assert!(code.starts_with("import { Button } from \"@acme/ui\";\n"), "{code}");
    assert!(code.contains("export function HomeScreen() {"));
    assert!(code.contains("<Button size=\"lg\" withIcon>\n        시작하기\n      </Button>"), "{code}");
    assert!(code.contains("{\"안녕하세요 {이름}\"}"), "text with braces is a string expression: {code}");
    assert!(code.contains("TODO: 컴포넌트 \"Card\"(card)에 코드 연결이 없어"), "{code}");
    assert!(code.contains("// TODO 1곳"), "{code}");
    // A main component gives an example with its own values.
    let example = react_code(&design(), "button").unwrap();
    assert!(example.contains("<Button size=\"sm\" withIcon={false}>"), "{example}");
}

#[test]
fn code_fields_are_checked() {
    let mut d = design();
    d["nodes"][2]["code"] = json!({ "component": "Home" });
    d["nodes"][0]["code"]["props"]["Size"]["map"]["Huge"] = json!("xl");
    d["nodes"][0]["code"]["props"]["Colour"] = json!({ "prop": "color" });
    let errors = parse_doc(&js::file_text(&d)).errors;
    assert_eq!(errors, ["nodes[2].code: 코드 연결은 메인 컴포넌트(component: true)에만 쓸 수 있습니다"]);
    d["nodes"][2].as_object_mut().unwrap().remove("code");
    let doc = parse_doc(&js::file_text(&d)).doc.unwrap();
    let warnings = doc_warnings(&doc);
    assert!(warnings.contains(&"nodes[0].code.props.Size.map.Huge: \"Size\"에 없는 값입니다".to_string()), "{warnings:?}");
    assert!(warnings.contains(&"nodes[0].code.props.Colour: 컴포넌트에 \"Colour\" 속성이 없습니다".to_string()), "{warnings:?}");
}

#[test]
fn versions_compare_restore_and_review_marks() {
    let history = Memory::default();
    let ctx =
        ToolContext { design_file: "/ws/design/page.json", guide: "", export_file: None, rules: None, guidelines: None, history: Some(&history), host: None };
    let call = |name: &str, args: Value, text: &str| {
        let out = run_tool(name, &args, text, &ctx);
        assert!(!out.is_error, "{name}: {}", out.text);
        out
    };
    let start = js::file_text(&design());
    call("save_version", json!({ "label": "시안 1" }), &start);
    // A person approves the screen.
    let text = call("mark_ready", json!({ "id": "home" }), &start).write.unwrap();
    assert!(call("get_outline", json!({}), &text).text.contains("검토 완료]"));
    // An agent's edit to the reviewed screen is told first.
    let edit = call("update_layer", json!({ "id": "title", "changes": { "text": "반가워요" } }), &text);
    assert!(edit.text.starts_with("검토 완료 프레임이 바뀌었습니다: Home screen (home)"), "{}", edit.text);
    let text = edit.write.unwrap();
    assert!(call("get_outline", json!({}), &text).text.contains("검토 완료 후 변경됨"));
    // Moving the screen on the canvas is not a change.
    let moved = call("update_layer", json!({ "id": "home", "changes": { "x": 900 } }), &text);
    assert!(!moved.text.contains("검토 완료"));
    let report: Value = serde_json::from_str(&call("compare_versions", json!({ "from": "v1" }), &text).text).unwrap();
    assert_eq!(report["summary"]["changed"], 2, "{report}");
    let title = report["layers"].as_array().unwrap().iter().find(|l| l["id"] == "title").unwrap();
    assert_eq!(title["changes"], json!([{ "key": "text", "before": "안녕하세요 {이름}", "after": "반가워요" }]));
    let lines = call("compare_versions", json!({ "from": "v1", "nodeId": "title", "format": "text" }), &text).text;
    assert!(lines.contains("text: \"안녕하세요 {이름}\" → \"반가워요\""), "{lines}");
    // Restoring keeps the design before it as a version.
    let restored = call("restore_version", json!({ "id": "v1" }), &text);
    assert_eq!(restored.write.as_deref(), Some(start.as_str()));
    let versions: Value = serde_json::from_str(&call("list_versions", json!({}), &text).text).unwrap();
    assert_eq!(versions["versions"][0]["label"], "되돌리기 전");
    let none = run_tool("compare_versions", &json!({ "from": "v9" }), &text, &ctx);
    assert!(none.is_error);
}
