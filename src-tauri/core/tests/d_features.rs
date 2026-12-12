//! Per-layer rule settings, copied components, names of icon-only links and buttons, note replies
//! and contexts, guide sections, the component spec as YAML with its checklist, spec sheets made
//! again when their component changes, and the design system report, on the synthetic design in
//! `tests/golden/library.json`.

use std::fs;
use std::path::PathBuf;

use michelangelo_core::library::{self, external, spec};
use michelangelo_core::tools::{run_tool, Host, ToolContext};
use michelangelo_core::{export_html, js, parse_doc};
use serde_json::{json, Value};

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name)
}

fn read(name: &str) -> String {
    fs::read_to_string(golden(name)).unwrap()
}

fn ctx<'a>(host: Option<&'a (dyn Host + Sync)>) -> ToolContext<'a> {
    ToolContext {
        design_file: "/ws/design/page.json",
        guide: "# Guide\n\n## Checks (점검)\n\nThree checks.\n\n## Review notes (메모)\n\nNotes.\n",
        export_file: None,
        rules: None,
        guidelines: Some("# Voice\n\nShort sentences.\n"),
        history: None,
        host,
    }
}

#[test]
fn guide_sections() {
    let text = read("library.json");
    let c = ctx(None);
    assert_eq!(run_tool("get_guide", &json!({ "section": "review notes" }), &text, &c).text, "## Review notes (메모)\n\nNotes.\n");
    assert_eq!(
        run_tool("get_guide", &json!({ "section": "Voice" }), &text, &c).text,
        "From the project guidelines (design/guidelines.md):\n\n# Voice\n\nShort sentences.\n"
    );
    let list = run_tool("get_guide", &json!({ "section": "list" }), &text, &c).text;
    assert!(list.contains("- Checks (점검) (") && list.contains("- Voice ("), "{list}");
    assert!(run_tool("get_guide", &json!({ "section": "nothing here" }), &text, &c).is_error);
}

#[test]
fn notes_reply_without_closing_and_point_at_a_variant() {
    let text = read("library.json");
    let c = ctx(None);
    let replied = run_tool("reply_note", &json!({ "id": "note-1", "text": "어떤 문구가 좋을까요?" }), &text, &c);
    assert_eq!(replied.text, "답글을 남김: note-1 (메모는 열려 있어요)");
    let text = replied.write.unwrap();
    let d = parse_doc(&text).doc.unwrap();
    assert_eq!(d["notes"][0]["resolved"], json!(false));
    assert_eq!(d["notes"][0]["replies"].as_array().unwrap().last().unwrap()["text"], json!("어떤 문구가 좋을까요?"));
    assert!(run_tool("reply_note", &json!({ "id": "nope", "text": "x" }), &text, &c).is_error);
    let added = run_tool("add_note", &json!({ "text": "큰 버튼 글자가 넘쳐요", "layerId": "button-label", "context": "button-large" }), &text, &c);
    assert!(!added.is_error, "{}", added.text);
    let listed: Value = serde_json::from_str(&run_tool("get_notes", &json!({}), &added.write.unwrap(), &c).text).unwrap();
    let note = listed["notes"].as_array().unwrap().iter().find(|n| n["context"] == json!("button-large")).unwrap().clone();
    assert_eq!(note["contextKind"], json!("variant"));
    assert_eq!(note["contextName"], json!("Button · Size=Large, State=Default"));
    assert!(run_tool("add_note", &json!({ "text": "x", "layerId": "button-label", "context": "nope" }), &text, &c).is_error);
}

fn small() -> Value {
    json!({ "version": 2, "nodes": [
        { "id": "home", "type": "frame", "x": 0, "y": 0, "width": 390, "height": 800, "children": [
            { "id": "close", "type": "frame", "name": "닫기 버튼", "x": 0, "y": 0, "width": 44, "height": 44, "link": { "url": "https://example.com" },
              "children": [{ "id": "close-icon", "type": "image", "x": 0, "y": 0, "width": 24, "height": 24, "src": "data:image/png;base64,AA==", "alt": "" }] },
            { "id": "named", "type": "frame", "x": 0, "y": 60, "width": 44, "height": 44, "ariaLabel": "메뉴 열기", "link": { "url": "https://example.com" } },
            { "id": "text-link", "type": "frame", "x": 0, "y": 120, "width": 120, "height": 44, "link": { "url": "https://example.com" },
              "children": [{ "id": "text-link-label", "type": "text", "x": 0, "y": 0, "width": 100, "height": 20, "text": "더 보기" }] }
        ] }
    ] })
}

