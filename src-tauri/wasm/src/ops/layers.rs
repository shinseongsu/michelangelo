//! Small rules about one layer: media playback settings and sources, CSS lengths, and check rules turned off on it.

use michelangelo_core::media;
use serde_json::{json, Map, Value};

use super::tree;
use super::{arg, str_arg};

/// A CSS length as a number and its unit: `16` → 16 px, `".01em"` → 0.01 em, `"2px"` → 2 px; anything else is 0 px.
pub fn parse_length(value: &Value) -> (f64, String) {
    if let Some(n) = value.as_f64() {
        return (if n.is_finite() { n } else { 0.0 }, "px".into());
    }
    let Some(s) = value.as_str().map(str::trim) else { return (0.0, "px".into()) };
    let unit = ["px", "rem", "em", "%"].iter().find(|u| s.ends_with(*u)).copied();
    let number = unit.map_or(s, |u| &s[..s.len() - u.len()]);
    let digits = number.strip_prefix('-').unwrap_or(number);
    let well_formed = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && digits.matches('.').count() <= 1
        && digits != "."
        && !(digits.starts_with('.') && digits.len() == 1);
    match number.parse::<f64>() {
        Ok(n) if well_formed => (n, unit.unwrap_or("px").to_string()),
        _ => (0.0, "px".into()),
    }
}

/// The check rules a layer's `lint` turned off (not the 문구 점검 numbers).
fn rules_off(lint: Option<&Value>) -> Vec<String> {
    lint.and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, v)| *v == "off" || v.as_array().and_then(|a| a.first()).is_some_and(|f| f == "off"))
        .map(|(k, _)| k.clone())
        .collect()
}

/// Changes a layer's `lint`, dropping it when it ends up empty.
fn with_lint(n: &mut Map<String, Value>, change: &dyn Fn(&mut Map<String, Value>)) {
    let mut lint = n.get("lint").and_then(Value::as_object).cloned().unwrap_or_default();
    change(&mut lint);
    n.shift_remove("lint");
    if !lint.is_empty() {
        n.insert("lint".into(), Value::Object(lint));
    }
}

/// The layer a finding's setting goes on: the layer itself, or the instance on the canvas for a layer inside one.
fn lint_target(id: &str) -> &str {
    id.split(michelangelo_core::resolve::SEP).next().unwrap_or(id)
}

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match op {
        // `{ node: { type, media } }` with a poster cut to its start → the settings with defaults.
        "media_options" => arg(args, "node").map(|n| {
            let o = media::media_options(n.as_object().unwrap_or(&Map::new()));
            json!({
                "autoplay": o.autoplay, "loop": o.looped, "muted": o.muted, "controls": o.controls, "fit": o.fit, "speed": o.speed,
                "poster": o.poster.is_some(), "artboard": o.artboard, "stateMachine": o.state_machine, "animation": o.animation,
            })
        }),
        // `{ type, src }` (the start of the source) → whether that kind may use it.
        "media_src_ok" => (|| {
            let node = Map::from_iter([("type".to_string(), json!(str_arg(args, "type")?)), ("src".to_string(), json!(str_arg(args, "src")?))]);
            Ok(json!(media::media_src(&node).is_some()))
        })(),
        "lottie_aspect" => str_arg(args, "fit").map(|f| json!(media::lottie_aspect(f))),
        "parse_length" => Ok({
            let (n, unit) = parse_length(args.get("value").unwrap_or(&Value::Null));
            json!({ "n": n, "unit": unit })
        }),
        "rules_off" => Ok(json!(rules_off(args.get("lint")))),
        // `{ doc, nodeId, rule }`: turns a rule off for the layer a finding is on.
        "turn_rule_off" => (|| {
            let (target, rule) = (lint_target(str_arg(args, "nodeId")?).to_string(), str_arg(args, "rule")?);
            let mut doc = arg(args, "doc")?.clone();
            tree::update(&mut doc, &[&target], &mut |n| with_lint(n, &|l| _ = l.insert(rule.into(), json!("off"))));
            Ok(json!({ "doc": doc }))
        })(),
        // `{ doc, layerId, rule }`: takes a layer's setting away, so the document's rule applies again.
        "clear_rule" => (|| {
            let (layer, rule) = (str_arg(args, "layerId")?, str_arg(args, "rule")?);
            let mut doc = arg(args, "doc")?.clone();
            tree::update(&mut doc, &[layer], &mut |n| with_lint(n, &|l| _ = l.shift_remove(rule)));
            Ok(json!({ "doc": doc }))
        })(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_keep_their_unit() {
        assert_eq!(parse_length(&json!(16)), (16.0, "px".into()));
        assert_eq!(parse_length(&json!(".01em")), (0.01, "em".into()));
        assert_eq!(parse_length(&json!(" -2px ")), (-2.0, "px".into()));
        assert_eq!(parse_length(&json!("1.5rem")), (1.5, "rem".into()));
        assert_eq!(parse_length(&json!("3.")), (3.0, "px".into()));
        assert_eq!(parse_length(&json!("abc")), (0.0, "px".into()));
        assert_eq!(parse_length(&json!(".")), (0.0, "px".into()));
        assert_eq!(parse_length(&json!("1e3")), (0.0, "px".into()));
    }
}
