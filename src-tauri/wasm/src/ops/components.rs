//! Editing component sets from the component panel: variants, properties, and their values. Which variant an
//! instance shows is read by `components` of the core; these are the edits, on the whole document because
//! instances anywhere pick from a main's values.

use michelangelo_core::components::{fill, main_values, set_entries, slot_of, variant_props, Values};
use michelangelo_core::js;
use michelangelo_core::tools::random_id;
use serde_json::{json, Map, Value};

use super::tree::{self, find, instances_of, layers_of};
use super::{arg, str_arg};

/// Names of the property types, as the panel shows them.
pub const PROP_LABELS: [(&str, &str); 5] = [("variant", "베리언트"), ("text", "텍스트"), ("boolean", "불리언"), ("swap", "인스턴스 교체"), ("slot", "슬롯")];

/// Values a new `State` variant takes first.
pub const VARIANT_PRESETS: [&str; 2] = ["Hover", "Pressed"];

fn label_of(kind: &str) -> &'static str {
    PROP_LABELS.iter().find(|(k, _)| *k == kind).map_or("속성", |(_, l)| l)
}

fn s(v: Option<&Value>) -> String {
    js::string(v)
}

fn props(n: &Map<String, Value>) -> Vec<Value> {
    n.get("props").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn find_prop<'a>(main: &'a Map<String, Value>, prop_id: &str) -> Option<&'a Map<String, Value>> {
    main.get("props").and_then(Value::as_array)?.iter().filter_map(Value::as_object).find(|p| p.get("id").is_some_and(|x| x == prop_id))
}

fn prop_values(p: &Map<String, Value>) -> Vec<Value> {
    p.get("values").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// "Size=Large, State=Hover".
pub fn values_label(values: &Values) -> String {
    values.iter().map(|(k, v)| format!("{k}={}", s(Some(v)))).collect::<Vec<_>>().join(", ")
}

fn is_set(main: &Map<String, Value>) -> bool {
    !variant_props(main).is_empty()
}

fn unique_name(taken: &[String], base: &str) -> String {
    if !taken.iter().any(|t| t == base) {
        return base.to_string();
    }
    let mut i = 2;
    while taken.contains(&format!("{base} {i}")) {
        i += 1;
    }
    format!("{base} {i}")
}

/// Changes the main (every layer with its id).
fn update_main(doc: &mut Value, main_id: &str, f: &mut dyn FnMut(&mut Map<String, Value>)) {
    tree::update(doc, &[main_id], f);
}

/// Layers of a main a property of `kind` can be bound to.
pub fn bindable<'a>(main: &'a Map<String, Value>, kind: &str) -> Vec<&'a Map<String, Value>> {
    let all = layers_of(main);
    let want = match kind {
        "text" => "text",
        "swap" => "instance",
        "slot" => "frame",
        "variant" => return vec![],
        _ => return all,
    };
    all.into_iter().filter(|n| n.get("type").is_some_and(|x| x == want)).collect()
}

/// Adds a property, bound to `layer` or to the first layer of the right kind no property uses yet.
fn add_prop(doc: &mut Value, main_id: &str, kind: &str, layer: Option<&str>) -> Option<String> {
    let main = find(doc, main_id)?;
    let names: Vec<String> = props(main).iter().map(|p| s(p.get("name"))).collect();
    let id = random_id("prop");
    let prop = if kind == "variant" {
        json!({ "id": id, "name": unique_name(&names, &format!("Property {}", variant_props(main).len() + 1)), "type": kind, "values": ["Default"] })
    } else {
        let layers = bindable(main, kind);
        let used: Vec<String> = props(main).iter().filter(|p| p.get("type").is_some_and(|t| t == kind)).map(|p| s(p.get("layer"))).collect();
        let pick = layers
            .iter()
            .find(|l| layer.is_some_and(|w| l.get("id").is_some_and(|x| x == w)))
            .or_else(|| layers.iter().find(|l| !used.contains(&s(l.get("id")))))
            .or_else(|| layers.first())?;
        let base = pick.get("name").and_then(Value::as_str).unwrap_or(label_of(kind)).to_string();
        json!({ "id": id, "name": unique_name(&names, &base), "type": kind, "layer": pick.get("id") })
    };
    update_main(doc, main_id, &mut |n| {
        let mut list = props(n);
        list.push(prop.clone());
        n.insert("props".into(), Value::Array(list));
    });
    Some(id)
}

