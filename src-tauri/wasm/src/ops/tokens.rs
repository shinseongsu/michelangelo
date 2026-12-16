//! Design values (tokens), their collections and modes: `modes` and `tokens` of the core. The editor sends only
//! the part of the document they read (`tokens`, `theme`, `tokenCollections`, `modes`, `extended`), and for
//! breakpoint widths a summary of its top-level frames.

use std::collections::HashMap;

use michelangelo_core::modes::{self, Collection, COLLECTIONS, COLOR, EXTENDED, MODES};
use michelangelo_core::{js, tokens};
use serde_json::{json, Map, Value};

use super::{arg, str_arg};

fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

/// A collection as the editor reads it (no empty `media`, `overrides` only on an extension).
fn collection_json(c: &Collection) -> Value {
    let mut v = c.to_json();
    if c.media.is_empty() {
        if let Some(m) = v.as_object_mut() {
            m.shift_remove("media");
        }
    }
    v
}

/// One collection the editor holds (its modes already filled in from its root).
fn collection_from(v: &Value) -> Result<Collection, String> {
    let mut c = obj(v);
    let id = c.get("id").and_then(Value::as_str).ok_or("collection.id가 없습니다")?.to_string();
    c.shift_remove("extends");
    let one = Map::from_iter([(COLLECTIONS.to_string(), json!([c]))]);
    let mut found = modes::collections(&one).into_iter().find(|x| x.id == id).ok_or_else(|| format!("모드가 없는 컬렉션입니다: {id}"))?;
    found.extends = v.get("extends").and_then(Value::as_str).map(str::to_string);
    Ok(found)
}

fn chosen_from(v: Option<&Value>) -> HashMap<String, String> {
    v.and_then(Value::as_object).into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
}

fn token(args: &Value) -> Result<Map<String, Value>, String> {
    arg(args, "token")?.as_object().cloned().ok_or_else(|| "token이 객체가 아닙니다".into())
}

/// `base` made into an id (letters, digits, `_`, `-`) that `taken` does not have: `base`, `base-2`, ….
fn free_id(wanted: &str, fallback: &str, taken: &[&str]) -> String {
    // Each run of other characters becomes one `-`.
    let mut base = String::new();
    let mut in_run = false;
    for c in js::trim(wanted).to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' {
            base.push(c);
            in_run = false;
        } else if !in_run {
            base.push('-');
            in_run = true;
        }
    }
    let base = base.trim_matches('-');
    let base = if base.is_empty() { fallback } else { base };
    let mut id = base.to_string();
    let mut i = 2;
    while taken.contains(&id.as_str()) {
        id = format!("{base}-{i}");
        i += 1;
    }
    id
}

/// The collections, shown modes, shown extensions, and tokens as they show: everything the panels read.
fn view(doc: &Map<String, Value>) -> Value {
    let all = modes::collections(doc);
    let selected: Map<String, Value> = {
        let picked = modes::selected(doc);
        all.iter().filter_map(|c| Some((c.id.clone(), json!(picked.get(&c.id)?)))).collect()
    };
    let shown: Map<String, Value> = modes::shown_extensions(doc).into_iter().map(|(k, v)| (k, json!(v))).collect();
    let applied = modes::applied(doc).get("tokens").cloned().unwrap_or_else(|| json!([]));
    json!({ "collections": all.iter().map(collection_json).collect::<Vec<_>>(), "selected": selected, "shown": shown, "applied": applied })
}

/// `--token-<id>` variables as an object, from `"k:v;k:v"`.
fn variables(css: &str) -> Value {
    let vars: Map<String, Value> = css.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.to_string(), json!(v))).collect();
    Value::Object(vars)
}

/// CSS variables a frame of `width` px sets for viewport-width collections.
fn viewport_variables(doc: &Map<String, Value>, width: f64) -> Value {
    let all = modes::collections(doc);
    let vp: Vec<&Collection> = all.iter().filter(|c| !c.viewport.is_empty()).collect();
    if vp.is_empty() {
        return json!({});
    }
    let applied = modes::applied(doc);
    let mut chosen = modes::selected(&applied);
    for c in &vp {
        if let Some(m) = c.mode_for_width(width) {
            chosen.insert(c.id.clone(), m.to_string());
        }
    }
    let ids: Vec<&str> = vp.iter().map(|c| c.id.as_str()).collect();
    variables(&tokens::declarations_with(&applied, &chosen, &|t| ids.contains(&modes::collection_of(t))))
}

