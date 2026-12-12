//! The core as a command line tool, for the editor's browser dev server (`npm run dev`), which runs
//! in Node and has no Tauri commands. Input is read from stdin and the result written to stdout:
//!
//! - `parse`: a design file → `{"doc": …}` or `{"errors": […]}`
//! - `save`: the editor's document → `{"text": "<formatted file>"}` or `{"errors": […]}`
//! - `export-html [start page]`: a document → the site's HTML
//! - `check [rules file]`: `{"doc", "kinds", "page"?}` → a report per kind (see `check::run_checks`)
//! - `fix [rules file]`: `{"doc", "kinds", "keys"?}` → `{"doc", "applied"}` (see `check::fix_doc`)
//! - `library`: `{"doc", "op", …}` → the answer of `library::run` (usages, unused, rename_token, palette, spec, …)

use std::io::{Read, Write};

use michelangelo_core::check::{self, Kind};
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
        "check" | "fix" => {
            let request = michelangelo_core::validate::parse_json(input)?;
            let rules = match start {
                Some(path) => std::fs::read_to_string(path).ok(),
                None => None,
            };
            let kinds: Vec<Kind> = match request.get("kinds").and_then(|k| k.as_array()) {
                Some(list) => list.iter().filter_map(|k| k.as_str()).filter_map(Kind::parse).collect(),
                None => Kind::ALL.to_vec(),
            };
            let doc = &request["doc"];
            let out = if command == "check" {
                check::run_checks(doc, &kinds, rules.as_deref(), request.get("page").and_then(|p| p.as_str()), None)
            } else {
                let keys: Option<Vec<String>> =
                    request.get("keys").and_then(|k| k.as_array()).map(|l| l.iter().filter_map(|k| k.as_str().map(String::from)).collect());
                check::fix_doc(doc, &kinds, rules.as_deref(), keys.as_deref())
            };
            js::stringify(&out, 0)
        }
        "library" => {
            let request = michelangelo_core::validate::parse_json(input)?;
            let op = request.get("op").and_then(|o| o.as_str()).unwrap_or_default();
            js::stringify(&michelangelo_core::library::run(&request["doc"], op, &request)?, 0)
        }
        other => return Err(format!("unknown command {other:?}: use parse, save, export-html, check, fix, or library")),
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
