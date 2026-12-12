//! Rule settings on a layer: `"lint": { "token-color": "off" }` turns a rule off (or sets another
//! severity) for that layer and everything inside it, like an inline ESLint comment. A setting on a
//! layer inside a main component holds for every instance of it; one on an instance holds for that
//! instance only. The innermost setting wins.
//!
//! The same `lint` object holds the 문구 점검 settings (`max-lines`, …), which the editor reads; the
//! two sets of rule names do not overlap.

use std::collections::HashMap;

use serde_json::{Map, Value};

use super::config::RULES;
use super::{Finding, Severity};
use crate::resolve::SEP;

/// Rule names of the editor's 문구 점검, which also live in `lint`.
pub const TEXT_RULES: [&str; 6] = ["max-lines", "no-clip", "no-overflow", "no-escape", "min-font-size", "max-length"];

/// A severity from a layer setting: `"off"` … `"error"`, or `[severity, value]`.
fn parse(v: &Value) -> Option<Severity> {
    let s = match v {
        Value::Array(pair) => pair.first()?.as_str()?,
        other => other.as_str()?,
    };
    [Severity::Off, Severity::Info, Severity::Warn, Severity::Error].into_iter().find(|x| x.as_str() == s)
}

/// Every layer by id with its parent's id, main components included (the first of an id wins).
struct Tree<'a> {
    node: HashMap<&'a str, &'a Map<String, Value>>,
    parent: HashMap<&'a str, &'a str>,
}

fn tree(doc: &Value) -> Tree<'_> {
    fn walk<'a>(list: &'a [Value], parent: Option<&'a str>, out: &mut Tree<'a>) {
        for n in list {
            let Some(map) = n.as_object() else { continue };
            let Some(id) = map.get("id").and_then(Value::as_str) else { continue };
            if out.node.contains_key(id) {
                continue;
            }
            out.node.insert(id, map);
            if let Some(p) = parent {
                out.parent.insert(id, p);
            }
            if let Some(children) = map.get("children").and_then(Value::as_array) {
                walk(children, Some(id), out);
            }
        }
    }
    let mut out = Tree { node: HashMap::new(), parent: HashMap::new() };
    walk(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), None, &mut out);
    out
}

/// Whether any layer has a `lint` setting for one of the check rules; most documents have none.
fn any_setting(doc: &Value) -> bool {
    fn walk(list: &[Value]) -> bool {
        list.iter().any(|n| {
            n.get("lint").and_then(Value::as_object).is_some_and(|l| l.keys().any(|k| RULES.iter().any(|r| r.id == k)))
                || n.get("children").and_then(Value::as_array).is_some_and(|c| walk(c))
        })
    }
    walk(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]))
}

impl Tree<'_> {
    /// The setting for `rule` on the layer the canvas names `id`: the innermost layer first, then
    /// its parents, then the instance it is in, and so on outward.
    fn setting(&self, id: &str, rule: &str) -> Option<Severity> {
        for part in id.split(SEP).collect::<Vec<_>>().into_iter().rev() {
            let mut at = Some(part);
            let mut steps = 0;
            while let Some(layer) = at {
                if let Some(s) = self.node.get(layer).and_then(|n| n.get("lint")).and_then(|l| l.get(rule)).and_then(parse) {
                    return Some(s);
                }
                at = self.parent.get(layer).copied();
                steps += 1;
                if steps > 10_000 {
                    break;
                }
            }
        }
        None
    }
}

/// Applies layer settings: drops findings a layer turned off and gives the others the layer's
/// severity (a close-value hint stays a hint). Returns how many were turned off.
pub fn apply(doc: &Value, findings: &mut Vec<Finding>, default: impl Fn(&str) -> Severity) -> usize {
    if !any_setting(doc) {
        return 0;
    }
    let tree = tree(doc);
    let before = findings.len();
    findings.retain_mut(|f| match tree.setting(&f.node_id, f.rule) {
        None => true,
        Some(Severity::Off) => false,
        Some(s) => {
            // A finding the check already lowered to a hint (a close token) keeps that level.
            if !(f.severity == Severity::Info && default(f.rule) != Severity::Info) {
                f.severity = s;
            }
            true
        }
    });
    before - findings.len()
}

