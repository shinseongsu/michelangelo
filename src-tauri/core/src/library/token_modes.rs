//! Tokens with their collections and modes as one list (MCP `get_tokens`), and the edits the MCP
//! tools `set_token`, `set_collection`, and `select_modes` make. Values are written the way the
//! format keeps them (see [`crate::modes`]): the first mode in `value`, the mode named dark of the
//! color collection in `dark`, every other mode in `values`, so a document that only uses light and
//! dark keeps its old shape.

use serde_json::{json, Map, Value};

use crate::js;
use crate::modes::{self, Collection, COLLECTIONS, COLOR, MODES};

/// Every collection with its modes and the shown one, and every token with its value in each mode.
pub fn list(doc: &Value) -> Value {
    let empty = Map::new();
    let map = doc.as_object().unwrap_or(&empty);
    let applied = modes::applied(map);
    let map = &*applied;
    let shown = modes::selected(map);
    let all = modes::collections(map);
    let extended = modes::shown_extensions(map);
    let collections: Vec<Value> = all
        .iter()
        .map(|c| {
            let mut v = c.to_json();
            v["shown"] = json!(shown.get(&c.id));
            if !modes::uses_modes(map) {
                v["implicit"] = json!(true);
            }
            if let Some((_, e)) = extended.iter().find(|(r, _)| *r == c.id) {
                v["shownExtension"] = json!(e);
            }
            v
        })
        .collect();
    let tokens: Vec<Value> = map
        .get("tokens")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .map(|t| {
            let cid = modes::collection_of(t);
            let mut values = Map::new();
            let mut own = Vec::new();
            for m in all.iter().find(|c| c.id == cid).map(|c| c.modes.clone()).unwrap_or_default() {
                values.insert(m.clone(), modes::value_in(t, &m).cloned().unwrap_or(Value::Null));
                if modes::has_value(t, &m) {
                    own.push(m);
                }
            }
            json!({ "id": t.get("id"), "name": t.get("name"), "kind": t.get("kind"), "collection": cid, "values": values, "ownModes": own, "shown": modes::value_with(t, &shown) })
        })
        .collect();
    json!({ "collections": collections, "tokens": tokens, "css": "var(--token-<id>)" })
}

fn find_collection<'a>(all: &'a [Collection], id: &str) -> Result<&'a Collection, String> {
    all.iter().find(|c| c.id == id).ok_or_else(|| format!("컬렉션 \"{id}\"이 없습니다. set_collection으로 만드세요"))
}

/// Writes one mode's value of a token (`null` removes it, so the mode shows `value`).
fn put_value(t: &mut Map<String, Value>, c: &Collection, mode: &str, v: &Value) {
    modes::put_mode_value(t, c, mode, v);
}

