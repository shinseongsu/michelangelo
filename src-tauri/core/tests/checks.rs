//! Golden tests for 점검 (design, accessibility, and writing checks) on a small synthetic design,
//! and the MCP check tools on it. Regenerate the expected files only after reading every change.

use std::fs;
use std::path::PathBuf;

use michelangelo_core::check::{fix_doc, run_checks, Kind};
use michelangelo_core::tools::{run_tool, ToolContext};
use michelangelo_core::{js, parse_doc};
use serde_json::{json, Value};

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name)
}

fn read(name: &str) -> String {
    fs::read_to_string(golden(name)).unwrap()
}

/// Compares with the expected file; `MICHELANGELO_BLESS=1` writes it instead.
fn expect(name: &str, got: &Value) {
    let text = js::file_text(got);
    if std::env::var_os("MICHELANGELO_BLESS").is_some() {
        fs::write(golden(name), &text).unwrap();
    }
    assert_eq!(text, read(name), "{name} differs");
}

#[test]
fn reports_match_the_reference() {
    let doc = parse_doc(&read("checks.json")).doc.unwrap();
    let rules = read("checks.rules.json");
    expect("checks.report.json", &run_checks(&doc, &Kind::ALL, Some(&rules), None, None));
    expect("checks.default.json", &run_checks(&doc, &Kind::ALL, None, Some("page-app"), Some(3)));
}

#[test]
fn fixes_match_the_reference_and_keep_the_file_valid() {
    let doc = parse_doc(&read("checks.json")).doc.unwrap();
    let rules = read("checks.rules.json");
    let fixed = fix_doc(&doc, &Kind::ALL, Some(&rules), None);
    expect("checks.fixed.json", &fixed);
    assert!(parse_doc(&js::file_text(&fixed["doc"])).doc.is_some(), "the fixed design is valid");
    // Every safe fix is gone after one round; the unsafe ones stay for review.
    let again = run_checks(&fixed["doc"], &Kind::ALL, Some(&rules), None, None);
    for kind in Kind::ALL {
        assert_eq!(again[kind.as_str()]["summary"]["fixable"], json!(0), "{}", kind.as_str());
    }
    // A chosen unsafe fix is applied when named by its key.
    let report = run_checks(&doc, &[Kind::Accessibility], Some(&rules), None, None);
    let key =
        report["accessibility"]["findings"].as_array().unwrap().iter().find(|f| f["rule"] == "image-alt" && f.get("fix").is_some()).unwrap()["key"].clone();
    let chosen = fix_doc(&doc, &[Kind::Accessibility], Some(&rules), Some(&[key.as_str().unwrap().to_string()]));
    assert_eq!(chosen["doc"]["nodes"][1]["children"][2]["alt"], json!("대표 얼굴"));
}

#[test]
fn mcp_check_tools_report_and_fix() {
    let text = read("checks.json");
    let rules = read("checks.rules.json");
    let ctx = ToolContext {
        design_file: "/ws/design/page.json",
        guide: "GUIDE",
        export_file: None,
        rules: Some(&rules),
        guidelines: Some("# Brand\n\nPrimary actions sit at the bottom."),
        history: None,
        host: None,
    };
    let guide = run_tool("get_guide", &json!({}), &text, &ctx);
    assert!(
        guide.text.starts_with("GUIDE\n\n---\n\n# Project guidelines (design/guidelines.md)") && guide.text.contains("Primary actions sit at the bottom."),
        "{}",
        guide.text
    );
    let bare = ToolContext { guidelines: Some("  \n"), ..ctx };
    assert_eq!(run_tool("get_guide", &json!({}), &text, &bare).text, "GUIDE");

    let design = run_tool("check_design", &json!({ "limit": 2 }), &text, &ctx);
    let report: Value = serde_json::from_str(&design.text).unwrap();
    assert_eq!(report["findings"].as_array().unwrap().len(), 2);
    assert_eq!(report["truncated"], json!(14));
    assert_eq!(report["coverage"]["document"]["color"]["tokens"], json!(2));
    assert!(run_tool("check_writing", &json!({ "page": "nope" }), &text, &ctx).is_error);
    assert!(run_tool("check_accessibility", &json!({ "limit": 0 }), &text, &ctx).is_error);

    let preview = run_tool("fix_issues", &json!({ "kind": "writing", "dryRun": true }), &text, &ctx);
    assert!(!preview.is_error && preview.write.is_none() && preview.text.starts_with("미리보기 5개"), "{}", preview.text);
    let fixed = run_tool("fix_issues", &json!({ "kind": "writing" }), &text, &ctx);
    assert!(fixed.text.starts_with("고침 5개"), "{}", fixed.text);
    let saved: Value = serde_json::from_str(fixed.write.as_deref().unwrap()).unwrap();
    assert_eq!(saved["nodes"][0]["children"][0]["text"], json!("가입을 시작해요"));
    assert!(run_tool("fix_issues", &json!({ "keys": ["nope@/x"] }), &text, &ctx).is_error);
    assert!(run_tool("fix_issues", &json!({ "kind": "colors" }), &text, &ctx).is_error);
}
