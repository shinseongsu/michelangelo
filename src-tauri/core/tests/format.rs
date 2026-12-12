//! Behaviour of the format: design values (tokens), extended layout, saving, and the typed model.

use michelangelo_core::css::node_css;
use michelangelo_core::model::DesignDoc;
use michelangelo_core::tools::{run_tool, ToolContext};
use michelangelo_core::{doc_warnings, export_html, parse_doc};
use serde_json::{json, Map, Value};

const CTX: ToolContext = ToolContext {
    design_file: "/ws/design/page.json",
    guide: "GUIDE",
    export_file: Some("/ws/site.html"),
    rules: None,
    guidelines: None,
    history: None,
    host: None,
};

fn base() -> Value {
    json!({ "direction": "column", "gap": 8, "padding": 16, "align": "start", "justify": "start" })
}

/// A one-page document whose page is a stack with `layout` and three children.
fn doc_with(layout: Value, extra: Value, tokens: Option<Value>) -> Value {
    let mut l = base();
    for (k, v) in layout.as_object().unwrap() {
        l[k] = v.clone();
    }
    let mut page = json!({ "id": "home", "type": "frame", "name": "Home", "x": 0, "y": 0, "width": 400, "height": 300, "layout": l,
        "children": [
            { "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 50, "height": 40, "widthMode": "fill" },
            { "id": "b", "type": "rectangle", "x": 0, "y": 0, "width": 50, "height": 40 },
            { "id": "c", "type": "rectangle", "x": 0, "y": 0, "width": 50, "height": 40 }
        ] });
    for (k, v) in extra.as_object().unwrap() {
        page[k] = v.clone();
    }
    let mut doc = json!({ "version": 2, "nodes": [page] });
    if let Some(t) = tokens {
        doc["tokens"] = t;
    }
    doc
}

fn parsed(doc: &Value) -> Value {
    let p = parse_doc(&doc.to_string());
    assert_eq!(p.errors, Vec::<String>::new());
    p.doc.unwrap()
}

fn page_css(doc: &Value) -> Map<String, Value> {
    node_css(doc["nodes"][0].as_object().unwrap(), None, false)
}

#[test]
fn grid_lays_out_equal_columns_and_fill_children_fill_their_column() {
    let doc = parsed(&doc_with(json!({ "direction": "grid", "columns": 4, "rowGap": 24 }), json!({}), None));
    let css = page_css(&doc);
    assert_eq!(css["display"], "grid");
    assert_eq!(css["gridTemplateColumns"], "repeat(4, minmax(0, 1fr))");
    assert!(!css.contains_key("flexDirection") && !css.contains_key("gap"));
    assert_eq!((&css["rowGap"], &css["columnGap"]), (&json!(24), &json!(8)));
    let page = doc["nodes"][0].as_object().unwrap();
    let child = node_css(doc["nodes"][0]["children"][0].as_object().unwrap(), Some(page), false);
    assert_eq!((&child["width"], &child["minWidth"]), (&json!("100%"), &json!(0)));
    let three = parsed(&doc_with(json!({ "direction": "grid" }), json!({}), None));
    assert_eq!(page_css(&three)["gridTemplateColumns"], "repeat(3, minmax(0, 1fr))");
}

#[test]
fn only_an_explicit_wrap_sets_flex_wrap() {
    let css = page_css(&parsed(&doc_with(json!({ "direction": "row", "wrap": true, "rowGap": 4 }), json!({}), None)));
    assert_eq!([&css["flexWrap"], &css["rowGap"], &css["columnGap"]], [&json!("wrap"), &json!(4), &json!(8)]);
    assert_eq!(page_css(&parsed(&doc_with(json!({ "direction": "row", "wrap": false }), json!({}), None)))["flexWrap"], "nowrap");
    let legacy = page_css(&parsed(&doc_with(json!({ "direction": "row" }), json!({ "style": { "flexWrap": "wrap" } }), None)));
    assert_eq!((&legacy["flexWrap"], &legacy["gap"], legacy.get("rowGap")), (&json!("wrap"), &json!(8), None));
}

#[test]
fn per_side_padding_replaces_the_shorthand() {
    let css = page_css(&parsed(&doc_with(json!({ "paddingTop": 4, "paddingLeft": 24 }), json!({}), None)));
    assert!(!css.contains_key("padding"));
    assert_eq!([&css["paddingTop"], &css["paddingRight"], &css["paddingBottom"], &css["paddingLeft"]], [&json!(4), &json!(16), &json!(16), &json!(24)]);
    let styled = page_css(&parsed(&doc_with(json!({ "paddingTop": 4 }), json!({ "style": { "paddingTop": 30 } }), None)));
    let keys: Vec<&String> = styled.keys().collect();
    assert_eq!(styled["paddingTop"], 4);
    assert!(keys.iter().position(|k| *k == "paddingTop") < keys.iter().position(|k| *k == "paddingLeft"));
}

#[test]
fn design_value_bindings_win_over_stack_numbers() {
    let tokens = json!([{ "id": "sp", "name": "Space", "kind": "number", "value": 12 }, { "id": "pad", "name": "Pad", "kind": "number", "value": 20 }]);
    let style = json!({ "style": { "padding": "var(--token-pad)", "rowGap": "var(--token-sp)", "paddingBottom": "var(--token-sp)" } });
    let doc = parsed(&doc_with(json!({ "direction": "grid", "columns": 2, "rowGap": 3, "paddingTop": 2 }), style, Some(tokens)));
    let css = page_css(&doc);
    assert_eq!((&css["rowGap"], &css["columnGap"]), (&json!("var(--token-sp)"), &json!(8)));
    let html = export_html(&doc, None);
    assert!(html.contains(":root{--token-sp:12px;--token-pad:20px}"));
    assert!(html.contains("row-gap:var(--token-sp);column-gap:8px"));
}

#[test]
fn breakpoint_dropping_side_padding_reverts_longhands_first() {
    let mut doc = doc_with(json!({ "paddingTop": 40 }), json!({}), None);
    doc["nodes"][0]["breakpoints"] = json!([{ "id": "bp", "name": "Phone", "width": 390, "overrides": { "home": { "layout": base() } } }]);
    let html = export_html(&parsed(&doc), None);
    let rule = &html[html.find("@media").unwrap()..];
    assert!(rule.find("padding-top:revert") < rule.find("padding:16px"));
}

#[test]
fn layout_errors_name_the_path_and_the_fix() {
    let cases = [
        (json!({ "direction": "stack" }), "nodes[0].layout.direction: row, column, grid 중 하나여야 합니다"),
        (json!({ "direction": "grid", "columns": 2.5 }), "nodes[0].layout.columns: 1–100 사이 정수여야 합니다"),
        (json!({ "rowGap": -1 }), "nodes[0].layout.rowGap: 0 이상의 숫자여야 합니다. 단위 없이 숫자만 쓰세요"),
        (
            json!({ "paddingTop": "var(--token-sp)" }),
            "nodes[0].layout.paddingTop: 0 이상의 숫자여야 합니다. 디자인 값은 layout이 아니라 style.paddingTop에 \"var(--token-sp)\"로 쓰고",
        ),
    ];
    for (layout, message) in cases {
        let text = doc_with(layout, json!({}), None).to_string();
        let out = run_tool("validate", &json!({}), &text, &CTX);
        assert!(out.is_error && out.text.starts_with(message), "{}", out.text);
    }
    let warned = run_tool("validate", &json!({}), &doc_with(json!({ "direction": "row", "wrap": "yes" }), json!({}), None).to_string(), &CTX);
    assert!(!warned.is_error && warned.text.contains("경고 1개:\nnodes[0].layout.wrap: true 또는 false로 쓰세요"));
}

#[test]
fn number_tokens_stay_numbers_and_strings_warn() {
    let doc = |value: Value| json!({ "version": 2, "tokens": [{ "id": "space", "name": "Space", "kind": "number", "value": value }], "nodes": [] }).to_string();
    assert_eq!(run_tool("validate", &json!({}), &doc(json!(4)), &CTX).text, "문제 없음");
    let legacy = parse_doc(&doc(json!("4")));
    assert_eq!(doc_warnings(legacy.doc.as_ref().unwrap())[0], "tokens[0].value: 숫자를 문자열 \"4\"로 썼습니다. 따옴표 없이 4로 쓰세요 (number 토큰은 px)");
    assert!(parse_doc(&doc(json!("4px"))).errors[0].starts_with("tokens[0].value: number 토큰의 값은 숫자여야 합니다"));
    let edited = run_tool("update_layer", &json!({ "id": "space", "changes": { "name": "S" } }), &doc(json!(4)), &CTX);
    let saved: Value = serde_json::from_str(&edited.write.unwrap()).unwrap();
    assert_eq!(saved["tokens"][0]["value"], json!(4));
}

#[test]
fn typed_model_keeps_unknown_fields() {
    let text = include_str!("golden/components.json");
    let value = parse_doc(text).doc.unwrap();
    let typed = DesignDoc::from_value(value.clone()).unwrap();
    assert_eq!(typed.nodes[0].children.as_ref().unwrap().len(), 9);
    // Same data after a round trip, field order and number spelling aside.
    assert_eq!(canon(&typed.to_value()), canon(&value));
}

/// Sorted keys and numbers as f64, so `0` and `0.0` compare equal.
fn canon(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64()),
        Value::Array(a) => Value::Array(a.iter().map(canon).collect()),
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), canon(&m[k]))).collect())
        }
        other => other.clone(),
    }
}