/// Adds or changes a token: `name`, `kind`, `collection`, `value` (first mode), and `values` by mode
/// name (`null` removes one); `delete` removes it. Returns what happened, in a line.
pub fn set_token(doc: &mut Value, args: &Value) -> Result<String, String> {
    let id = args.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("id는 영문·숫자·_·-로만 된 문자열이어야 합니다".into());
    }
    if let Some(ext) = args.get("extension").and_then(Value::as_str) {
        return set_override(doc, &id, ext, args.get("values"));
    }
    let map = doc.as_object_mut().ok_or("문서가 객체가 아닙니다")?;
    let all = modes::collections(map);
    let mut tokens: Vec<Value> = map.get("tokens").and_then(Value::as_array).cloned().unwrap_or_default();
    let at = tokens.iter().position(|t| t.get("id").is_some_and(|x| x == id.as_str()));
    if js::truthy(args.get("delete")) {
        let i = at.ok_or_else(|| format!("토큰 \"{id}\"이 없습니다"))?;
        tokens.remove(i);
        if tokens.is_empty() {
            map.shift_remove("tokens");
        } else {
            map.insert("tokens".into(), Value::Array(tokens));
        }
        return Ok(format!("토큰을 지움: {id} (쓰던 곳은 find_usages로 확인하세요)"));
    }
    let mut t = match at {
        Some(i) => tokens[i].as_object().cloned().unwrap_or_default(),
        None => {
            let kind = args.get("kind").and_then(Value::as_str).ok_or("새 토큰에는 kind(color, number, string)가 필요합니다")?;
            let mut t = Map::new();
            t.insert("id".into(), json!(id));
            t.insert("name".into(), args.get("name").cloned().unwrap_or_else(|| json!(id)));
            t.insert("kind".into(), json!(kind));
            t.insert("value".into(), args.get("value").cloned().unwrap_or(Value::Null));
            t
        }
    };
    for k in ["name", "kind", "value"] {
        if let Some(v) = args.get(k).filter(|v| !v.is_null()) {
            t.insert(k.into(), v.clone());
        }
    }
    match args.get("unit").and_then(Value::as_str) {
        Some("") => {
            t.insert("unit".into(), json!(""));
        }
        Some(_) => {
            t.shift_remove("unit");
        }
        None => {}
    }
    if let Some(c) = args.get("collection").and_then(Value::as_str) {
        let target = find_collection(&all, c)?;
        if c == COLOR {
            t.shift_remove("collection");
        } else {
            t.insert("collection".into(), json!(c));
        }
        // Values of modes the new collection does not have would make the file invalid.
        if let Some(values) = t.get_mut("values").and_then(Value::as_object_mut) {
            values.retain(|m, _| target.modes.iter().any(|x| x == m));
            if values.is_empty() {
                t.shift_remove("values");
            }
        }
        if !target.modes.iter().any(|m| m == "dark") {
            t.shift_remove("dark");
        }
    }
    if let Some(values) = args.get("values").and_then(Value::as_object) {
        let c = find_collection(&all, modes::collection_of(&t))?.clone();
        for (mode, v) in values {
            if !c.modes.iter().any(|m| m == mode) {
                return Err(format!("컬렉션 {}에 모드 \"{mode}\"이 없습니다 ({})", c.id, c.modes.join(", ")));
            }
            put_value(&mut t, &c, mode, v);
        }
    }
    let line = format!("토큰을 {}: {id}", if at.is_some() { "고침" } else { "만듦" });
    match at {
        Some(i) => tokens[i] = Value::Object(t),
        None => tokens.push(Value::Object(t)),
    }
    map.insert("tokens".into(), Value::Array(tokens));
    Ok(line)
}

/// Overrides a token's values in an extension (`values` by mode, `null` taking one back to the parent's).
fn set_override(doc: &mut Value, id: &str, ext: &str, values: Option<&Value>) -> Result<String, String> {
    let map = doc.as_object_mut().ok_or("문서가 객체가 아닙니다")?;
    let all = modes::collections(map);
    let c = all
        .iter()
        .find(|c| c.id == ext && c.extends.is_some())
        .ok_or_else(|| format!("확장 컬렉션 \"{ext}\"이 없습니다. set_collection에 extends를 주어 만드세요"))?;
    let root = modes::root_of(&all, ext);
    let token = map
        .get("tokens")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .find(|t| t.get("id").is_some_and(|x| x == id))
        .ok_or_else(|| format!("토큰 \"{id}\"이 없습니다"))?;
    if modes::collection_of(token) != root {
        return Err(format!("{ext}은 {root} 컬렉션을 확장합니다. 토큰 {id}은 {} 컬렉션입니다", modes::collection_of(token)));
    }
    let values = values.and_then(Value::as_object).ok_or("values에 모드별 값을 주세요 (예: { \"light\": \"#0a7\" }; null은 덮어쓰기를 지움)")?;
    let mut list: Vec<Value> = map.get(COLLECTIONS).and_then(Value::as_array).cloned().unwrap_or_default();
    let entry = list.iter_mut().filter_map(Value::as_object_mut).find(|x| x.get("id").is_some_and(|i| i == ext)).ok_or("확장 컬렉션을 찾을 수 없습니다")?;
    let mut overrides = entry.get("overrides").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut mine = overrides.get(id).and_then(Value::as_object).cloned().unwrap_or_default();
    for (mode, v) in values {
        if !c.modes.contains(mode) {
            return Err(format!("{root}에 모드 \"{mode}\"이 없습니다 ({})", c.modes.join(", ")));
        }
        if v.is_null() {
            mine.shift_remove(mode);
        } else {
            mine.insert(mode.clone(), v.clone());
        }
    }
    if mine.is_empty() {
        overrides.shift_remove(id);
    } else {
        overrides.insert(id.into(), Value::Object(mine));
    }
    entry.insert("overrides".into(), Value::Object(overrides));
    map.insert(COLLECTIONS.into(), Value::Array(list));
    Ok(format!("확장 {ext}에서 토큰 {id}의 값을 바꿈"))
}

