//! Text, Markdown and JSON renderers for lint reports and the rule catalog.

use std::collections::BTreeSet;

use crate::checks::{estimate_tokens, Report, Violation};
use crate::json::{self, JsonValue};
use crate::pytext::{char_len, pad_right, py_split_ws, take_chars};
use crate::rules::{rule_by_id, severity_order, Rule, RULES, SEVERITIES};
use crate::{TOOL_NAME, VERSION};

const ANSI_HIGH: &str = "\x1b[31m";
const ANSI_MEDIUM: &str = "\x1b[33m";
const ANSI_LOW: &str = "\x1b[36m";
const ANSI_PASS: &str = "\x1b[32m";
const ANSI_FAIL: &str = "\x1b[31m";
const ANSI_BOLD: &str = "\x1b[1m";
const ANSI_DIM: &str = "\x1b[2m";
const ANSI_RESET: &str = "\x1b[0m";

fn severity_icon(severity: &str) -> &'static str {
    match severity {
        "high" => "🔴",
        "medium" => "🟠",
        "low" => "🟡",
        _ => "",
    }
}

fn ansi_code(color: &str) -> &'static str {
    match color {
        "high" => ANSI_HIGH,
        "medium" => ANSI_MEDIUM,
        "low" => ANSI_LOW,
        "pass" => ANSI_PASS,
        "fail" => ANSI_FAIL,
        "bold" => ANSI_BOLD,
        "dim" => ANSI_DIM,
        _ => ANSI_RESET,
    }
}

fn paint(text: &str, color: &str, enabled: bool) -> String {
    if !enabled {
        return text.to_string();
    }
    format!("{}{}{}", ansi_code(color), text, ANSI_RESET)
}

pub fn severity_counts(report: &Report) -> (usize, usize, usize) {
    let mut high = 0usize;
    let mut medium = 0usize;
    let mut low = 0usize;
    for violation in &report.violations {
        match violation.rule().severity {
            "high" => high += 1,
            "medium" => medium += 1,
            "low" => low += 1,
            _ => {}
        }
    }
    (high, medium, low)
}

pub fn rule_counts(report: &Report) -> Vec<(&'static str, usize)> {
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for violation in &report.violations {
        match counts.iter_mut().find(|(id, _)| *id == violation.rule_id) {
            Some((_, count)) => *count += 1,
            None => counts.push((violation.rule_id, 1)),
        }
    }
    counts.sort_by_key(|(id, _)| {
        let rule = rule_by_id(id).expect("rule id");
        (-severity_order(rule.severity), *id)
    });
    counts
}

pub fn failing_count(report: &Report) -> usize {
    let threshold = severity_order(&report.fail_on);
    report
        .violations
        .iter()
        .filter(|v| severity_order(v.rule().severity) >= threshold)
        .count()
}

fn tool_tokens(raw: &JsonValue) -> i64 {
    let compact = json::dump_compact(raw);
    estimate_tokens(char_len(&compact) as i64, 4)
}

fn dialects_of(report: &Report) -> String {
    let unique: BTreeSet<&str> = report.tools.iter().map(|t| t.dialect.as_str()).collect();
    if unique.is_empty() {
        "unknown".to_string()
    } else {
        unique.into_iter().collect::<Vec<_>>().join("+")
    }
}

// --------------------------------------------------------------------------- text

