//! Notes, usages, token renaming, and generated frames on a small synthetic design
//! (`tests/golden/library.json`), through the core functions and the MCP tools. Regenerate the
//! expected files with `MICHELANGELO_BLESS=1` only after reading every change.

use std::fs;
use std::path::PathBuf;

use michelangelo_core::library::{self, notes, spec, usages};
use michelangelo_core::tools::{run_tool, ToolContext};
use michelangelo_core::{export_html, js, parse_doc};
use serde_json::{json, Value};

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name)
}

fn read(name: &str) -> String {
    fs::read_to_string(golden(name)).unwrap()
}

fn expect_text(name: &str, got: &str) {
    if std::env::var_os("MICHELANGELO_BLESS").is_some() {
        fs::write(golden(name), got).unwrap();
    }
    assert_eq!(got, read(name), "{name} differs");
}

fn doc() -> Value {
    parse_doc(&read("library.json")).doc.expect("library.json is valid")
}

fn usage_ids(v: &Value) -> Vec<String> {
    v["usages"].as_array().unwrap().iter().map(|u| format!("{} {}", u["nodeId"].as_str().unwrap(), u["via"].as_str().unwrap_or(""))).collect()
}

#[test]
fn token_usages_and_what_a_change_reaches() {
    let d = doc();
    let brand = usages::find(&d, &usages::Query::Token("brand".into()), None).unwrap();
    assert_eq!(usage_ids(&brand), ["button style.background"]);
    assert_eq!(brand["affected"]["tokens"], json!([{ "token": "focus-ring", "path": "tokens[3].value" }]));
    // button has 4 instances; card holds one of them and has 2 instances of its own.
    assert_eq!(
        brand["affected"]["components"],
        json!([{ "id": "button", "name": "Button", "instances": 4 }, { "id": "card", "name": "Card", "instances": 2 }])
    );
    assert_eq!(brand["affected"]["instances"], json!(6));
    let ink = usages::find(&d, &usages::Query::Token("ink".into()), None).unwrap();
    assert_eq!(usage_ids(&ink), ["signup-title style.color", "button style.background", "card-title style.color"]);
    assert_eq!(ink["usages"][1]["context"], json!("button-pressed"));
    assert_eq!(ink["byPage"], json!([{ "page": "page-app", "name": "App", "count": 1 }, { "page": "page-system", "name": "System", "count": 2 }]));
    expect_text("library.usages.json", &js::file_text(&json!({ "brand": brand, "ink": ink })));
    assert!(usages::find(&d, &usages::Query::Token("nope".into()), None).is_err());
}

#[test]
fn component_and_variant_usages() {
    let d = doc();
    let q = |id: &str, variant: Option<&str>, values: Option<Value>| usages::Query::Component {
        id: id.into(),
        variant: variant.map(str::to_string),
        values: values.and_then(|v| v.as_object().cloned()),
        partial: false,
    };
    let button = usages::find(&d, &q("button", None, None), None).unwrap();
    // home-card picks the Large variant of the button inside it.
    assert_eq!(
        usage_ids(&button),
        ["signup-cta instance", "signup-later instance", "home-card::card-action values", "home-cta instance", "card-action instance"]
    );
    assert_eq!(button["byVariant"], json!({ "button-large": 2, "button-disabled": 1, "button": 2 }));
    assert_eq!(button["affected"]["throughComponents"], json!(2));
    assert_eq!(button["usages"][4]["inComponent"], json!("card"));
    let large = usages::find(&d, &q("button", None, Some(json!({ "Size": "Large" }))), None).unwrap();
    assert_eq!(usage_ids(&large), ["signup-cta instance", "home-card::card-action values"]);
    // One property alone: every variant with Size Large, whatever its other properties.
    let partial = usages::Query::Component { id: "button".into(), variant: None, values: json!({ "Size": "Large" }).as_object().cloned(), partial: true };
    let partial = usages::find(&d, &partial, None).unwrap();
    assert_eq!(partial["variants"], json!(["button-large", "button-large-pressed"]));
    assert_eq!(usage_ids(&partial), ["signup-cta instance", "home-card::card-action values"]);
    let disabled = usages::find(&d, &q("button", Some("button-disabled"), None), None).unwrap();
    assert_eq!(usage_ids(&disabled), ["signup-later instance"]);
    let star = usages::find(&d, &q("icon-star", None, None), None).unwrap();
    assert_eq!(usage_ids(&star), ["card-action::button-icon swap"]);
    assert_eq!(star["affected"]["preferredIn"], json!([{ "component": "button", "prop": "Icon" }]));
    let arrow = usages::find(&d, &q("icon-arrow", None, None), Some(0)).unwrap();
    assert_eq!(arrow["count"], json!(1));
    assert_eq!(arrow["truncated"], json!(1));
    assert_eq!(arrow["affected"]["throughComponents"], json!(6));
    assert!(usages::find(&d, &q("button", Some("nope"), None), None).is_err());
}

