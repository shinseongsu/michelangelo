//! The few JavaScript rules the file format depends on, so results match what the editor's
//! TypeScript produced: number formatting, `toFixed`, `String(value)`, truthiness, object key
//! order, and `JSON.stringify`.

use serde_json::{Map, Value};

/// JavaScript `Number.prototype.toString()` for a finite or non-finite number.
pub fn num(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let sign = if v < 0.0 { "-" } else { "" };
    // Shortest round-trip digits, as JavaScript picks them.
    let sci = format!("{:e}", v.abs());
    let (mantissa, exp) = sci.split_once('e').expect("exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().expect("exponent") + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let e = if e < 0 { format!("-{}", -e) } else { format!("+{e}") };
        if k == 1 {
            format!("{digits}e{e}")
        } else {
            format!("{}.{}e{e}", &digits[..1], &digits[1..])
        }
    };
    format!("{sign}{body}")
}

/// JavaScript `Number.prototype.toFixed(digits)`: ties go to the larger magnitude.
pub fn to_fixed(v: f64, digits: usize) -> String {
    if !v.is_finite() || v.abs() >= 1e21 {
        return num(v);
    }
    let negative = v < 0.0;
    let x = v.abs();
    // Enough decimals to write `x` exactly: one per fractional bit.
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i32;
    let mantissa = bits & ((1u64 << 52) - 1);
    let (m, e) = if exp == 0 { (mantissa, -1074) } else { (mantissa | (1u64 << 52), exp - 1075) };
    let frac_bits = if m == 0 { 0 } else { (-(e + m.trailing_zeros() as i32)).max(0) as usize };
    let exact = format!("{:.*}", frac_bits.max(digits + 1), x);
    let (int_part, frac) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut kept: Vec<u8> = int_part.bytes().chain(frac.bytes().take(digits)).collect();
    if frac.as_bytes().get(digits).is_some_and(|d| *d >= b'5') {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let int_len = kept.len() - digits;
    let text = String::from_utf8(kept).expect("digits");
    let out = if digits == 0 { text } else { format!("{}.{}", &text[..int_len], &text[int_len..]) };
    if negative {
        format!("-{out}")
    } else {
        out
    }
}

/// `Number(v.toFixed(digits))`.
pub fn round(v: f64, digits: usize) -> f64 {
    to_fixed(v, digits).parse().unwrap_or(v)
}

/// JavaScript `Number(string)`: trimmed, empty is 0, hex/octal/binary prefixes, `Infinity`, else NaN.
pub fn number_from_str(s: &str) -> f64 {
    let t = trim(s);
    if t.is_empty() {
        return 0.0;
    }
    let radix = |prefix: &str, radix: u32| t.strip_prefix(prefix).or_else(|| t.strip_prefix(&prefix.to_uppercase())).map(|d| (d, radix));
    if let Some((digits, r)) = radix("0x", 16).or_else(|| radix("0o", 8)).or_else(|| radix("0b", 2)) {
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(r)) {
            return f64::NAN;
        }
        return digits.chars().fold(0.0, |acc, c| acc * r as f64 + c.to_digit(r).unwrap_or(0) as f64);
    }
    let unsigned = t.strip_prefix(['+', '-']).unwrap_or(t);
    if unsigned == "Infinity" {
        return if t.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(i) => (&unsigned[..i], Some(&unsigned[i + 1..])),
        None => (unsigned, None),
    };
    let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |d: &str| d.bytes().all(|b| b.is_ascii_digit());
    let mantissa_ok = digits(whole) && digits(frac) && !(whole.is_empty() && frac.is_empty()) && mantissa.matches('.').count() <= 1;
    let exponent_ok = exponent.is_none_or(|e| {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && digits(e)
    });
    if mantissa_ok && exponent_ok {
        t.parse().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

/// A finite JSON number.
pub fn finite(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|n| n.is_finite())
}

/// `Number.isInteger`.
pub fn is_integer(v: Option<&Value>) -> bool {
    finite(v).is_some_and(|n| n.fract() == 0.0)
}

/// `typeof v === 'object' && v !== null && !Array.isArray(v)`.
pub fn object(v: Option<&Value>) -> Option<&Map<String, Value>> {
    v.and_then(Value::as_object)
}

/// JavaScript truthiness of a present value (`undefined` is `None` and falsy).
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `v ?? fallback`: `null` and missing both fall through.
pub fn nullish(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| !x.is_null())
}

/// JavaScript `String(v)` (and template literal interpolation); `None` is `undefined`.
pub fn string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => num(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(items)) => items.iter().map(|x| if x.is_null() { String::new() } else { string(Some(x)) }).collect::<Vec<_>>().join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// Whether a key is an array index, which JavaScript objects list first, in numeric order.
fn is_index(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 10
        && key.bytes().all(|b| b.is_ascii_digit())
        && (key == "0" || !key.starts_with('0'))
        && key.parse::<u64>().is_ok_and(|n| n < u32::MAX as u64)
}

