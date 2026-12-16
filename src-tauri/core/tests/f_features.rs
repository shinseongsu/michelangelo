//! F 묶음: code for Vue, Svelte, and HTML, CSS classes with media queries and states, components as
//! code, checking a code connection against the code's props, and making a component from code.

use michelangelo_core::code::{generate, react::react_code};
use michelangelo_core::tools::{run_tool, Host, ToolContext};
use michelangelo_core::{doc_warnings, js, parse_doc};
use serde_json::{json, Value};

fn design() -> Value {
    json!({ "version": 2,
      "tokens": [{ "id": "brand", "name": "Brand", "kind": "color", "value": "#3366ff" }],
      "nodes": [
        { "id": "icon-star", "type": "frame", "name": "Star", "component": true, "x": 0, "y": 400, "width": 16, "height": 16, "style": { "background": "gold" } },
        { "id": "button", "type": "frame", "name": "Pill button", "component": true, "x": 0, "y": 0, "width": 120, "height": 44, "widthMode": "hug",
          "layout": { "direction": "row", "gap": 8, "padding": 12, "align": "center", "justify": "center" },
          "style": { "background": "var(--token-brand)", "borderRadius": 999 },
          "props": [
            { "id": "p-size", "name": "Size", "type": "variant", "values": ["Small", "Large"] },
            { "id": "p-state", "name": "State", "type": "variant", "values": ["Default", "Pressed", "Hover"] },
            { "id": "p-label", "name": "Label", "type": "text", "layer": "label" },
            { "id": "p-icon", "name": "Icon", "type": "swap", "layer": "icon" },
            { "id": "p-show", "name": "Show icon", "type": "boolean", "layer": "icon" }
          ],
          "values": { "Size": "Small", "State": "Default" },
          "hoverVariant": { "State": "Hover" },
          "variants": [
            { "id": "b-large", "values": { "Size": "Large" }, "overrides": { "label": { "style": { "fontSize": 18 } } } },
            { "id": "b-pressed", "values": { "State": "Pressed" }, "overrides": { "button": { "style": { "background": "#123456" } } } },
            { "id": "b-hover", "values": { "State": "Hover" }, "overrides": { "button": { "style": { "background": "#2255ee" } } } }
          ],
          "children": [
            { "id": "icon", "type": "instance", "componentId": "icon-star", "name": "Icon", "x": 0, "y": 0, "width": 16, "height": 16, "hidden": true },
            { "id": "label", "type": "text", "name": "Label", "x": 0, "y": 0, "width": 60, "height": 20, "text": "Start", "style": { "color": "#fff" } }
          ] },
        { "id": "home", "type": "frame", "name": "Home screen", "x": 400, "y": 0, "width": 800, "height": 600,
          "layout": { "direction": "column", "gap": 16, "padding": 24, "align": "start", "justify": "start" },
          "breakpoints": [{ "id": "home-phone", "name": "Phone", "width": 390, "overrides": { "title": { "style": { "fontSize": 20 } } } }],
          "children": [
            { "id": "title", "type": "text", "name": "Title", "x": 0, "y": 0, "width": 300, "height": 30, "text": "Hello", "style": { "fontSize": 32 },
              "link": { "url": "https://example.com" } },
            { "id": "cta", "type": "instance", "componentId": "button", "x": 0, "y": 0, "width": 120, "height": 44, "values": { "Size": "Large" },
              "overrides": { "label": { "text": "Go" }, "icon": { "hidden": false } }, "hover": { "scale": 1.05 }, "press": { "scale": 0.95 } }
          ] }
      ] })
}

fn text_of(files: &[michelangelo_core::code::ir::File], path: &str) -> String {
    files
        .iter()
        .find(|f| f.path == path)
        .map(|f| f.text.clone())
        .unwrap_or_else(|| panic!("no {path} in {:?}", files.iter().map(|f| &f.path).collect::<Vec<_>>()))
}

#[test]
fn react_inline_stays_the_same() {
    let doc = design();
    let files = generate(&doc, "home", "react", false, false).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].text, react_code(&doc, "home").unwrap());
}