/// A value of `prop` no variant uses yet, for a new variant.
fn fresh_value(prop: &Map<String, Value>) -> String {
    let used: Vec<String> = prop_values(prop).iter().map(|v| s(Some(v))).collect();
    if prop.get("name").is_some_and(|n| n == "State") {
        if let Some(p) = VARIANT_PRESETS.iter().find(|p| !used.iter().any(|u| u == *p)) {
            return p.to_string();
        }
    }
    let mut i = used.len() + 1;
    while used.contains(&format!("Variant{i}")) {
        i += 1;
    }
    format!("Variant{i}")
}

/// Adds a variant that copies `from` (a variant, or the main when `None`), with a new value of the first property.
fn add_variant(doc: &mut Value, main_id: &str, from: Option<&str>) -> Result<String, String> {
    if !find(doc, main_id).is_some_and(is_set) {
        add_prop(doc, main_id, "variant", None);
    }
    let main = find(doc, main_id).ok_or_else(|| format!("{main_id}가 없습니다"))?;
    let first = variant_props(main).first().copied().cloned().ok_or("베리언트 속성이 없습니다")?;
    let first_id = first.get("id").cloned();
    let first_name = s(first.get("name"));
    let value = fresh_value(&first);
    let from =
        main.get("variants").and_then(Value::as_array).into_iter().flatten().find(|v| from.is_some_and(|f| v.get("id").is_some_and(|x| x == f))).cloned();
    let mut values = fill(main, from.as_ref().and_then(|f| f.get("values")).or(main.get("values")));
    values.insert(first_name, json!(value));
    let id = random_id("variant");
    let variant = json!({ "id": id, "values": values, "overrides": from.as_ref().and_then(|f| f.get("overrides")).cloned().unwrap_or_else(|| json!({})) });
    update_main(doc, main_id, &mut |n| {
        let list: Vec<Value> = props(n)
            .into_iter()
            .map(|mut p| {
                if p.get("id") == first_id.as_ref() {
                    let mut v = p.get("values").and_then(Value::as_array).cloned().unwrap_or_default();
                    v.push(json!(value));
                    p["values"] = Value::Array(v);
                }
                p
            })
            .collect();
        n.insert("props".into(), Value::Array(list));
        let mut vs = n.get("variants").and_then(Value::as_array).cloned().unwrap_or_default();
        vs.push(variant.clone());
        n.insert("variants".into(), Value::Array(vs));
    });
    Ok(id)
}

/// Removes a variant; instances that named it by id go back to the main's look.
fn remove_variant(doc: &mut Value, main_id: &str, variant_id: &str) {
    tree::each_mut(doc, &mut |n| {
        let is_main = n.get("id").is_some_and(|x| x == main_id);
        if is_main {
            if let Some(vs) = n.get_mut("variants").and_then(Value::as_array_mut) {
                vs.retain(|v| v.get("id").is_none_or(|x| x != variant_id));
            }
        }
        if is_main || n.get("componentId").is_some_and(|c| c == main_id) {
            if n.get("variant").is_some_and(|v| v == variant_id) {
                n.shift_remove("variant");
            }
            if n.get("hoverVariant").is_some_and(|v| v == variant_id) {
                n.shift_remove("hoverVariant");
            }
            if let Some(ixs) = n.get_mut("interactions").and_then(Value::as_array_mut) {
                ixs.retain(|ix| ix.get("to").is_none_or(|x| x != variant_id) && ix.get("from").is_none_or(|x| x != variant_id));
            }
        }
    });
}

fn same_combo(a: &Values, b: &Values) -> bool {
    a.iter().all(|(k, v)| b.get(k) == Some(v))
}

/// Gives the main (`None`) or a variant new property values; refused when another variant has that combination.
fn set_variant_values(doc: &mut Value, main_id: &str, variant_id: Option<&str>, change: &Map<String, Value>) -> Result<(), String> {
    let Some(main) = find(doc, main_id) else { return Ok(()) };
    let entries = set_entries(main);
    let Some((_, values)) = entries.iter().find(|(id, _)| id.as_deref() == variant_id) else { return Ok(()) };
    let mut next = values.clone();
    for (k, v) in change {
        next.insert(k.clone(), v.clone());
    }
    if entries.iter().any(|(id, v)| id.as_deref() != variant_id && same_combo(v, &next)) {
        return Err(format!("{} 조합은 이미 있습니다", values_label(&next)));
    }
    update_main(doc, main_id, &mut |n| {
        let list: Vec<Value> = props(n)
            .into_iter()
            .map(|mut p| {
                let name = s(p.get("name"));
                if p.get("type").is_some_and(|t| t == "variant") {
                    if let Some(v) = change.get(&name).filter(|v| !v.is_null()) {
                        let mut vs = p.get("values").and_then(Value::as_array).cloned().unwrap_or_default();
                        if !vs.contains(v) {
                            vs.push(v.clone());
                            p["values"] = Value::Array(vs);
                        }
                    }
                }
                p
            })
            .collect();
        n.insert("props".into(), Value::Array(list));
        match variant_id {
            None => {
                n.insert("values".into(), Value::Object(next.clone()));
            }
            Some(vid) => {
                for v in n.get_mut("variants").and_then(Value::as_array_mut).into_iter().flatten() {
                    if v.get("id").is_some_and(|x| x == vid) {
                        v["values"] = Value::Object(next.clone());
                    }
                }
            }
        }
    });
    prune_values(doc, main_id);
    Ok(())
}

