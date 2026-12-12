//! Golden tests: small synthetic documents whose expected results were produced by the editor's
//! earlier TypeScript code (validation, saved text, warnings, exported HTML, and MCP tool results on
//! the starter design). The Rust core must match them exactly.

use std::fs;
use std::path::PathBuf;

use michelangelo_core::tools::{run_tool, tools, ToolContext};
use michelangelo_core::{doc_warnings, export_html, js, parse_doc};
use serde_json::{json, Value};

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name)
}

const DOCS: [&str; 14] = [
    "components",
    "motion",
    "media",
    "breakpoints",
    "tokens",
    "layout",
    "v1",
    "legacy-variants",
    "pages",
    "errors",
    "numbers",
    "broken",
    "notobject",
    "nonodes",
];

#[test]
fn parse_matches_the_reference() {
    for name in DOCS {
        let text = fs::read_to_string(golden(&format!("{name}.json"))).unwrap();
        let want: Value = serde_json::from_str(&fs::read_to_string(golden(&format!("{name}.parse.json"))).unwrap()).unwrap();
        let parsed = parse_doc(&text);
        let got = match &parsed.doc {
            Some(doc) => json!({ "errors": parsed.errors, "warnings": doc_warnings(doc), "saved": js::file_text(doc) }),
            None => json!({ "errors": parsed.errors }),
        };
        if name == "broken" {
            // JSON syntax errors are worded by the parser; only the prefix is the format's own.
            assert!(got["errors"][0].as_str().unwrap().starts_with("JSON 파싱 실패: "), "{got}");
            continue;
        }
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn export_matches_the_reference() {
    let mut checked = 0;
    for name in DOCS {
        let path = golden(&format!("{name}.html"));
        let Ok(want) = fs::read_to_string(&path) else { continue };
        let doc = parse_doc(&fs::read_to_string(golden(&format!("{name}.json"))).unwrap()).doc.unwrap();
        assert!(export_html(&doc, None) == want, "{name}: export differs");
        checked += 1;
    }
    assert_eq!(checked, 9);
}

#[test]
fn mcp_tools_match_the_reference() {
    if std::env::var_os("MICHELANGELO_BLESS").is_some() {
        fs::write(golden("tools.json"), js::stringify(&Value::Array(tools()), 1)).unwrap();
    }
    let want: Value = serde_json::from_str(&fs::read_to_string(golden("tools.json")).unwrap()).unwrap();
    assert_eq!(Value::Array(tools()), want);
    let template = include_str!("../../../design/page.json");
    let ctx = ToolContext {
        design_file: "/ws/design/page.json",
        guide: "GUIDE",
        export_file: Some("/ws/site.html"),
        rules: None,
        guidelines: None,
        history: None,
        host: None,
    };
    let calls = fs::read_to_string(golden("template-tools.jsonl")).unwrap();
    for line in calls.lines() {
        let call: Value = serde_json::from_str(line).unwrap();
        let name = call["name"].as_str().unwrap();
        let out = run_tool(name, &call["args"], template, &ctx);
        let want = &call["out"];
        assert_eq!(out.text, want["text"].as_str().unwrap(), "{name} {}", call["args"]);
        assert_eq!(out.is_error, want["isError"] == json!(true), "{name}");
        assert_eq!(out.write.as_deref(), want["write"].as_str(), "{name}");
        assert_eq!(out.export_html.as_deref(), want["exportHtml"].as_str(), "{name}");
    }
}