#[test]
fn a_screen_gets_classes_media_queries_and_states() {
    let doc = design();
    let files = generate(&doc, "home", "react", true, false).unwrap();
    let css = text_of(&files, "home-screen.css");
    assert!(css.contains("@media (max-width:799px) {\n  .home-screen__title {\n    font-size: 20px;"), "{css}");
    assert!(css.contains(".home-screen__pill-button:hover {"), "hover effect: {css}");
    assert!(css.contains(".home-screen__pill-button:active {"), "press effect: {css}");
    // The instance is Large and there is no Large·Hover variant, so (like the exported site) it has no hover look.
    assert!(!css.contains("#2255ee"), "no hover variant for Large: {css}");
    let tsx = text_of(&files, "HomeScreen.tsx");
    assert!(tsx.contains("<a className=\"home-screen__title\" href=\"https://example.com\" target=\"_blank\" rel=\"noopener\">Hello</a>"), "{tsx}");
    assert!(tsx.contains("import './tokens.css';"), "{tsx}");
    assert!(text_of(&files, "tokens.css").contains(":root {\n  --token-brand: #3366ff;"));
}

#[test]
fn a_component_becomes_props_variants_and_states() {
    let doc = design();
    let files = generate(&doc, "button", "react", false, true).unwrap();
    let tsx = text_of(&files, "PillButton.tsx");
    for want in [
        "size?: 'Small' | 'Large';",
        "label?: string;",
        "icon?: ReactNode;",
        "showIcon?: boolean;",
        "export function PillButton({ size = 'Small', state = 'Default', label = 'Start', icon, showIcon = false }: PillButtonProps)",
        "data-size={size} data-state={state}",
        "{showIcon && (",
        "{icon ?? (",
        "{label}",
    ] {
        assert!(tsx.contains(want), "{want}\n{tsx}");
    }
    let css = text_of(&files, "pill-button.css");
    assert!(css.contains(".pill-button[data-size=\"Small\"][data-state=\"Default\"]:active {\n  background: #123456;"), "Pressed follows :active: {css}");
    assert!(css.contains(".pill-button[data-size=\"Small\"][data-state=\"Default\"]:hover {\n  background: #2255ee;"), "hover variant: {css}");
    assert!(css.contains(".pill-button[data-size=\"Large\"][data-state=\"Default\"] .pill-button__label {\n  font-size: 18px;"), "{css}");
    assert!(!css.contains("display: none"), "the boolean shows the icon, not CSS: {css}");

    let vue = text_of(&generate(&doc, "button", "vue", true, true).unwrap(), "PillButton.vue");
    assert!(vue.contains(":data-size=\"size\""), "{vue}");
    assert!(vue.contains("<template v-if=\"showIcon\">"), "{vue}");
    assert!(vue.contains("<slot name=\"icon\">"), "{vue}");
    assert!(vue.contains("<style>\n"), "{vue}");
    let svelte = text_of(&generate(&doc, "button", "svelte", true, true).unwrap(), "PillButton.svelte");
    assert!(svelte.contains("let { size = 'Small', state: stateValue = 'Default'"), "a prop named like a rune gets a local name: {svelte}");
    assert!(svelte.contains("data-state={stateValue}"), "{svelte}");
    assert!(svelte.contains("{#if icon}\n"), "{svelte}");
    let html = generate(&doc, "button", "html", true, true).unwrap();
    let js = text_of(&html, "pill-button.js");
    assert!(js.contains("customElements.define('pill-button', PillButtonElement);"), "{js}");
    assert!(js.contains("<slot name=\"label\">Start</slot>"), "{js}");
    assert!(text_of(&html, "pill-button.html").contains("<pill-button size=\"Large\" state=\"Default\"></pill-button>"));
}

