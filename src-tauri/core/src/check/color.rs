//! CSS colors as the checks need them: finding color literals in a style value, WCAG 2.x contrast,
//! and how far apart two colors look (CIE76 ΔE in Lab).

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    /// 0 to 1.
    pub a: f64,
}

pub const WHITE: Rgba = Rgba { r: 255.0, g: 255.0, b: 255.0, a: 1.0 };
pub const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

/// Named colors seen in hand-written styles. Others are left alone (not counted, not checked).
const NAMED: [(&str, [u8; 3]); 12] = [
    ("white", [255, 255, 255]),
    ("black", [0, 0, 0]),
    ("red", [255, 0, 0]),
    ("green", [0, 128, 0]),
    ("blue", [0, 0, 255]),
    ("yellow", [255, 255, 0]),
    ("orange", [255, 165, 0]),
    ("gray", [128, 128, 128]),
    ("grey", [128, 128, 128]),
    ("silver", [192, 192, 192]),
    ("navy", [0, 0, 128]),
    ("purple", [128, 0, 128]),
];

/// A color literal inside a style value: its byte range and color.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub color: Rgba,
}

fn hex(s: &str) -> Option<Rgba> {
    let digits: Vec<u32> = s.chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
    let pair = |i: usize| f64::from(digits[i] * 16 + digits[i + 1]);
    let single = |i: usize| f64::from(digits[i] * 17);
    Some(match digits.len() {
        3 => Rgba { r: single(0), g: single(1), b: single(2), a: 1.0 },
        4 => Rgba { r: single(0), g: single(1), b: single(2), a: single(3) / 255.0 },
        6 => Rgba { r: pair(0), g: pair(2), b: pair(4), a: 1.0 },
        8 => Rgba { r: pair(0), g: pair(2), b: pair(4), a: pair(6) / 255.0 },
        _ => return None,
    })
}

