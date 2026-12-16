//! 문구 점검 (text lint): its rules and settings, the stressed design (larger fonts, longer copy), and the problems
//! read from the canvas measurements. Measuring the rendered canvas stays in the page.

use michelangelo_core::modes::{self, Collection};
use michelangelo_core::{js, motion};
use serde_json::{json, Map, Value};

use super::{arg, str_arg};

/// A long string the page kept (`src/core.ts`); never changed here.
const STAND_IN: &str = "\u{0}long:";

const SEVERITIES: [&str; 3] = ["off", "warn", "error"];

struct Rule {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    unit: Option<&'static str>,
    default_value: Option<f64>,
    hint: &'static str,
    /// Rules about the copy itself are checked once, on the real design, not under stress.
    base_only: bool,
}

const RULES: [Rule; 6] = [
    Rule {
        id: "max-lines",
        label: "최대 줄 수",
        description: "문구가 정한 줄 수를 넘지 않아야 합니다",
        unit: Some("줄"),
        default_value: Some(2.0),
        hint: "너비를 Fill로 넓히거나, 문구를 줄이거나, 글씨가 커질 때 배치를 위아래로 바꿔 보세요.",
        base_only: false,
    },
    Rule {
        id: "no-clip",
        label: "잘림 금지",
        description: "부모 프레임이 글자를 잘라 숨기면 안 됩니다",
        unit: None,
        default_value: None,
        hint: "부모 프레임 높이를 Hug로 바꾸거나 텍스트 높이를 Hug로 바꿔 보세요.",
        base_only: false,
    },
    Rule {
        id: "no-overflow",
        label: "상자 넘침 금지",
        description: "문구가 텍스트 상자보다 크면 안 됩니다",
        unit: None,
        default_value: None,
        hint: "텍스트의 너비나 높이를 Hug 또는 Fill로 바꿔 보세요.",
        base_only: false,
    },
    Rule {
        id: "no-escape",
        label: "프레임 이탈 금지",
        description: "문구가 부모 프레임 밖으로 나가면 안 됩니다",
        unit: None,
        default_value: None,
        hint: "부모 프레임을 Hug로 바꾸거나 오토 레이아웃으로 감싸 보세요.",
        base_only: false,
    },
    Rule {
        id: "min-font-size",
        label: "최소 글씨 크기",
        description: "글씨가 정한 크기보다 작으면 안 됩니다",
        unit: Some("px"),
        default_value: Some(12.0),
        hint: "읽기 어려운 크기입니다. 글씨를 키워 보세요.",
        base_only: true,
    },
    Rule {
        id: "max-length",
        label: "최대 글자 수",
        description: "문구가 정한 글자 수를 넘지 않아야 합니다",
        unit: Some("자"),
        default_value: Some(40.0),
        hint: "문구를 더 짧게 다듬어 보세요.",
        base_only: true,
    },
];

fn rule(id: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.id == id)
}

fn rules_json() -> Value {
    let mut out = Map::new();
    for r in &RULES {
        let mut o = json!({ "label": r.label, "description": r.description, "hint": r.hint });
        if let Some(u) = r.unit {
            o["unit"] = json!(u);
        }
        if let Some(d) = r.default_value {
            o["defaultValue"] = json!(d);
        }
        if r.base_only {
            o["baseOnly"] = json!(true);
        }
        out.insert(r.id.into(), o);
    }
    Value::Object(out)
}

fn default_lint() -> Value {
    json!({
        "rules": { "max-lines": "off", "no-clip": "error", "no-overflow": "error", "no-escape": "warn", "min-font-size": ["warn", 12], "max-length": "off" },
        "fontScales": [1, 1.5, 2],
        "lengthScales": [1, 1.5],
    })
}

