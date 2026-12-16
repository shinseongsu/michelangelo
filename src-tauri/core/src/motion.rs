//! Transitions as CSS and data for the export runtime: springs sampled into `linear()`, ease curves
//! as `cubic-bezier()`, and the starting values of appear effects.

use serde_json::{json, Map, Value};

use crate::js;

pub const MOTION_KEYS: [&str; 8] = ["opacity", "x", "y", "scale", "rotate", "rotateX", "rotateY", "skew"];
pub const APPEAR_TRIGGERS: [&str; 5] = ["load", "inView", "scroll", "scrollDown", "scrollUp"];
pub const APPEAR_PRESETS: [&str; 7] = ["fade", "slideUp", "slideDown", "slideLeft", "slideRight", "scale", "flip"];
pub const PAGE_TRANSITIONS: [&str; 7] = ["none", "fade", "slideLeft", "slideRight", "slideUp", "push", "scale"];
pub const INTERACTION_TRIGGERS: [&str; 7] = ["tap", "press", "mouseEnter", "mouseLeave", "delay", "inView", "scroll"];
pub const EASE_NAMES: [&str; 4] = ["linear", "easeIn", "easeOut", "easeInOut"];

/// A transition ready for CSS and the Web Animations API. `easing` works everywhere; `linear` is the
/// exact spring curve for browsers that support CSS `linear()`. `css` replaces the whole value.
#[derive(Clone, Debug, PartialEq)]
pub struct Timing {
    pub duration: f64,
    pub delay: f64,
    pub easing: String,
    pub linear: Option<String>,
    pub css: Option<String>,
}

/// The legacy fixed transition of hover effects and hover variants.
pub fn legacy_hover() -> Timing {
    Timing { duration: 200.0, delay: 0.0, easing: "ease".into(), linear: None, css: Some(".2s ease".into()) }
}

fn num(v: Option<&Value>, fallback: f64) -> f64 {
    js::finite(v).unwrap_or(fallback)
}

/// JavaScript `Math.round`: halves go up.
pub fn math_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// Position of a spring from 0 toward 1 at time `t` seconds, released at rest.
fn spring_at(omega: f64, zeta: f64, t: f64) -> f64 {
    if zeta < 1.0 {
        let wd = omega * (1.0 - zeta * zeta).sqrt();
        return 1.0 - (-zeta * omega * t).exp() * ((wd * t).cos() + ((zeta * omega) / wd) * (wd * t).sin());
    }
    if zeta == 1.0 {
        return 1.0 - (-omega * t).exp() * (1.0 + omega * t);
    }
    let s = (zeta * zeta - 1.0).sqrt();
    let r1 = -omega * (zeta - s);
    let r2 = -omega * (zeta + s);
    1.0 - (r2 * (r1 * t).exp() - r1 * (r2 * t).exp()) / (r2 - r1)
}

/// Seconds until the spring stays within 0.1% of its target (at most 10 s).
fn settle_time(omega: f64, zeta: f64) -> f64 {
    let step = 1.0 / 1000.0;
    let mut last = 0.0;
    let mut t = 0.0;
    while t < 10.0 {
        if (1.0 - spring_at(omega, zeta, t)).abs() > 0.001 {
            last = t;
        }
        t += step;
    }
    f64::max(step, last + step)
}

/// The spring's curve over its settle time, as 49 samples of progress (values may overshoot 1).
fn spring_samples(t: &Map<String, Value>) -> (f64, Vec<f64>) {
    spring_samples_n(t, 48)
}

/// The spring's curve over its settle time, as `count + 1` samples of progress, and its length in seconds.
pub fn spring_samples_n(t: &Map<String, Value>, count: usize) -> (f64, Vec<f64>) {
    let has = |k: &str| t.contains_key(k);
    let time_based = !has("stiffness") && !has("damping") && !has("mass") && (has("duration") || has("bounce"));
    let (omega, zeta) = if time_based {
        (1.0, (1.0 - num(t.get("bounce"), 0.2)).clamp(0.05, 1.0))
    } else {
        let k = f64::max(1.0, num(t.get("stiffness"), 400.0));
        let m = f64::max(0.01, num(t.get("mass"), 1.0));
        let c = f64::max(0.0, num(t.get("damping"), 30.0));
        ((k / m).sqrt(), f64::max(0.01, c / (2.0 * (k * m).sqrt())))
    };
    let seconds = settle_time(omega, zeta);
    let values = (0..=count).map(|i| if i == count { 1.0 } else { spring_at(omega, zeta, (seconds * i as f64) / count as f64) }).collect();
    (if time_based { num(t.get("duration"), 400.0) / 1000.0 } else { seconds }, values)
}

