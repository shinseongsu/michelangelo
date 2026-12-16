//! The design file format of Michelangelo, shared by the editor and the MCP server: reading and
//! validating `design/page.json`, resolving components and breakpoints, layout and design-value CSS,
//! the exported HTML site, and the MCP tools.
//!
//! # Where the code lives
//!
//! - This crate is the single source for the format's rules. The desktop app (`src-tauri/src`) calls it
//!   for loading, saving, external edits, the preview, and HTML export; the MCP server
//!   (`src-tauri/mcp`) runs its tools from [`tools`]; the browser dev server (`server/designSync.ts`)
//!   runs the `michelangelo-core` command line tool in `src/bin`.
//! - The editor (`src/`, TypeScript and React) keeps only what the canvas needs on every frame while
//!   you edit, because a Tauri call is asynchronous and would copy the whole document each time:
//!   layer CSS (`render.ts` `nodeCss`, `layout.ts`), component and breakpoint views (`resolve.ts`,
//!   `components.ts`, which also hold the editing operations), token variables (`tokens.ts`), motion
//!   curves for the canvas and Lottie export (`motion.ts`, `lottie.ts`), and 문구 점검 (`textCheck.ts`),
//!   which measures the rendered canvas under larger fonts and longer copy. Those copies follow the
//!   same rules as [`css`], [`layout`], [`resolve`], and [`tokens`]; `test/*.test.ts` pins them.
//! - [`check`] holds the 점검 rules: design values written by hand, accessibility, and writing. The
//!   MCP tools `check_design`, `check_accessibility`, `check_writing`, and `fix_issues` and the
//!   editor's 점검 panel (Tauri commands `design_check` and `design_fix`) both run it, with the
//!   project's `design/check-rules.json`. Only 문구 점검, which measures the rendered canvas, stays in
//!   TypeScript; the panel shows its large-text results next to the accessibility check.
//!   A layer's `lint` turns rules off for itself ([`check::layer`]); [`check::detached`] finds layers
//!   copied from a component. The exported site is checked with axe-core in the app's window, not
//!   here: axe-core needs a browser, so the MCP tool `check_site` asks the open app (through
//!   [`tools::Host`] and `michelangelo-shared`'s `site_check` files).
//! - [`library`] holds the design system as a whole: review notes (`notes`), where tokens and
//!   components are used and what nothing uses, renaming a token with its references, and frames made
//!   from the design system (token palette, component spec sheet; top-level frames with `generated`,
//!   which are not site pages and which checks leave out), plus the component spec as JSON and
//!   Markdown. The MCP tools in [`library::tools`] and the editor's 메모 and 디자인 시스템 panels
//!   (Tauri command `design_library`) both run it. The editor adds, closes, and reopens notes itself
//!   (`src/notes.ts`), because sending a large document for a one-line change would be slow; the
//!   result is the same shape, and `validate` checks it.
//! - [`modes`] holds token collections and modes (the light/dark theme is the `color` collection);
//!   [`library::token_modes`] the MCP tools that edit them. [`review`] compares versions of the
//!   design (the version files live in `design/.history`, kept by `michelangelo-shared`) and marks
//!   reviewed frames; [`code`] connects main components to code components and writes React.
//! - [`guide`] returns one section of the guide or the project's guidelines (`get_guide({ section })`).
//!   [`library::report`] sums up the design system, and [`library::external`] reads other design files
//!   the host found in a folder a person named (the host keeps to that folder).
//!
//! # Same results as before
//!
//! The functions work on `serde_json::Value` so that a file keeps every field this version does not
//! know, and so that messages and output follow the editor's earlier TypeScript exactly (see [`js`]:
//! number formatting, `toFixed`, key order, `JSON.stringify`). [`model`] has typed structs for code
//! that wants fields by name. `tests/golden` holds small synthetic documents with the results the
//! TypeScript produced; the tests check that this crate gives the same text.
//!
//! Known differences from the TypeScript: JSON syntax errors are worded by the parser
//! (`JSON 파싱 실패: …`); where the TypeScript stopped with a type error (for example `children` or
//! `src` of the wrong type) the single error now names the field; text, names, and ids that are not
//! strings are written as text in the export instead of stopping it; and a version 1 file without a
//! background no longer exports `background:undefined`.

pub mod check;
pub mod clock;
pub mod code;
pub mod components;
pub mod css;
pub mod doc;
pub mod export;
pub mod guide;
pub mod js;
pub mod layout;
pub mod library;
pub mod media;
pub mod model;
pub mod modes;
pub mod motion;
pub mod resolve;
pub mod review;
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