/// A style value, following a token binding: the bound token's shown value, else the value itself.
fn style_value(doc: &Map<String, Value>, value: Option<&Value>) -> Value {
    let Some(id) = tokens::token_ref(value) else { return value.cloned().unwrap_or(Value::Null) };
    let applied = modes::applied(doc);
    let chosen = modes::selected(&applied);
    let token =
        applied.get("tokens").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).find(|t| t.get("id").is_some_and(|x| x == id));
    match token {
        Some(t) => modes::value_with(t, &chosen).cloned().unwrap_or(Value::Null),
        None => value.cloned().unwrap_or(Value::Null),
    }
}

/// Sets a mode value (`null` removes it) the way the format keeps it.
fn put(t: &mut Map<String, Value>, c: &Collection, mode: &str, v: &Value) {
    modes::put_mode_value(t, c, mode, v);
}

/// The document with a collection added or replaced; values of modes it no longer has are dropped.
fn put_collection(doc: &mut Map<String, Value>, c: &Value) -> Result<(), String> {
    let id = c.get("id").and_then(Value::as_str).ok_or("collection.id가 없습니다")?.to_string();
    let new_modes: Vec<String> = c.get("modes").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect();
    if let Some(old) = modes::collections(doc).into_iter().find(|x| x.id == id) {
        let gone: Vec<String> = old.modes.iter().filter(|m| !new_modes.contains(m)).cloned().collect();
        if !gone.is_empty() {
            for t in doc.get_mut("tokens").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
                if modes::collection_of(t) == id {
                    for m in &gone {
                        put(t, &old, m, &Value::Null);
                    }
                }
            }
        }
    }
    let list = doc.entry(COLLECTIONS).or_insert_with(|| json!([])).as_array_mut().ok_or("tokenCollections가 배열이 아닙니다")?;
    match list.iter_mut().find(|x| x.get("id").is_some_and(|x| x == id.as_str())) {
        Some(x) => *x = c.clone(),
        None => list.push(c.clone()),
    }
    let drop_pick = doc.get(MODES).and_then(|m| m.get(&id)).and_then(Value::as_str).is_some_and(|m| !new_modes.iter().any(|x| x == m));
    if drop_pick {
        if let Some(m) = doc.get_mut(MODES).and_then(Value::as_object_mut) {
            m.shift_remove(&id);
            if m.is_empty() {
                doc.shift_remove(MODES);
            }
        }
    }
    if id == COLOR && doc.get("theme").and_then(Value::as_str).is_some_and(|t| !new_modes.iter().any(|x| x == t)) {
        doc.shift_remove("theme");
    }
    Ok(())
}

fn remove_collection(doc: &mut Map<String, Value>, id: &str) {
    let list: Vec<Value> =
        doc.get(COLLECTIONS).and_then(Value::as_array).into_iter().flatten().filter(|c| c.get("id").is_none_or(|x| x != id)).cloned().collect();
    let picked: Map<String, Value> =
        doc.get(MODES).and_then(Value::as_object).into_iter().flatten().filter(|(k, _)| *k != id).map(|(k, v)| (k.clone(), v.clone())).collect();
    doc.shift_remove(COLLECTIONS);
    doc.shift_remove(MODES);
    if !list.is_empty() {
        doc.insert(COLLECTIONS.into(), Value::Array(list));
        if !picked.is_empty() {
            doc.insert(MODES.into(), Value::Object(picked));
        }
    }
}

fn select_mode(doc: &mut Map<String, Value>, collection: &str, mode: &str) {
    if collection == COLOR {
        let had = doc.shift_remove("theme").is_some();
        if mode != "light" || had {
            doc.insert("theme".into(), json!(mode));
        }
        return;
    }
    let picks = doc.entry(MODES).or_insert_with(|| json!({}));
    if !picks.is_object() {
        *picks = json!({});
    }
    picks[collection] = json!(mode);
}

fn pick_extension(doc: &mut Map<String, Value>, root: &str, ext: Option<&str>) {
    let mut picks = doc.shift_remove(EXTENDED).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    picks.shift_remove(root);
    if let Some(e) = ext {
        picks.insert(root.into(), json!(e));
    }
    if !picks.is_empty() {
        doc.insert(EXTENDED.into(), Value::Object(picks));
    }
}

