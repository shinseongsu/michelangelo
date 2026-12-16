//! How reports read in the panels: 점검 summaries and labels, 디자인 시스템 lines, the 내보낸 사이트 점검 report
//! built from axe-core results (with Korean rule names), and the 기록 comparison line.

use michelangelo_core::js;
use serde_json::{json, Map, Value};

use super::{arg, str_arg};

pub const KIND_LABEL: [(&str, &str); 3] = [("design", "디자인"), ("accessibility", "접근성"), ("writing", "문체")];

pub const CATEGORY_LABEL: [(&str, &str); 4] = [("color", "색"), ("radius", "모서리"), ("spacing", "간격"), ("fontSize", "글자 크기")];

pub const RULE_LABEL: [(&str, &str); 18] = [
    ("token-color", "색 토큰"),
    ("token-radius", "모서리 토큰"),
    ("token-spacing", "간격 토큰"),
    ("token-font-size", "글자 크기 토큰"),
    ("pattern-primary-action", "주요 버튼 위치"),
    ("component-detached", "떨어져 나온 레이어"),
    ("contrast", "글자 대비"),
    ("touch-target-min", "누르는 영역 (최소)"),
    ("touch-target", "누르는 영역 (권장)"),
    ("image-alt", "이미지 대체 텍스트"),
    ("pressable-name", "링크·버튼 이름"),
    ("text-scale-fixed", "글자 배율에 안 커짐"),
    ("large-text-clip", "큰 글씨에서 잘림(추정)"),
    ("button-states", "버튼 상태"),
    ("dictionary", "바꿀 말"),
    ("ending", "끝맺음"),
    ("no-title-period", "제목 마침표"),
    ("no-double-space", "띄어쓰기 두 번"),
];

pub const CHECK_STATUS: [(&str, &str); 5] = [("ok", "통과"), ("warn", "확인 필요"), ("fail", "고칠 것"), ("unknown", "직접 확인"), ("n/a", "해당 없음")];

pub const CHANGE_LABEL: [(&str, &str); 4] = [("added", "추가"), ("removed", "삭제"), ("changed", "바뀜"), ("moved", "이동")];

/// axe-core rules a designed site meets most often, in the editor's voice. Others fall back to axe-core's
/// Korean locale (which lacks newer rules such as target-size), then to English.
pub const RULE_KO: [(&str, &str); 23] = [
    ("color-contrast", "글자와 배경의 대비가 WCAG AA 기준보다 낮아요"),
    ("link-name", "링크에 읽을 수 있는 이름이 없어요"),
    ("button-name", "버튼에 읽을 수 있는 이름이 없어요"),
    ("image-alt", "이미지에 대체 텍스트(alt)가 없어요"),
    ("target-size", "누르는 영역이 24×24px보다 작아요"),
    ("html-has-lang", "html 요소에 언어(lang)가 없어요"),
    ("document-title", "페이지 제목(title)이 없어요"),
    ("frame-title", "iframe에 제목이 없어요"),
    ("nested-interactive", "누르는 요소 안에 또 누르는 요소가 있어요"),
    ("aria-prohibited-attr", "이 요소에 쓸 수 없는 ARIA 속성이 있어요"),
    ("aria-conditional-attr", "역할과 맞지 않는 ARIA 속성이 있어요"),
    ("aria-deprecated-role", "더 쓰지 않는 ARIA 역할을 썼어요"),
    ("aria-braille-equivalent", "점자용 ARIA 속성에 맞는 일반 속성이 없어요"),
    ("aria-tab-name", "탭에 읽을 수 있는 이름이 없어요"),
    ("meta-refresh-no-exceptions", "페이지가 저절로 새로 고쳐져요"),
    ("summary-name", "summary 요소에 읽을 수 있는 이름이 없어요"),
    ("duplicate-id-aria", "ARIA가 가리키는 id가 겹쳐요"),
    ("video-caption", "동영상에 자막이 없어요"),
    ("scrollable-region-focusable", "스크롤되는 영역에 키보드로 갈 수 없어요"),
    ("role-img-alt", "그림 역할 요소에 대체 텍스트가 없어요"),
    ("svg-img-alt", "SVG 그림에 대체 텍스트가 없어요"),
    ("input-image-alt", "이미지 버튼에 대체 텍스트가 없어요"),
    ("label", "입력 칸에 이름표(label)가 없어요"),
];

const IMPACT: [(&str, &str); 4] = [("critical", "심각"), ("serious", "높음"), ("moderate", "보통"), ("minor", "낮음")];