#[test]
fn export_writes_grid_wrap_row_gap_and_side_padding() {
    let html =
        export_html(&parsed(&doc_with(json!({ "direction": "grid", "columns": 2, "rowGap": 30, "paddingTop": 5, "paddingBottom": 7 }), json!({}), None)), None);
    assert!(html.contains("display:grid;grid-template-columns:repeat(2, minmax(0, 1fr))"));
    assert!(html.contains("row-gap:30px;column-gap:8px;padding-top:5px;padding-right:16px;padding-bottom:7px;padding-left:16px"));
    assert!(html.contains("width:100%;height:40px;flex-shrink:0;min-width:0px"));
    let wrapped = export_html(&parsed(&doc_with(json!({ "direction": "row", "wrap": true }), json!({}), None)), None);
    assert!(wrapped.contains("flex-direction:row;flex-wrap:wrap;gap:8px;padding:16px"));
}

#[test]
fn wrong_token_values_are_rejected_with_their_path() {
    let doc = |token: Value| json!({ "version": 2, "tokens": [token], "nodes": [] }).to_string();
    let cases = [
        (json!({ "id": "space", "name": "S", "kind": "number", "value": 4, "dark": true }), "tokens[0].dark: number"),
        (json!({ "id": "brand", "name": "B", "kind": "color", "value": 5 }), "tokens[0].value: color 토큰의 값은 문자열"),
        (json!({ "id": "my brand", "name": "B", "kind": "color", "value": "#fff" }), "tokens[0].id: 영문·숫자"),
        (json!({ "id": "b", "name": "B", "kind": "size", "value": 4 }), "tokens[0].kind: color, number, string"),
    ];
    for (token, message) in cases {
        let out = run_tool("validate", &json!({}), &doc(token), &CTX);
        assert!(out.is_error && out.text.starts_with(message), "{}", out.text);
    }
    let twice = json!({ "version": 2, "theme": "sepia", "tokens": [{ "id": "a", "name": "A", "kind": "color", "value": "#000" }, { "id": "a", "name": "A", "kind": "color", "value": "#000" }], "nodes": [] });
    assert_eq!(parse_doc(&twice.to_string()).errors, ["theme: light 또는 dark가 필요합니다", "tokens[1].id: id 중복 \"a\". 다른 id로 바꾸세요"]);
}
