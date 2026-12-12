//! Validation of a layer's motion and navigation fields; component references are checked by the
//! document validation.

use serde_json::{Map, Value};

use crate::js;
use crate::motion::{APPEAR_PRESETS, APPEAR_TRIGGERS, EASE_NAMES, INTERACTION_TRIGGERS, MOTION_KEYS, PAGE_TRANSITIONS};

fn one_of(list: &[&str], v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| list.contains(&s))
}

fn finite(v: Option<&Value>) -> bool {
    js::finite(v).is_some()
}

pub fn transition_errors(t: Option<&Value>, where_: &str) -> Vec<String> {
    let Some(t) = t else { return vec![] };
    let Some(t) = t.as_object() else { return vec![format!("{where_}: transition은 객체여야 합니다")] };
    let mut errors = Vec::new();
    if !one_of(&["spring", "ease", "instant"], t.get("type")) {
        errors.push(format!("{where_}: transition.type은 spring, ease, instant 중 하나여야 합니다"));
    }
    for key in ["stiffness", "damping", "mass", "bounce", "duration", "delay"] {
        if t.contains_key(key) && !js::finite(t.get(key)).is_some_and(|n| n >= 0.0) {
            errors.push(format!("{where_}: transition.{key}는 0 이상의 숫자여야 합니다"));
        }
    }
    if js::finite(t.get("bounce")).is_some_and(|b| b > 1.0) {
        errors.push(format!("{where_}: transition.bounce는 0에서 1 사이여야 합니다"));
    }
    if let Some(ease) = t.get("ease") {
        let points = ease.as_array().is_some_and(|a| a.len() == 4 && a.iter().all(|v| finite(Some(v))));
        if !one_of(&EASE_NAMES, Some(ease)) && !points {
            errors.push(format!("{where_}: transition.ease는 {} 또는 [x1, y1, x2, y2]여야 합니다", EASE_NAMES.join(", ")));
        }
    }
    errors
}

fn values_errors(v: Option<&Value>, where_: &str, required: bool) -> Vec<String> {
    let Some(v) = v else { return if required { vec![format!("{where_}: 값 객체가 필요합니다")] } else { vec![] } };
    let Some(v) = v.as_object() else { return vec![format!("{where_}: 객체여야 합니다")] };
    values_map_errors(js::entries(v).into_iter(), where_)
}

fn values_map_errors<'a>(entries: impl Iterator<Item = (&'a String, &'a Value)>, where_: &str) -> Vec<String> {
    entries
        .filter_map(|(k, x)| {
            if !MOTION_KEYS.contains(&k.as_str()) {
                Some(format!("{where_}.{k}: {}만 쓸 수 있습니다", MOTION_KEYS.join(", ")))
            } else if !finite(Some(x)) {
                Some(format!("{where_}.{k}: 숫자여야 합니다"))
            } else {
                None
            }
        })
        .collect()
}

fn numbers(o: &Map<String, Value>, keys: &[&str], where_: &str) -> Vec<String> {
    keys.iter().filter(|k| o.contains_key(**k) && !finite(o.get(**k))).map(|k| format!("{where_}.{k}: 숫자여야 합니다")).collect()
}

fn booleans(o: &Map<String, Value>, keys: &[&str], where_: &str) -> Vec<String> {
    keys.iter().filter(|k| o.get(**k).is_some_and(|v| !v.is_boolean())).map(|k| format!("{where_}.{k}: true 또는 false여야 합니다")).collect()
}

fn strings(o: &Map<String, Value>, keys: &[&str], where_: &str) -> Vec<String> {
    keys.iter().filter(|k| o.get(**k).is_some_and(|v| !v.is_string())).map(|k| format!("{where_}.{k}: 문자열이어야 합니다")).collect()
}

fn effect_errors(h: Option<&Value>, where_: &str) -> Vec<String> {
    let Some(h) = h else { return vec![] };
    let Some(h) = h.as_object() else { return vec![format!("{where_}: 객체여야 합니다")] };
    let mut out = numbers(h, &["scale", "opacity", "x", "y", "rotate"], where_);
    out.extend(strings(h, &["background", "boxShadow"], where_));
    out.extend(transition_errors(h.get("transition"), where_));
    out
}

pub fn page_transition_errors(p: Option<&Value>, where_: &str) -> Vec<String> {
    let Some(p) = p else { return vec![] };
    let Some(p) = p.as_object() else { return vec![format!("{where_}: 객체여야 합니다")] };
    let mut out = Vec::new();
    if !one_of(&PAGE_TRANSITIONS, p.get("type")) {
        out.push(format!("{where_}.type: {} 중 하나여야 합니다", PAGE_TRANSITIONS.join(", ")));
    }
    out.extend(transition_errors(p.get("transition"), where_));
    out
}

