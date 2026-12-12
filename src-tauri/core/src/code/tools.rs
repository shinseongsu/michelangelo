//! MCP tool for code connection. [`crate::tools`] lists it and sends calls here.

use serde_json::{json, Map, Value};

use super::react::react_code;
use crate::tools::{fail, ok, Outcome};

pub fn defs() -> Vec<Value> {
    let mut t = Map::new();
    t.insert("name".into(), json!("get_code"));
    t.insert("title".into(), json!("코드로 보기"));
    t.insert(
        "description".into(),
        json!("Returns a layer or frame as React (TSX). Instances of main components with a `code` connection become those code components (imports, props mapped from variant values, text, booleans, swaps, and slots); other layers are written as the exported site draws them (a div with the same inline style), and an instance of a component without `code` gets a TODO comment. Connect a main component by setting its `code` field with update_layer: { \"package\": \"@acme/ui\", \"import\": \"Button\", \"component\": \"Button\", \"props\": { \"Size\": { \"prop\": \"size\", \"map\": { \"Large\": \"lg\" } }, \"Label\": { \"prop\": \"children\" } } }."),
    );
    t.insert(
        "inputSchema".into(),
        json!({ "type": "object", "properties": { "nodeId": { "type": "string" }, "target": { "type": "string", "enum": ["react"], "description": "Default react" } }, "required": ["nodeId"], "additionalProperties": false }),
    );
    t.insert("annotations".into(), json!({ "readOnlyHint": true }));
    vec![Value::Object(t)]
}

/// Runs the tool, or `None` when the name is not this one.
pub fn run(name: &str, a: &Value, doc: Option<&Value>, errors: &[String]) -> Option<Outcome> {
    if name != "get_code" {
        return None;
    }
    let Some(doc) = doc else { return Some(fail(errors.join("\n"))) };
    let id = a.get("nodeId").and_then(Value::as_str).unwrap_or_default();
    Some(match react_code(doc, id) {
        Ok(code) => ok(code),
        Err(e) => fail(e),
    })
}
