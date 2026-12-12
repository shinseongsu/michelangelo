//! Where other design files use this design's token or component: design files in folders a person
//! names (other projects on the same computer, which may have copied or shared the design system).
//! A token matches by id; a component by id, else by name. Each file says whether it defines the
//! token or component, whether the value (or the component's structure) is the same as here, and
//! where it is used, as [`super::usages::find`] gives it.
//!
//! This module only reads texts it is given. Finding the files, inside the named folder only and
//! without following symbolic links, is the host's job (`michelangelo-shared`'s `designs`).

use serde_json::{json, Map, Value};

use super::usages::{find, Query};
use crate::check::walk::layer_index;
use crate::js;
use crate::validate::parse_doc;

/// One design file the host read: its path as shown, and its text (or why it could not be read).
pub struct Design {
    pub file: String,
    pub text: Result<String, String>,
}

fn token<'a>(doc: &'a Value, id: &str) -> Option<&'a Value> {
    doc.get("tokens").and_then(Value::as_array)?.iter().find(|t| t.get("id").is_some_and(|x| x == id))
}

fn shown(t: &Value) -> Value {
    let empty = Map::new();
    let map = t.as_object().unwrap_or(&empty);
    crate::modes::value_with(map, &std::collections::HashMap::new()).cloned().unwrap_or(Value::Null)
}

/// A main component by id, else by name: `(id, how it matched)`.
fn component<'a>(doc: &'a Value, id: &str, name: &str) -> Option<(&'a str, &'static str)> {
    let index = layer_index(doc);
    if let Some((k, _)) = index.get_key_value(id).filter(|(_, m)| js::truthy(m.get("component"))) {
        return Some((k, "id"));
    }
    let lower = name.trim().to_lowercase();
    let mut found: Vec<&str> = index
        .iter()
        .filter(|(_, m)| {
            js::truthy(m.get("component")) && !lower.is_empty() && m.get("name").and_then(Value::as_str).is_some_and(|n| n.trim().to_lowercase() == lower)
        })
        .map(|(k, _)| *k)
        .collect();
    found.sort_unstable();
    found.first().map(|k| (*k, "name"))
}

/// The structure of a main: layer types in order, for "same component?" without comparing copy.
fn structure(node: &Value) -> String {
    let kind = js::string(node.get("type"));
    let kids: Vec<String> = node.get("children").and_then(Value::as_array).into_iter().flatten().map(structure).collect();
    if kids.is_empty() {
        kind
    } else {
        format!("{kind}({})", kids.join(","))
    }
}