/// As in Figma, a property's values are the ones in use: values nothing uses are dropped.
fn prune_values(doc: &mut Value, main_id: &str) {
    let Some(main) = find(doc, main_id).cloned() else { return };
    let mut used: Vec<String> = set_entries(&main).iter().flat_map(|(_, v)| v.iter().map(|(k, x)| format!("{k}={}", s(Some(x))))).collect();
    let mut note = |v: Option<&Value>, used: &mut Vec<String>| {
        if let Some(o) = v.and_then(Value::as_object) {
            used.extend(o.iter().map(|(k, x)| format!("{k}={}", s(Some(x)))));
        }
    };
    let note_ix = |n: &Map<String, Value>, used: &mut Vec<String>, note: &mut dyn FnMut(Option<&Value>, &mut Vec<String>)| {
        for ix in n.get("interactions").and_then(Value::as_array).into_iter().flatten() {
            note(ix.get("to"), used);
            note(ix.get("from"), used);
        }
    };
    note(main.get("hoverVariant"), &mut used);
    note_ix(&main, &mut used, &mut note);
    tree::each(doc, &mut |n| {
        if n.get("componentId").is_some_and(|c| c == main_id) {
            note(n.get("values"), &mut used);
            note(n.get("hoverVariant"), &mut used);
            note_ix(n, &mut used, &mut note);
        }
        for o in n.get("overrides").and_then(Value::as_object).into_iter().flat_map(|o| o.values()) {
            note(o.get("values"), &mut used);
        }
    });
    let own = main_values(&main);
    update_main(doc, main_id, &mut |n| {
        n.insert("values".into(), Value::Object(own.clone()));
        let list: Vec<Value> = props(n)
            .into_iter()
            .map(|mut p| {
                if p.get("type").is_some_and(|t| t == "variant") {
                    let name = s(p.get("name"));
                    let kept: Vec<Value> =
                        prop_values(p.as_object().unwrap_or(&Map::new())).into_iter().filter(|v| used.contains(&format!("{name}={}", s(Some(v))))).collect();
                    p["values"] = Value::Array(kept);
                }
                p
            })
            .collect();
        n.insert("props".into(), Value::Array(list));
    });
}

/// Every stored set of values that picks from the main's variant properties, rewritten by `f`.
/// A rewrite of one set of variant values.
type Rewrite<'a> = dyn Fn(&Map<String, Value>) -> Map<String, Value> + 'a;

fn rewrite_values(doc: &mut Value, main_id: &str, f: &Rewrite) {
    let fix = |n: &mut Map<String, Value>, key: &str| {
        if let Some(o) = n.get(key).and_then(Value::as_object) {
            let next = f(o);
            n.insert(key.into(), Value::Object(next));
        }
    };
    let fix_ix = |n: &mut Map<String, Value>| {
        for ix in n.get_mut("interactions").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            for key in ["from", "to"] {
                if let Some(o) = ix.get(key).and_then(Value::as_object) {
                    let next = f(o);
                    ix.insert(key.into(), Value::Object(next));
                }
            }
        }
    };
    tree::each_mut(doc, &mut |n| {
        if n.get("id").is_some_and(|x| x == main_id) {
            fix(n, "values");
            for v in n.get_mut("variants").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
                fix(v, "values");
            }
            fix(n, "hoverVariant");
            fix_ix(n);
        }
        if n.get("type").is_some_and(|t| t == "instance") && n.get("componentId").is_some_and(|c| c == main_id) {
            fix(n, "values");
            fix(n, "hoverVariant");
            fix_ix(n);
        }
    });
}

