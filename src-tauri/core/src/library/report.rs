//! `report_design_system`: the state of the design system in one answer — how many tokens and
//! components there are and which nothing uses, how much of the design uses tokens, how many
//! findings each check has, and how many layers were copied from a component instead of used as an
//! instance. Computed when asked; on a large design it runs every check once.

use serde_json::{json, Map, Value};

use crate::check::{self, read_config, Kind};
use crate::js;

fn count_by(list: &[Value], key: &str) -> Map<String, Value> {
    let mut out = Map::new();
    for v in list {
        let k = js::string(v.get(key));
        let n = out.get(&k).and_then(Value::as_u64).unwrap_or(0);
        out.insert(k, json!(n + 1));
    }
    out
}

/// The report as JSON. `rules` is the project's `design/check-rules.json`.
pub fn report(doc: &Value, rules: Option<&str>) -> Value {
    let config = read_config(rules);
    let unused = super::usages::unused(doc);
    let tokens: Vec<Value> = doc.get("tokens").and_then(Value::as_array).cloned().unwrap_or_default();
    let unused_tokens = unused["tokens"].as_array().cloned().unwrap_or_default();
    let mut mains = Vec::new();
    let mut variants = 0;
    for s in check::walk::spots(doc, None).iter().filter(|s| !s.is_override && js::truthy(s.obj.get("component"))) {
        mains.push(s.id.clone());
        variants += s.obj.get("variants").and_then(Value::as_array).map_or(0, Vec::len);
    }
    let unused_components = unused["components"].as_array().cloned().unwrap_or_default();
    let unused_variants = unused["variants"].as_array().cloned().unwrap_or_default();

    let mut checks = Map::new();
    let mut coverage = Value::Null;
    let mut detached = Vec::new();
    for kind in Kind::ALL {
        let report = check::check(doc, kind, &config, None);
        let json = check::report_json(kind, &report, &config, Some(0));
        let mut summary = json["summary"].clone();
        if let Some(n) = json.get("ignoredByLayer") {
            summary["ignoredByLayer"] = n.clone();
        }
        checks.insert(kind.as_str().into(), summary);
        if kind == Kind::Design {
            coverage = json["coverage"]["document"].clone();
            detached = report
                .findings
                .iter()
                .filter(|f| f.rule == check::detached::RULE)
                .map(|f| json!({ "nodeId": f.node_id, "page": f.page, "component": f.extra.get("component") }))
                .collect();
        }
    }
    let mut cover_total = (0, 0);
    for c in coverage.as_object().into_iter().flat_map(|m| m.values()) {
        cover_total.0 += c["tokens"].as_u64().unwrap_or(0);
        cover_total.1 += c["total"].as_u64().unwrap_or(0);
    }
    let rate = if cover_total.1 == 0 { Value::Null } else { json!(js::round(cover_total.0 as f64 / cover_total.1 as f64, 3)) };
    let notes = super::notes::list(doc, super::notes::Filter::All, None);
    json!({
        "tokens": {
            "total": tokens.len(),
            "byKind": count_by(&tokens, "kind"),
            "used": tokens.len() - unused_tokens.len(),
            "unused": unused_tokens,
        },
        "components": {
            "total": mains.len(),
            "used": mains.len() - unused_components.len(),
            "unused": unused_components,
            "variants": { "total": variants, "unused": unused_variants },
            "detached": { "count": detached.len(), "layers": detached.iter().take(50).cloned().collect::<Vec<_>>() },
        },
        "coverage": { "rate": rate, "tokens": cover_total.0, "total": cover_total.1, "byCategory": coverage },
        "checks": Value::Object(checks),
        "notes": { "open": notes["open"], "resolved": notes["resolved"] },
    })
}

fn pct(v: &Value) -> String {
    v.as_f64().map_or("—".into(), |r| format!("{}%", (r * 100.0).round()))
}

/// The report in a few lines for people.
pub fn text(r: &Value) -> String {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let len = |v: &Value| v.as_array().map_or(0, Vec::len);
    let mut lines = vec![
        format!("토큰 {}개 · 쓰는 것 {} · 안 쓰는 것 {}", n(&r["tokens"]["total"]), n(&r["tokens"]["used"]), len(&r["tokens"]["unused"])),
        format!(
            "컴포넌트 {}개 · 인스턴스가 있는 것 {} · 안 쓰는 것 {} · 안 쓰는 변형 {}/{}",
            n(&r["components"]["total"]),
            n(&r["components"]["used"]),
            len(&r["components"]["unused"]),
            len(&r["components"]["variants"]["unused"]),
            n(&r["components"]["variants"]["total"])
        ),
        format!("떨어져 나온 레이어(인스턴스가 아닌 복사본) {}개", n(&r["components"]["detached"]["count"])),
        format!("토큰 사용률 {} ({}/{}곳)", pct(&r["coverage"]["rate"]), n(&r["coverage"]["tokens"]), n(&r["coverage"]["total"])),
    ];
    for (kind, label) in [("design", "디자인"), ("accessibility", "접근성"), ("writing", "문체")] {
        let s = &r["checks"][kind];
        lines.push(format!("{label} 점검: 오류 {} · 경고 {} · 참고 {}", n(&s["errors"]), n(&s["warnings"]), n(&s["info"])));
    }
    lines.push(format!("메모: 열림 {} · 닫힘 {}", n(&r["notes"]["open"]), n(&r["notes"]["resolved"])));
    lines.join("\n")
}