/// Makes or changes an extension: a collection with `extends` that only overrides values.
fn set_extension(doc: &mut Value, id: &str, args: &Value) -> Result<String, String> {
    let map = doc.as_object_mut().ok_or("문서가 객체가 아닙니다")?;
    let parent = args.get("extends").and_then(Value::as_str).unwrap_or_default();
    let all = modes::collections(map);
    if !all.iter().any(|c| c.id == parent) || parent == id {
        return Err(format!("extends: 없는 컬렉션 \"{parent}\"입니다"));
    }
    if modes::chain(&all, parent).iter().any(|c| c.id == id) {
        return Err("확장이 돌고 돌게 됩니다".into());
    }
    if map.get("tokens").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).any(|t| modes::collection_of(t) == id) {
        return Err(format!("토큰이 {id}에 있어 확장으로 바꿀 수 없습니다"));
    }
    let mut list: Vec<Value> = map.get(COLLECTIONS).and_then(Value::as_array).cloned().unwrap_or_default();
    let at = list.iter().position(|c| c.get("id").is_some_and(|x| x == id));
    let mut c = at.and_then(|i| list[i].as_object().cloned()).unwrap_or_default();
    c.insert("id".into(), json!(id));
    c.insert("name".into(), args.get("name").cloned().or_else(|| c.get("name").cloned()).unwrap_or_else(|| json!(id)));
    c.insert("extends".into(), json!(parent));
    for k in ["modes", "media", "viewport", "fontScale"] {
        c.shift_remove(k);
    }
    if !c.contains_key("overrides") {
        c.insert("overrides".into(), json!({}));
    }
    match at {
        Some(i) => list[i] = Value::Object(c),
        None => list.push(Value::Object(c)),
    }
    store_collections(map, list);
    Ok(format!("확장 컬렉션을 {}: {id} ({parent} 확장)", if at.is_some() { "고침" } else { "만듦" }))
}

