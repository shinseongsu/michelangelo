//! Operations the editor calls, grouped by the part of the design they work on.

use serde_json::Value;

mod components;
mod layers;
mod lottie;
mod motion;
mod notes;
mod report;
mod review;
mod text_check;
mod tokens;
pub(crate) mod tree;

/// Runs `op` on `args`.
pub fn run(op: &str, args: &Value) -> Result<Value, String> {
    for run in [review::run, notes::run, tokens::run, components::run, motion::run, layers::run, text_check::run, report::run, lottie::run] {
        if let Some(out) = run(op, args) {
            return out;
        }
    }
    Err(format!("알 수 없는 작업입니다: {op}"))
}

/// A string argument.
pub(crate) fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key).and_then(Value::as_str).ok_or_else(|| format!("{key}가 없습니다"))
}

/// An argument that must be there (any JSON).
pub(crate) fn arg<'a>(args: &'a Value, key: &str) -> Result<&'a Value, String> {
    args.get(key).ok_or_else(|| format!("{key}가 없습니다"))
}