pub fn render_text(report: &Report, color: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    let active_files = report.files.iter().filter(|f| !f.skipped).count();
    let skipped_files = report.files.iter().filter(|f| f.skipped).count();
    lines.push(format!("{} {} · {}", TOOL_NAME, VERSION, report.target));
    let mut header = format!(
        "dialect: {} · {} tool(s) · {} file(s)",
        dialects_of(report),
        report.tools.len(),
        active_files
    );
    if skipped_files > 0 {
        header.push_str(&format!(" · {} non-tool file(s) skipped", skipped_files));
    }
    lines.push(header);
    lines.push(String::new());

    let (high, medium, low) = severity_counts(report);
    let total = report.violations.len();
    let status = paint(&report.status.to_uppercase(), &report.status, color);
    if total == 0 {
        lines.push(format!(
            "Summary: no violations · fail-on: {} → {}",
            report.fail_on, status
        ));
    } else {
        lines.push(format!(
            "Summary: {} violation(s) — {} high, {} medium, {} low · fail-on: {} → {}",
            total, high, medium, low, report.fail_on, status
        ));
        lines.push(String::new());
        for (rule_id, count) in rule_counts(report) {
            let rule = rule_by_id(rule_id).expect("rule id");
            let label = paint(&pad_right(rule.severity, 6), rule.severity, color);
            lines.push(format!(
                "  {} {} {} x{}",
                rule_id,
                pad_right(rule.name, 36),
                label,
                count
            ));
        }
    }

    for (index, tool) in report.tools.iter().enumerate() {
        let label = if tool.name.is_empty() {
            "(unnamed)"
        } else {
            tool.name.as_str()
        };
        let pointer = if tool.pointer.is_empty() {
            "(root)"
        } else {
            tool.pointer.as_str()
        };
        let tool_violations = report.violations_for(index);
        lines.push(String::new());
        if tool_violations.is_empty() {
            lines.push(format!("-- tool \"{}\" · {} · clean", label, pointer));
            continue;
        }
        let mut mix_counts = [0usize; 3];
        for violation in &tool_violations {
            match violation.rule().severity {
                "high" => mix_counts[0] += 1,
                "medium" => mix_counts[1] += 1,
                "low" => mix_counts[2] += 1,
                _ => {}
            }
        }
        let mix_text = SEVERITIES
            .iter()
            .zip(mix_counts.iter())
            .filter(|(_, count)| **count > 0)
            .map(|(sev, count)| format!("{} {}", count, sev))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!(
            "-- tool \"{}\" · {} · {} violation(s) ({})",
            label,
            pointer,
            tool_violations.len(),
            mix_text
        ));
        for violation in tool_violations {
            let rule = violation.rule();
            let tag = paint(
                &format!("[{}]", pad_right(rule.severity, 6)),
                rule.severity,
                color,
            );
            lines.push(format!(
                "  {} {} {} · {}",
                tag, violation.rule_id, rule.name, violation.location
            ));
            lines.push(format!("           {}", violation.message));
            if !violation.evidence.is_empty() {
                lines.push(format!("           evidence: {}", violation.evidence));
            }
            lines.push(format!("           fix: {}", rule.fix));
        }
    }

    lines.push(String::new());
    if report.exit_code == 1 {
        lines.push(format!(
            "Result: FAIL — {} violation(s) at or above '{}' (exit 1)",
            failing_count(report),
            report.fail_on
        ));
    } else {
        lines.push(format!(
            "Result: PASS — 0 violation(s) at or above '{}' (exit 0)",
            report.fail_on
        ));
    }
    format!("{}\n", lines.join("\n"))
}

// --------------------------------------------------------------------------- markdown

fn md_cell(text: &str, limit: usize) -> String {
    let collapsed = py_split_ws(text).join(" ");
    let collapsed = if char_len(&collapsed) > limit {
        format!("{}…", take_chars(&collapsed, limit - 1))
    } else {
        collapsed
    };
    collapsed.replace('|', "\\|").replace('`', "'")
}

