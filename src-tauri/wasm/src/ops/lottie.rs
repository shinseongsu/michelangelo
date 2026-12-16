//! The motion part of turning a frame into Lottie: each layer's appear, text effect, and loop sampled frame by frame
//! with the curves the site uses (springs included), then thinned to keyframes. Drawing the layers stays in the page.

use michelangelo_core::motion::{self, math_round};
use serde_json::{json, Map, Value};

use super::arg;

/// Loops get at least one full cycle; other motion this much rest at the end (ms).
const TAIL: f64 = 400.0;
const MAX_MS: f64 = 60_000.0;

enum Shape {
    Instant,
    Ease([f64; 4]),
    Spring(Vec<f64>),
}

/// Progress 0..1 (springs may overshoot) of a transition at `u` = elapsed / duration.
struct Curve {
    duration: f64,
    delay: f64,
    shape: Shape,
}

fn finite(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn cubic_bezier([x1, y1, x2, y2]: [f64; 4], x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let b = |a: f64, c: f64, s: f64| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * c * s * s * (1.0 - s) + s.powi(3);
    let (mut lo, mut hi, mut s) = (0.0, 1.0, x);
    for _ in 0..40 {
        s = (lo + hi) / 2.0;
        if b(x1, x2, s) < x {
            lo = s;
        } else {
            hi = s;
        }
    }
    b(y1, y2, s)
}

impl Curve {
    fn at(&self, u: f64) -> f64 {
        match &self.shape {
            Shape::Instant => 1.0,
            Shape::Ease(p) => cubic_bezier(*p, u),
            Shape::Spring(values) => {
                if u <= 0.0 {
                    return 0.0;
                }
                if u >= 1.0 {
                    return 1.0;
                }
                let i = u * (values.len() - 1) as f64;
                let k = i.floor() as usize;
                values[k] + (values[k + 1] - values[k]) * (i - k as f64)
            }
        }
    }
}

fn spring() -> Value {
    json!({ "type": "spring", "stiffness": 400, "damping": 30, "mass": 1 })
}

fn curve(t: Option<&Value>, fallback: &Value) -> Curve {
    let tr = t.filter(|t| t.is_object()).unwrap_or(fallback);
    let delay = finite(tr.get("delay")).unwrap_or(0.0).max(0.0);
    match tr.get("type").and_then(Value::as_str) {
        Some("instant") => Curve { duration: 0.0, delay, shape: Shape::Instant },
        Some("ease") => {
            Curve { duration: finite(tr.get("duration")).unwrap_or(300.0).max(0.0), delay, shape: Shape::Ease(motion::ease_points(tr.get("ease"))) }
        }
        _ => {
            let (seconds, values) = motion::spring_samples_n(tr.as_object().unwrap_or(&Map::new()), 240);
            Curve { duration: math_round(seconds * 1000.0), delay, shape: Shape::Spring(values) }
        }
    }
}

fn appear_curve(a: &Value) -> Curve {
    if let Some(t) = a.get("transition").filter(|t| !t.is_null()) {
        let mut c = curve(Some(t), &spring());
        if let (Some(d), None) = (a.get("delay").and_then(Value::as_f64), t.get("delay")) {
            c.delay = d.max(0.0);
        }
        return c;
    }
    let fallback = json!({ "type": "ease", "ease": [0.2, 0.7, 0.2, 1], "duration": a.get("duration").cloned().unwrap_or(json!(600)), "delay": a.get("delay").cloned().unwrap_or(json!(0)) });
    curve(Some(&fallback), &spring())
}

#[derive(Clone, Copy)]
struct Pose {
    opacity: f64,
    x: f64,
    y: f64,
    scale: f64,
    rotate: f64,
    skew: f64,
}

const REST: Pose = Pose { opacity: 1.0, x: 0.0, y: 0.0, scale: 1.0, rotate: 0.0, skew: 0.0 };

fn to_pose(v: &Value) -> Pose {
    let g = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
    Pose { opacity: g("opacity", 1.0), x: g("x", 0.0), y: g("y", 0.0), scale: g("scale", 1.0), rotate: g("rotate", 0.0), skew: g("skew", 0.0) }
}

fn lerp(a: Pose, b: Pose, p: f64) -> Pose {
    let l = |x: f64, y: f64| x + (y - x) * p;
    Pose {
        opacity: l(a.opacity, b.opacity),
        x: l(a.x, b.x),
        y: l(a.y, b.y),
        scale: l(a.scale, b.scale),
        rotate: l(a.rotate, b.rotate),
        skew: l(a.skew, b.skew),
    }
}

/// Appear and loop run together, as in the site: offsets add, opacity and scale multiply.
fn combine(a: Pose, b: Pose) -> Pose {
    Pose { opacity: a.opacity * b.opacity, x: a.x + b.x, y: a.y + b.y, scale: a.scale * b.scale, rotate: a.rotate + b.rotate, skew: a.skew + b.skew }
}

enum Part {
    /// Starts at `from` and eases to rest.
    From { pose: Pose, curve: Curve },
    /// Goes from rest to `to` and back (mirror) or again (loop).
    Loop { target: Pose, curve: Curve, length: f64, mirror: bool },
}

impl Part {
    fn end(&self) -> f64 {
        match self {
            Part::From { curve, .. } => curve.delay + curve.duration,
            Part::Loop { curve, length, mirror, .. } => curve.delay + length * if *mirror { 2.0 } else { 1.0 },
        }
    }

    fn at(&self, ms: f64) -> Pose {
        match self {
            Part::From { pose, curve } => {
                if ms <= curve.delay {
                    *pose
                } else {
                    lerp(*pose, REST, curve.at(if curve.duration != 0.0 { (ms - curve.delay) / curve.duration } else { 1.0 }))
                }
            }
            Part::Loop { target, curve, length, mirror } => {
                if ms <= curve.delay {
                    return REST;
                }
                let n = (ms - curve.delay) / length;
                let i = n.floor();
                let u = n - i;
                lerp(REST, *target, curve.at(if *mirror && i as i64 % 2 == 1 { 1.0 - u } else { u }))
            }
        }
    }
}

struct Motion {
    parts: Vec<Part>,
    cycle: Option<(f64, f64)>,
}

impl Motion {
    fn end(&self) -> f64 {
        self.parts.iter().map(Part::end).fold(f64::NEG_INFINITY, f64::max)
    }

    fn at(&self, ms: f64) -> Pose {
        self.parts.iter().fold(REST, |pose, p| combine(pose, p.at(ms)))
    }
}

/// A layer's motion, and what Lottie cannot show of it.
fn motion_of(node: &Value, warn: &mut Vec<String>) -> Option<Motion> {
    let name = node.get("name").and_then(Value::as_str).or(node.get("id").and_then(Value::as_str)).unwrap_or_default().to_string();
    let check_3d = |v: &Value, warn: &mut Vec<String>| {
        let on = |k: &str| v.get(k).and_then(Value::as_f64).is_some_and(|n| n != 0.0);
        if on("rotateX") || on("rotateY") {
            warn.push(format!("{name}: 3D 회전(rotateX/rotateY)은 Lottie에서 빠집니다"));
        }
    };
    let mut parts = Vec::new();
    let mut cycle = None;
    if let Some(a) = node.get("appear").filter(|a| a.is_object()) {
        let trigger = a.get("trigger").and_then(Value::as_str).unwrap_or_default();
        if trigger != "scrollDown" && trigger != "scrollUp" {
            let from = motion::appear_from(a);
            check_3d(&from, warn);
            parts.push(Part::From { pose: to_pose(&from), curve: appear_curve(a) });
            if trigger != "load" {
                warn.push(format!("{name}: 스크롤 등장 효과는 처음부터 재생됩니다"));
            }
        }
    }
    if let Some(t) = node.get("textEffect").filter(|t| t.is_object() && node.get("type").is_some_and(|x| x == "text")) {
        let from = match t.get("initial").filter(|i| !i.is_null()) {
            Some(i) => Value::Object(motion::clean_values(Some(i))),
            None => json!({ "opacity": 0, "y": 12 }),
        };
        check_3d(&from, warn);
        parts.push(Part::From { pose: to_pose(&from), curve: curve(t.get("transition"), &spring()) });
        warn.push(format!("{name}: 글자 효과는 글자별이 아니라 레이어 전체로 재생됩니다"));
    }
    if let Some(l) = node.get("loop").filter(|l| l.get("to").is_some_and(|t| !t.is_null())) {
        let to = Value::Object(motion::clean_values(l.get("to")));
        check_3d(&to, warn);
        let c = curve(l.get("transition"), &json!({ "type": "ease", "ease": "easeInOut", "duration": 1000 }));
        let length = if c.duration != 0.0 { c.duration } else { 1000.0 };
        let mirror = l.get("type").is_some_and(|t| t == "mirror");
        cycle = Some((c.delay, length * if mirror { 2.0 } else { 1.0 }));
        parts.push(Part::Loop { target: to_pose(&to), curve: c, length, mirror });
    }
    if node.get("ticker").is_some_and(|t| !t.is_null() && t != false) {
        warn.push(format!("{name}: 티커는 Lottie에서 빠집니다"));
    }
    let interactive = node.get("machine").is_some_and(|m| !m.is_null())
        || node.get("interactions").and_then(Value::as_array).is_some_and(|l| !l.is_empty())
        || node.get("hoverState").is_some_and(|h| !h.is_null());
    if interactive {
        warn.push(format!("{name}: 탭·호버·딜레이 베리언트 인터랙션은 Lottie에서 빠집니다"));
    }
    (!parts.is_empty()).then_some(Motion { parts, cycle })
}

fn r3(v: f64) -> f64 {
    math_round(v * 1000.0) / 1000.0
}

/// Frame-by-frame values thinned to the keyframes needed to stay within `eps` (Ramer–Douglas–Peucker).
fn animated(values: &[Vec<f64>], eps: f64) -> Value {
    let first = &values[0];
    if values.iter().all(|v| v.iter().zip(first).all(|(x, y)| (x - y).abs() < 1e-6)) {
        return if first.len() == 1 { json!({ "a": 0, "k": r3(first[0]) }) } else { json!({ "a": 0, "k": first.iter().map(|v| r3(*v)).collect::<Vec<_>>() }) };
    }
    let last = values.len() - 1;
    let mut keep = vec![0, last];
    let mut stack = vec![(0, last)];
    while let Some((a, b)) = stack.pop() {
        let (mut worst, mut at) = (-1.0_f64, 0);
        for i in a + 1..b {
            let p = (i - a) as f64 / (b - a) as f64;
            let d = values[i].iter().enumerate().map(|(k, x)| (x - (values[a][k] + (values[b][k] - values[a][k]) * p)).abs()).fold(f64::NEG_INFINITY, f64::max);
            if d > worst {
                worst = d;
                at = i;
            }
        }
        if worst > eps {
            keep.push(at);
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    keep.sort_unstable();
    keep.dedup();
    let dims = first.len();
    let frames: Vec<Value> = keep
        .iter()
        .enumerate()
        .map(|(j, f)| {
            let mut k = json!({ "t": f, "s": values[*f].iter().map(|v| r3(*v)).collect::<Vec<_>>() });
            if j < keep.len() - 1 {
                k["i"] = json!({ "x": vec![1; dims], "y": vec![1; dims] });
                k["o"] = json!({ "x": vec![0; dims], "y": vec![0; dims] });
            }
            k
        })
        .collect();
    json!({ "a": 1, "k": frames })
}

/// A layer's Lottie transform (`ks`) over `frames + 1` frames at `fps`.
fn transform(node: &Value, b: &Value, opacity: f64, fps: f64, frames: usize) -> Value {
    let motion = motion_of(node, &mut Vec::new());
    let g = |k: &str| b.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (w, h) = (g("w"), g("h"));
    let (cx, cy) = (g("x") + w / 2.0, g("y") + h / 2.0);
    let poses: Vec<Pose> = (0..=frames).map(|f| motion.as_ref().map_or(REST, |m| m.at((f as f64 / fps) * 1000.0))).collect();
    let sample = |f: &dyn Fn(&Pose) -> Vec<f64>| poses.iter().map(f).collect::<Vec<_>>();
    json!({
        "o": animated(&sample(&|p| vec![(p.opacity * opacity).clamp(0.0, 1.0) * 100.0]), 0.2),
        "r": animated(&sample(&|p| vec![p.rotate]), 0.05),
        "p": animated(&sample(&|p| vec![cx + p.x, cy + p.y, 0.0]), 0.05),
        "a": { "a": 0, "k": [r3(w / 2.0), r3(h / 2.0), 0] },
        "s": animated(&sample(&|p| vec![p.scale * 100.0, p.scale * 100.0, 100.0]), 0.05),
        "sk": animated(&sample(&|p| vec![p.skew]), 0.05),
        "sa": { "a": 0, "k": 0 },
    })
}

/// The length the motion of a frame and its layers needs, in ms.
fn motion_length(node: &Value) -> f64 {
    fn visit(n: &Value, end: &mut f64, cycle_end: &mut f64) {
        if n.get("hidden").is_some_and(|h| h == true) {
            return;
        }
        if let Some(m) = motion_of(n, &mut Vec::new()) {
            *end = end.max(m.end());
            if let Some((start, length)) = m.cycle {
                *cycle_end = cycle_end.max(start + length);
            }
        }
        for c in n.get("children").and_then(Value::as_array).into_iter().flatten() {
            visit(c, end, cycle_end);
        }
    }
    let (mut end, mut cycle_end) = (0.0, 0.0);
    visit(node, &mut end, &mut cycle_end);
    if end == 0.0 {
        return 1000.0;
    }
    MAX_MS.min((end + if cycle_end != 0.0 { 0.0 } else { TAIL }).max(cycle_end))
}

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match op {
        // `{ node }` → what Lottie cannot show of the layer's motion.
        "lottie_motion_warnings" => arg(args, "node").map(|n| {
            let mut warn = Vec::new();
            motion_of(n, &mut warn);
            json!(warn)
        }),
        // `{ node, box: { x, y, w, h }, opacity, fps, frames }` → the layer's `ks`.
        "lottie_transform" => (|| {
            let n = |k: &str| args.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            Ok(transform(arg(args, "node")?, arg(args, "box")?, n("opacity"), n("fps").max(1.0), n("frames").max(0.0) as usize))
        })(),
        "lottie_motion_length" => arg(args, "node").map(|n| json!(motion_length(n))),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn still_layers_have_one_value_and_motion_has_keyframes() {
        let ks = transform(&json!({ "id": "a" }), &json!({ "x": 0, "y": 0, "w": 10, "h": 20 }), 1.0, 10.0, 10);
        assert_eq!(ks["o"], json!({ "a": 0, "k": 100.0 }));
        assert_eq!(ks["p"], json!({ "a": 0, "k": [5.0, 10.0, 0.0] }));
        let fade =
            json!({ "id": "b", "appear": { "trigger": "load", "preset": "fade", "transition": { "type": "ease", "ease": "linear", "duration": 1000 } } });
        let ks = transform(&fade, &json!({ "x": 0, "y": 0, "w": 10, "h": 10 }), 1.0, 10.0, 10);
        assert_eq!(ks["o"]["a"], json!(1));
        assert_eq!(ks["o"]["k"][0]["s"], json!([0.0]));
        assert_eq!(motion_length(&fade), 1400.0);
        assert_eq!(motion_length(&json!({ "id": "c" })), 1000.0);
    }
}
