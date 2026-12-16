//! The Rust core for the editor: the same rules the app and the MCP server use, called in the page.
//!
//! One entry point, `call(op, args)`, takes JSON and gives JSON back (`{"ok": …}` or `{"error": "…"}`), so the
//! glue stays small and every operation lives here in Rust. The editor sends only the part of the document an
//! operation reads (for example the tokens and collections), never the whole file when it can help it.

use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

mod ops;

/// Core version, to check the module loaded.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Runs one operation of the core on JSON arguments.
#[wasm_bindgen]
pub fn call(op: &str, args: &str) -> String {
    let out = michelangelo_core::validate::parse_json(args).and_then(|args| ops::run(op, &args));
    let payload = match out {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": e }),
    };
    michelangelo_core::js::stringify(&payload, 0)
}

/// Runs an operation directly (tests and other Rust callers).
pub fn run(op: &str, args: &Value) -> Result<Value, String> {
    ops::run(op, args)
}
