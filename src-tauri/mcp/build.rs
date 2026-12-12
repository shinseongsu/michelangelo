//! Bundles the pure-JS tool core (mcp/core-entry.ts → parseDoc, tree helpers, exportHtml, runTool)
//! with esbuild, so the editor's own validation and export code runs inside this binary.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..").canonicalize().unwrap();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("core.js");
    for path in ["src", "mcp/core.ts", "mcp/core-entry.ts", "AGENTS.md", "CLAUDE.md", "design/page.json"] {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
    }
    let esbuild = root.join("node_modules/esbuild/bin/esbuild");
    // npm installs esbuild's native binary at this path (a JS shim on platforms without one).
    let mut cmd = if std::fs::read(&esbuild).map(|b| b.starts_with(b"#!")).unwrap_or(false) {
        let mut c = Command::new("node");
        c.arg(&esbuild);
        c
    } else {
        Command::new(&esbuild)
    };
    let status = cmd
        .arg(root.join("mcp/core-entry.ts"))
        .args(["--bundle", "--format=iife", "--target=es2020", "--log-level=warning"])
        .arg(format!("--outfile={}", out.display()))
        .status()
        .expect("esbuild is needed to bundle the JS core (run `npm install` first)");
    assert!(status.success(), "esbuild failed to bundle mcp/core-entry.ts");
}