fn is_setting(v: &Value) -> bool {
    match v {
        Value::String(s) => SEVERITIES.contains(&s.as_str()),
        Value::Array(a) => a.len() == 2 && a[0].as_str().is_some_and(|s| SEVERITIES.contains(&s)) && a[1].as_f64().is_some_and(|n| n >= 0.0),
        _ => false,
    }
}

/// Reads `textLint` from the document, falling back to defaults and listing anything it had to ignore.
fn read_config(raw: Option<&Value>) -> (Value, Vec<String>) {
    let defaults = default_lint();
    let mut errors = Vec::new();
    let mut rules = defaults["rules"].as_object().cloned().unwrap_or_default();
    for (id, setting) in raw.and_then(|r| r.get("rules")).and_then(Value::as_object).into_iter().flatten() {
        if rule(id).is_none() {
            errors.push(format!("알 수 없는 규칙 \"{id}\"은 무시했습니다"));
        } else if !is_setting(setting) {
            errors.push(format!("규칙 \"{id}\"의 값이 올바르지 않아 기본값을 씁니다 (예: \"error\" 또는 [\"error\", 2])"));
        } else {
            rules.insert(id.clone(), setting.clone());
        }
    }
    let mut scales = |key: &str| -> Value {
        match raw.and_then(|r| r.get(key)) {
            None => defaults[key].clone(),
            Some(Value::Array(list)) if !list.is_empty() && list.iter().all(|n| n.as_f64().is_some_and(|n| (1.0..=4.0).contains(&n))) => {
                Value::Array(list.clone())
            }
            Some(_) => {
                errors.push(format!("{key}는 1~4 사이 숫자 배열이어야 해서 기본값을 씁니다"));
                defaults[key].clone()
            }
        }
    };
    let font = scales("fontScales");
    let length = scales("lengthScales");
    (json!({ "rules": rules, "fontScales": font, "lengthScales": length }), errors)
}

/// Each rule's severity and number for a layer: its own `lint` settings over the document's.
fn rules_for(lint: Option<&Value>, config: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    for r in &RULES {
        let base = config.get("rules").and_then(|x| x.get(r.id)).cloned().unwrap_or_else(|| json!("off"));
        let local = lint.and_then(|l| l.get(r.id));
        let setting = match local {
            // A bare number on a layer means "this rule, with this number, at the document's severity (or error)".
            Some(Value::Number(n)) => {
                let sev = match &base {
                    Value::Array(a) => a[0].clone(),
                    v if v == "off" => json!("error"),
                    v => v.clone(),
                };
                json!([sev, n])
            }
            Some(v) if is_setting(v) => v.clone(),
            _ => base,
        };
        let (severity, value) = match setting {
            Value::Array(a) => (a[0].clone(), a.get(1).cloned()),
            s => (s, r.default_value.map(|d| json!(d))),
        };
        let mut o = json!({ "severity": severity });
        if let Some(v) = value {
            o["value"] = v;
        }
        out.insert(r.id.into(), o);
    }
    out
}

/// The document's 글자 배율 collection (one with `fontScale`), when it has one.
fn scale_collection(doc: &Map<String, Value>) -> Option<Collection> {
    modes::collections(doc).into_iter().find(|c| !c.font_scale.is_empty() && c.extends.is_none())
}

/// The stress of rendering a 글자 배율 mode: px font sizes grow by its scale over the first mode's.
fn mode_stress(c: &Value, mode: &str, length_scale: f64) -> Value {
    let scale = |m: Option<&str>| m.and_then(|m| c.get("fontScale")?.get(m)?.as_f64());
    let base = scale(c.get("modes").and_then(|m| m.get(0)).and_then(Value::as_str)).unwrap_or(1.0);
    let font = motion::math_round((scale(Some(mode)).unwrap_or(1.0) / base) * 100.0) / 100.0;
    json!({ "fontScale": font, "lengthScale": length_scale, "textMode": mode })
}