/// Adds or changes a collection (`name`, `modes`, `media` by mode name, `null` removing one), or
/// deletes it when no token is in it. Values of modes taken out are removed from every token.
pub fn set_collection(doc: &mut Value, args: &Value) -> Result<String, String> {
    let id = args.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    if args.get("extends").and_then(Value::as_str).is_some() && !js::truthy(args.get("delete")) {
        return set_extension(doc, &id, args);
    }
    let map = doc.as_object_mut().ok_or("문서가 객체가 아닙니다")?;
    let all = modes::collections(map);
    if all.iter().any(|c| c.extends.as_deref() == Some(id.as_str())) && js::truthy(args.get("delete")) {
        return Err(format!("{id}을 확장한 컬렉션이 있어 지울 수 없습니다"));
    }
    let mut list: Vec<Value> = map.get(COLLECTIONS).and_then(Value::as_array).cloned().unwrap_or_default();
    let at = list.iter().position(|c| c.get("id").is_some_and(|x| x == id.as_str()));
    let in_use =
        map.get("tokens").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).filter(|t| modes::collection_of(t) == id).count();
    if js::truthy(args.get("delete")) {
        if in_use > 0 {
            return Err(format!("토큰 {in_use}개가 컬렉션 {id}에 있습니다. 먼저 set_token으로 다른 컬렉션에 옮기세요"));
        }
        let i = at.ok_or_else(|| format!("컬렉션 \"{id}\"이 없습니다"))?;
        list.remove(i);
        if let Some(m) = map.get_mut(MODES).and_then(Value::as_object_mut) {
            m.shift_remove(&id);
        }
        if let Some(m) = map.get_mut(modes::EXTENDED).and_then(Value::as_object_mut) {
            m.retain(|_, v| v != id.as_str());
            if m.is_empty() {
                map.shift_remove(modes::EXTENDED);
            }
        }
        store_collections(map, list);
        return Ok(format!("컬렉션을 지움: {id}"));
    }
    let old = all.iter().find(|c| c.id == id).cloned();
    let mut c = match (at, &old) {
        (Some(i), _) => list[i].as_object().cloned().unwrap_or_default(),
        (None, Some(implicit)) => implicit.to_json().as_object().cloned().unwrap_or_default(),
        (None, None) => {
            let mut c = Map::new();
            c.insert("id".into(), json!(id));
            c.insert("name".into(), json!(id));
            c
        }
    };
    if let Some(name) = args.get("name").and_then(Value::as_str) {
        c.insert("name".into(), json!(name));
    }
    if let Some(m) = args.get("modes").filter(|m| m.is_array()) {
        c.insert("modes".into(), m.clone());
    }
    if !c.get("modes").and_then(Value::as_array).is_some_and(|m| !m.is_empty()) {
        return Err("modes에 모드 이름을 하나 이상 주세요 (예: [\"default\", \"reduced\"])".into());
    }
    let new_modes: Vec<String> = c["modes"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect();
    let mut media = c.get("media").and_then(Value::as_object).cloned().unwrap_or_default();
    if let Some(changes) = args.get("media").and_then(Value::as_object) {
        for (m, q) in changes {
            if q.is_null() {
                media.shift_remove(m);
            } else {
                media.insert(m.clone(), q.clone());
            }
        }
    }
    media.retain(|m, _| new_modes.contains(m));
    if media.is_empty() {
        c.shift_remove("media");
    } else {
        c.insert("media".into(), Value::Object(media));
    }
    for key in ["viewport", "fontScale"] {
        match args.get(key) {
            None => {}
            Some(Value::Null) => {
                c.shift_remove(key);
            }
            Some(Value::String(s)) if key == "viewport" && s == "breakpoints" => {
                c.insert(key.into(), Value::Object(modes::viewport_from_breakpoints(map, &new_modes)?));
            }
            Some(v) => {
                let mut m = v.as_object().cloned().ok_or_else(|| format!("{key}: 모드 이름 → 숫자 객체여야 합니다"))?;
                m.retain(|k, _| new_modes.contains(k));
                c.insert(key.into(), Value::Object(m));
            }
        }
        if let Some(m) = c.get_mut(key).and_then(Value::as_object_mut) {
            m.retain(|k, _| new_modes.contains(k));
        }
    }
    // Taking a mode out takes its values out of every token in the collection.
    if let Some(old) = &old {
        let gone: Vec<&String> = old.modes.iter().filter(|m| !new_modes.contains(m)).collect();
        if new_modes.first() != old.modes.first() && in_use > 0 {
            return Err("첫 모드는 토큰의 value에 들어 있어 바꿀 수 없습니다. 첫 모드는 그대로 두고 다른 모드를 더하거나 빼세요".into());
        }
        if let Some(tokens) = map.get_mut("tokens").and_then(Value::as_array_mut) {
            for t in tokens.iter_mut().filter_map(Value::as_object_mut).filter(|t| modes::collection_of(t) == id) {
                for m in &gone {
                    if m.as_str() == "dark" {
                        t.shift_remove("dark");
                    }
                    if let Some(v) = t.get_mut("values").and_then(Value::as_object_mut) {
                        v.shift_remove(m.as_str());
                    }
                }
                if t.get("values").and_then(Value::as_object).is_some_and(Map::is_empty) {
                    t.shift_remove("values");
                }
            }
        }
    }
    let made = at.is_none() && old.is_none();
    match at {
        Some(i) => list[i] = Value::Object(c),
        None => list.push(Value::Object(c)),
    }
    store_collections(map, list);
    // A shown mode that is gone goes back to the first mode.
    if let Some(picked) = map.get_mut(MODES).and_then(Value::as_object_mut) {
        if picked.get(&id).and_then(Value::as_str).is_some_and(|m| !new_modes.iter().any(|x| x == m)) {
            picked.shift_remove(&id);
        }
    }
    if id == COLOR && map.get("theme").and_then(Value::as_str).is_some_and(|t| !new_modes.iter().any(|x| x == t)) {
        map.shift_remove("theme");
    }
    tidy_modes(map);
    Ok(format!("컬렉션을 {}: {id} ({})", if made { "만듦" } else { "고침" }, new_modes.join(", ")))
}

fn store_collections(map: &mut Map<String, Value>, list: Vec<Value>) {
    if list.is_empty() {
        map.shift_remove(COLLECTIONS);
        map.shift_remove(MODES);
    } else {
        map.insert(COLLECTIONS.into(), Value::Array(list));
    }
}