pub fn render_markdown(report: &Report) -> String {
    let (high, medium, low) = severity_counts(report);
    let total = report.violations.len();
    let active_files = report.files.iter().filter(|f| !f.skipped).count();
    let headline = if report.status == "fail" {
        "❌ FAIL"
    } else {
        "✅ PASS"
    };
    let mut lines: Vec<String> = vec![
        format!("## {}: {} ({} violation(s))", TOOL_NAME, headline, total),
        String::new(),
        format!(
            "`{}` · dialect `{}` · {} tool(s) · {} file(s) · fail-on `{}` · exit `{}`",
            report.target,
            dialects_of(report),
            report.tools.len(),
            active_files,
            report.fail_on,
            report.exit_code
        ),
        String::new(),
        "| Severity | Count |".to_string(),
        "|---|---|".to_string(),
        format!("| 🔴 high | {} |", high),
        format!("| 🟠 medium | {} |", medium),
        format!("| 🟡 low | {} |", low),
    ];
    if total > 0 {
        lines.push(String::new());
        lines.push("### Violations by rule".to_string());
        lines.push(String::new());
        lines.push("| Rule | Severity | Count | What it catches |".to_string());
        lines.push("|---|---|---|---|".to_string());
        for (rule_id, count) in rule_counts(report) {
            let rule = rule_by_id(rule_id).expect("rule id");
            lines.push(format!(
                "| `{}` {} | {} {} | {} | {} |",
                rule_id,
                rule.name,
                severity_icon(rule.severity),
                rule.severity,
                count,
                md_cell(rule.summary, 90)
            ));
        }
    }

    for (index, tool) in report.tools.iter().enumerate() {
        let label = if tool.name.is_empty() {
            "(unnamed)"
        } else {
            tool.name.as_str()
        };
        let pointer = if tool.pointer.is_empty() {
            "(root)"
        } else {
            tool.pointer.as_str()
        };
        let tool_violations = report.violations_for(index);
        lines.push(String::new());
        lines.push(format!(
            "### `{}` — {} violation(s)",
            label,
            tool_violations.len()
        ));
        lines.push(String::new());
        if tool_violations.is_empty() {
            lines.push("✅ clean".to_string());
            continue;
        }
        lines.push(format!(
            "`{}` · dialect `{}` · ~{} tokens",
            pointer,
            tool.dialect,
            tool_tokens(&tool.raw)
        ));
        lines.push(String::new());
        lines.push("| Severity | Rule | Location | Message | Evidence |".to_string());
        lines.push("|---|---|---|---|---|".to_string());
        for violation in tool_violations {
            let rule = violation.rule();
            let evidence = if violation.evidence.is_empty() {
                "—".to_string()
            } else {
                format!("`{}`", md_cell(&violation.evidence, 60))
            };
            lines.push(format!(
                "| {} {} | `{}` {} | `{}` | {} | {} |",
                severity_icon(rule.severity),
                rule.severity,
                violation.rule_id,
                rule.name,
                md_cell(&violation.location, 70),
                md_cell(&violation.message, 140),
                evidence
            ));
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

// --------------------------------------------------------------------------- json

fn violation_to_dict(violation: &Violation) -> JsonValue {
    let rule = violation.rule();
    JsonValue::obj(vec![
        ("rule", JsonValue::str(violation.rule_id)),
        ("name", JsonValue::str(rule.name)),
        ("severity", JsonValue::str(rule.severity)),
        ("category", JsonValue::str(rule.category)),
        ("tool", JsonValue::str(&violation.tool)),
        ("file", JsonValue::str(&violation.file)),
        ("location", JsonValue::str(&violation.location)),
        ("message", JsonValue::str(&violation.message)),
        ("evidence", JsonValue::str(&violation.evidence)),
        ("hint", JsonValue::str(rule.fix)),
    ])
}

pub fn report_to_dict(report: &Report) -> JsonValue {
    let (high, medium, low) = severity_counts(report);
    let failing = failing_count(report);
    let mut tools_payload: Vec<JsonValue> = Vec::new();
    for (index, tool) in report.tools.iter().enumerate() {
        let tool_violations = report.violations_for(index);
        let highest = if tool_violations.is_empty() {
            JsonValue::Null
        } else {
            let best = tool_violations
                .iter()
                .max_by_key(|v| severity_order(v.rule().severity))
                .map(|v| v.rule().severity)
                .unwrap_or("low");
            JsonValue::str(best)
        };
        tools_payload.push(JsonValue::obj(vec![
            ("name", JsonValue::str(&tool.name)),
            ("pointer", JsonValue::str(&tool.pointer)),
            ("file", JsonValue::str(&tool.source)),
            ("dialect", JsonValue::str(&tool.dialect)),
            ("violations", JsonValue::Int(tool_violations.len() as i64)),
            ("highest", highest),
            ("tokens", JsonValue::Int(tool_tokens(&tool.raw))),
        ]));
    }
    let by_rule: Vec<JsonValue> = rule_counts(report)
        .into_iter()
        .map(|(rule_id, count)| {
            let rule = rule_by_id(rule_id).expect("rule id");
            JsonValue::obj(vec![
                ("id", JsonValue::str(rule_id)),
                ("name", JsonValue::str(rule.name)),
                ("severity", JsonValue::str(rule.severity)),
                ("count", JsonValue::Int(count as i64)),
            ])
        })
        .collect();
    let files_payload: Vec<JsonValue> = report
        .files
        .iter()
        .map(|info| {
            JsonValue::obj(vec![
                ("path", JsonValue::str(&info.path)),
                ("dialect", JsonValue::str(&info.dialect)),
                ("tools", JsonValue::Int(info.tools as i64)),
                ("skipped", JsonValue::Bool(info.skipped)),
            ])
        })
        .collect();
    let violations_payload: Vec<JsonValue> =
        report.violations.iter().map(violation_to_dict).collect();
    let active_files = report.files.iter().filter(|f| !f.skipped).count();
    let skipped_files = report.files.iter().filter(|f| f.skipped).count();

    JsonValue::obj(vec![
        ("tool", JsonValue::str(TOOL_NAME)),
        ("version", JsonValue::str(VERSION)),
        ("target", JsonValue::str(&report.target)),
        ("fail_on", JsonValue::str(&report.fail_on)),
        ("status", JsonValue::str(&report.status)),
        ("exit_code", JsonValue::Int(report.exit_code as i64)),
        (
            "summary",
            JsonValue::obj(vec![
                ("files", JsonValue::Int(active_files as i64)),
                ("files_skipped", JsonValue::Int(skipped_files as i64)),
                ("tools", JsonValue::Int(report.tools.len() as i64)),
                ("violations", JsonValue::Int(report.violations.len() as i64)),
                ("failing", JsonValue::Int(failing as i64)),
                (
                    "by_severity",
                    JsonValue::obj(vec![
                        ("high", JsonValue::Int(high as i64)),
                        ("medium", JsonValue::Int(medium as i64)),
                        ("low", JsonValue::Int(low as i64)),
                    ]),
                ),
                ("by_rule", JsonValue::Array(by_rule)),
                (
                    "token_estimate",
                    JsonValue::obj(vec![
                        ("total", JsonValue::Int(report.token_stats.total)),
                        (
                            "over_budget",
                            JsonValue::Int(report.token_stats.over_budget),
                        ),
                    ]),
                ),
            ]),
        ),
        ("files", JsonValue::Array(files_payload)),
        ("tools", JsonValue::Array(tools_payload)),
        ("violations", JsonValue::Array(violations_payload)),
    ])
}

pub fn render_json(report: &Report) -> String {
    format!("{}\n", json::dump_pretty(&report_to_dict(report)))
}

// --------------------------------------------------------------------------- rule catalog

pub fn render_rules_text(rules: &[&Rule]) -> String {
    let mut lines: Vec<String> = vec![
        format!("{} {} · {} rules", TOOL_NAME, VERSION, rules.len()),
        String::new(),
        format!(
            "{} {} {} {} Summary",
            pad_right("ID", 7),
            pad_right("Severity", 8),
            pad_right("Category", 12),
            pad_right("Name", 38)
        ),
        format!(
            "{} {} {} {} {}",
            "-".repeat(7),
            "-".repeat(8),
            "-".repeat(12),
            "-".repeat(38),
            "-".repeat(40)
        ),
    ];
    for rule in rules {
        lines.push(format!(
            "{} {} {} {} {}",
            pad_right(rule.id, 7),
            pad_right(rule.severity, 8),
            pad_right(rule.category, 12),
            pad_right(rule.name, 38),
            rule.summary
        ));
    }
    lines.push(String::new());
    lines.push(
        "Every finding prints a fix hint from the rule's `fix` text; scan with --ignore <ID> to silence one."
            .to_string(),
    );
    format!("{}\n", lines.join("\n"))
}

pub fn render_rules_markdown(rules: &[&Rule]) -> String {
    let mut lines: Vec<String> = vec![
        format!("## {} rules ({})", TOOL_NAME, rules.len()),
        String::new(),
        "| ID | Severity | Category | Rule | What it catches |".to_string(),
        "|---|---|---|---|---|".to_string(),
    ];
    for rule in rules {
        lines.push(format!(
            "| `{}` | {} {} | {} | {} | {} |",
            rule.id,
            severity_icon(rule.severity),
            rule.severity,
            rule.category,
            rule.name,
            md_cell(rule.summary, 90)
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

pub fn rules_to_list(rules: &[&Rule]) -> Vec<JsonValue> {
    rules
        .iter()
        .map(|rule| {
            JsonValue::obj(vec![
                ("id", JsonValue::str(rule.id)),
                ("name", JsonValue::str(rule.name)),
                ("severity", JsonValue::str(rule.severity)),
                ("category", JsonValue::str(rule.category)),
                ("summary", JsonValue::str(rule.summary)),
                ("why", JsonValue::str(rule.why)),
                ("fix", JsonValue::str(rule.fix)),
            ])
        })
        .collect()
}

pub fn render_rules_json(rules: &[&Rule]) -> String {
    let payload = JsonValue::obj(vec![
        ("tool", JsonValue::str(TOOL_NAME)),
        ("version", JsonValue::str(VERSION)),
        ("rules", JsonValue::Array(rules_to_list(rules))),
    ]);
    format!("{}\n", json::dump_pretty(&payload))
}

/// All rules in catalog order as references.
pub fn all_rules() -> Vec<&'static Rule> {
    RULES.iter().collect()
}