#[test]
fn unused_tokens_components_and_variants() {
    let unused = usages::unused(&doc());
    assert_eq!(unused["tokens"], json!([{ "id": "unused-gray", "name": "Unused gray", "kind": "color" }]));
    assert_eq!(unused["components"], json!([{ "id": "icon-unused", "name": "Unused icon", "page": "page-system" }]));
    let variants: Vec<&str> = unused["variants"].as_array().unwrap().iter().map(|v| v["id"].as_str().unwrap()).collect();
    assert_eq!(variants, ["button-pressed", "button-large-pressed"]);
}

#[test]
fn rename_keeps_the_design_valid_and_the_site_the_same() {
    let d = doc();
    let before = export_html(&d, None);
    let r = library::rename::rename_token(&d, "brand", "primary", Some("Primary")).unwrap();
    // id, name, focus-ring's value, and the button background.
    assert_eq!(r.changes.len(), 4);
    let text = js::file_text(&r.doc);
    assert!(!text.contains("--token-brand)") && text.contains("var(--token-brand-soft)"));
    let parsed = parse_doc(&text);
    assert!(parsed.doc.is_some(), "{:?}", parsed.errors);
    assert!(michelangelo_core::doc_warnings(parsed.doc.as_ref().unwrap()).is_empty());
    assert_eq!(export_html(&r.doc, None), before.replace("--token-brand:", "--token-primary:").replace("var(--token-brand)", "var(--token-primary)"));
}