#[test]
fn connected_components_are_used_in_every_framework() {
    let mut doc = design();
    doc["nodes"][1]["code"] = json!({ "package": "@acme/ui", "import": "Button",
        "props": { "Size": { "prop": "size", "map": { "Small": "sm", "Large": "lg" } }, "State": { "prop": "state" }, "Label": { "prop": "children" },
                   "Icon": { "prop": "icon" }, "Show icon": { "prop": "withIcon" } } });
    let tsx = text_of(&generate(&doc, "home", "react", true, false).unwrap(), "HomeScreen.tsx");
    assert!(tsx.contains("import { Button } from '@acme/ui';"), "{tsx}");
    assert!(tsx.contains("<Button size=\"lg\" state=\"Default\" withIcon icon={<>"), "{tsx}");
    let vue = text_of(&generate(&doc, "home", "vue", true, false).unwrap(), "HomeScreen.vue");
    assert!(vue.contains("<Button size=\"lg\" state=\"Default\" :withIcon=\"true\">\n      <template #icon>"), "{vue}");
    let svelte = text_of(&generate(&doc, "home", "svelte", true, false).unwrap(), "HomeScreen.svelte");
    assert!(svelte.contains("{#snippet icon()}"), "{svelte}");
    let html = text_of(&generate(&doc, "home", "html", true, false).unwrap(), "home-screen.html");
    assert!(html.contains("<!-- 코드 컴포넌트 Button (@acme/ui): 디자인대로 그렸습니다 -->"), "plain HTML draws it: {html}");
}

#[test]
fn variant_interactions_become_state_and_handlers() {
    let mut doc = design();
    doc["nodes"][1]["interactions"] = json!([{ "on": "tap", "to": { "Size": "Large" } }]);
    let tsx = text_of(&generate(&doc, "button", "react", true, true).unwrap(), "PillButton.tsx");
    assert!(tsx.contains("const [curSize, setCurSize] = useState(size);"), "{tsx}");
    assert!(tsx.contains("onClick={() => setCurSize((v) => ({ 'Small': 'Large', 'Large': 'Small' } as Record<string, typeof v>)[String(v)] ?? v)}"), "{tsx}");
    // In a screen, the instance's interactions run on a state variable of the screen. The instance is
    // already Large, so tapping to Large changes nothing and makes no state.
    let still = text_of(&generate(&doc, "home", "react", true, false).unwrap(), "HomeScreen.tsx");
    assert!(!still.contains("useState"), "{still}");
    doc["nodes"][2]["children"][1]["interactions"] = json!([{ "on": "tap", "to": { "Size": "Small" } }]);
    let screen = text_of(&generate(&doc, "home", "react", true, false).unwrap(), "HomeScreen.tsx");
    assert!(screen.contains("const [v1, setV1] = useState(0);"), "{screen}");
    assert!(screen.contains("<button className=\"home-screen__pill-button\" type=\"button\" data-v={v1}"), "{screen}");
}

struct Files(Vec<(&'static str, &'static str)>);

impl Host for Files {
    fn designs_in(&self, _folder: &str) -> Result<Vec<michelangelo_core::library::external::Design>, String> {
        Ok(vec![])
    }
    fn check_site(&self, _args: &Value) -> Result<Value, String> {
        Err("없음".into())
    }
    fn read_text(&self, path: &str) -> Result<String, String> {
        self.0.iter().find(|(p, _)| *p == path).map(|(_, t)| t.to_string()).ok_or_else(|| format!("{path}: 없음"))
    }
    fn list_files(&self, _dir: &str) -> Result<Vec<String>, String> {
        Ok(self.0.iter().map(|(p, _)| p.to_string()).collect())
    }
}

const BUTTON_TSX: &str = "import type { ReactNode } from 'react';\nexport interface ButtonProps {\n  size?: 'sm' | 'md';\n  children: ReactNode;\n  tone: 'brand' | 'neutral';\n  withIcon?: boolean;\n  icon?: ReactNode;\n  onClick?: () => void;\n}\nexport function Button({ size = 'md', ...rest }: ButtonProps) { return null; }\n";

fn ctx<'a>(host: &'a Files) -> ToolContext<'a> {
    ToolContext { design_file: "/ws/design/page.json", guide: "", export_file: None, rules: None, guidelines: None, history: None, host: Some(host) }
}

