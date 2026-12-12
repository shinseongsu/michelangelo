//! E 묶음: extended collections, viewport-width modes, DTCG files, and the large-text check.

use michelangelo_core::library::{dtcg, token_modes};
use michelangelo_core::{export_html, modes, parse_doc, tokens};
use serde_json::{json, Value};

fn branded() -> Value {
    json!({ "version": 2,
        "tokenCollections": [
            { "id": "color", "name": "색", "modes": ["light", "dark"], "media": { "dark": "(prefers-color-scheme: dark)" } },
            { "id": "brand-b", "name": "브랜드 B", "extends": "color", "overrides": { "brand": { "light": "#00aa77", "dark": "#33cc99" } } },
            { "id": "space", "name": "간격", "modes": ["base", "md"], "viewport": { "base": 0, "md": 768 } }
        ],
        "tokens": [
            { "id": "brand", "name": "Brand", "kind": "color", "value": "#3355ff", "dark": "#99aaff" },
            { "id": "ink", "name": "Ink", "kind": "color", "value": "#111111", "dark": "#eeeeee" },
            { "id": "gutter", "name": "Gutter", "kind": "number", "collection": "space", "value": 16, "values": { "md": 32 } },
            { "id": "leading", "name": "Leading", "kind": "number", "unit": "", "value": 1.5 }
        ],
        "nodes": [{ "id": "home", "type": "frame", "x": 0, "y": 0, "width": 1280, "height": 800, "style": { "background": "var(--token-brand)" },
            "breakpoints": [{ "id": "home-phone", "name": "Phone", "width": 390, "overrides": {} }, { "id": "home-tab", "name": "Tablet", "width": 768, "overrides": {} }] }]
    })
}

#[test]
fn extension_overrides_values_and_exports_attributes() {
    let mut doc = branded();
    assert!(parse_doc(&doc.to_string()).errors.is_empty(), "{:?}", parse_doc(&doc.to_string()).errors);
    let map = doc.as_object().unwrap().clone();
    let all = modes::collections(&map);
    assert_eq!(all.iter().find(|c| c.id == "brand-b").unwrap().modes, ["light", "dark"], "an extension has its parent's modes");
    let css = tokens::site_css(&map, false);
    assert!(css.starts_with(":root{--token-brand:#3355ff;--token-ink:#111111;--token-gutter:16px;--token-leading:1.5}"), "{css}");
    assert!(css.contains(":root[data-extend-color=\"brand-b\"]{--token-brand:#00aa77;--token-ink:#111111;--token-leading:1.5}"), "{css}");
    assert!(
        css.contains(":root[data-extend-color=\"brand-b\"][data-mode-color=\"dark\"]{--token-brand:#33cc99;--token-ink:#eeeeee;--token-leading:1.5}"),
        "{css}"
    );
    assert!(css.contains("@media (min-width:768px){:root:not([data-mode-space]){--token-gutter:32px}}"), "{css}");
    // Picking the extension shows its values on :root.
    token_modes::select(&mut doc, json!({ "brand-b": "" }).as_object().unwrap()).unwrap();
    assert_eq!(doc["extended"], json!({ "color": "brand-b" }));
    let css = tokens::site_css(doc.as_object().unwrap(), false);
    assert!(css.starts_with(":root{--token-brand:#00aa77;"), "{css}");
    assert!(css.contains(":root[data-extend-color=\"color\"]{--token-brand:#3355ff;--token-ink:#111111;--token-leading:1.5}"), "{css}");
    // Overrides are edited with set_token's extension.
    token_modes::set_token(&mut doc, &json!({ "id": "brand", "extension": "brand-b", "values": { "dark": null } })).unwrap();
    assert_eq!(doc["tokenCollections"][1]["overrides"], json!({ "brand": { "light": "#00aa77" } }));
    assert!(export_html(&doc, None).contains("data-extend-color"));
}

#[test]
fn extension_and_viewport_mistakes_are_reported() {
    let mut doc = branded();
    doc["tokenCollections"][1]["modes"] = json!(["x"]);
    doc["tokenCollections"][1]["overrides"]["gutter"] = json!({ "base": 1 });
    doc["tokenCollections"][2]["viewport"] = json!({ "base": "wide" });
    doc["extended"] = json!({ "color": "space" });
    let errors = parse_doc(&doc.to_string()).errors;
    assert!(errors.iter().any(|e| e.contains("tokenCollections[1].modes")), "{errors:?}");
    assert!(errors.iter().any(|e| e.contains("overrides.gutter")), "{errors:?}");
    assert!(errors.iter().any(|e| e.contains("tokenCollections[2].viewport")), "{errors:?}");
    assert!(errors.iter().any(|e| e.starts_with("extended.color")), "{errors:?}");
}

#[test]
fn viewport_starts_come_from_breakpoints() {
    let mut doc = branded();
    token_modes::set_collection(&mut doc, &json!({ "id": "space", "modes": ["base", "md", "lg"], "viewport": "breakpoints" })).unwrap();
    assert_eq!(doc["tokenCollections"][2]["viewport"], json!({ "base": 0.0, "md": 768.0, "lg": 1280.0 }));
    let c = modes::collections(doc.as_object().unwrap()).into_iter().find(|c| c.id == "space").unwrap();
    assert_eq!((c.mode_for_width(390.0), c.mode_for_width(900.0), c.mode_for_width(2000.0)), (Some("base"), Some("md"), Some("lg")));
}

#[test]
fn dtcg_round_trip_keeps_everything() {
    let doc = branded();
    let file = dtcg::export(&doc);
    assert_eq!(file["color"]["brand"]["$type"], "color");
    assert_eq!(file["brand-b"]["$extends"], "{color}");
    assert_eq!(file["space"]["gutter"]["$value"], json!({ "value": 16, "unit": "px" }));
    assert_eq!(file["color"]["leading"]["$type"], "number");
    let empty = json!({ "version": 2, "nodes": doc["nodes"] });
    let back = dtcg::import(&empty, &file, true).unwrap();
    for k in ["tokens", "tokenCollections"] {
        assert_eq!(back.doc[k], doc[k], "{k}");
    }
    // Read back into the design itself, the file is the same byte for byte.
    let again = dtcg::import(&doc, &file, true).unwrap();
    assert_eq!(michelangelo_core::js::file_text(&again.doc), michelangelo_core::js::file_text(&doc), "byte for byte");
    assert_eq!((again.unchanged, again.changed.len(), again.added.len()), (4, 0, 0));
}