#[test]
fn icon_only_links_need_a_name() {
    let d = parse_doc(&js::file_text(&small())).doc.unwrap();
    let c = ctx(None);
    let report: Value = serde_json::from_str(&run_tool("check_accessibility", &json!({}), &js::file_text(&d), &c).text).unwrap();
    let names: Vec<&Value> = report["findings"].as_array().unwrap().iter().filter(|f| f["rule"] == "pressable-name").collect();
    assert_eq!(names.len(), 1, "{report}");
    assert_eq!(names[0]["nodeId"], json!("close"));
    assert_eq!(names[0]["severity"], json!("error"));
    assert_eq!(names[0]["fix"], json!({ "pointer": "/nodes/0/children/0/ariaLabel", "set": "닫기 버튼" }));
    let html = export_html(&d, None);
    assert!(html.contains("aria-label=\"메뉴 열기\""));
    // Turning the rule off on the page frame leaves the link alone.
    let mut off = d.clone();
    off["nodes"][0]["lint"] = json!({ "pressable-name": "off" });
    let report: Value = serde_json::from_str(&run_tool("check_accessibility", &json!({}), &js::file_text(&off), &c).text).unwrap();
    assert_eq!(report["summary"]["byRule"].get("pressable-name"), None);
    assert_eq!(report["ignoredByLayer"], json!(1));
    let mut bad = d;
    bad["nodes"][0]["children"][1]["ariaLabel"] = json!(3);
    assert!(parse_doc(&js::file_text(&bad)).errors.iter().any(|e| e.contains("ariaLabel")));
}

#[test]
fn spec_yaml_checklist_and_sheets_made_again() {
    let text = read("library.json");
    let d = parse_doc(&text).doc.unwrap();
    let s = spec::component_spec(&d, "button").unwrap();
    let yaml = spec::yaml(&s);
    if std::env::var_os("MICHELANGELO_BLESS").is_some() {
        fs::write(golden("library.spec.yaml"), &yaml).unwrap();
    }
    assert_eq!(yaml, read("library.spec.yaml"));
    assert!(yaml.contains("checklist:\n  - id: contrast\n"), "{yaml}");

    let c = ctx(None);
    let made = run_tool("make_spec_sheet", &json!({ "id": "button" }), &text, &c);
    let text = made.write.unwrap();
    let sheet = |t: &str| parse_doc(t).doc.unwrap()["nodes"].as_array().unwrap().iter().find(|n| n["id"] == "spec-button").cloned().unwrap();
    let first = sheet(&text);
    assert_eq!(first["generatedFrom"], json!("button"));
    assert_eq!(first["generatedHash"].as_str().unwrap(), spec::sheet_hash(first.as_object().unwrap()));
    assert!(first.to_string().contains("체크리스트"));

    // Changing the main makes the sheet again, in the same edit.
    let edit = run_tool("update_layer", &json!({ "id": "button", "changes": { "description": "Round button" } }), &text, &c);
    assert!(edit.text.contains("스펙 시트를 다시 만들었습니다: spec-button"), "{}", edit.text);
    let text = edit.write.unwrap();
    assert!(sheet(&text).to_string().contains("Round button"));
    // An edit elsewhere leaves it alone.
    let other = run_tool("update_layer", &json!({ "id": "signup-title", "changes": { "name": "Title" } }), &text, &c);
    assert!(!other.text.contains("스펙 시트"), "{}", other.text);

    // A sheet a person changed is not overwritten, and the answer says so.
    let moved = run_tool("update_layer", &json!({ "id": "spec-button", "changes": { "x": 5000 } }), &text, &c);
    assert!(!moved.text.contains("스펙 시트"), "moving is not an edit: {}", moved.text);
    let hand = run_tool("update_layer", &json!({ "id": "spec-button-title", "changes": { "text": "버튼 (손으로 고침)" } }), &moved.write.unwrap(), &c);
    let text = hand.write.unwrap();
    let edit = run_tool("update_layer", &json!({ "id": "button", "changes": { "description": "Pill" } }), &text, &c);
    assert!(edit.text.contains("사람이 고친 스펙 시트는 덮어쓰지 않았습니다"), "{}", edit.text);
    assert!(sheet(&edit.write.unwrap()).to_string().contains("손으로 고침"));

    // The editor asks the same through library::run.
    let mut d2 = parse_doc(&text).doc.unwrap();
    let refreshed = library::run(&d2, "refresh_specs", &json!({})).unwrap();
    assert_eq!(refreshed["edited"], json!([]), "nothing changed since: {refreshed}");
    d2["nodes"].as_array_mut().unwrap().retain(|n| n["id"] != "button");
    assert_eq!(library::run(&d2, "refresh_specs", &json!({})).unwrap()["missing"], json!(["spec-button"]));
}