#[test]
fn check_code_props_finds_mismatches() {
    let mut doc = design();
    doc["nodes"][1]["code"] = json!({ "package": "@acme/ui", "import": "Button",
        "props": { "Size": { "prop": "size", "map": { "Small": "sm", "Large": "lg" } }, "State": { "prop": "state" }, "Label": { "prop": "children" },
                   "Icon": { "prop": "icon" }, "Show icon": { "prop": "withIcon" } } });
    let text = js::file_text(&doc);
    let host = Files(vec![("ui/src/Button.tsx", BUTTON_TSX)]);
    let out = run_tool("check_code_props", &json!({ "dir": "ui" }), &text, &ctx(&host));
    assert!(!out.is_error, "{}", out.text);
    let report: Value = serde_json::from_str(&out.text).unwrap();
    let c = &report["components"][0];
    assert_eq!(c["source"], json!("ui/src/Button.tsx"));
    let kinds: Vec<(String, String)> =
        c["problems"].as_array().unwrap().iter().map(|p| (p["kind"].as_str().unwrap().to_string(), p["prop"].as_str().unwrap().to_string())).collect();
    assert_eq!(kinds, vec![("value".into(), "size".into()), ("missing".into(), "state".into()), ("required".into(), "tone".into())], "{}", out.text);
    let notes: Vec<&str> = c["notes"].as_array().unwrap().iter().map(|n| n["kind"].as_str().unwrap()).collect();
    assert_eq!(notes, vec!["code-values"], "md is not in the design; onClick is an event");
}

#[test]
fn import_code_component_makes_and_updates_a_main() {
    let host = Files(vec![("ui/Button.tsx", BUTTON_TSX)]);
    let empty = js::file_text(&json!({ "version": 2, "nodes": [] }));
    let out = run_tool("import_code_component", &json!({ "source": "ui/Button.tsx", "package": "@acme/ui" }), &empty, &ctx(&host));
    assert!(!out.is_error, "{}", out.text);
    let written = out.write.expect("saved");
    let doc = parse_doc(&written).doc.expect("valid");
    assert!(doc_warnings(&doc).is_empty(), "{:?}", doc_warnings(&doc));
    let main = &doc["nodes"][0];
    assert_eq!(main["code"]["import"], json!("Button"));
    assert_eq!(main["values"], json!({ "Size": "md", "Tone": "brand" }));
    let names: Vec<&str> = main["props"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["Size", "Label", "Tone", "With icon", "Icon"]);
    // The generated component checks clean against the code it came from.
    let check = run_tool("check_code_props", &json!({}), &written, &ctx(&host));
    let report: Value = serde_json::from_str(&check.text).unwrap();
    assert_eq!(report["components"][0]["problems"], json!([]), "{}", check.text);
    // And its code compiles as a component of its own.
    let files = generate(&doc, "code-button", "react", true, true).unwrap();
    assert!(text_of(&files, "Button.tsx").contains("tone?: 'brand' | 'neutral';"));
}

#[test]
fn get_code_writes_files_into_a_folder() {
    let text = js::file_text(&design());
    let host = Files(vec![]);
    let out = run_tool("get_code", &json!({ "nodeId": "button", "target": "svelte", "component": true, "dir": "generated/button" }), &text, &ctx(&host));
    assert!(!out.is_error, "{}", out.text);
    let paths: Vec<&str> = out.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, vec!["generated/button/PillButton.svelte", "generated/button/tokens.css"]);
    assert!(out.text.starts_with("파일 2개를 썼습니다"));
    let bad = run_tool("get_code", &json!({ "nodeId": "button", "target": "angular" }), &text, &ctx(&host));
    assert!(bad.is_error);
}

#[test]
fn a_code_source_must_be_text() {
    let mut doc = design();
    doc["nodes"][1]["code"] = json!({ "import": "Button", "source": 3 });
    let parsed = parse_doc(&js::file_text(&doc));
    assert!(parsed.errors.iter().any(|e| e.contains("code.source")), "{:?}", parsed.errors);
}