fn add_extension(doc: &mut Map<String, Value>, parent: &str, name: &str) {
    let all = modes::collections(doc);
    let taken: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
    let id = free_id(name, &format!("{parent}-ext"), &taken);
    let shown_name = if js::trim(name).is_empty() { id.clone() } else { js::trim(name).to_string() };
    let stored = json!({ "id": id, "name": shown_name, "extends": parent, "overrides": {} });
    let list = doc.entry(COLLECTIONS).or_insert_with(|| json!([]));
    if let Some(l) = list.as_array_mut() {
        l.push(stored);
    }
    pick_extension(doc, parent, Some(&id));
}

fn set_override(doc: &mut Map<String, Value>, ext: &str, token: &str, mode: &str, v: &Value) {
    for c in doc.get_mut(COLLECTIONS).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
        if c.get("id").is_none_or(|x| x != ext) {
            continue;
        }
        let mut overrides = c.get("overrides").and_then(Value::as_object).cloned().unwrap_or_default();
        let mut mine = overrides.get(token).and_then(Value::as_object).cloned().unwrap_or_default();
        if v.is_null() {
            mine.shift_remove(mode);
        } else {
            mine.insert(mode.into(), v.clone());
        }
        if mine.is_empty() {
            overrides.shift_remove(token);
        } else {
            overrides.insert(token.into(), Value::Object(mine));
        }
        c.insert("overrides".into(), Value::Object(overrides));
    }
}

fn remove_extension(doc: &mut Map<String, Value>, ext: &str) {
    let list: Vec<Value> =
        doc.get(COLLECTIONS).and_then(Value::as_array).into_iter().flatten().filter(|c| c.get("id").is_none_or(|x| x != ext)).cloned().collect();
    let picks: Map<String, Value> =
        doc.get(EXTENDED).and_then(Value::as_object).into_iter().flatten().filter(|(_, e)| *e != ext).map(|(k, v)| (k.clone(), v.clone())).collect();
    doc.shift_remove(COLLECTIONS);
    doc.shift_remove(EXTENDED);
    if !list.is_empty() {
        doc.insert(COLLECTIONS.into(), Value::Array(list));
    }
    if !picks.is_empty() {
        doc.insert(EXTENDED.into(), Value::Object(picks));
    }
}

/// Moves a token to another collection, dropping values of modes that collection does not have.
fn move_token(t: &mut Map<String, Value>, to: &Collection) {
    if to.id == COLOR {
        t.shift_remove("collection");
    } else {
        t.insert("collection".into(), json!(to.id));
    }
    if let Some(values) = t.get("values").and_then(Value::as_object).cloned() {
        let kept: Map<String, Value> = values.into_iter().filter(|(m, _)| to.modes.contains(m)).collect();
        if kept.is_empty() {
            t.shift_remove("values");
        } else {
            t.insert("values".into(), Value::Object(kept));
        }
    }
    if !to.modes.iter().any(|m| m == "dark") {
        t.shift_remove("dark");
    }
}

/// Ready-made collections people add from the panel.
fn presets() -> Value {
    json!([
        { "id": "text-scale", "name": "글자 배율", "modes": ["default", "large"], "fontScale": { "default": 1, "large": 1.3 } },
        { "id": "viewport", "name": "화면 너비", "modes": ["base", "md", "lg"], "viewport": { "base": 0, "md": 768, "lg": 1280 } },
        { "id": "motion", "name": "모션", "modes": ["default", "reduced"], "media": { "reduced": "(prefers-reduced-motion: reduce)" } },
        { "id": "brand", "name": "브랜드", "modes": ["a", "b"] }
    ])
}

