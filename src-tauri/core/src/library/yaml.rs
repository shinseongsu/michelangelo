//! A small YAML writer for JSON values (block style, two-space indent), for the component spec as
//! YAML. Strings that YAML could read as something else (numbers, booleans, null, dates, text with
//! `: ` or ` #`, leading or trailing spaces, several lines) are written in double quotes with JSON
//! escapes, which YAML 1.2 reads the same way. Key order is kept.

use serde_json::Value;

/// Whether a string must be quoted to read back as the same string.
fn needs_quotes(s: &str) -> bool {
    if s.is_empty() || s.trim() != s || s.contains('\n') || s.contains('\r') || s.contains('\t') {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    if ["true", "false", "yes", "no", "on", "off", "null", "~", "y", "n"].contains(&lower.as_str()) {
        return true;
    }
    if s.parse::<f64>().is_ok() || lower.starts_with("0x") || lower.starts_with("0o") || lower == ".inf" || lower == "-.inf" || lower == ".nan" {
        return true;
    }
    // A date or time would be read as one by some readers.
    if s.len() >= 8 && s.as_bytes()[..4].iter().all(u8::is_ascii_digit) && s.as_bytes()[4] == b'-' {
        return true;
    }
    let first = s.chars().next().unwrap_or(' ');
    if "-?:,[]{}#&*!|>'\"%@`".contains(first) {
        return true;
    }
    s.contains(": ") || s.contains(" #") || s.ends_with(':') || s.chars().any(|c| c.is_control())
}

fn scalar(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => crate::js::num(n.as_f64().unwrap_or(0.0)),
        Value::String(s) if needs_quotes(s) => serde_json::to_string(s).unwrap_or_default(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => "[]".into(),
        Value::Object(o) if o.is_empty() => "{}".into(),
        _ => String::new(),
    }
}

fn key(k: &str) -> String {
    if needs_quotes(k) {
        serde_json::to_string(k).unwrap_or_default()
    } else {
        k.to_string()
    }
}

fn is_block(v: &Value) -> bool {
    matches!(v, Value::Array(a) if !a.is_empty()) || matches!(v, Value::Object(o) if !o.is_empty())
}

fn write(v: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match v {
        Value::Object(o) if !o.is_empty() => {
            for (k, x) in o {
                if is_block(x) {
                    out.push_str(&format!("{pad}{}:\n", key(k)));
                    write(x, indent + 2, out);
                } else {
                    out.push_str(&format!("{pad}{}: {}\n", key(k), scalar(x)));
                }
            }
        }
        Value::Array(a) if !a.is_empty() => {
            for x in a {
                match x {
                    Value::Object(o) if !o.is_empty() => {
                        // The first key goes on the dash line; the rest line up under it.
                        let mut inner = String::new();
                        write(x, indent + 2, &mut inner);
                        out.push_str(&format!("{pad}- {}", &inner[indent + 2..]));
                    }
                    Value::Array(inner) if !inner.is_empty() => {
                        out.push_str(&format!("{pad}-\n"));
                        write(x, indent + 2, out);
                    }
                    _ => out.push_str(&format!("{pad}- {}\n", scalar(x))),
                }
            }
        }
        other => out.push_str(&format!("{pad}{}\n", scalar(other))),
    }
}

/// The value as a YAML document.
pub fn to_yaml(v: &Value) -> String {
    let mut out = String::new();
    write(v, 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn writes_blocks_and_quotes_what_needs_it() {
        let v = json!({
            "id": "button", "name": "Button: primary", "count": 3, "ratio": 4.5, "on": true, "none": null, "empty": [], "map": {},
            "values": ["Small", "yes", "12", "#fff", "a #b", " pad", "2026-12-13T00:00:00Z", "두 줄\n글"],
            "parts": [{ "id": "label", "style": { "color": "var(--token-ink)" } }, { "id": "icon" }],
            "grid": [[1, 2], []]
        });
        assert_eq!(
            to_yaml(&v),
            "id: button\nname: \"Button: primary\"\ncount: 3\nratio: 4.5\n\"on\": true\nnone: null\nempty: []\nmap: {}\nvalues:\n  - Small\n  - \"yes\"\n  - \"12\"\n  - \"#fff\"\n  - \"a #b\"\n  - \" pad\"\n  - \"2026-12-13T00:00:00Z\"\n  - \"두 줄\\n글\"\nparts:\n  - id: label\n    style:\n      color: var(--token-ink)\n  - id: icon\ngrid:\n  -\n    - 1\n    - 2\n  - []\n"
        );
    }
}