fn rename_prop(doc: &mut Value, main_id: &str, prop_id: &str, name: &str) -> Result<(), String> {
    let Some(main) = find(doc, main_id) else { return Ok(()) };
    let Some(prop) = find_prop(main, prop_id) else { return Ok(()) };
    let old = s(prop.get("name"));
    if name.is_empty() || name == old {
        return Ok(());
    }
    if props(main).iter().any(|p| p.get("name").is_some_and(|n| n == name)) {
        return Err(format!("\"{name}\" 속성이 이미 있습니다"));
    }
    let is_variant = prop.get("type").is_some_and(|t| t == "variant");
    update_main(doc, main_id, &mut |n| {
        let list: Vec<Value> = props(n)
            .into_iter()
            .map(|mut p| {
                if p.get("id").is_some_and(|x| x == prop_id) {
                    p["name"] = json!(name);
                }
                p
            })
            .collect();
        n.insert("props".into(), Value::Array(list));
    });
    if is_variant {
        rewrite_values(doc, main_id, &|v| v.iter().map(|(k, x)| (if *k == old { name.to_string() } else { k.clone() }, x.clone())).collect());
    }
    Ok(())
}

fn rename_value(doc: &mut Value, main_id: &str, prop_id: &str, from: &str, to: &str) -> Result<(), String> {
    let Some(prop) = find(doc, main_id).and_then(|m| find_prop(m, prop_id)).cloned() else { return Ok(()) };
    if to.is_empty() || from == to {
        return Ok(());
    }
    if prop_values(&prop).iter().any(|v| v == to) {
        return Err(format!("\"{to}\" 값이 이미 있습니다"));
    }
    let name = s(prop.get("name"));
    update_main(doc, main_id, &mut |n| {
        let list: Vec<Value> = props(n)
            .into_iter()
            .map(|mut p| {
                if p.get("id").is_some_and(|x| x == prop_id) {
                    let vs: Vec<Value> = prop_values(p.as_object().unwrap_or(&Map::new())).into_iter().map(|v| if v == from { json!(to) } else { v }).collect();
                    p["values"] = Value::Array(vs);
                }
                p
            })
            .collect();
        n.insert("props".into(), Value::Array(list));
    });
    rewrite_values(doc, main_id, &|v| {
        let mut out = v.clone();
        if v.get(&name).is_some_and(|x| x == from) {
            out.insert(name.clone(), json!(to));
        }
        out
    });
    Ok(())
}

/// Moves a value one place earlier or later; the main keeps the values it showed.
fn move_value(doc: &mut Value, main_id: &str, prop_id: &str, value: &str, delta: i64) {
    let Some(main) = find(doc, main_id) else { return };
    let Some(prop) = find_prop(main, prop_id) else { return };
    let mut list = prop_values(prop);
    let Some(i) = list.iter().position(|v| v == value) else { return };
    let j = i as i64 + delta;
    if j < 0 || j as usize >= list.len() {
        return;
    }
    list.swap(i, j as usize);
    let own = main_values(main);
    update_main(doc, main_id, &mut |n| {
        n.insert("values".into(), Value::Object(own.clone()));
        let next: Vec<Value> = props(n)
            .into_iter()
            .map(|mut p| {
                if p.get("id").is_some_and(|x| x == prop_id) {
                    p["values"] = Value::Array(list.clone());
                }
                p
            })
            .collect();
        n.insert("props".into(), Value::Array(next));
    });
}

/// An instance without the content of one slot.
pub fn without_slot(inst: &mut Map<String, Value>, slot_layer: &str, main: &Map<String, Value>) {
    let kept: Vec<Value> =
        inst.get("children").and_then(Value::as_array).into_iter().flatten().filter(|c| slot_of(main, c).is_none_or(|s| s != slot_layer)).cloned().collect();
    inst.shift_remove("children");
    if !kept.is_empty() {
        inst.insert("children".into(), Value::Array(kept));
    }
}