/// A `scrollSection` name: no spaces (as `\s`), quotes, angle brackets, or `#`.
fn section_name(s: &str) -> bool {
    !s.is_empty() && !s.chars().any(|c| js::is_space(c) || "\"'<>#".contains(c))
}

/// Checks a node's motion and navigation fields.
pub fn motion_errors(n: &Map<String, Value>, where_: &str, top_level: bool) -> Vec<String> {
    let mut errors = effect_errors(n.get("hover"), &format!("{where_}.hover"));
    errors.extend(effect_errors(n.get("press"), &format!("{where_}.press")));
    let kind = n.get("type");
    let is_type = |t: &str| kind.is_some_and(|k| k == t);
    if let Some(a) = n.get("appear") {
        let w = format!("{where_}.appear");
        if let Some(a) = a.as_object() {
            if !one_of(&APPEAR_TRIGGERS, a.get("trigger")) {
                errors.push(format!("{w}.trigger: {} 중 하나여야 합니다", APPEAR_TRIGGERS.join(", ")));
            }
            if a.contains_key("preset") && !one_of(&APPEAR_PRESETS, a.get("preset")) {
                errors.push(format!("{w}.preset: {} 중 하나여야 합니다", APPEAR_PRESETS.join(", ")));
            }
            let skip = ["trigger", "preset", "duration", "delay", "threshold", "offset", "replay", "exit", "transition"];
            errors.extend(values_map_errors(js::entries(a).into_iter().filter(|(k, _)| !skip.contains(&k.as_str())), &w));
            errors.extend(numbers(a, &["duration", "delay", "threshold", "offset"], &w));
            errors.extend(booleans(a, &["replay"], &w));
            errors.extend(values_errors(a.get("exit"), &format!("{w}.exit"), false));
            errors.extend(transition_errors(a.get("transition"), &w));
            if js::finite(a.get("threshold")).is_some_and(|t| !(0.0..=1.0).contains(&t)) {
                errors.push(format!("{w}.threshold: 0에서 1 사이여야 합니다"));
            }
        } else {
            errors.push(format!("{w}: 객체여야 합니다"));
        }
    }
    if let Some(l) = n.get("loop") {
        let w = format!("{where_}.loop");
        if let Some(l) = l.as_object() {
            if l.contains_key("type") && !one_of(&["loop", "mirror"], l.get("type")) {
                errors.push(format!("{w}.type: loop 또는 mirror여야 합니다"));
            }
            errors.extend(values_errors(l.get("to"), &format!("{w}.to"), true));
            errors.extend(transition_errors(l.get("transition"), &w));
        } else {
            errors.push(format!("{w}: 객체여야 합니다"));
        }
    }
    if let Some(s) = n.get("scrollTransform") {
        let w = format!("{where_}.scrollTransform");
        if let Some(s) = s.as_object() {
            if s.contains_key("trigger") && !one_of(&["layer", "page"], s.get("trigger")) {
                errors.push(format!("{w}.trigger: layer 또는 page여야 합니다"));
            }
            errors.extend(numbers(s, &["start", "end"], &w));
            errors.extend(values_errors(s.get("from"), &format!("{w}.from"), true));
            errors.extend(values_errors(s.get("to"), &format!("{w}.to"), true));
        } else {
            errors.push(format!("{w}: 객체여야 합니다"));
        }
    }
    if n.contains_key("scrollSpeed") && !finite(n.get("scrollSpeed")) {
        errors.push(format!("{where_}.scrollSpeed: 숫자여야 합니다"));
    }
    if let Some(t) = n.get("ticker") {
        let w = format!("{where_}.ticker");
        if let Some(t) = t.as_object() {
            if !is_type("frame") || !js::truthy(n.get("layout")) {
                errors.push(format!("{w}: ticker는 스택(layout이 있는 frame)에만 쓸 수 있습니다"));
            }
            if t.contains_key("direction") && !one_of(&["left", "right", "up", "down"], t.get("direction")) {
                errors.push(format!("{w}.direction: left, right, up, down 중 하나여야 합니다"));
            }
            errors.extend(numbers(t, &["speed", "gap", "hoverSpeed"], &w));
        } else {
            errors.push(format!("{w}: 객체여야 합니다"));
        }
    }
    if let Some(t) = n.get("textEffect") {
        let w = format!("{where_}.textEffect");
        if let Some(t) = t.as_object() {
            if !is_type("text") {
                errors.push(format!("{w}: textEffect는 text 레이어에만 쓸 수 있습니다"));
            }
            if t.contains_key("split") && !one_of(&["char", "word", "line"], t.get("split")) {
                errors.push(format!("{w}.split: char, word, line 중 하나여야 합니다"));
            }
            if t.contains_key("trigger") && !one_of(&["load", "inView"], t.get("trigger")) {
                errors.push(format!("{w}.trigger: load 또는 inView여야 합니다"));
            }
            errors.extend(numbers(t, &["stagger"], &w));
            errors.extend(booleans(t, &["replay"], &w));
            errors.extend(values_errors(t.get("initial"), &format!("{w}.initial"), false));
            errors.extend(transition_errors(t.get("transition"), &w));
        } else {
            errors.push(format!("{w}: 객체여야 합니다"));
        }
    }
    if n.contains_key("position") && !one_of(&["relative", "absolute", "fixed", "sticky"], n.get("position")) {
        errors.push(format!("{where_}.position: relative, absolute, fixed, sticky 중 하나여야 합니다"));
    }
    if let Some(pin) = n.get("pin") {
        if let Some(pin) = pin.as_object() {
            for (k, v) in js::entries(pin) {
                if !["top", "right", "bottom", "left"].contains(&k.as_str()) || !finite(Some(v)) {
                    errors.push(format!("{where_}.pin.{k}: top, right, bottom, left 숫자만 쓸 수 있습니다"));
                }
            }
        } else {
            errors.push(format!("{where_}.pin: 객체여야 합니다"));
        }
    }
    if n.get("scrollSection").is_some_and(|s| !s.as_str().is_some_and(section_name)) {
        errors.push(format!("{where_}.scrollSection: 공백과 # 없는 이름이어야 합니다"));
    }
    if let Some(link) = n.get("link") {
        let w = format!("{where_}.link");
        if let Some(link) = link.as_object() {
            errors.extend(strings(link, &["frame", "section", "url", "overlay"], &w));
            errors.extend(booleans(link, &["smooth", "newTab", "close"], &w));
            errors.extend(numbers(link, &["offset"], &w));
        } else {
            errors.push(format!("{w}: 객체여야 합니다"));
        }
    }
    if let Some(overlay) = n.get("overlay") {
        let w = format!("{where_}.overlay");
        if !top_level || !is_type("frame") || js::truthy(n.get("component")) {
            errors.push(format!("{w}: overlay는 최상위 frame에만 쓸 수 있습니다"));
        }
        if let Some(o) = overlay.as_object() {
            if o.contains_key("placement") && !one_of(&["center", "top", "bottom", "left", "right"], o.get("placement")) {
                errors.push(format!("{w}.placement: center, top, bottom, left, right 중 하나여야 합니다"));
            }
            errors.extend(strings(o, &["backdrop"], &w));
            errors.extend(booleans(o, &["closeOnBackdrop", "closeOnEsc"], &w));
        } else if !overlay.is_boolean() {
            errors.push(format!("{w}: true 또는 객체여야 합니다"));
        }
    }
    if let Some(p) = n.get("pageTransition") {
        if !top_level || !is_type("frame") {
            errors.push(format!("{where_}.pageTransition: 최상위 frame에만 쓸 수 있습니다"));
        }
        errors.extend(page_transition_errors(Some(p), &format!("{where_}.pageTransition")));
    }
    if n.contains_key("interactions") || n.contains_key("transition") {
        if !js::truthy(n.get("component")) && !is_type("instance") {
            errors.push(format!("{where_}: interactions와 transition은 메인 컴포넌트나 instance에만 쓸 수 있습니다"));
        }
        errors.extend(transition_errors(n.get("transition"), where_));
    }
    if let Some(list) = n.get("interactions") {
        let Some(list) = list.as_array() else {
            errors.push(format!("{where_}.interactions: 배열이어야 합니다"));
            return errors;
        };
        for (i, ix) in list.iter().enumerate() {
            let w = format!("{where_}.interactions[{i}]");
            let Some(ix) = ix.as_object() else {
                errors.push(format!("{w}: 객체여야 합니다"));
                continue;
            };
            let on = ix.get("on");
            if !one_of(&INTERACTION_TRIGGERS, on) {
                errors.push(format!("{w}.on: {} 중 하나여야 합니다", INTERACTION_TRIGGERS.join(", ")));
            }
            if !ix.contains_key("to") && !ix.contains_key("overlay") {
                errors.push(format!("{w}: to(베리언트) 또는 overlay가 필요합니다"));
            }
            if ix.contains_key("overlay") && !on.is_some_and(|o| o == "tap") {
                errors.push(format!("{w}: overlay는 on이 tap일 때만 쓸 수 있습니다"));
            }
            if on.is_some_and(|o| o == "delay") && !finite(ix.get("delay")) {
                errors.push(format!("{w}: delay 인터랙션에는 delay(ms)가 필요합니다"));
            }
            if on.is_some_and(|o| o == "scroll") && !finite(ix.get("offset")) {
                errors.push(format!("{w}: scroll 인터랙션에는 offset(px)이 필요합니다"));
            }
            errors.extend(numbers(ix, &["delay", "offset"], &w));
            errors.extend(booleans(ix, &["toggle", "replay"], &w));
            errors.extend(strings(ix, &["overlay"], &w));
            errors.extend(transition_errors(ix.get("transition"), &w));
        }
    }
    errors
}
