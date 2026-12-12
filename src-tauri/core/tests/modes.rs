//! Token collections and modes: validation, the exported site's CSS, contrast in every color mode,
//! and the MCP tools that read and edit them.

use michelangelo_core::check::{run_checks, Kind};
use michelangelo_core::export::export_html_with;
use michelangelo_core::tools::{run_tool, ToolContext};
use michelangelo_core::{export_html, js, parse_doc};
use serde_json::{json, Value};

fn doc() -> Value {
    json!({ "version": 2,
        "tokenCollections": [
            { "id": "color", "name": "색", "modes": ["light", "dark"], "media": { "dark": "(prefers-color-scheme: dark)" } },
            { "id": "brand", "name": "브랜드", "modes": ["a", "b"] },
            { "id": "motion", "name": "모션", "modes": ["default", "reduced"], "media": { "reduced": "(prefers-reduced-motion: reduce)" } }
        ],
        "modes": { "brand": "a" },
        "tokens": [
            { "id": "bg", "name": "Bg", "kind": "color", "value": "#ffffff", "dark": "#111111" },
            { "id": "ink", "name": "Ink", "kind": "color", "value": "#111111", "dark": "#f5f5f5" },
            { "id": "accent", "name": "Accent", "kind": "color", "collection": "brand", "value": "#1d4ed8", "values": { "b": "#fde68a" } },
            { "id": "fast", "name": "Fast", "kind": "number", "collection": "motion", "value": 200, "values": { "reduced": 0 } }
        ],
        "nodes": [{ "id": "home", "type": "frame", "name": "Home", "x": 0, "y": 0, "width": 400, "height": 300, "style": { "background": "var(--token-bg)" },
            "children": [
                { "id": "title", "type": "text", "name": "Title", "x": 20, "y": 20, "width": 200, "height": 30, "text": "안녕하세요", "style": { "color": "var(--token-ink)", "fontSize": 16 } },
                { "id": "tag", "type": "text", "name": "Tag", "x": 20, "y": 80, "width": 200, "height": 30, "text": "새 소식", "style": { "color": "var(--token-accent)", "fontSize": 16 } }
            ] }]
    })
}

fn parsed(v: &Value) -> Value {
    let p = parse_doc(&js::file_text(v));
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    p.doc.unwrap()
}

#[test]
fn the_site_has_a_variable_set_per_mode() {
    let d = parsed(&doc());
    let html = export_html(&d, None);
    assert!(html.contains(":root{--token-bg:#ffffff;--token-ink:#111111;--token-accent:#1d4ed8;--token-fast:200px}"), "{html}");
    assert!(html.contains(":root[data-mode-color=\"dark\"]{--token-bg:#111111;--token-ink:#f5f5f5}"));
    assert!(html.contains("@media (prefers-color-scheme: dark){:root:not([data-mode-color]){--token-bg:#111111;--token-ink:#f5f5f5}}"));
    assert!(html.contains(":root[data-mode-brand=\"b\"]{--token-accent:#fde68a}"));
    assert!(html.contains("@media (prefers-reduced-motion: reduce){:root:not([data-mode-motion]){--token-fast:0px}}"));
    // A document showing dark gives light to devices that prefer light.
    let mut dark = d.clone();
    dark["theme"] = json!("dark");
    assert!(export_html(&dark, None)
        .contains("@media not all and (prefers-color-scheme: dark){:root:not([data-mode-color]){--token-bg:#ffffff;--token-ink:#111111}}"));
    // The editor's preview keeps the modes picked in the editor.
    assert!(!export_html_with(&d, None, true).contains("@media (prefers-color-scheme"));
}

#[test]
fn contrast_is_checked_in_every_color_mode() {
    let d = parsed(&doc());
    let report = run_checks(&d, &[Kind::Accessibility], None, None, None);
    let contrast = &report["accessibility"]["contrast"];
    assert_eq!(contrast["themes"], json!(["light · a", "light · b", "dark · a", "dark · b"]));
    let messages: Vec<String> = report["accessibility"]["findings"].as_array().unwrap().iter().map(|f| js::string(f.get("message"))).collect();
    // The yellow of brand b is too light on white; the blue of brand a too dark on the dark background.
    assert!(messages.iter().any(|m| m.contains("'Tag'") && m.contains("라이트 · b")), "{messages:?}");
    assert!(messages.iter().any(|m| m.contains("'Tag'") && m.contains("다크 · a")), "{messages:?}");
    assert!(!messages.iter().any(|m| m.contains("'Title'")), "{messages:?}");
}

#[test]
fn unknown_collections_and_modes_are_errors() {
    let mut d = doc();
    d["modes"] = json!({ "brand": "c" });
    d["tokens"][2]["values"] = json!({ "z": "#000" });
    d["theme"] = json!("dim");
    let errors = parse_doc(&js::file_text(&d)).errors;
    assert_eq!(
        errors,
        ["theme: color 컬렉션의 모드 중 하나가 필요합니다", "modes.brand: a, b 중 하나여야 합니다", "tokens[2].values.z: 컬렉션 brand에 없는 모드입니다"]
    );
    let mut d = doc();
    d["tokens"][3]["values"] = json!({ "reduced": "fast" });
    assert_eq!(parse_doc(&js::file_text(&d)).errors, ["tokens[3].values.reduced: number 토큰의 값은 숫자여야 합니다. 단위 없이 숫자만 쓰세요 (예: 16 → 16px)"]);
}

#[test]
fn mcp_tools_read_and_edit_modes() {
    let ctx = ToolContext { design_file: "/ws/design/page.json", guide: "", export_file: None, rules: None, guidelines: None, history: None, host: None };
    let start = js::file_text(&json!({ "version": 2, "nodes": [], "tokens": [{ "id": "bg", "name": "Bg", "kind": "color", "value": "#fff" }] }));
    let call = |name: &str, args: Value, text: &str| {
        let out = run_tool(name, &args, text, &ctx);
        assert!(!out.is_error, "{name}: {}", out.text);
        out
    };
    // A dark value on a document without collections keeps the old shape.
    let text = call("set_token", json!({ "id": "bg", "values": { "dark": "#000" } }), &start).write.unwrap();
    assert!(text.contains("\"dark\": \"#000\"") && !text.contains("tokenCollections"));
    let text = call("set_collection", json!({ "id": "text", "name": "글자 배율", "modes": ["default", "large"] }), &text).write.unwrap();
    let text =
        call("set_token", json!({ "id": "body", "kind": "number", "name": "Body", "collection": "text", "value": 16, "values": { "large": 20 } }), &text)
            .write
            .unwrap();
    let text = call("select_modes", json!({ "modes": { "text": "large", "color": "dark" } }), &text).write.unwrap();
    let listed: Value = serde_json::from_str(&call("get_tokens", json!({}), &text).text).unwrap();
    assert_eq!(listed["collections"][1]["shown"], "large");
    assert_eq!(listed["tokens"][1]["shown"], 20);
    assert_eq!(listed["tokens"][0]["values"], json!({ "light": "#fff", "dark": "#000" }));
    let bad = run_tool("set_token", &json!({ "id": "body", "values": { "huge": 30 } }), &text, &ctx);
    assert!(bad.is_error && bad.text.contains("huge"));
}
