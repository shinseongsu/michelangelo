//! Layers that play something: a video file, a Lottie animation (JSON), or a Rive file (.riv).

use serde_json::{Map, Value};

use crate::js;

pub const MEDIA_TYPES: [&str; 3] = ["video", "lottie", "rive"];
pub const MEDIA_FITS: [&str; 3] = ["cover", "contain", "fill"];

pub fn is_media(kind: &str) -> bool {
    MEDIA_TYPES.contains(&kind)
}

fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// Whether `src` is a source a layer of this kind may use: a web address or an embedded file.
fn allowed_src(kind: &str, src: &str) -> bool {
    let web = starts_with_ci(src, "http:") || starts_with_ci(src, "https:");
    let data = |mime: &str| starts_with_ci(src, &format!("data:{mime};")) || starts_with_ci(src, &format!("data:{mime},"));
    web || match kind {
        "video" => starts_with_ci(src, "data:video/"),
        "lottie" => data("application/json"),
        "rive" => data("application/octet-stream"),
        _ => false,
    }
}

/// Image sources the export embeds: a web address or a `data:image/` URL.
pub fn image_src(src: &str) -> bool {
    starts_with_ci(src, "http:") || starts_with_ci(src, "https:") || starts_with_ci(src, "data:image/")
}

/// A media layer's playback settings with their defaults filled in.
pub struct MediaOptions {
    pub autoplay: bool,
    pub looped: bool,
    pub muted: bool,
    pub controls: bool,
    pub fit: String,
    pub speed: f64,
    pub poster: Option<String>,
    pub artboard: Option<String>,
    pub state_machine: Option<String>,
    pub animation: Option<String>,
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(js::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

pub fn media_options(node: &Map<String, Value>) -> MediaOptions {
    let empty = Map::new();
    let m = node.get("media").and_then(Value::as_object).unwrap_or(&empty);
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    let fit = match m.get("fit").and_then(Value::as_str) {
        Some(f) if MEDIA_FITS.contains(&f) => f.to_string(),
        _ => if kind == "video" { "cover" } else { "contain" }.to_string(),
    };
    let poster = text(m.get("poster")).filter(|p| image_src(p));
    MediaOptions {
        autoplay: m.get("autoplay") != Some(&Value::Bool(false)),
        looped: m.get("loop") != Some(&Value::Bool(false)),
        muted: m.get("muted") != Some(&Value::Bool(false)),
        controls: m.get("controls") == Some(&Value::Bool(true)),
        fit,
        speed: js::finite(m.get("speed")).filter(|s| *s > 0.0).unwrap_or(1.0),
        poster,
        artboard: text(m.get("artboard")),
        state_machine: text(m.get("stateMachine")),
        animation: text(m.get("animation")),
    }
}

/// The layer's source if it is one its kind may use.
pub fn media_src(node: &Map<String, Value>) -> Option<String> {
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    let src = js::trim(node.get("src")?.as_str()?);
    (!src.is_empty() && is_media(kind) && allowed_src(kind, src)).then(|| src.to_string())
}

/// Lottie's SVG `preserveAspectRatio` for a fit.
pub fn lottie_aspect(fit: &str) -> &'static str {
    match fit {
        "cover" => "xMidYMid slice",
        "fill" => "none",
        _ => "xMidYMid meet",
    }
}

/// Validation messages for a layer's `media` and `src`.
pub fn media_errors(node: &Map<String, Value>, where_: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    if let Some(media) = node.get("media") {
        if !is_media(kind) {
            errors.push(format!("{where_}: media는 video, lottie, rive에만 쓸 수 있습니다"));
        } else if let Some(m) = media.as_object() {
            for k in ["autoplay", "loop", "muted", "controls"] {
                if m.get(k).is_some_and(|v| !v.is_boolean()) {
                    errors.push(format!("{where_}: media.{k}는 true 또는 false여야 합니다"));
                }
            }
            for k in ["poster", "artboard", "stateMachine", "animation"] {
                if m.get(k).is_some_and(|v| !v.is_string()) {
                    errors.push(format!("{where_}: media.{k}는 문자열이어야 합니다"));
                }
            }
            if m.get("fit").is_some_and(|f| !f.as_str().is_some_and(|f| MEDIA_FITS.contains(&f))) {
                errors.push(format!("{where_}: media.fit은 {} 중 하나여야 합니다", MEDIA_FITS.join(", ")));
            }
            // `typeof speed === 'number' && speed > 0`: any positive number passes, even a huge one.
            if m.get("speed").is_some_and(|s| !s.as_f64().is_some_and(|s| s > 0.0)) {
                errors.push(format!("{where_}: media.speed는 0보다 큰 숫자여야 합니다"));
            }
        } else {
            errors.push(format!("{where_}: media는 객체여야 합니다"));
        }
    }
    if is_media(kind) {
        if let Some(src) = node.get("src").and_then(Value::as_str) {
            let src = js::trim(src);
            if !src.is_empty() && !allowed_src(kind, src) {
                let allowed = match kind {
                    "video" => "https: 또는 data:video/",
                    "lottie" => "https: 또는 data:application/json",
                    _ => "https: 또는 data:application/octet-stream",
                };
                errors.push(format!("{where_}: {kind}의 src는 {allowed} URL이어야 합니다"));
            }
        }
    }
    errors
}