/// Points of a transition's curve for a small preview, x and y from 0 to 1 (y may overshoot).
pub fn curve_preview(t: Option<&Value>) -> Vec<[f64; 2]> {
    let tr = t.and_then(Value::as_object).cloned().unwrap_or_else(|| default_transition().as_object().cloned().unwrap_or_default());
    match tr.get("type").and_then(Value::as_str) {
        Some("instant") => vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
        Some("ease") => {
            let [x1, y1, x2, y2] = ease_points(tr.get("ease"));
            (0..=32)
                .map(|i| {
                    let s = f64::from(i) / 32.0;
                    let b = |a: f64, c: f64| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * c * s * s * (1.0 - s) + s.powi(3);
                    [b(x1, x2), b(y1, y2)]
                })
                .collect()
        }
        _ => spring_samples_n(&tr, 40).1.into_iter().enumerate().map(|(i, v)| [i as f64 / 40.0, v]).collect(),
    }
}

pub fn ease_points(ease: Option<&Value>) -> [f64; 4] {
    if let Some(list) = ease.and_then(Value::as_array) {
        let nums: Vec<f64> = list.iter().filter_map(|v| js::finite(Some(v))).collect();
        if list.len() == 4 && nums.len() == 4 {
            return [nums[0].clamp(0.0, 1.0), nums[1], nums[2].clamp(0.0, 1.0), nums[3]];
        }
    }
    match ease.and_then(Value::as_str) {
        Some("linear") => [0.0, 0.0, 1.0, 1.0],
        Some("easeIn") => [0.42, 0.0, 1.0, 1.0],
        Some("easeInOut") => [0.42, 0.0, 0.58, 1.0],
        _ => [0.0, 0.0, 0.58, 1.0],
    }
}

fn bezier(p: [f64; 4]) -> String {
    format!("cubic-bezier({})", p.iter().map(|v| js::num(js::round(*v, 3))).collect::<Vec<_>>().join(","))
}

/// Framer's default: a spring.
pub fn default_transition() -> Value {
    json!({ "type": "spring", "stiffness": 400, "damping": 30, "mass": 1 })
}

/// Turns a stored transition into durations and easing strings; `fallback` is used when `t` is missing.
pub fn timing(t: Option<&Value>, fallback: Option<Value>) -> Timing {
    let fallback = fallback.unwrap_or_else(default_transition);
    let tr = match t {
        Some(Value::Object(map)) => map.clone(),
        // An array is an object to JavaScript; it has none of the fields.
        Some(Value::Array(_)) => Map::new(),
        _ => fallback.as_object().cloned().unwrap_or_default(),
    };
    let delay = f64::max(0.0, num(tr.get("delay"), 0.0));
    match tr.get("type").and_then(Value::as_str) {
        Some("instant") => Timing { duration: 0.0, delay, easing: "linear".into(), linear: None, css: None },
        Some("ease") => {
            Timing { duration: f64::max(0.0, num(tr.get("duration"), 300.0)), delay, easing: bezier(ease_points(tr.get("ease"))), linear: None, css: None }
        }
        _ => {
            let (seconds, values) = spring_samples(&tr);
            let bouncy = values.iter().any(|v| *v > 1.001);
            Timing {
                duration: math_round(seconds * 1000.0),
                delay,
                easing: if bouncy { "cubic-bezier(.34,1.4,.64,1)" } else { "cubic-bezier(.2,.8,.2,1)" }.into(),
                linear: Some(format!("linear({})", values.iter().map(|v| js::num(js::round(*v, 4))).collect::<Vec<_>>().join(","))),
                css: None,
            }
        }
    }
}

