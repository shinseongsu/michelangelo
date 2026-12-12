//! The design file format of Michelangelo, shared by the editor (through Tauri commands) and the
//! MCP server: reading and validating `design/page.json`, resolving components and breakpoints,
//! layout and design-value CSS, and the exported HTML site.
//!
//! The functions work on `serde_json::Value` so that a file keeps every field this version does not
//! know, and so that messages and output follow the editor's earlier TypeScript exactly (see `js`).

pub mod components;
pub mod css;
pub mod doc;
pub mod export;
pub mod js;
pub mod layout;
pub mod media;
pub mod model;
pub mod motion;
pub mod resolve;
pub mod tokens;
pub mod tools;
pub mod validate;

pub use export::export_html;
pub use validate::{doc_warnings, parse_doc, Parsed};

/// Problems found by a check: errors make the file invalid, warnings do not.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Issues {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}