fn channel(part: &str, max: f64) -> Option<f64> {
    let part = part.trim();
    let v = match part.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok()? / 100.0 * max,
        None => part.parse::<f64>().ok()?,
    };
    v.is_finite().then_some(v.clamp(0.0, max))
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (f64, f64, f64) {
    let h = h.rem_euclid(360.0) / 360.0;
    let f = |n: f64| {
        let k = (n + h * 12.0) % 12.0;
        let a = s * l.min(1.0 - l);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    (f(0.0) * 255.0, f(8.0) * 255.0, f(4.0) * 255.0)
}

/// `rgb()`, `rgba()`, `hsl()`, or `hsla()` with comma or space syntax.
fn function(name: &str, args: &str) -> Option<Rgba> {
    let (main, slash_alpha) = match args.split_once('/') {
        Some((m, a)) => (m, Some(a)),
        None => (args, None),
    };
    let parts: Vec<&str> = if main.contains(',') { main.split(',').collect() } else { main.split_whitespace().collect() };
    let (rest, alpha) = match (parts.len(), slash_alpha) {
        (3, Some(a)) => (&parts[..], Some(a)),
        (3, None) => (&parts[..], None),
        (4, None) => (&parts[..3], Some(parts[3])),
        _ => return None,
    };
    let a = match alpha {
        Some(a) => channel(a, 1.0)?,
        None => 1.0,
    };
    if name.starts_with("rgb") {
        Some(Rgba { r: channel(rest[0], 255.0)?, g: channel(rest[1], 255.0)?, b: channel(rest[2], 255.0)?, a })
    } else {
        let h = rest[0].trim().trim_end_matches("deg").parse::<f64>().ok()?;
        let (r, g, b) = hsl_to_rgb(h, channel(rest[1], 1.0)?, channel(rest[2], 1.0)?);
        Some(Rgba { r, g, b, a })
    }
}

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// Every color literal in a CSS value, in order. Text inside `url(...)` and `var(...)` is skipped.
pub fn find_colors(value: &str) -> Vec<Found> {
    let mut out = Vec::new();
    let bytes = value.as_bytes();
    let lower = value.to_ascii_lowercase();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &lower[i..];
        let before_ok = i == 0 || !word_char(value[..i].chars().next_back().unwrap_or(' '));
        if rest.starts_with("url(") || rest.starts_with("var(") {
            i += rest.find(')').map_or(rest.len(), |e| e + 1);
            continue;
        }
        if bytes[i] == b'#' {
            let len = value[i + 1..].find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(value.len() - i - 1);
            let after_ok = value[i + 1 + len..].chars().next().is_none_or(|c| !word_char(c));
            if let (true, Some(color)) = (after_ok, hex(&value[i + 1..i + 1 + len])) {
                out.push(Found { start: i, end: i + 1 + len, text: value[i..i + 1 + len].to_string(), color });
            }
            i += 1 + len;
            continue;
        }
        if before_ok {
            if let Some(name) = ["rgba(", "rgb(", "hsla(", "hsl("].iter().find(|n| rest.starts_with(**n)) {
                if let Some(close) = rest.find(')') {
                    if let Some(color) = function(name, &rest[name.len()..close]) {
                        out.push(Found { start: i, end: i + close + 1, text: value[i..i + close + 1].to_string(), color });
                    }
                    i += close + 1;
                    continue;
                }
            }
            if let Some((name, rgb)) = NAMED.iter().find(|(n, _)| rest.starts_with(n) && rest[n.len()..].chars().next().is_none_or(|c| !word_char(c))) {
                let color = Rgba { r: f64::from(rgb[0]), g: f64::from(rgb[1]), b: f64::from(rgb[2]), a: 1.0 };
                out.push(Found { start: i, end: i + name.len(), text: value[i..i + name.len()].to_string(), color });
                i += name.len();
                continue;
            }
        }
        i += value[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// The color of a single-color value such as `"#fff"` or `"rgba(0,0,0,.5)"`.
pub fn parse(value: &str) -> Option<Rgba> {
    let found = find_colors(value.trim());
    match found.as_slice() {
        [one] if one.start == 0 && one.end == value.trim().len() => Some(one.color),
        _ => None,
    }
}

impl Rgba {
    /// Same color, ignoring rounding below one step of 8-bit color.
    pub fn same(&self, other: &Rgba) -> bool {
        (self.r - other.r).abs() < 0.5 && (self.g - other.g).abs() < 0.5 && (self.b - other.b).abs() < 0.5 && (self.a - other.a).abs() < 0.004
    }

    /// This color with its alpha (times `opacity`) laid over an opaque `under`.
    pub fn over(&self, under: &Rgba, opacity: f64) -> Rgba {
        let a = (self.a * opacity).clamp(0.0, 1.0);
        let mix = |top: f64, bottom: f64| top * a + bottom * (1.0 - a);
        Rgba { r: mix(self.r, under.r), g: mix(self.g, under.g), b: mix(self.b, under.b), a: 1.0 }
    }

    /// WCAG 2.x relative luminance.
    pub fn luminance(&self) -> f64 {
        let lin = |c: f64| {
            let c = c / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    fn lab(&self) -> (f64, f64, f64) {
        let lin = |c: f64| {
            let c = c / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = (lin(self.r), lin(self.g), lin(self.b));
        let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
        let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
        (116.0 * f(y) - 16.0, 500.0 * (f(x) - f(y)), 200.0 * (f(y) - f(z)))
    }

    /// CIE76 color difference; about 2 is barely visible. Alpha differences add as if over white.
    pub fn distance(&self, other: &Rgba) -> f64 {
        let (a, b) = (self.over(&WHITE, 1.0).lab(), other.over(&WHITE, 1.0).lab());
        let alpha = (self.a - other.a).abs() * 100.0;
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt() + alpha
    }

    pub fn hex(&self) -> String {
        let c = |v: f64| v.round().clamp(0.0, 255.0) as u8;
        let base = format!("#{:02x}{:02x}{:02x}", c(self.r), c(self.g), c(self.b));
        if self.a < 1.0 {
            format!("{base}{:02x}", c(self.a * 255.0))
        } else {
            base
        }
    }
}

/// WCAG 2.x contrast ratio between two opaque colors, 1 to 21.
pub fn contrast(a: &Rgba, b: &Rgba) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_colors_in_values() {
        let found = find_colors("1px solid #D9DFE5, 0 0 0 3px rgba(0, 0, 0, .5) url(#abc) var(--token-x) white");
        let texts: Vec<&str> = found.iter().map(|f| f.text.as_str()).collect();
        assert_eq!(texts, ["#D9DFE5", "rgba(0, 0, 0, .5)", "white"]);
        assert_eq!(found[1].color.a, 0.5);
        assert!(find_colors("#12345").is_empty() && find_colors("white-space").is_empty());
        assert_eq!(parse("#fff"), Some(WHITE));
        assert_eq!(parse("rgb(255 255 255 / 50%)").map(|c| c.a), Some(0.5));
        assert_eq!(parse("hsl(0, 100%, 50%)").map(|c| c.hex()), Some("#ff0000".into()));
        assert_eq!(parse("linear-gradient(#fff, #000)"), None);
    }

    #[test]
    fn contrast_follows_wcag() {
        assert!((contrast(&WHITE, &BLACK) - 21.0).abs() < 1e-9);
        // #767676 on white is the classic 4.54:1.
        let gray = parse("#767676").unwrap();
        assert!((contrast(&gray, &WHITE) - 4.54).abs() < 0.01);
        let half = parse("rgba(0,0,0,0.5)").unwrap().over(&WHITE, 1.0);
        assert_eq!(half.hex(), "#808080");
        assert!(parse("#6366f1").unwrap().distance(&parse("#6366f2").unwrap()) < 1.0);
    }
}