/// An edit of the document's mode part.
type Edit<'a> = dyn Fn(&mut Map<String, Value>) -> Result<(), String> + 'a;

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    let doc = || args.get("doc").map(obj).ok_or_else(|| "doc가 없습니다".to_string());
    // Runs an edit on the document's mode part and gives that part back.
    let edit = |f: &Edit| -> Result<Value, String> {
        let mut d = doc()?;
        f(&mut d)?;
        Ok(Value::Object(d))
    };
    Some(match op {
        "mode_view" => doc().map(|d| view(&d)),
        "token_variables" => doc().map(|d| variables(&tokens::variable_css(&d))),
        "viewport_variables" => doc().map(|d| viewport_variables(&d, args.get("width").and_then(Value::as_f64).unwrap_or(0.0))),
        "tokens_with_extension" => (|| Ok(json!(modes::tokens_with_extension(&doc()?, str_arg(args, "ext")?))))(),
        "style_value" => doc().map(|d| style_value(&d, args.get("value"))),
        "root_of" => (|| {
            let all: Vec<Collection> = arg(args, "collections")?.as_array().into_iter().flatten().filter_map(|c| collection_from(c).ok()).collect();
            Ok(json!(modes::root_of(&all, str_arg(args, "id")?)))
        })(),
        "put_mode_value" => (|| {
            let mut t = token(args)?;
            put(&mut t, &collection_from(arg(args, "collection")?)?, str_arg(args, "mode")?, args.get("value").unwrap_or(&Value::Null));
            Ok(Value::Object(t))
        })(),
        "move_token" => (|| {
            let mut t = token(args)?;
            move_token(&mut t, &collection_from(arg(args, "to")?)?);
            Ok(Value::Object(t))
        })(),
        "value_in" => (|| Ok(modes::value_in(&token(args)?, str_arg(args, "mode")?).cloned().unwrap_or(Value::Null)))(),
        "has_value" => (|| Ok(json!(modes::has_value(&token(args)?, str_arg(args, "mode")?))))(),
        "value_with" => (|| Ok(modes::value_with(&token(args)?, &chosen_from(args.get("chosen"))).cloned().unwrap_or(Value::Null)))(),
        "unit_of" => token(args).map(|t| json!(tokens::unit_of(&t))),
        "collection_of" => token(args).map(|t| json!(modes::collection_of(&t))),
        "uses_modes" => doc().map(|d| json!(modes::uses_modes(&d))),
        "mode_label" => str_arg(args, "mode").map(|m| json!(modes::mode_label(m))),
        "mode_presets" => Ok(presets()),
        "free_id" => (|| {
            let taken: Vec<&str> = args.get("taken").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
            Ok(json!(free_id(str_arg(args, "name")?, str_arg(args, "fallback")?, &taken)))
        })(),
        "put_collection" => (|| {
            let c = arg(args, "collection")?;
            edit(&|d| put_collection(d, c))
        })(),
        "remove_collection" => (|| {
            let id = str_arg(args, "id")?;
            edit(&|d| {
                remove_collection(d, id);
                Ok(())
            })
        })(),
        "select_mode" => (|| {
            let (c, m) = (str_arg(args, "collection")?, str_arg(args, "mode")?);
            edit(&|d| {
                select_mode(d, c, m);
                Ok(())
            })
        })(),
        "pick_extension" => (|| {
            let (root, ext) = (str_arg(args, "root")?, args.get("ext").and_then(Value::as_str));
            edit(&|d| {
                pick_extension(d, root, ext);
                Ok(())
            })
        })(),
        "add_extension" => (|| {
            let (parent, name) = (str_arg(args, "parent")?, args.get("name").and_then(Value::as_str).unwrap_or_default());
            edit(&|d| {
                add_extension(d, parent, name);
                Ok(())
            })
        })(),
        "set_override" => (|| {
            let (ext, tok, mode) = (str_arg(args, "ext")?, str_arg(args, "token")?, str_arg(args, "mode")?);
            let v = args.get("value").unwrap_or(&Value::Null);
            edit(&|d| {
                set_override(d, ext, tok, mode, v);
                Ok(())
            })
        })(),
        "remove_extension" => (|| {
            let ext = str_arg(args, "ext")?;
            edit(&|d| {
                remove_extension(d, ext);
                Ok(())
            })
        })(),
        // `{ doc: { nodes: [top-level frame summaries] } }` → widths, smallest first.
        "breakpoint_widths" => doc().map(|d| json!(modes::breakpoint_widths(&d))),
        // `{ doc, modes }` → `{ mode: start }`, or the reason as an error.
        "viewport_from_breakpoints" => (|| {
            let names: Vec<String> = arg(args, "modes")?.as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)).collect();
            modes::viewport_from_breakpoints(&doc()?, &names).map(Value::Object)
        })(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_made_from_names() {
        assert_eq!(free_id("  Brand Blue!", "token", &[]), "brand-blue");
        assert_eq!(free_id("가나", "token", &[]), "token");
        assert_eq!(free_id("a", "x", &["a", "a-2"]), "a-3");
    }
}