/// Warnings for `lint` settings `validate` can see: not an object, or a rule or setting it does not know.
pub fn lint_warnings(doc: &Value) -> Vec<String> {
    fn walk(list: &[Value], at: &str, out: &mut Vec<String>) {
        for (i, n) in list.iter().enumerate() {
            let here = format!("{at}[{i}]");
            if let Some(lint) = n.get("lint") {
                match lint.as_object() {
                    None => out.push(format!("{here}.lint: 객체여야 합니다 (예: {{ \"token-color\": \"off\" }})")),
                    Some(map) => {
                        for (k, v) in map {
                            if TEXT_RULES.contains(&k.as_str()) {
                                continue;
                            }
                            if !RULES.iter().any(|r| r.id == k) {
                                out.push(format!("{here}.lint.{k}: 알 수 없는 규칙이라 무시합니다"));
                            } else if parse(v).is_none() {
                                out.push(format!("{here}.lint.{k}: \"off\", \"info\", \"warn\", \"error\" 중 하나여야 합니다"));
                            }
                        }
                    }
                }
            }
            if let Some(children) = n.get("children").and_then(Value::as_array) {
                walk(children, &format!("{here}.children"), out);
            }
        }
    }
    let mut out = Vec::new();
    walk(doc.get("nodes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]), "nodes", &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::walk::Loc;
    use serde_json::json;

    fn finding(rule: &'static str, id: &str, severity: Severity) -> Finding {
        Finding::new(rule, severity, id, "", Loc::default(), String::new())
    }

    #[test]
    fn innermost_setting_wins() {
        let doc = json!({ "nodes": [
            { "id": "home", "type": "frame", "lint": { "token-color": "off" }, "children": [
                { "id": "card", "type": "frame", "lint": { "token-color": "error" }, "children": [{ "id": "title", "type": "text" }] },
                { "id": "note", "type": "text" },
                { "id": "cta", "type": "instance", "componentId": "btn" }
            ] },
            { "id": "btn", "type": "frame", "component": true, "children": [{ "id": "btn-label", "type": "text", "lint": { "contrast": "off" } }] }
        ] });
        let mut list = vec![
            finding("token-color", "note", Severity::Warn),
            finding("token-color", "title", Severity::Warn),
            finding("token-color", "title", Severity::Info),
            finding("contrast", "cta::btn-label", Severity::Error),
            finding("contrast", "btn-label", Severity::Error),
            finding("token-color", "cta::btn-label", Severity::Warn),
            finding("image-alt", "note", Severity::Warn),
        ];
        let off = apply(&doc, &mut list, |_| Severity::Warn);
        assert_eq!(off, 4);
        let left: Vec<(&str, &str, Severity)> = list.iter().map(|f| (f.rule, f.node_id.as_str(), f.severity)).collect();
        assert_eq!(left, [("token-color", "title", Severity::Error), ("token-color", "title", Severity::Info), ("image-alt", "note", Severity::Warn)]);
    }

    #[test]
    fn warns_about_unknown_settings() {
        let doc = json!({ "nodes": [{ "id": "a", "lint": { "max-lines": 2, "token-colour": "off", "contrast": "quiet" }, "children": [{ "id": "b", "lint": "off" }] }] });
        assert_eq!(
            lint_warnings(&doc),
            [
                "nodes[0].lint.token-colour: 알 수 없는 규칙이라 무시합니다",
                "nodes[0].lint.contrast: \"off\", \"info\", \"warn\", \"error\" 중 하나여야 합니다",
                "nodes[0].children[0].lint: 객체여야 합니다 (예: { \"token-color\": \"off\" })"
            ]
        );
    }
}
