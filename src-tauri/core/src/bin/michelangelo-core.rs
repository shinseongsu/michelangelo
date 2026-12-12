//! The core as a command line tool, for the editor's browser dev server (`npm run dev`), which runs
//! in Node and has no Tauri commands. Input is read from stdin and the result written to stdout:
//!
//! - `parse`: a design file → `{"doc": …}` or `{"errors": […]}`
//! - `save`: the editor's document → `{"text": "<formatted file>"}` or `{"errors": […]}`
//! - `export-html [start page]`: a document → the site's HTML

use std::io::{Read, Write};

use michelangelo_core::{export_html, js, parse_doc};
use serde_json::json;

fn run(command: &str, start: Option<&str>, input: &str) -> Result<String, String> {
    Ok(match command {
        "parse" => {
            let parsed = parse_doc(input);
            js::stringify(&parsed.doc.map(|doc| json!({ "doc": doc })).unwrap_or_else(|| json!({ "errors": parsed.errors })), 0)
        }
        "save" => {
            let parsed = parse_doc(input);
            js::stringify(&parsed.doc.map(|doc| json!({ "text": js::file_text(&doc) })).unwrap_or_else(|| json!({ "errors": parsed.errors })), 0)
        }
        "export-html" => export_html(&michelangelo_core::validate::parse_json(input)?, start),
        other => return Err(format!("unknown command {other:?}: use parse, save, or export-html")),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut input = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("{e}");
        std::process::exit(1);
    }
    let command = args.first().cloned().unwrap_or_default();
    let start = args.get(1).cloned();
    // Deeply nested designs recurse deeply.
    let worker = std::thread::Builder::new().stack_size(256 * 1024 * 1024).spawn(move || run(&command, start.as_deref(), &input));
    match worker.map(|w| w.join()) {
        Ok(Ok(Ok(out))) => {
            let _ = std::io::stdout().write_all(out.as_bytes());
        }
        Ok(Ok(Err(e))) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
        _ => {
            eprintln!("internal error");
            std::process::exit(3);
        }
    }
}