/// Object entries in JavaScript order: array-index keys ascending, then the rest as inserted.
pub fn entries(map: &Map<String, Value>) -> Vec<(&String, &Value)> {
    if !map.keys().any(|k| is_index(k)) {
        return map.iter().collect();
    }
    let mut index: Vec<(&String, &Value)> = map.iter().filter(|(k, _)| is_index(k)).collect();
    index.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(0));
    index.extend(map.iter().filter(|(k, _)| !is_index(k)));
    index
}

/// JavaScript `JSON.stringify(value)` (`indent` 0) or `JSON.stringify(value, null, indent)`.
pub fn stringify(value: &Value, indent: usize) -> String {
    let mut out = String::new();
    write_json(&mut out, value, indent, 0);
    out
}

/// The file text the editor and the MCP save: two-space JSON and a final newline.
pub fn file_text(value: &Value) -> String {
    let mut out = stringify(value, 2);
    out.push('\n');
    out
}

pub fn quote(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_json(out: &mut String, value: &Value, indent: usize, depth: usize) {
    let newline = |out: &mut String, depth: usize| {
        if indent > 0 {
            out.push('\n');
            out.push_str(&" ".repeat(indent * depth));
        }
    };
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            let x = n.as_f64().unwrap_or(f64::NAN);
            out.push_str(&if x.is_finite() { num(x) } else { "null".into() });
        }
        Value::String(s) => quote(out, s),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write_json(out, item, indent, depth + 1);
            }
            newline(out, depth);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (key, item)) in entries(map).into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                quote(out, key);
                out.push(':');
                if indent > 0 {
                    out.push(' ');
                }
                write_json(out, item, indent, depth + 1);
            }
            newline(out, depth);
            out.push('}');
        }
    }
}

/// JavaScript `encodeURIComponent`.
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Escapes text for HTML content and attribute values.
pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// `s.slice(0, n)` counted in UTF-16 units, as JavaScript strings are.
pub fn slice_utf16(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&units)
}

/// `s.length` in UTF-16 units.
pub fn len_utf16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// JavaScript `String.prototype.trim()` whitespace.
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// The characters JavaScript's `\s` and `trim()` treat as white space.
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_print_like_javascript() {
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
            (10.0, "10"),
            (1.5, "1.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (1e-7, "1e-7"),
            (1.2345e-7, "1.2345e-7"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.000001, "0.000001"),
            (-2.5e-10, "-2.5e-10"),
            (5e-324, "5e-324"),
        ];
        for (v, want) in cases {
            assert_eq!(num(v), want, "{v:?}");
        }
    }

    #[test]
    fn to_fixed_rounds_ties_up() {
        assert_eq!(to_fixed(0.125, 2), "0.13");
        assert_eq!(to_fixed(0.0625, 3), "0.063");
        assert_eq!(to_fixed(1.005, 2), "1.00");
        assert_eq!(to_fixed(-0.0625, 3), "-0.063");
        assert_eq!(to_fixed(9.9999, 3), "10.000");
        assert_eq!(to_fixed(2.0, 0), "2");
        assert_eq!(round(0.99995, 4), 1.0);
    }

    #[test]
    fn stringify_matches_json_stringify() {
        let v: Value = serde_json::from_str(r#"{"b":1,"10":2,"2":[],"a":{},"s":"\u0001\t\"x "}"#).unwrap();
        assert_eq!(stringify(&v, 0), r#"{"2":[],"10":2,"b":1,"a":{},"s":"\u0001\t\"x"#.to_string() + "\u{2028}\"}");
        assert_eq!(stringify(&json!({ "a": [1, { "b": 2.0 }] }), 2), "{\n  \"a\": [\n    1,\n    {\n      \"b\": 2\n    }\n  ]\n}");
    }

    #[test]
    fn strings_like_javascript() {
        assert_eq!(string(Some(&json!([1, null, "a", [2, 3]]))), "1,,a,2,3");
        assert_eq!(string(Some(&json!({}))), "[object Object]");
        assert_eq!(encode_uri_component("a b/é"), "a%20b%2F%C3%A9");
        assert_eq!(number_from_str(" 4 "), 4.0);
        assert_eq!(number_from_str("0x1A"), 26.0);
        assert_eq!(number_from_str(".5e1"), 5.0);
        assert!(number_from_str("4px").is_nan() && number_from_str("inf").is_nan() && number_from_str("1.2.3").is_nan());
        assert_eq!(number_from_str("-Infinity"), f64::NEG_INFINITY);
    }
}
