//! Component sets: which variant an instance shows, which it switches to on hover, and every
//! variant it can reach through its interactions.

use serde_json::{Map, Value};

use crate::js;

pub type Values = Map<String, Value>;

/// `undefined` for the main itself, else a variant id.
pub type State = Option<String>;

pub fn variant_props(main: &Map<String, Value>) -> Vec<&Map<String, Value>> {
    main.get("props")
        .and_then(Value::as_array)
        .map(|p| p.iter().filter_map(Value::as_object).filter(|p| p.get("type").is_some_and(|t| t == "variant")).collect())
        .unwrap_or_default()
}

fn variants(main: &Map<String, Value>) -> &[Value] {
    main.get("variants").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn has_variant(main: &Map<String, Value>, id: &str) -> bool {
    variants(main).iter().any(|v| v.get("id").is_some_and(|x| x == id))
}

/// The main's own combination; a property it leaves out takes its first value.
pub fn main_values(main: &Map<String, Value>) -> Values {
    let mut out = Values::new();
    for p in variant_props(main) {
        let name = js::string(p.get("name"));
        let own = js::nullish(main.get("values").and_then(|v| v.get(&name))).or_else(|| p.get("values").and_then(|v| v.get(0)));
        insert(&mut out, name, own);
    }
    out
}

/// `out[key] = value`; JavaScript's `undefined` (a property without values) compares like `null` here.
fn insert(out: &mut Values, key: String, value: Option<&Value>) {
    out.insert(key, value.cloned().unwrap_or(Value::Null));
}

/// A full combination: `values` with every property it leaves out taken from the main.
pub fn fill(main: &Map<String, Value>, values: Option<&Value>) -> Values {
    let own = main_values(main);
    own.iter().map(|(k, v)| (k.clone(), js::nullish(values.and_then(|x| x.get(k))).cloned().unwrap_or_else(|| v.clone()))).collect()
}

/// Variant id (`None` for the main) with its full combination, in canvas order.
pub fn set_entries(main: &Map<String, Value>) -> Vec<(State, Values)> {
    let mut out = vec![(None, main_values(main))];
    for v in variants(main) {
        out.push((v.get("id").map(|id| js::string(Some(id))), fill(main, v.get("values"))));
    }
    out
}

/// Every variant (and the main, as `None`) whose values include all of `some`; properties left out
/// of `some` may have any value.
pub fn states_with(main: &Map<String, Value>, some: &Values) -> Vec<State> {
    set_entries(main).into_iter().filter(|(_, values)| some.iter().all(|(k, v)| values.get(k) == Some(v))).map(|(id, _)| id).collect()
}

/// The variant showing `wanted`, or the closest one (most matching properties, earliest first).
pub fn match_variant(main: &Map<String, Value>, wanted: &Values) -> (State, bool) {
    let target = fill(main, Some(&Value::Object(wanted.clone())));
    let mut best: (State, i64) = (None, -1);
    for (id, values) in set_entries(main) {
        let score = target.iter().filter(|(k, v)| values.get(*k) == Some(*v)).count() as i64;
        if score > best.1 {
            best = (id, score);
        }
    }
    (best.0, best.1 == target.len() as i64)
}

/// The combination an instance asks for: its `values`, or those of the variant it names.
pub fn wanted_values(main: &Map<String, Value>, inst: &Map<String, Value>) -> Values {
    if js::truthy(inst.get("values")) {
        return fill(main, inst.get("values"));
    }
    let named = variants(main).iter().find(|x| x.get("id") == inst.get("variant"));
    fill(main, named.and_then(|v| v.get("values")))
}

/// Which variant an instance shows, by id (`None` for the main itself).
pub fn shown_variant(main: &Map<String, Value>, inst: &Map<String, Value>) -> State {
    if !js::truthy(inst.get("values")) && js::truthy(inst.get("variant")) {
        if let Some(v) = inst.get("variant").and_then(Value::as_str).filter(|v| has_variant(main, v)) {
            return Some(v.to_string());
        }
    }
    match_variant(main, &wanted_values(main, inst)).0
}

pub(crate) fn merged(base: Values, change: Option<&Value>) -> Values {
    let mut out = base;
    if let Some(change) = change.and_then(Value::as_object) {
        for (k, v) in js::entries(change) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// The variant an instance switches to while hovered, if it has one.
pub fn hover_target(main: &Map<String, Value>, inst: &Map<String, Value>) -> State {
    let hover = js::nullish(inst.get("hoverVariant")).or(main.get("hoverVariant"))?;
    if let Some(id) = hover.as_str() {
        return has_variant(main, id).then(|| id.to_string());
    }
    let (id, exact) = match_variant(main, &merged(wanted_values(main, inst), Some(hover)));
    if exact {
        id
    } else {
        None
    }
}

/// The variant `to` leads to from `from`; outer `None` when none matches exactly.
fn target_of(main: &Map<String, Value>, from: &State, to: &Value) -> Option<State> {
    if let Some(id) = to.as_str() {
        return has_variant(main, id).then(|| Some(id.to_string()));
    }
    let values = set_entries(main).into_iter().find(|(id, _)| id == from).map(|(_, v)| v).unwrap_or_default();
    let (id, exact) = match_variant(main, &merged(values, Some(to)));
    exact.then_some(id)
}

fn is_at(main: &Map<String, Value>, state: &State, from: Option<&Value>) -> bool {
    let Some(from) = from else { return true };
    if let Some(id) = from.as_str() {
        return state.as_deref() == Some(id);
    }
    let values = set_entries(main).into_iter().find(|(id, _)| id == state).map(|(_, v)| v).unwrap_or_default();
    from.as_object().is_none_or(|f| js::entries(f).into_iter().all(|(k, v)| values.get(k) == Some(v)))
}

/// One interaction and which state leads to which (`go[i] = j`).
pub struct Move {
    pub ix: Value,
    pub go: Vec<(usize, usize)>,
}

/// Every variant an instance can reach through its interactions, starting with the one it shows,
/// and for each interaction which state leads to which. At most 24 states.
pub fn reachable_states(main: &Map<String, Value>, inst: &Map<String, Value>) -> Option<(Vec<State>, Vec<Move>)> {
    let list = js::nullish(inst.get("interactions")).or_else(|| js::nullish(main.get("interactions"))).and_then(Value::as_array)?;
    let mut moves: Vec<Move> = list.iter().filter(|ix| ix.is_object()).map(|ix| Move { ix: ix.clone(), go: vec![] }).collect();
    if moves.is_empty() {
        return None;
    }
    let mut states: Vec<State> = vec![shown_variant(main, inst)];
    let mut i = 0;
    while i < states.len() && states.len() <= 24 {
        for m in moves.iter_mut() {
            let Some(to) = m.ix.get("to") else { continue };
            if !is_at(main, &states[i], m.ix.get("from")) {
                continue;
            }
            let Some(target) = target_of(main, &states[i], to) else { continue };
            if target == states[i] {
                continue;
            }
            let j = match states.iter().position(|s| *s == target) {
                Some(j) => j,
                None => {
                    states.push(target);
                    states.len() - 1
                }
            };
            m.go.push((i, j));
        }
        i += 1;
    }
    Some((states, moves))
}

/// Slot layer a slot child goes in: its own `slot`, or the main's first slot.
pub fn slot_of(main: &Map<String, Value>, child: &Value) -> Option<Value> {
    if let Some(slot) = js::nullish(child.get("slot")) {
        return Some(slot.clone());
    }
    let props = main.get("props").and_then(Value::as_array)?;
    props.iter().find(|p| p.get("type").is_some_and(|t| t == "slot")).and_then(|p| p.get("layer")).cloned()
}
