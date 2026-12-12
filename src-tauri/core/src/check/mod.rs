//! 점검: design checks that read the document and say what to change, like a linter. Three kinds:
//!
//! - [`design`] (디자인 점검): values written by hand where a design value (token) exists, token
//!   coverage per document and canvas page, screen pattern rules from `design/check-rules.json`, and
//!   layers copied from a main component instead of being instances ([`detached`]).
//! - [`a11y`] (접근성 점검): WCAG 2.x text contrast in the light and dark theme, touch target size,
//!   image `alt`, names of links and buttons that show only an icon, and pressed/disabled variants of
//!   button components. Larger fonts breaking layout
//!   are measured on the rendered canvas by the editor's 문구 점검 (`src/textCheck.ts`).
//! - [`writing`] (문체 점검): a replace-this-with-that dictionary, sentence endings (해요체 or
//!   합니다체), no period after a title, and double spaces, from `design/check-rules.json`.
//!
//! A layer's own `lint` setting turns a rule off for it and what is inside it ([`layer`]).
//!
//! Every finding names the layer, the JSON path of the value, the current value, and the suggestion.
//! A finding may carry a [`Fix`]; `safe` fixes do not change how the design looks (a token with the
//! same value) or follow a rule the project wrote down, so they can be applied all at once.

pub mod a11y;
pub mod color;
pub mod config;
pub mod design;
pub mod detached;
pub mod fix;
pub mod large_text;
pub mod layer;
pub mod walk;
pub mod writing;

use serde_json::{json, Map, Value};

pub use config::{read_config, Config, Severity};
pub use fix::{apply_fixes, Fix, FixOp};
pub use walk::Loc;

/// Where a project keeps its check rules, relative to the project folder.
pub const RULES_FILE: &str = "design/check-rules.json";
/// Where a project keeps its own design guidelines, relative to the project folder.
pub const GUIDELINES_FILE: &str = "design/guidelines.md";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Design,
    Accessibility,
    Writing,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Design, Kind::Accessibility, Kind::Writing];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Design => "design",
            Kind::Accessibility => "accessibility",
            Kind::Writing => "writing",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: Severity,
    /// The layer as the canvas names it (`<instance>::<layer>` inside an instance).
    pub node_id: String,
    /// Breakpoint or variant whose override holds the value, if any.
    pub context: Option<String>,
    /// Canvas page id.
    pub page: String,
    /// Where the value is in the file.
    pub loc: Loc,
    pub message: String,
    pub current: Option<Value>,
    pub suggestion: Option<String>,
    pub token: Option<String>,
    pub fix: Option<Fix>,
    /// The fix keeps the look (or follows a rule the project wrote), so it may be applied without review.
    pub safe: bool,
    /// Rule-specific numbers, such as `ratio` and `themes` for contrast.
    pub extra: Map<String, Value>,
}

impl Finding {
    pub fn new(rule: &'static str, severity: Severity, node_id: impl Into<String>, page: &str, loc: Loc, message: String) -> Self {
        Finding {
            rule,
            severity,
            node_id: node_id.into(),
            context: None,
            page: page.to_string(),
            loc,
            message,
            current: None,
            suggestion: None,
            token: None,
            fix: None,
            safe: false,
            extra: Map::new(),
        }
    }
}

/// What one check found, plus kind-specific summaries (coverage, candidates, notes).
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub extra: Map<String, Value>,
}

/// Runs one kind of check. `page` limits it to one canvas page.
pub fn check(doc: &Value, kind: Kind, config: &Config, page: Option<&str>) -> Report {
    let config = &config.clone().with_pages(doc);
    let mut report = match kind {
        Kind::Design => design::check(doc, config, page),
        Kind::Accessibility => a11y::check(doc, config, page),
        Kind::Writing => writing::check(doc, config, page),
    };
    let off = layer::apply(doc, &mut report.findings, |rule| config.severity(rule));
    if off > 0 {
        report.extra.insert("ignoredByLayer".into(), json!(off));
    }
    let order = |s: Severity| match s {
        Severity::Error => 0,
        Severity::Warn => 1,
        _ => 2,
    };
    report.findings.sort_by_key(|f| order(f.severity));
    report
}