pub const WCAG_TAGS: [&str; 5] = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

/// Motion that starts layers hidden or moving; the site check looks at the page at rest.
const MOTION_ATTRS: [&str; 6] = ["data-appear", "data-te", "data-loop", "data-st", "data-ss", "data-pt"];

fn table(pairs: &[(&str, &str)]) -> Value {
    Value::Object(pairs.iter().map(|(k, v)| (k.to_string(), json!(v))).collect())
}

fn lookup<'a>(pairs: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn n(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// The first `count` UTF-16 units of a string, as JavaScript's `slice(0, count)` cuts it.
fn utf16_cut(s: &str, count: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(count).collect::<Vec<_>>())
}

/// A value as one short line: `empty` when missing, else the text or its JSON, cut to `max` with "…".
fn short(v: Option<&Value>, empty: &str, max: usize, keep: usize) -> String {
    let text = match v {
        None | Some(Value::Null) => return empty.into(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => js::stringify(other, 0),
    };
    if text.encode_utf16().count() > max {
        format!("{}…", utf16_cut(&text, keep))
    } else {
        text
    }
}

/// "42%" for a coverage rate, or "—" when nothing of that kind is in the design.
fn percent(c: Option<&Value>) -> String {
    match c.and_then(|c| c.get("rate")).and_then(Value::as_f64) {
        Some(rate) => format!("{}%", js::num(michelangelo_core::motion::math_round(rate * 100.0))),
        None => "—".into(),
    }
}

/// A design check with nothing to compare: values are written by hand, but no token is used.
fn no_tokens(report: &Value) -> bool {
    report.get("kind").is_some_and(|k| k == "design")
        && report.get("findings").and_then(Value::as_array).is_none_or(Vec::is_empty)
        && report
            .get("coverage")
            .and_then(|c| c.get("document"))
            .and_then(Value::as_object)
            .is_some_and(|d| d.values().any(|c| n(c, "total") > 0.0 && n(c, "tokens") == 0.0))
}

fn summary_text(report: &Value) -> String {
    let s = &report["summary"];
    let parts: Vec<String> = [("오류", n(s, "errors")), ("경고", n(s, "warnings")), ("참고", n(s, "info"))]
        .iter()
        .filter(|(_, c)| *c != 0.0)
        .map(|(l, c)| format!("{l} {}", js::num(*c)))
        .collect();
    if !parts.is_empty() {
        return parts.join(" · ");
    }
    if no_tokens(report) {
        "같은 값의 토큰이 없어 바꿀 곳을 찾지 못했어요. 아래 토큰 후보로 디자인 값을 만들어 보세요"
    } else {
        "찾은 문제가 없어요"
    }
    .into()
}

fn summary_tone(report: &Value) -> &'static str {
    let s = &report["summary"];
    if n(s, "errors") != 0.0 {
        "bad"
    } else if n(s, "warnings") != 0.0 || no_tokens(report) {
        "warn"
    } else {
        "good"
    }
}

/// Rules in a report, most findings first, for the filter chips.
fn rule_counts(report: &Value) -> Value {
    let mut list: Vec<(String, f64)> =
        report["summary"]["byRule"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_f64().unwrap_or(0.0))).collect();
    list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)));
    json!(list.into_iter().map(|(rule, count)| json!({ "rule": rule, "count": count })).collect::<Vec<_>>())
}

/// "3곳 · 홈 2, 설정 1" for a usage count with its pages.
fn usage_line(r: &Value) -> String {
    if n(r, "count") == 0.0 {
        return "쓰는 곳이 없어요".into();
    }
    let pages: Vec<String> = r["byPage"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| format!("{} {}", p.get("name").and_then(Value::as_str).unwrap_or("페이지"), js::num(n(p, "count"))))
        .collect();
    format!("{}곳 · {}", js::num(n(r, "count")), pages.join(", "))
}

/// What a change reaches, in one line.
fn impact_line(r: &Value) -> Option<String> {
    let a = &r["affected"];
    let mut parts = Vec::new();
    let comps = a["components"].as_array().cloned().unwrap_or_default();
    if !comps.is_empty() {
        let names: Vec<String> = comps.iter().map(|c| js::string(c.get("name"))).collect();
        parts.push(format!("컴포넌트 {}개({})", comps.len(), names.join(", ")));
    }
    let instances = a.get("instances").or(a.get("throughComponents")).and_then(Value::as_f64).unwrap_or(0.0);
    if instances != 0.0 {
        parts.push(format!("그 인스턴스 {}개", js::num(instances)));
    }
    if let Some(tokens) = a["tokens"].as_array().filter(|t| !t.is_empty()) {
        parts.push(format!("토큰 {}", tokens.iter().map(|t| js::string(t.get("token"))).collect::<Vec<_>>().join(", ")));
    }
    (!parts.is_empty()).then(|| format!("바꾸면 함께 바뀌어요: {}", parts.join(" · ")))
}