/// Removes a property. A variant property can go only if every variant stays unique without it.
fn remove_prop(doc: &mut Value, main_id: &str, prop_id: &str) -> Result<(), String> {
    let Some(main) = find(doc, main_id).cloned() else { return Ok(()) };
    let Some(prop) = find_prop(&main, prop_id).cloned() else { return Ok(()) };
    let name = s(prop.get("name"));
    if prop.get("type").is_some_and(|t| t == "variant") {
        let left: Vec<String> = set_entries(&main).into_iter().map(|(_, v)| values_label(&v.into_iter().filter(|(k, _)| *k != name).collect())).collect();
        let mut seen = left.clone();
        seen.sort();
        seen.dedup();
        if seen.len() != left.len() {
            return Err(format!("{name}을 지우면 같은 조합의 베리언트가 생깁니다"));
        }
    }
    update_main(doc, main_id, &mut |n| {
        let list: Vec<Value> = props(n).into_iter().filter(|p| p.get("id").is_none_or(|x| x != prop_id)).collect();
        n.insert("props".into(), Value::Array(list));
    });
    match prop.get("type").and_then(Value::as_str) {
        Some("variant") => {
            rewrite_values(doc, main_id, &|v| v.iter().filter(|(k, _)| **k != name).map(|(k, x)| (k.clone(), x.clone())).collect());
            // Without variant properties the variants cannot be told apart; the last property takes them with it.
            if !find(doc, main_id).is_some_and(is_set) {
                let drop = ["variants", "values", "hoverVariant", "interactions"];
                update_main(doc, main_id, &mut |n| drop.iter().for_each(|k| _ = n.shift_remove(*k)));
                let ids = instances_of(doc, main_id);
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                tree::update(doc, &ids, &mut |n| ["variant", "values", "hoverVariant", "interactions"].iter().for_each(|k| _ = n.shift_remove(*k)));
            }
        }
        Some("slot") => {
            let layer = s(prop.get("layer"));
            let ids = instances_of(doc, main_id);
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            tree::update(doc, &ids, &mut |n| without_slot(n, &layer, &main));
        }
        _ => {}
    }
    Ok(())
}

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    let edit = |f: &mut dyn FnMut(&mut Value) -> Result<Option<String>, String>| -> Result<Value, String> {
        let mut doc = arg(args, "doc")?.clone();
        let id = f(&mut doc)?;
        let mut out = json!({ "doc": doc });
        if let Some(id) = id {
            out["id"] = json!(id);
        }
        Ok(out)
    };
    let main = || str_arg(args, "mainId");
    Some(match op {
        "add_prop" => (|| {
            let (m, kind, layer) = (main()?, str_arg(args, "type")?, args.get("layerId").and_then(Value::as_str));
            edit(&mut |d| Ok(add_prop(d, m, kind, layer)))
        })(),
        "add_variant" => (|| {
            let (m, from) = (main()?, args.get("fromId").and_then(Value::as_str));
            edit(&mut |d| add_variant(d, m, from).map(Some))
        })(),
        "remove_variant" => (|| {
            let (m, v) = (main()?, str_arg(args, "variantId")?);
            edit(&mut |d| {
                remove_variant(d, m, v);
                Ok(None)
            })
        })(),
        "set_variant_values" => (|| {
            let (m, v) = (main()?, args.get("variantId").and_then(Value::as_str));
            let change = arg(args, "change")?.as_object().cloned().unwrap_or_default();
            edit(&mut |d| set_variant_values(d, m, v, &change).map(|_| None))
        })(),
        "rename_prop" => (|| {
            let (m, p, name) = (main()?, str_arg(args, "propId")?, str_arg(args, "name")?);
            edit(&mut |d| rename_prop(d, m, p, name).map(|_| None))
        })(),
        "rename_value" => (|| {
            let (m, p, from, to) = (main()?, str_arg(args, "propId")?, str_arg(args, "from")?, str_arg(args, "to")?);
            edit(&mut |d| rename_value(d, m, p, from, to).map(|_| None))
        })(),
        "move_value" => (|| {
            let (m, p, value) = (main()?, str_arg(args, "propId")?, str_arg(args, "value")?);
            let delta = args.get("delta").and_then(Value::as_i64).unwrap_or(0);
            edit(&mut |d| {
                move_value(d, m, p, value, delta);
                Ok(None)
            })
        })(),
        "remove_prop" => (|| {
            let (m, p) = (main()?, str_arg(args, "propId")?);
            edit(&mut |d| remove_prop(d, m, p).map(|_| None))
        })(),
        // `{ doc: { inst, main }, slotLayer }` → the same with the instance without that slot's content.
        "without_slot" => (|| {
            let mut pair = arg(args, "doc")?.clone();
            let main = pair.get("main").and_then(Value::as_object).cloned().unwrap_or_default();
            let inst = pair.get_mut("inst").and_then(Value::as_object_mut).ok_or("inst가 객체가 아닙니다")?;
            without_slot(inst, str_arg(args, "slotLayer")?, &main);
            Ok(json!({ "doc": pair }))
        })(),
        "values_label" => arg(args, "values").map(|v| json!(values_label(&v.as_object().cloned().unwrap_or_default()))),
        "prop_labels" => Ok(Value::Object(PROP_LABELS.iter().map(|(k, l)| (k.to_string(), json!(l))).collect())),
        "variant_presets" => Ok(json!(VARIANT_PRESETS)),
        "instances_of" => (|| Ok(json!(instances_of(arg(args, "doc")?, main()?))))(),
        _ => return None,
    })
}