/// Lengthens a string by repeating its own words, so the added copy wraps like the original.
pub fn lengthen(text: &str, scale: f64) -> String {
    if scale <= 1.0 || text.trim().is_empty() {
        return text.to_string();
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let target = motion::math_round(units.len() as f64 * scale) as usize;
    // Words and the spaces between them, as `text.split(/(\s+)/)` gives them.
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_space = false;
    for ch in text.chars() {
        let space = ch.is_whitespace();
        if space != in_space {
            words.push(std::mem::take(&mut cur));
            in_space = space;
        }
        cur.push(ch);
    }
    words.push(cur);
    let mut out: Vec<u16> = units.clone();
    let mut i = 0;
    while out.len() < target {
        // Separate each repeat from the last so the added copy wraps between words, like real copy.
        if i == 0 && !out.last().is_some_and(|c| char::from_u32(u32::from(*c)).is_some_and(char::is_whitespace)) {
            out.push(u16::from(b' '));
        }
        out.extend(words[i].encode_utf16());
        i = (i + 1) % words.len();
    }
    out.truncate(target);
    String::from_utf16_lossy(&out)
}

const DEFAULT_FONT_SIZE: f64 = 16.0;

/// A copy of the design with fonts and copy stressed, walking every object so overrides change with their layers.
fn stress_doc(doc: &mut Value, font_scale: f64, length_scale: f64) {
    if font_scale == 1.0 && length_scale == 1.0 {
        return;
    }
    fn walk(v: &mut Value, key: Option<&str>, font: f64, length: f64) {
        match v {
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, None, font, length)),
            Value::Object(o) => {
                let keys: Vec<String> = o.keys().cloned().collect();
                for k in keys {
                    if let Some(x) = o.get_mut(&k) {
                        walk(x, Some(&k), font, length);
                    }
                }
                if key != Some("style") {
                    if let Some(t) = o.get("text").and_then(Value::as_str).filter(|t| !t.starts_with(STAND_IN)) {
                        let longer = lengthen(t, length);
                        o.insert("text".into(), json!(longer));
                    }
                }
                let is_text = o.get("type").is_some_and(|t| t == "text");
                match o.get_mut("style") {
                    Some(Value::Object(style)) if style.get("fontSize").is_some_and(Value::is_number) => {
                        let size = style["fontSize"].as_f64().unwrap_or(DEFAULT_FONT_SIZE);
                        style.insert("fontSize".into(), json!(motion::math_round(size * font * 10.0) / 10.0));
                    }
                    Some(Value::Object(style)) if is_text => {
                        style.insert("fontSize".into(), json!(DEFAULT_FONT_SIZE * font));
                    }
                    None if is_text => {
                        o.insert("style".into(), json!({ "fontSize": DEFAULT_FONT_SIZE * font }));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    walk(doc, None, font_scale, length_scale);
}

/// The first `n` UTF-16 units of a string, as JavaScript's `slice(0, n)` cuts it.
fn utf16_prefix(s: &str, n: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(n).collect::<Vec<_>>())
}

/// A layer's name for messages: its name, else its copy, else its id, cut at 20 characters.
fn display_name(node: Option<&Value>, id: &str) -> String {
    let text = node.and_then(|n| n.get("text")).and_then(Value::as_str).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "));
    let own = node.and_then(|n| n.get("name")).and_then(Value::as_str).filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("text") && *n != "텍스트");
    let name = own.map(str::to_string).or(text.filter(|t| !t.is_empty())).unwrap_or_else(|| id.to_string());
    if name.encode_utf16().count() > 20 {
        format!("{}…", utf16_prefix(&name, 19))
    } else {
        name
    }
}

/// Korean particles depend on whether the name ends in a final consonant; both forms when it is not Hangul.
fn josa(word: &str, with_batchim: &str, without: &str) -> String {
    let last = word.encode_utf16().last().map_or(0, i64::from) - 0xac00;
    if !(0..=11171).contains(&last) {
        return format!("{with_batchim}({without})");
    }
    if last % 28 != 0 { with_batchim } else { without }.to_string()
}

fn px(n: f64) -> String {
    format!("{}px", js::num(motion::math_round(n)))
}

/// Problems from canvas measurements under one stress.
fn lint(items: &[Value], stress: &Value, config: &Value) -> Vec<Value> {
    let f = |k: &str| stress.get(k).and_then(Value::as_f64).unwrap_or(1.0);
    let base = f("fontScale") == 1.0 && f("lengthScale") == 1.0;
    let text_mode = stress.get("textMode").and_then(Value::as_str).unwrap_or_default();
    let mut out = Vec::new();
    for (index, m) in items.iter().enumerate() {
        let id = m.get("id").and_then(Value::as_str).unwrap_or_default();
        let node = m.get("node").filter(|n| !n.is_null());
        let rules = rules_for(node.and_then(|n| n.get("lint")), config);
        let name = display_name(node, id);
        let quoted = format!("'{name}'");
        let context = m.get("context").cloned().unwrap_or(Value::Null);
        let mut add = |rule_id: &str, message: String| {
            let r = &rules[rule_id];
            let severity = r["severity"].as_str().unwrap_or("off");
            if severity == "off" || (rule(rule_id).is_some_and(|x| x.base_only) && !base) {
                return;
            }
            out.push(json!({
                "index": index,
                "key": format!("{}/{id}/{rule_id}/{text_mode}{}/{}", context.as_str().unwrap_or_default(), js::num(f("fontScale")), js::num(f("lengthScale"))),
                "id": id, "context": context, "rule": rule_id, "severity": severity, "message": message,
                "hint": rule(rule_id).map_or("", |x| x.hint),
            }));
        };
        let num = |k: &str| m.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let value = |r: &str| rules[r].get("value").and_then(Value::as_f64);
        if let Some(max) = value("max-lines").filter(|max| num("lines") > *max) {
            add("max-lines", format!("{quoted} 문구가 {}줄로 넘어가요. 최대 {}줄까지 허용돼요.", js::num(num("lines")), js::num(max)));
        }
        if let Some(esc) = m.get("escape").filter(|e| e.is_object()) {
            let frame = esc.get("frameName").and_then(Value::as_str).unwrap_or_default();
            let amount = px(esc.get("amount").and_then(Value::as_f64).unwrap_or(0.0));
            if esc.get("clipped").is_some_and(|c| c == true) {
                add("no-clip", format!("{quoted} 문구 끝이 '{frame}' 프레임에 {amount}만큼 잘려 보이지 않아요."));
            } else {
                add("no-escape", format!("{quoted} 문구가 '{frame}' 프레임 밖으로 {amount} 나가요."));
            }
        }
        if num("overflow") != 0.0 {
            add("no-overflow", format!("{quoted} 문구가 텍스트 상자보다 {} 커요.", px(num("overflow"))));
        }
        if let Some(min) = value("min-font-size").filter(|min| num("fontSize") < *min) {
            add("min-font-size", format!("{quoted} 글씨가 {}로, 최소 {}보다 작아요.", px(num("fontSize")), px(min)));
        }
        let chars = node.and_then(|n| n.get("text")).and_then(Value::as_str).map_or(0, |t| t.chars().count());
        if let Some(max) = value("max-length").filter(|max| chars as f64 > *max) {
            add("max-length", format!("{quoted}{} {chars}자로, 최대 {}자를 넘어요.", josa(&name, "은", "는"), js::num(max)));
        }
    }
    out
}

/// "글씨 150% · 문구 1.5배", or "원래 디자인".
fn describe_stress(stress: &Value) -> String {
    let f = |k: &str| stress.get(k).and_then(Value::as_f64).unwrap_or(1.0);
    let mut parts = Vec::new();
    match stress.get("textMode").and_then(Value::as_str).filter(|m| !m.is_empty()) {
        Some(m) => parts.push(format!("{} 모드", modes::mode_label(m))),
        None if f("fontScale") != 1.0 => parts.push(format!("글씨 {}%", js::num(motion::math_round(f("fontScale") * 100.0)))),
        None => {}
    }
    if f("lengthScale") != 1.0 {
        parts.push(format!("문구 {}배", js::num(f("lengthScale"))));
    }
    if parts.is_empty() {
        "원래 디자인".into()
    } else {
        parts.join(" · ")
    }
}

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match op {
        "text_rules" => Ok(rules_json()),
        "text_lint_default" => Ok(default_lint()),
        "text_lint_config" => Ok({
            let (config, errors) = read_config(args.get("textLint"));
            json!({ "config": config, "errors": errors })
        }),
        "text_rules_for" => arg(args, "config").map(|c| Value::Object(rules_for(args.get("lint"), c))),
        // `{ doc }` (the mode part) → the 글자 배율 collection or null.
        "scale_collection" => Ok(args.get("doc").and_then(Value::as_object).and_then(scale_collection).map_or(Value::Null, |c| {
            let mut v = c.to_json();
            if c.media.is_empty() {
                if let Some(o) = v.as_object_mut() {
                    o.shift_remove("media");
                }
            }
            v
        })),
        // `{ collection, mode, lengthScale }`.
        "mode_stress" => {
            (|| Ok(mode_stress(arg(args, "collection")?, str_arg(args, "mode")?, args.get("lengthScale").and_then(Value::as_f64).unwrap_or(1.0))))()
        }
        "lengthen" => (|| Ok(json!(lengthen(str_arg(args, "text")?, args.get("scale").and_then(Value::as_f64).unwrap_or(1.0)))))(),
        // `{ doc, fontScale, lengthScale, textMode? }` → `{ doc }` stressed (and showing that 글자 배율 mode).
        "stress_doc" => (|| {
            let mut doc = arg(args, "doc")?.clone();
            if let Some(mode) = args.get("textMode").and_then(Value::as_str).filter(|m| !m.is_empty()) {
                if let Some(c) = doc.as_object().and_then(scale_collection) {
                    let picks = doc.as_object_mut().ok_or("doc가 객체가 아닙니다")?.entry(modes::MODES).or_insert_with(|| json!({}));
                    if !picks.is_object() {
                        *picks = json!({});
                    }
                    picks[c.id.as_str()] = json!(mode);
                }
            }
            stress_doc(&mut doc, args.get("fontScale").and_then(Value::as_f64).unwrap_or(1.0), args.get("lengthScale").and_then(Value::as_f64).unwrap_or(1.0));
            Ok(json!({ "doc": doc }))
        })(),
        "display_name" => (|| Ok(json!(display_name(args.get("node").filter(|n| !n.is_null()), str_arg(args, "id")?))))(),
        // `{ items: [measurement + node + escape.frameName], stress, config }` → problems with `index`.
        "lint_texts" => (|| Ok(json!(lint(arg(args, "items")?.as_array().map(Vec::as_slice).unwrap_or(&[]), arg(args, "stress")?, arg(args, "config")?))))(),
        "describe_stress" => arg(args, "stress").map(|s| json!(describe_stress(s))),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_is_lengthened_by_its_own_words() {
        assert_eq!(lengthen("가입하기 버튼", 1.5), "가입하기 버튼 가입하");
        assert_eq!(lengthen("abc", 2.0), "abc ab");
        assert_eq!(lengthen("hi", 1.0), "hi");
    }

    #[test]
    fn names_and_particles() {
        assert_eq!(josa("버튼", "은", "는"), "은");
        assert_eq!(josa("하기", "은", "는"), "는");
        assert_eq!(josa("Sign up", "은", "는"), "은(는)");
        assert_eq!(display_name(Some(&json!({ "name": "Text", "text": "  가입   하기 " })), "t"), "가입 하기");
    }
}