/// `query` is `{ token }` or `{ component }` (an id in this design); `limit` caps the uses listed per file.
pub fn external_usages(ours: &Value, query: &Query, designs: &[Design], limit: usize) -> Result<Value, String> {
    let mut files = Vec::new();
    let (what, ours_value) = match query {
        Query::Token(id) => {
            let t = token(ours, id).ok_or_else(|| format!("이 디자인에 토큰 \"{id}\"이 없습니다"))?;
            (json!({ "token": id }), shown(t))
        }
        Query::Component { id, .. } => {
            let index = layer_index(ours);
            let main =
                index.get(id.as_str()).filter(|m| js::truthy(m.get("component"))).ok_or_else(|| format!("이 디자인에 메인 컴포넌트 \"{id}\"이 없습니다"))?;
            (json!({ "component": id, "name": main.get("name") }), json!(structure(&Value::Object((*main).clone()))))
        }
    };
    for d in designs {
        let text = match &d.text {
            Ok(t) => t,
            Err(e) => {
                files.push(json!({ "file": d.file, "error": e }));
                continue;
            }
        };
        let parsed = parse_doc(text);
        let Some(theirs) = parsed.doc else {
            files.push(json!({ "file": d.file, "error": format!("디자인 파일이 올바르지 않습니다: {}", parsed.errors.first().cloned().unwrap_or_default()) }));
            continue;
        };
        let mut o = json!({ "file": d.file });
        let theirs_query = match query {
            Query::Token(id) => {
                match token(&theirs, id) {
                    Some(t) => {
                        o["defined"] = json!(true);
                        o["value"] = shown(t);
                        o["sameValue"] = json!(shown(t) == ours_value);
                    }
                    None => o["defined"] = json!(false),
                }
                Some(Query::Token(id.clone()))
            }
            Query::Component { id, .. } => {
                let name = js::string(what.get("name"));
                match component(&theirs, id, &name) {
                    Some((found, by)) => {
                        o["defined"] = json!(true);
                        o["component"] = json!(found);
                        o["matchedBy"] = json!(by);
                        let node = layer_index(&theirs).get(found).map(|m| Value::Object((*m).clone())).unwrap_or(Value::Null);
                        o["sameStructure"] = json!(json!(structure(&node)) == ours_value);
                        Some(Query::Component { id: found.to_string(), variant: None, values: None, partial: false })
                    }
                    None => {
                        o["defined"] = json!(false);
                        None
                    }
                }
            }
        };
        let used = match theirs_query {
            Some(q) => find(&theirs, &q, Some(limit)).unwrap_or_else(|_| json!({ "count": 0, "usages": [] })),
            None => json!({ "count": 0, "usages": [] }),
        };
        o["count"] = used["count"].clone();
        o["byPage"] = used.get("byPage").cloned().unwrap_or(json!([]));
        o["usages"] = used["usages"].clone();
        if let Some(t) = used.get("truncated") {
            o["truncated"] = t.clone();
        }
        files.push(o);
    }
    let using = files.iter().filter(|f| f["count"].as_u64().unwrap_or(0) > 0).count();
    let mut out = what;
    if let Query::Token(_) = query {
        out["value"] = ours_value;
    }
    out["searched"] = json!(designs.len());
    out["filesUsingIt"] = json!(using);
    out["files"] = Value::Array(files);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(file: &str, v: Value) -> Design {
        Design { file: file.into(), text: Ok(v.to_string()) }
    }

    #[test]
    fn finds_tokens_and_components_in_other_files() {
        let ours = json!({ "version": 2, "tokens": [{ "id": "brand", "name": "Brand", "kind": "color", "value": "#3355ff" }], "nodes": [
            { "id": "btn", "type": "frame", "component": true, "name": "Button", "x": 0, "y": 0, "width": 10, "height": 10, "children": [{ "id": "btn-t", "type": "text", "x": 0, "y": 0, "width": 1, "height": 1, "text": "a" }] }
        ] });
        let other = json!({ "version": 2, "tokens": [{ "id": "brand", "name": "Brand", "kind": "color", "value": "#111111" }], "nodes": [
            { "id": "b2", "type": "frame", "component": true, "name": "button", "x": 0, "y": 0, "width": 10, "height": 10, "children": [{ "id": "b2-t", "type": "text", "x": 0, "y": 0, "width": 1, "height": 1, "text": "b" }] },
            { "id": "home", "type": "frame", "x": 0, "y": 0, "width": 10, "height": 10, "style": { "color": "var(--token-brand)" }, "children": [{ "id": "go", "type": "instance", "componentId": "b2", "x": 0, "y": 0, "width": 10, "height": 10 }] }
        ] });
        let designs = vec![d("shop/design/page.json", other), Design { file: "bad/design/page.json".into(), text: Ok("{".into()) }];
        let t = external_usages(&ours, &Query::Token("brand".into()), &designs, 10).unwrap();
        assert_eq!(t["files"][0]["count"], json!(1), "{t}");
        assert_eq!(t["files"][0]["sameValue"], json!(false));
        assert!(t["files"][1]["error"].as_str().unwrap().starts_with("디자인 파일이 올바르지 않습니다"));
        let c = external_usages(&ours, &Query::Component { id: "btn".into(), variant: None, values: None, partial: false }, &designs, 10).unwrap();
        assert_eq!(c["files"][0]["matchedBy"], json!("name"));
        assert_eq!(c["files"][0]["sameStructure"], json!(true));
        assert_eq!(c["files"][0]["usages"][0]["nodeId"], json!("go"));
        assert_eq!(c["filesUsingIt"], json!(1));
        assert!(external_usages(&ours, &Query::Token("nope".into()), &designs, 10).is_err());
    }
}
