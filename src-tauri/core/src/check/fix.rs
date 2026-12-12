//! Fixes a check suggests, and applying them to a copy of the document. Each fix says where (a JSON
//! Pointer) and what: set a value, replace text inside a string, or drop an ending. A fix whose
//! target no longer looks as the check saw it is skipped, so a stale list never overwrites an edit.

use serde_json::{json, Map, Value};

use super::walk::{Loc, Seg};

#[derive(Debug, Clone, PartialEq)]
pub enum FixOp {
    /// Sets the value, creating objects on the way (for a binding in `style` next to a `layout` number).
    Set(Value),
    /// Replaces `find` in the string. `word` needs a CSS word boundary on both sides; `all` replaces every one.
    Replace { find: String, with: String, word: bool, all: bool },
    /// Removes this ending from the string.
    StripSuffix(String),
    /// Turns runs of spaces between two letters into one space.
    CollapseSpaces,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fix {
    pub loc: Loc,
    pub op: FixOp,
}

impl Fix {
    pub fn set(loc: Loc, value: Value) -> Fix {
        Fix { loc, op: FixOp::Set(value) }
    }

    pub fn replace(loc: Loc, find: &str, with: &str, word: bool, all: bool) -> Fix {
        Fix { loc, op: FixOp::Replace { find: find.into(), with: with.into(), word, all } }
    }