/// A key for each finding that stays the same while the document does: rule, JSON pointer, and a
/// counter when one value has several findings of the same rule.
pub fn keys(findings: &[Finding]) -> Vec<String> {
    let mut seen = std::collections::HashMap::<String, usize>::new();
    findings
        .iter()
        .map(|f| {
            let base = format!("{}@{}", f.rule, f.loc.pointer());
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            if *n == 1 {
                base
            } else {
                format!("{base}#{n}")
            }
        })
        .collect()
}

/// The report as JSON for the MCP tools and the editor: a summary, the first `limit` findings, and
/// the kind's own summaries.
pub fn report_json(kind: Kind, report: &Report, config: &Config, limit: Option<usize>) -> Value {
    let keys = keys(&report.findings);
    let count = |s: Severity| report.findings.iter().filter(|f| f.severity == s).count();
    let mut by_rule = Map::new();
    for f in &report.findings {
        let n = by_rule.get(f.rule).and_then(Value::as_u64).unwrap_or(0);
        by_rule.insert(f.rule.to_string(), json!(n + 1));
    }
    let fixable = report.findings.iter().filter(|f| f.safe && f.fix.is_some()).count();
    let shown = limit.unwrap_or(usize::MAX).min(report.findings.len());
    let findings: Vec<Value> = report.findings.iter().zip(&keys).take(shown).map(|(f, key)| finding_json(f, key)).collect();
    let mut out = Map::new();
    out.insert("kind".into(), json!(kind.as_str()));
    out.insert(
        "summary".into(),
        json!({ "errors": count(Severity::Error), "warnings": count(Severity::Warn), "info": count(Severity::Info), "fixable": fixable, "byRule": by_rule }),
    );
    for (k, v) in &report.extra {
        out.insert(k.clone(), v.clone());
    }
    if !config.errors.is_empty() {
        out.insert("configErrors".into(), json!(config.errors));
    }
    out.insert("findings".into(), Value::Array(findings));
    if shown < report.findings.len() {
        out.insert("truncated".into(), json!(report.findings.len() - shown));
    }
    Value::Object(out)
}

fn finding_json(f: &Finding, key: &str) -> Value {
    let mut o = Map::new();
    o.insert("key".into(), json!(key));
    o.insert("rule".into(), json!(f.rule));
    o.insert("severity".into(), json!(f.severity.as_str()));
    o.insert("nodeId".into(), json!(f.node_id));
    if let Some(c) = &f.context {
        o.insert("context".into(), json!(c));
    }
    o.insert("page".into(), json!(f.page));
    o.insert("path".into(), json!(f.loc.dotted()));
    o.insert("message".into(), json!(f.message));
    if let Some(v) = &f.current {
        o.insert("current".into(), v.clone());
    }
    if let Some(s) = &f.suggestion {
        o.insert("suggestion".into(), json!(s));
    }
    if let Some(t) = &f.token {
        o.insert("token".into(), json!(t));
    }
    o.insert("fixable".into(), json!(f.safe && f.fix.is_some()));
    if let Some(fix) = &f.fix {
        o.insert("fix".into(), fix.to_json());
    }
    for (k, v) in &f.extra {
        o.insert(k.clone(), v.clone());
    }
    Value::Object(o)
}

/// A short name for messages: the layer name, else its text, else its id, at most 20 characters.
pub fn display_name(node: &Map<String, Value>, id: &str) -> String {
    let text = node.get("text").and_then(Value::as_str).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    let name = node.get("name").and_then(Value::as_str).filter(|n| !n.is_empty() && !matches!(n.to_lowercase().as_str(), "text" | "텍스트"));
    let name = name.map(str::to_string).or_else(|| (!text.is_empty()).then_some(text)).unwrap_or_else(|| id.to_string());
    if name.chars().count() > 20 {
        format!("{}…", name.chars().take(19).collect::<String>())
    } else {
        name
    }
}