fn spec_file_name(id: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for c in id.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('-');
            in_run = true;
        }
    }
    format!("{out}-spec.md")
}

/// The exported HTML ready for checking: motion attributes removed and reduced motion on.
fn static_site(html: &str) -> String {
    let mut out = html.to_string();
    for a in MOTION_ATTRS {
        let open = format!(" {a}=\"");
        while let Some(start) = out.find(&open) {
            let Some(len) = out[start + open.len()..].find('"') else { break };
            out.replace_range(start..start + open.len() + len + 1, "");
        }
    }
    // The first <body …> gets data-rm="always" in place of its data-rm="<letters>".
    if let Some(body) = out.find("<body") {
        if let Some(end) = out[body..].find('>').map(|e| body + e) {
            let tag = &out[body..end];
            if let Some(at) = tag.find(" data-rm=\"") {
                let value_start = body + at + " data-rm=\"".len();
                if let Some(close) = out[value_start..].find('"') {
                    let value = &out[value_start..value_start + close];
                    if value.chars().all(|c| c.is_ascii_lowercase()) {
                        out.replace_range(value_start..value_start + close, "always");
                    }
                }
            }
        }
    }
    out
}

fn rule_help(rule: &str, help: &str, locale: Option<&Value>) -> String {
    lookup(&RULE_KO, rule)
        .map(str::to_string)
        .or_else(|| locale.and_then(|l| l.get("rules")?.get(rule)?.get("help")?.as_str()).map(str::to_string))
        .unwrap_or_else(|| help.to_string())
}

fn empty_report(version: &str) -> Value {
    json!({ "engine": "axe-core", "version": version, "tags": WCAG_TAGS, "pages": [], "violations": [], "incomplete": [], "summary": { "violations": 0, "elements": 0, "incomplete": 0 } })
}

/// Adds one page's axe-core results; `layers` maps an axe target to the layer it was drawn from.
fn add_page(report: &mut Value, page: &Value, result: &Value, layers: &Map<String, Value>, locale: Option<&Value>) {
    let page_id = js::string(page.get("id"));
    let list = |k: &str| result.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let (violations, incomplete) = (list("violations"), list("incomplete"));
    for v in &violations {
        let id = js::string(v.get("id"));
        let rules = report["violations"].as_array_mut().expect("violations");
        let at = match rules.iter().position(|r| r["rule"] == id.as_str()) {
            Some(i) => i,
            None => {
                rules.push(json!({
                    "rule": id, "impact": v.get("impact").cloned().unwrap_or(Value::Null),
                    "help": rule_help(&id, &js::string(v.get("help")), locale), "helpUrl": v.get("helpUrl"), "nodes": [],
                }));
                rules.len() - 1
            }
        };
        for node in v.get("nodes").and_then(Value::as_array).into_iter().flatten() {
            let target = node.get("target").and_then(|t| t.get(0)).and_then(Value::as_str).unwrap_or_default();
            let layer = layers.get(target).and_then(Value::as_str).map_or_else(|| page_id.clone(), str::to_string);
            let nodes = rules[at]["nodes"].as_array_mut().expect("nodes");
            nodes.push(json!({
                "nodeId": layer, "page": page_id,
                "html": utf16_cut(&js::string(node.get("html")), 200),
                "summary": utf16_cut(node.get("failureSummary").and_then(Value::as_str).unwrap_or_default(), 400),
            }));
        }
    }
    for i in &incomplete {
        let id = js::string(i.get("id"));
        let count = i.get("nodes").and_then(Value::as_array).map_or(0, Vec::len);
        let known = report["incomplete"].as_array_mut().expect("incomplete");
        match known.iter_mut().find(|r| r["rule"] == id.as_str()) {
            Some(r) => r["count"] = json!(n(r, "count") as usize + count),
            None => known.push(json!({ "rule": id, "help": rule_help(&id, &js::string(i.get("help")), locale), "count": count })),
        }
    }
    let count = |list: &[Value]| list.iter().map(|r| r.get("nodes").and_then(Value::as_array).map_or(0, Vec::len)).sum::<usize>();
    let pages = report["pages"].as_array_mut().expect("pages");
    pages.push(json!({ "id": page_id, "name": page.get("name"), "violations": count(&violations), "incomplete": count(&incomplete) }));
    let rules = report["violations"].as_array().cloned().unwrap_or_default();
    let summary = json!({
        "violations": rules.len(),
        "elements": count(&rules),
        "incomplete": report["incomplete"].as_array().map_or(0.0, |l| l.iter().map(|r| n(r, "count")).sum::<f64>()),
    });
    report["summary"] = summary;
}