fn tidy_modes(map: &mut Map<String, Value>) {
    if map.get(MODES).and_then(Value::as_object).is_some_and(Map::is_empty) {
        map.shift_remove(MODES);
    }
}

/// Picks the shown mode of collections (`{ "color": "dark", "text": "large" }`); `color` is `theme`.
pub fn select(doc: &mut Value, picks: &Map<String, Value>) -> Result<String, String> {
    let map = doc.as_object_mut().ok_or("문서가 객체가 아닙니다")?;
    let all = modes::collections(map);
    let mut done = Vec::new();
    for (cid, mode) in picks {
        if let Some(ext) = all.iter().find(|c| c.id == *cid && c.extends.is_some()) {
            // An extension is picked for its root collection (`extended`); its mode is the root's.
            let root = modes::root_of(&all, &ext.id);
            let mut ex = map.get(modes::EXTENDED).and_then(Value::as_object).cloned().unwrap_or_default();
            ex.insert(root.clone(), json!(ext.id));
            map.insert(modes::EXTENDED.into(), Value::Object(ex));
            done.push(format!("{root}→{}", ext.id));
            if mode.is_null() || mode == "" {
                continue;
            }
            let picks = Map::from_iter([(root, mode.clone())]);
            done.push(select(doc, &picks)?.trim_start_matches("보이는 모드: ").to_string());
            return Ok(format!("보이는 모드: {}", done.join(", ")));
        }
        if mode.is_null() {
            // null takes the collection back to itself (no extension).
            if let Some(m) = map.get_mut(modes::EXTENDED).and_then(Value::as_object_mut) {
                m.shift_remove(cid);
                if m.is_empty() {
                    map.shift_remove(modes::EXTENDED);
                }
            }
            done.push(format!("{cid}: 확장 없음"));
            continue;
        }
        let c = find_collection(&all, cid)?;
        let mode = mode.as_str().filter(|m| c.modes.iter().any(|x| x == m)).ok_or_else(|| format!("{cid}: {} 중 하나를 주세요", c.modes.join(", ")))?;
        if cid == COLOR {
            map.insert("theme".into(), json!(mode));
        } else {
            let mut picked = map.get(MODES).and_then(Value::as_object).cloned().unwrap_or_default();
            picked.insert(cid.clone(), json!(mode));
            map.insert(MODES.into(), Value::Object(picked));
        }
        done.push(format!("{cid}={mode}"));
    }
    Ok(format!("보이는 모드: {}", done.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_keep_the_old_shape() {
        let mut doc = json!({ "version": 2, "nodes": [], "tokens": [{ "id": "bg", "name": "Bg", "kind": "color", "value": "#fff" }] });
        set_token(&mut doc, &json!({ "id": "bg", "values": { "dark": "#111" } })).unwrap();
        assert_eq!(doc["tokens"][0], json!({ "id": "bg", "name": "Bg", "kind": "color", "value": "#fff", "dark": "#111" }));
        select(&mut doc, json!({ "color": "dark" }).as_object().unwrap()).unwrap();
        assert_eq!(doc["theme"], "dark");
        assert!(doc.get(COLLECTIONS).is_none());
    }

    #[test]
    fn collections_modes_and_values() {
        let mut doc = json!({ "version": 2, "nodes": [] });
        set_collection(&mut doc, &json!({ "id": "text", "name": "글자 배율", "modes": ["default", "large"] })).unwrap();
        set_token(&mut doc, &json!({ "id": "body", "kind": "number", "collection": "text", "value": 16, "values": { "large": 20 } })).unwrap();
        assert_eq!(doc["tokens"][0]["values"], json!({ "large": 20 }));
        select(&mut doc, json!({ "text": "large" }).as_object().unwrap()).unwrap();
        assert_eq!(doc["modes"], json!({ "text": "large" }));
        assert!(set_collection(&mut doc, &json!({ "id": "text", "delete": true })).is_err());
        // Taking the mode out takes its values and the pick with it.
        set_collection(&mut doc, &json!({ "id": "text", "modes": ["default"] })).unwrap();
        assert!(doc["tokens"][0].get("values").is_none());
        assert!(doc.get(MODES).is_none());
        assert!(set_token(&mut doc, &json!({ "id": "body", "values": { "large": 1 } })).is_err());
    }
}