#[test]
fn spec_json_markdown_and_sheet() {
    let d = doc();
    let s = spec::component_spec(&d, "Button").unwrap();
    assert_eq!(s["id"], json!("button"));
    assert_eq!(s["states"]["pressed"]["variants"], json!(["button-pressed", "button-large-pressed"]));
    assert_eq!(s["states"]["pressed"]["press"], json!({ "scale": 0.97 }));
    assert_eq!(s["states"]["disabled"]["variants"], json!(["button-disabled"]));
    assert_eq!(s["states"]["focus"]["has"], json!(false));
    assert_eq!(s["usage"]["instances"], json!(4));
    let tokens: Vec<&str> = s["tokens"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(tokens, ["brand", "ink", "radius-pill", "space-3"]);
    expect_text("library.spec.json", &js::file_text(&s));
    expect_text("library.spec.md", &spec::markdown(&s));

    let (sheet, replaced) = spec::sheet(&d, "button", None).unwrap();
    assert!(!replaced);
    assert_eq!(sheet["id"], json!("spec-button"));
    assert_eq!(sheet["page"], json!("page-system"));
    let mut next = d.clone();
    library::place_generated(&mut next, sheet);
    let parsed = parse_doc(&js::file_text(&next));
    assert!(parsed.doc.is_some(), "{:?}", parsed.errors);
    // The sheet's instances are not usages, and the sheet is not a site page.
    let button = usages::find(&next, &usages::Query::Component { id: "button".into(), variant: None, values: None, partial: false }, None).unwrap();
    assert_eq!(button["count"], json!(5));
    assert_eq!(export_html(&next, None), export_html(&d, None));
    let (_, again) = spec::sheet(&next, "button", None).unwrap();
    assert!(again);
}

#[test]
fn notes_through_the_mcp_tools() {
    let mut text = read("library.json");
    let ctx = ToolContext {
        design_file: "/ws/design/page.json",
        guide: "GUIDE",
        export_file: Some("/ws/site.html"),
        rules: None,
        guidelines: None,
        history: None,
        host: None,
    };
    let call = |name: &str, args: Value, text: &str| run_tool(name, &args, text, &ctx);

    let open: Value = serde_json::from_str(&call("get_notes", json!({}), &text).text).unwrap();
    assert_eq!(open["open"], json!(1));
    assert_eq!(open["notes"][0]["layerName"], json!("signup-cta"));
    let all: Value = serde_json::from_str(&call("get_notes", json!({ "status": "all" }), &text).text).unwrap();
    assert_eq!(all["notes"][1]["layerMissing"], json!(true));
    assert!(call("get_notes", json!({ "status": "nope" }), &text).is_error);

    let added = call("add_note", json!({ "text": "간격을 16으로", "layerId": "signup-title", "author": "AI" }), &text);
    assert_eq!(added.text, "메모를 남김: note-3");
    text = added.write.unwrap();
    let spot = call("add_note", json!({ "text": "여기에 그림", "page": "page-app", "x": 40, "y": 900 }), &text);
    assert_eq!(spot.text, "메모를 남김: note-4");
    text = spot.write.unwrap();
    assert!(call("add_note", json!({ "text": "x", "layerId": "nope" }), &text).is_error);

    assert!(call("resolve_note", json!({ "id": "note-1", "reply": " " }), &text).is_error);
    let closed = call("resolve_note", json!({ "id": "note-1", "reply": "문구를 '가입하기'로 바꿨어요" }), &text);
    assert_eq!(closed.text, "메모를 닫음: note-1");
    text = closed.write.unwrap();
    let now: Value = serde_json::from_str(&call("get_notes", json!({ "page": "page-app" }), &text).text).unwrap();
    let ids: Vec<&str> = now["notes"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["note-3", "note-4"]);
    let d = parse_doc(&text).doc.unwrap();
    assert_eq!(d["notes"][0]["replies"][0]["text"], json!("문구를 '가입하기'로 바꿨어요"));
    assert_eq!(d["notes"][0]["resolvedBy"], json!("AI"));
    assert!(notes::note_errors(d.as_object().unwrap()).is_empty());
    assert_eq!(call("validate", json!({}), &text).text, "문제 없음");
}

#[test]
fn design_system_tools_through_mcp() {
    let text = read("library.json");
    let ctx = ToolContext {
        design_file: "/ws/design/page.json",
        guide: "GUIDE",
        export_file: Some("/ws/site.html"),
        rules: None,
        guidelines: None,
        history: None,
        host: None,
    };
    let call = |name: &str, args: Value, text: &str| run_tool(name, &args, text, &ctx);
    let usages: Value = serde_json::from_str(&call("find_usages", json!({ "component": "button", "values": { "State": "Disabled" } }), &text).text).unwrap();
    assert_eq!(usages["count"], json!(1));
    assert!(call("find_usages", json!({}), &text).is_error);
    let unused: Value = serde_json::from_str(&call("find_unused", json!({}), &text).text).unwrap();
    assert_eq!(unused["tokens"][0]["id"], json!("unused-gray"));

    let dry = call("rename_token", json!({ "from": "brand", "to": "primary", "dryRun": true }), &text);
    assert!(dry.write.is_none());
    assert!(dry.text.starts_with("미리보기 3곳"), "{}", dry.text);
    let renamed = call("rename_token", json!({ "from": "brand", "to": "primary" }), &text);
    let text = renamed.write.expect("saved");
    assert_eq!(call("validate", json!({}), &text).text, "문제 없음");
    assert!(!call("export_html", json!({}), &text).export_html.unwrap().contains("--token-brand:"));

    let palette = call("make_token_palette", json!({ "page": "page-system" }), &text);
    assert_eq!(palette.text, "만듦: token-palette (page page-system)");
    let text = palette.write.unwrap();
    let again = call("make_token_palette", json!({}), &text);
    assert_eq!(again.text, "다시 만듦: token-palette (page page-system)");
    let sheet = call("make_spec_sheet", json!({ "id": "card" }), &text);
    assert_eq!(sheet.text, "만듦: spec-card (page page-system)");
    let text = sheet.write.unwrap();
    assert_eq!(call("validate", json!({}), &text).text, "문제 없음");
    assert!(call("get_outline", json!({ "maxDepth": 1 }), &text).text.contains("token-palette  frame  Token palette"));
    let md = call("get_component_spec", json!({ "id": "card", "format": "markdown" }), &text).text;
    assert!(md.starts_with("# Card\n"), "{md}");
    assert!(md.contains("Extra · 슬롯"), "{md}");
    // Generated frames are left out of the checks.
    let design: Value = serde_json::from_str(&call("check_design", json!({ "limit": 200 }), &text).text).unwrap();
    assert!(design["findings"]
        .as_array()
        .unwrap()
        .iter()
        .all(|f| !f["nodeId"].as_str().unwrap().starts_with("token-palette") && !f["nodeId"].as_str().unwrap().starts_with("spec-")));
}