/// "추가 1 · 삭제 0 · 바뀜 2 · 이동 0 (프레임 1개)", or that nothing changed.
fn compare_line(r: &Value) -> String {
    let s = &r["summary"];
    let total = n(s, "added") + n(s, "removed") + n(s, "changed") + n(s, "moved");
    if total == 0.0 && r.get("document").and_then(Value::as_array).is_none_or(Vec::is_empty) {
        return "바뀐 것이 없어요".into();
    }
    format!(
        "추가 {} · 삭제 {} · 바뀜 {} · 이동 {} (프레임 {}개)",
        js::num(n(s, "added")),
        js::num(n(s, "removed")),
        js::num(n(s, "changed")),
        js::num(n(s, "moved")),
        js::num(n(s, "frames"))
    )
}

pub fn run(op: &str, args: &Value) -> Option<Result<Value, String>> {
    Some(match op {
        "report_labels" => Ok(json!({
            "kind": table(&KIND_LABEL), "category": table(&CATEGORY_LABEL), "rule": table(&RULE_LABEL),
            "checkStatus": table(&CHECK_STATUS), "change": table(&CHANGE_LABEL), "wcagTags": WCAG_TAGS,
        })),
        "percent" => Ok(json!(percent(args.get("coverage")))),
        "rule_counts" => arg(args, "report").map(rule_counts),
        // `{ value }` → one line for a value before or after a fix ("(없음)" when missing).
        "show_value" => Ok(json!(short(args.get("value"), "(없음)", 60, 59))),
        // `{ value }` → one line for a value in a version comparison ("없음" when missing).
        "short_value" => Ok(json!(short(args.get("value"), "없음", 60, 60))),
        "summary_text" => arg(args, "report").map(|r| json!(summary_text(r))),
        "summary_tone" => arg(args, "report").map(|r| json!(summary_tone(r))),
        "usage_line" => arg(args, "result").map(|r| json!(usage_line(r))),
        "impact_line" => arg(args, "result").map(|r| json!(impact_line(r))),
        "spec_file_name" => str_arg(args, "id").map(|id| json!(spec_file_name(id))),
        "static_site" => str_arg(args, "html").map(|h| json!(static_site(h))),
        "rule_help" => (|| Ok(json!(rule_help(str_arg(args, "rule")?, str_arg(args, "help")?, args.get("locale")))))(),
        "impact_label" => Ok(json!(args.get("impact").and_then(Value::as_str).map_or(String::new(), |i| lookup(&IMPACT, i).unwrap_or(i).to_string()))),
        "empty_site_report" => str_arg(args, "version").map(empty_report),
        // `{ report, page, result, layers: { target: layer }, locale? }` → the report with that page added.
        "add_site_page" => (|| {
            let mut report = arg(args, "report")?.clone();
            let layers = args.get("layers").and_then(Value::as_object).cloned().unwrap_or_default();
            add_page(&mut report, arg(args, "page")?, arg(args, "result")?, &layers, args.get("locale"));
            Ok(report)
        })(),
        "compare_line" => arg(args, "report").map(|r| json!(compare_line(r))),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_is_checked_at_rest() {
        let html = r#"<body class="x" data-rm="auto"><div data-appear="fade" data-id="a" data-loop="1">x</div></body>"#;
        assert_eq!(static_site(html), r#"<body class="x" data-rm="always"><div data-id="a">x</div></body>"#);
    }

    #[test]
    fn lines_read_like_the_panels() {
        assert_eq!(spec_file_name("my button/1"), "my-button-1-spec.md");
        assert_eq!(short(Some(&json!({ "a": 1 })), "(없음)", 60, 59), r#"{"a":1}"#);
        assert_eq!(percent(Some(&json!({ "rate": 0.425 }))), "43%");
        assert_eq!(percent(Some(&json!({ "rate": null }))), "—");
    }
}
