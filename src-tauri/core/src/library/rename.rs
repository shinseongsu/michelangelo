//! Renaming a token: its id (and name, if given) and every `var(--token-<id>)` in the document,
//! so nothing points at the old name. Returns the list of changes, so a caller can show it first.

use serde_json::{json, Value};

use super::usages::uses_token;

pub struct Renamed {
    pub doc: Value,
    /// (path, before, after) for every string that changed.
    pub changes: Vec<(String, Value, Value)>,
}

impl Renamed {
    pub fn changes_json(&self) -> Value {
        Value::Array(self.changes.iter().map(|(p, b, a)| json!({ "path": p, "before": b, "after": a })).collect())
    }
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Replaces `var(--token-<from>` with `var(--token-<to>` where the name ends there.
fn rewrite(s: &str, from: &str, to: &str) -> String {
    let needle = format!("var(--token-{from}");
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(&needle) {
        let after = &rest[i + needle.len()..];
        out.push_str(&rest[..i]);
        if after.starts_with(')') || after.trim_start().starts_with(',') {
            out.push_str(&format!("var(--token-{to}"));
        } else {
            out.push_str(&needle);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn walk(v: &mut Value, at: &str, from: &str, to: &str, out: &mut Vec<(String, Value, Value)>) {
    match v {
        Value::String(s) if !s.starts_with("data:") && uses_token(s, from) => {
            let next = rewrite(s, from, to);
            out.push((at.to_string(), json!(s.clone()), json!(next.clone())));
            *s = next;
        }
        Value::Array(items) => items.iter_mut().enumerate().for_each(|(i, x)| walk(x, &format!("{at}[{i}]"), from, to, out)),
        Value::Object(map) => map.iter_mut().for_each(|(k, x)| walk(x, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") }, from, to, out)),
        _ => {}
    }
}

/// Renames token `from` to `to` in a copy of the document. `name` also changes its display name.
pub fn rename_token(doc: &Value, from: &str, to: &str, name: Option<&str>) -> Result<Renamed, String> {
    let from = from.trim();
    let to = to.trim();
    if !valid_id(to) {
        return Err(format!("새 id \"{to}\"는 영문·숫자·_·-로만 써야 합니다"));
    }
    let tokens = doc.get("tokens").and_then(Value::as_array).ok_or("문서에 토큰이 없습니다")?;
    let Some(index) = tokens.iter().position(|t| t.get("id").is_some_and(|x| x == from)) else {
        return Err(format!("토큰 \"{from}\"을 찾을 수 없습니다"));
    };
    if from != to && tokens.iter().any(|t| t.get("id").is_some_and(|x| x == to)) {
        return Err(format!("토큰 \"{to}\"이 이미 있습니다. 다른 id를 쓰세요"));
    }
    let mut next = doc.clone();
    let mut changes = Vec::new();
    {
        let t = next["tokens"][index].as_object_mut().ok_or("토큰이 객체가 아닙니다")?;
        if from != to {
            changes.push((format!("tokens[{index}].id"), json!(from), json!(to)));
            t.insert("id".into(), json!(to));
        }
        if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty() && t.get("name").and_then(Value::as_str) != Some(n)) {
            changes.push((format!("tokens[{index}].name"), t.get("name").cloned().unwrap_or(Value::Null), json!(n)));
            t.insert("name".into(), json!(n));
        }
    }
    if from != to {
        if let Some(map) = next.as_object_mut() {
            for (k, v) in map.iter_mut() {
                walk(v, k, from, to, &mut changes);
            }
        }
    }
    if changes.is_empty() {
        return Err("바뀌는 것이 없습니다".into());
    }
    Ok(Renamed { doc: next, changes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_the_token_and_every_reference() {
        let doc = json!({ "version": 2, "tokens": [{ "id": "brand", "name": "Brand", "kind": "color", "value": "#33f" }, { "id": "brand-2", "name": "B2", "kind": "color", "value": "var(--token-brand)" }],
            "nodes": [{ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 1, "height": 1, "style": { "background": "var(--token-brand)", "border": "1px solid var(--token-brand-2)", "boxShadow": "0 0 2px var(--token-brand, #000)" } }] });
        let r = rename_token(&doc, "brand", "primary", Some("Primary")).unwrap();
        assert_eq!(r.doc["tokens"][0]["id"], json!("primary"));
        assert_eq!(r.doc["tokens"][0]["name"], json!("Primary"));
        assert_eq!(r.doc["tokens"][1]["value"], json!("var(--token-primary)"));
        assert_eq!(r.doc["nodes"][0]["style"]["background"], json!("var(--token-primary)"));
        assert_eq!(r.doc["nodes"][0]["style"]["border"], json!("1px solid var(--token-brand-2)"));
        assert_eq!(r.doc["nodes"][0]["style"]["boxShadow"], json!("0 0 2px var(--token-primary, #000)"));
        assert_eq!(r.changes.len(), 5);
        assert_eq!(r.changes[2].0, "tokens[1].value");
        assert!(rename_token(&doc, "brand", "brand-2", None).is_err());
        assert!(rename_token(&doc, "brand", "a b", None).is_err());
        assert!(rename_token(&doc, "nope", "x", None).is_err());
    }
}