#[test]
fn detached_layers_and_the_report() {
    let mut d = parse_doc(&read("library.json")).doc.unwrap();
    // A copy of the button's layers, as if someone detached an instance.
    let main = d["nodes"].as_array().unwrap().iter().find(|n| n["id"] == "button").cloned().unwrap();
    let mut copy = json!({ "id": "copied", "type": "frame", "name": "Button", "x": 0, "y": 0, "width": 120, "height": 40, "style": main["style"], "layout": main["layout"],
        "children": [{ "id": "copied-label", "type": "text", "x": 0, "y": 0, "width": 60, "height": 20, "text": "보내기", "style": main["children"][0]["style"] },
                     { "id": "copied-icon", "type": "instance", "componentId": "icon-arrow", "x": 0, "y": 0, "width": 16, "height": 16 }] });
    copy["page"] = json!("page-app");
    d["nodes"].as_array_mut().unwrap().push(copy);
    let text = js::file_text(&d);
    let c = ctx(None);
    let design: Value = serde_json::from_str(&run_tool("check_design", &json!({ "limit": 300 }), &text, &c).text).unwrap();
    let found: Vec<&Value> = design["findings"].as_array().unwrap().iter().filter(|f| f["rule"] == "component-detached").collect();
    assert_eq!(found.len(), 1, "{design}");
    assert_eq!(found[0]["component"], json!("button"));
    let key = found[0]["key"].as_str().unwrap();
    let fixed = run_tool("fix_issues", &json!({ "keys": [key] }), &text, &c);
    assert!(!fixed.is_error, "{}", fixed.text);
    let after = parse_doc(&fixed.write.unwrap()).doc.unwrap();
    let inst = after["nodes"].as_array().unwrap().iter().find(|n| n["id"] == "copied").unwrap();
    assert_eq!(inst["type"], json!("instance"));
    assert_eq!(inst["overrides"], json!({ "button-label": { "text": "보내기" } }));
    assert_eq!(inst["page"], json!("page-app"));

    let report: Value = serde_json::from_str(&run_tool("report_design_system", &json!({}), &text, &c).text).unwrap();
    assert_eq!(report["components"]["detached"]["count"], json!(1));
    assert_eq!(report["tokens"]["unused"][0]["id"], json!("unused-gray"));
    assert_eq!(report["checks"]["design"]["byRule"]["component-detached"], json!(1));
    let lines = run_tool("report_design_system", &json!({ "format": "text" }), &text, &c).text;
    assert!(lines.contains("떨어져 나온 레이어(인스턴스가 아닌 복사본) 1개"), "{lines}");
}

struct FakeHost;

impl Host for FakeHost {
    fn designs_in(&self, folder: &str) -> Result<Vec<external::Design>, String> {
        if folder != "/projects" {
            return Err("폴더를 열 수 없습니다".into());
        }
        Ok(vec![external::Design { file: "shop/design/page.json".into(), text: Ok(read("library.json")) }])
    }

    fn check_site(&self, _args: &Value) -> Result<Value, String> {
        Err("Michelangelo 앱이 이 프로젝트를 열고 있지 않아 점검하지 못했습니다".into())
    }
}

#[test]
fn host_tools() {
    let text = read("library.json");
    let host = FakeHost;
    let c = ctx(Some(&host));
    let out: Value = serde_json::from_str(&run_tool("find_external_usages", &json!({ "folder": "/projects", "token": "brand" }), &text, &c).text).unwrap();
    assert_eq!(out["files"][0]["sameValue"], json!(true));
    assert_eq!(out["files"][0]["count"], json!(1));
    assert!(run_tool("find_external_usages", &json!({ "folder": "/elsewhere", "token": "brand" }), &text, &c).is_error);
    let site = run_tool("check_site", &json!({}), &text, &c);
    assert!(site.is_error && site.text.contains("열고 있지 않아"));
    assert!(run_tool("check_site", &json!({}), &text, &ctx(None)).is_error);
}