    pub fn to_json(&self) -> Value {
        let pointer = self.loc.pointer();
        match &self.op {
            FixOp::Set(v) => json!({ "pointer": pointer, "set": v }),
            FixOp::Replace { find, with, all, .. } => json!({ "pointer": pointer, "replace": find, "with": with, "all": all }),
            FixOp::StripSuffix(s) => json!({ "pointer": pointer, "removeEnd": s }),
            FixOp::CollapseSpaces => json!({ "pointer": pointer, "collapseSpaces": true }),
        }
    }
}

fn boundary(c: Option<char>) -> bool {
    c.is_none_or(|c| !(c.is_ascii_alphanumeric() || matches!(c, '#' | '.' | '-' | '_' | '%')))
}

/// Byte offset of the first `find` at or after `from`, honoring CSS word boundaries when asked.
fn find_at(s: &str, find: &str, from: usize, word: bool) -> Option<usize> {
    let mut start = from;
    while let Some(i) = s.get(start..)?.find(find).map(|i| i + start) {
        let end = i + find.len();
        if !word || (boundary(s[..i].chars().next_back()) && boundary(s[end..].chars().next())) {
            return Some(i);
        }
        start = i + s[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// The string after the edit, or `None` when the edit no longer applies.
pub fn edit_text(s: &str, op: &FixOp) -> Option<String> {
    match op {
        FixOp::Set(_) => None,
        FixOp::Replace { find, with, word, all } => {
            let mut out = s.to_string();
            let mut at = find_at(&out, find, 0, *word)?;
            loop {
                out.replace_range(at..at + find.len(), with);
                let next = at + with.len();
                match (*all, find_at(&out, find, next, *word)) {
                    (true, Some(i)) => at = i,
                    _ => break,
                }
            }
            // Runs of spaces shrink one at a time; keep going until none is left.
            if *all && find.trim().is_empty() && with.len() < find.len() {
                while out.contains(find.as_str()) {
                    out = out.replace(find.as_str(), with);
                }
            }
            Some(out)
        }
        FixOp::StripSuffix(end) => s.trim_end().strip_suffix(end.as_str()).map(|t| t.to_string()),
        FixOp::CollapseSpaces => {
            let chars: Vec<char> = s.chars().collect();
            let mut out = String::new();
            let mut i = 0;
            while i < chars.len() {
                out.push(chars[i]);
                if chars[i].is_alphabetic() {
                    let run = chars[i + 1..].iter().take_while(|c| **c == ' ').count();
                    if run > 1 && chars.get(i + 1 + run).is_some_and(|c| c.is_alphabetic()) {
                        out.push(' ');
                        i += run;
                    }
                }
                i += 1;
            }
            (out != s).then_some(out)
        }
    }
}

fn step<'a>(value: &'a mut Value, seg: &Seg, create: bool) -> Option<&'a mut Value> {
    match (value, seg) {
        (Value::Array(list), Seg::Index(i)) => list.get_mut(*i),
        (Value::Array(list), Seg::Key(k)) => list.get_mut(k.parse::<usize>().ok()?),
        (Value::Object(map), Seg::Key(k)) => {
            if create && !map.contains_key(k) {
                map.insert(k.clone(), Value::Object(Map::new()));
            }
            map.get_mut(k)
        }
        (Value::Object(map), Seg::Index(i)) => map.get_mut(&i.to_string()),
        _ => None,
    }
}

/// One applied (or skipped) fix: where, what it was, and what it became.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub path: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
    /// Why it was skipped, when it was.
    pub skipped: Option<String>,
}

/// Applies the fixes to `doc` in order. Fixes that no longer apply are listed as skipped.
pub fn apply_fixes(doc: &mut Value, fixes: &[&Fix]) -> Vec<Applied> {
    fixes
        .iter()
        .map(|fix| {
            let path = fix.loc.dotted();
            let skip = |why: &str| Applied { path: path.clone(), before: None, after: None, skipped: Some(why.to_string()) };
            let Some((last, parents)) = fix.loc.0.split_last() else { return skip("위치가 없습니다") };
            let create = matches!(fix.op, FixOp::Set(_));
            let mut target = &mut *doc;
            for seg in parents {
                match step(target, seg, create) {
                    Some(next) => target = next,
                    None => return skip("값이 있던 곳이 바뀌었습니다"),
                }
            }
            // A whole layer in a list (a copied layer becoming an instance) is replaced in place.
            if let (Seg::Index(i), FixOp::Set(v), Some(list)) = (last, &fix.op, target.as_array_mut()) {
                let Some(slot) = list.get_mut(*i) else { return skip("값이 있던 곳이 바뀌었습니다") };
                let before = std::mem::replace(slot, v.clone());
                return Applied { path, before: Some(before), after: Some(v.clone()), skipped: None };
            }
            let Some(parent) = target.as_object_mut() else { return skip("값이 있던 곳이 바뀌었습니다") };
            let Seg::Key(key) = last else { return skip("위치가 올바르지 않습니다") };
            let before = parent.get(key).cloned();
            let after = match &fix.op {
                FixOp::Set(v) => v.clone(),
                op => match before.as_ref().and_then(Value::as_str).and_then(|s| edit_text(s, op)) {
                    Some(s) => Value::String(s),
                    None => return skip("값이 바뀌어 건너뛰었습니다"),
                },
            };
            parent.insert(key.clone(), after.clone());
            Applied { path, before, after: Some(after), skipped: None }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_strings_and_sets_values() {
        let r = |s: &str, f: &str, w: &str, word: bool, all: bool| edit_text(s, &FixOp::Replace { find: f.into(), with: w.into(), word, all });
        assert_eq!(r("18px 8px", "8px", "var(--token-s)", true, false).as_deref(), Some("18px var(--token-s)"));
        assert_eq!(r("#fff #ffffff", "#fff", "var(--token-w)", true, true).as_deref(), Some("var(--token-w) #ffffff"));
        assert_eq!(r("a   b  c", "  ", " ", false, true).as_deref(), Some("a b c"));
        assert_eq!(r("abc", "x", "y", false, false), None);
        assert_eq!(edit_text("제목.", &FixOp::StripSuffix(".".into())).as_deref(), Some("제목"));
        assert_eq!(edit_text("확인  해요   다음  →  b1", &FixOp::CollapseSpaces).as_deref(), Some("확인 해요 다음  →  b1"));
        assert_eq!(edit_text("a  →", &FixOp::CollapseSpaces), None);

        let mut doc = serde_json::json!({ "nodes": [{ "id": "a", "layout": { "gap": 8 }, "style": { "border": "1px solid #ddd" } }] });
        let at = Loc::default().key("nodes").index(0);
        let fixes = [
            Fix::set(at.key("style").key("gap"), serde_json::json!("var(--token-s)")),
            Fix::replace(at.key("style").key("border"), "#ddd", "var(--token-line)", true, false),
            Fix::replace(at.key("style").key("border"), "#ddd", "x", true, false),
            Fix::set(Loc::default().key("nodes").index(5).key("x"), serde_json::json!(1)),
        ];
        let applied = apply_fixes(&mut doc, &fixes.iter().collect::<Vec<_>>());
        assert_eq!(doc["nodes"][0]["style"], serde_json::json!({ "border": "1px solid var(--token-line)", "gap": "var(--token-s)" }));
        assert_eq!(applied.iter().map(|a| a.skipped.is_some()).collect::<Vec<_>>(), [false, false, true, true]);
    }
}