/// A Korean particle that fits the sound before it: `josa("값", "은", "는")` is "은". The sound of a
/// word in parentheses or quotes is skipped, digits are read as Korean numbers, and `px` as 픽셀.
/// For a Latin word both forms are given, as "은(는)".
pub fn josa(word: &str, with_final: &str, without: &str) -> String {
    let trimmed = word.trim_end_matches(|c: char| !c.is_alphanumeric());
    let rieul_ro = with_final == "으로";
    let final_of = |c: char| -> Option<Option<u32>> {
        let code = c as u32;
        if (0xac00..=0xd7a3).contains(&code) {
            let jong = (code - 0xac00) % 28;
            return Some((jong != 0).then_some(jong));
        }
        // 영 일 이 삼 사 오 육 칠 팔 구: the final sound of each digit.
        c.to_digit(10).map(|d| [Some(21), Some(8), None, Some(16), None, None, Some(1), Some(8), Some(8), None][d as usize])
    };
    let lower = trimmed.to_ascii_lowercase();
    let sound = if lower.ends_with("px") {
        Some(Some(8))
    } else if word.trim_start_matches('\'').starts_with('#') && lower.ends_with(|c: char| ('a'..='f').contains(&c)) {
        // Hex digits a–f are read 에이, 비, 씨, 디, 이, 에프: no final sound.
        Some(None)
    } else {
        trimmed.chars().last().and_then(final_of)
    };
    match sound {
        Some(Some(8)) if rieul_ro => without.to_string(),
        Some(Some(_)) => with_final.to_string(),
        Some(None) => without.to_string(),
        None => format!("{with_final}({without})"),
    }
}

/// Rounds for messages: at most two decimals, no trailing zeros.
pub fn short(n: f64) -> String {
    crate::js::num(crate::js::round(n, 2))
}

/// Runs the asked kinds and returns `{ "<kind>": report, … }` for the editor and the command line tool.
pub fn run_checks(doc: &Value, kinds: &[Kind], rules: Option<&str>, page: Option<&str>, limit: Option<usize>) -> Value {
    let config = read_config(rules);
    let mut out = Map::new();
    for kind in kinds {
        out.insert(kind.as_str().into(), report_json(*kind, &check(doc, *kind, &config, page), &config, limit));
    }
    Value::Object(out)
}

/// The findings a fix would apply: the ones named by `keys`, or every `safe` fix when no keys are given.
pub fn chosen_fixes(doc: &Value, kinds: &[Kind], config: &Config, keys: Option<&[String]>) -> Vec<(String, Finding)> {
    let mut out = Vec::new();
    for kind in kinds {
        let report = check(doc, *kind, config, None);
        let names = self::keys(&report.findings);
        for (key, f) in names.into_iter().zip(report.findings) {
            let wanted = match keys {
                Some(list) => list.contains(&key),
                None => f.safe,
            };
            if wanted && f.fix.is_some() {
                out.push((key, f));
            }
        }
    }
    out
}

/// Applies fixes to a copy of the document: `{ "doc": …, "applied": [{ key, path, before, after, skipped? }] }`.
pub fn fix_doc(doc: &Value, kinds: &[Kind], rules: Option<&str>, keys: Option<&[String]>) -> Value {
    let config = read_config(rules);
    let chosen = chosen_fixes(doc, kinds, &config, keys);
    let mut next = doc.clone();
    let fixes: Vec<&Fix> = chosen.iter().filter_map(|(_, f)| f.fix.as_ref()).collect();
    let applied = apply_fixes(&mut next, &fixes);
    let list: Vec<Value> = chosen
        .iter()
        .zip(applied)
        .map(|((key, _), a)| {
            let mut o = json!({ "key": key, "path": a.path, "before": a.before, "after": a.after });
            if let Some(why) = a.skipped {
                o["skipped"] = json!(why);
            }
            o
        })
        .collect();
    json!({ "doc": next, "applied": list })
}

#[cfg(test)]
mod tests {
    use super::josa;

    #[test]
    fn particles_follow_the_sound() {
        assert_eq!(josa("값", "은", "는"), "은");
        assert_eq!(josa("해요체", "은", "는"), "는");
        assert_eq!(josa("'눌러 주세요'", "을", "를"), "를");
        assert_eq!(josa("#1D2433", "은", "는"), "은");
        assert_eq!(josa("12px", "은", "는"), "은");
        assert_eq!(josa("발송됐어요.", "으로", "로"), "로");
        assert_eq!(josa("서울", "으로", "로"), "로");
        assert_eq!(josa("집", "으로", "로"), "으로");
        assert_eq!(josa("Primary", "을", "를"), "을(를)");
        assert_eq!(josa("#3355ff", "은", "는"), "는");
    }
}