/// Data the export runtime reads: duration, delay, easing, and the exact `linear()` curve.
pub fn timing_data(t: &Timing) -> Value {
    let mut out = Map::new();
    out.insert("d".into(), json!(t.duration));
    out.insert("w".into(), json!(t.delay));
    out.insert("e".into(), json!(t.easing));
    if let Some(l) = t.linear.as_ref().filter(|l| !l.is_empty()) {
        out.insert("l".into(), json!(l));
    }
    Value::Object(out)
}

/// `transition` declarations for these properties, each with its own timing. When a spring is
/// involved, a second declaration with `linear()` follows; browsers without `linear()` drop it.
pub fn transition_decl(items: &[(String, Timing)]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let value = |exact: bool| {
        items
            .iter()
            .map(|(prop, t)| {
                let curve = match (&t.css, exact, &t.linear) {
                    (Some(css), _, _) => return format!("{prop} {css}"),
                    (None, true, Some(l)) if !l.is_empty() => l.clone(),
                    _ => t.easing.clone(),
                };
                format!("{prop} {}ms {curve} {}ms", js::num(t.duration), js::num(t.delay))
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let first = format!("transition:{}", value(false));
    if items.iter().any(|(_, t)| t.linear.as_ref().is_some_and(|l| !l.is_empty())) {
        format!("{first};transition:{}", value(true))
    } else {
        first
    }
}

/// Starting values of the appear presets; values set on the appear effect win.
pub fn preset_values(name: &str) -> Option<Value> {
    Some(match name {
        "fade" => json!({ "opacity": 0 }),
        "slideUp" => json!({ "opacity": 0, "y": 40 }),
        "slideDown" => json!({ "opacity": 0, "y": -40 }),
        "slideLeft" => json!({ "opacity": 0, "x": 40 }),
        "slideRight" => json!({ "opacity": 0, "x": -40 }),
        "scale" => json!({ "opacity": 0, "scale": 0.8 }),
        "flip" => json!({ "opacity": 0, "rotateX": 90 }),
        _ => return None,
    })
}

/// Only finite numbers of known keys, so the values are safe to write into CSS and scripts.
pub fn clean_values(v: Option<&Value>) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(v) = v.and_then(Value::as_object) {
        for key in MOTION_KEYS {
            if js::finite(v.get(key)).is_some() {
                out.insert(key.into(), v[key].clone());
            }
        }
    }
    out
}

/// The starting state of an appear effect: preset first, then its own values.
pub fn appear_from(a: &Value) -> Value {
    let own = clean_values(Some(a));
    let preset = a.get("preset").and_then(Value::as_str).and_then(preset_values);
    // Older files: an effect without a preset starts transparent unless it says otherwise.
    let mut out = preset.unwrap_or_else(|| json!({ "opacity": 0 })).as_object().cloned().unwrap_or_default();
    for (k, v) in own {
        out.insert(k, v);
    }
    Value::Object(out)
}

/// The transition of an appear effect: its own, or the older duration/delay with the original curve.
pub fn appear_timing(a: &Value) -> Timing {
    let transition = a.get("transition");
    if js::truthy(transition) {
        let t = timing(transition, None);
        let own_delay = transition.and_then(Value::as_object).is_some_and(|tr| tr.contains_key("delay"));
        if a.get("delay").is_some() && !own_delay {
            return Timing { delay: f64::max(0.0, num(a.get("delay"), 0.0)), ..t };
        }
        return t;
    }
    timing(Some(&json!({ "type": "ease", "ease": [0.2, 0.7, 0.2, 1], "duration": num(a.get("duration"), 600.0), "delay": num(a.get("delay"), 0.0) })), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_spring_matches_the_editor() {
        let t = timing(None, None);
        assert_eq!(t.duration, 400.0);
        assert_eq!(t.easing, "cubic-bezier(.34,1.4,.64,1)");
        assert!(t.linear.unwrap().starts_with("linear(0,"));
    }

    #[test]
    fn ease_and_instant() {
        let t = timing(Some(&json!({ "type": "ease", "ease": [0.0625, 2, 1.5, 1], "duration": 150 })), None);
        assert_eq!((t.duration, t.easing.as_str()), (150.0, "cubic-bezier(0.063,2,1,1)"));
        assert_eq!(timing(Some(&json!({ "type": "instant", "delay": -5 })), None).delay, 0.0);
        assert_eq!(math_round(-2.5), -2.0);
        assert_eq!(math_round(0.49999999999999994), 0.0);
    }
}
