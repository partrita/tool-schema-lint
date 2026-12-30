mod common;

use common::*;
use tool_schema_lint::checks::analyze;
use tool_schema_lint::json::{self, JsonValue};
use tool_schema_lint::render::{
    all_rules, render_json, render_markdown, render_rules_json, render_rules_markdown,
    render_rules_text, render_text, report_to_dict,
};
use tool_schema_lint::VERSION;

fn mixed_report(dir: &std::path::Path) -> tool_schema_lint::checks::Report {
    let tools = [
        make_tool_with(&[("name", r#""good_tool""#)]),
        make_tool_with(&[
            ("name", r#""bad_tool""#),
            ("description", r#""Runs stuff.""#),
        ]),
    ];
    scan_tools(dir, &tools, None)
}

#[test]
fn test_render_text_pass() {
    let dir = TempDir::new("rt_pass");
    let report = scan_tools(dir.path(), &[make_tool()], None);
    let text = render_text(&report, false);
    assert!(text.contains(&format!("tool-schema-lint {}", VERSION)));
    assert!(text.contains("Summary: no violations"));
    assert!(text.contains("tool \"sample_tool\"") && text.contains("clean"));
    assert!(text.contains("Result: PASS") && text.contains("(exit 0)"));
    assert!(!text.contains("\x1b["));
}

#[test]
fn test_render_text_fail_lists_findings() {
    let dir = TempDir::new("rt_fail");
    let report = mixed_report(dir.path());
    let text = render_text(&report, false);
    assert!(text.contains("Summary: 2 violation(s)"));
    assert!(text.contains("TSL104"));
    assert!(text.contains("fix:"));
    assert!(text.contains("Result: FAIL") && text.contains("(exit 1)"));
    assert!(text.contains("bad_tool"));
}

#[test]
fn test_render_text_color_only_when_enabled() {
    let dir = TempDir::new("rt_color");
    let report = mixed_report(dir.path());
    let plain = render_text(&report, false);
    let colored = render_text(&report, true);
    assert!(!plain.contains("\x1b["));
    assert!(colored.contains("\x1b["));
    assert!(colored.contains("FAIL"));
    assert!(colored.contains("\x1b[31mFAIL\x1b[0m"));
}

#[test]
fn test_render_text_lists_rule_summary() {
    let dir = TempDir::new("rt_summary");
    let report = mixed_report(dir.path());
    let text = render_text(&report, false);
    assert!(text.contains("TSL104 tool-description-vague"));
    assert!(text.contains("high"));
}

#[test]
fn test_render_text_mentions_skipped_files() {
    let dir = TempDir::new("rt_skip");
    write_file(
        dir.path(),
        "tools.json",
        &json::dump_compact(&JsonValue::obj(vec![(
            "tools",
            JsonValue::Array(vec![make_tool()]),
        )])),
    );
    write_file(dir.path(), "config.json", r#"{"unrelated": true}"#);
    let report = analyze(dir.path().to_str().unwrap(), None).unwrap();
    let text = render_text(&report, false);
    assert!(text.contains("1 non-tool file(s) skipped"));
}

#[test]
fn test_render_markdown_structure() {
    let dir = TempDir::new("rt_md");
    let report = mixed_report(dir.path());
    let markdown = render_markdown(&report);
    assert!(markdown.starts_with("## tool-schema-lint: ❌ FAIL (2 violation(s))"));
    assert!(markdown.contains("| Severity | Count |"));
    assert!(markdown.contains("### Violations by rule"));
    assert!(markdown.contains("### `bad_tool`"));
    assert!(markdown.contains("### `good_tool` — 0 violation(s)"));
    assert!(markdown.contains("✅ clean"));
    assert!(markdown.contains("| Severity | Rule | Location | Message | Evidence |"));
}

#[test]
fn test_render_markdown_pass() {
    let dir = TempDir::new("rt_md_pass");
    let report = scan_tools(dir.path(), &[make_tool()], None);
    let markdown = render_markdown(&report);
    assert!(markdown.contains("✅ PASS (0 violation(s))"));
    assert!(markdown.contains("### `sample_tool` — 0 violation(s)"));
}

#[test]
fn test_render_markdown_escapes_pipes() {
    let dir = TempDir::new("rt_md_pipe");
    let report = scan_tools(
        dir.path(),
        &[make_tool_with(&[("description", r#""Runs | stuff.""#)])],
        None,
    );
    let markdown = render_markdown(&report);
    let row = markdown
        .lines()
        .find(|line| line.contains("TSL104") && line.starts_with("| 🔴"))
        .expect("violation row");
    assert!(row.contains("Runs \\| stuff"), "{}", row);
}

#[test]
fn test_render_json_is_valid_json() {
    let dir = TempDir::new("rt_json");
    let report = mixed_report(dir.path());
    let payload = json::parse(&render_json(&report)).unwrap();
    assert_eq!(
        payload.get("tool").unwrap().as_str(),
        Some("tool-schema-lint")
    );
    assert_eq!(payload.get("version").unwrap().as_str(), Some(VERSION));
    assert_eq!(payload.get("status").unwrap().as_str(), Some("fail"));
    assert_eq!(payload.get("exit_code").unwrap(), &JsonValue::Int(1));
    assert_eq!(payload.get("fail_on").unwrap().as_str(), Some("high"));
    let summary = payload.get("summary").unwrap();
    assert_eq!(summary.get("violations").unwrap(), &JsonValue::Int(2));
    assert_eq!(
        payload.get("violations").unwrap().as_array().unwrap().len(),
        2
    );
    assert!(matches!(
        summary.get("by_severity").unwrap().get("high").unwrap(),
        JsonValue::Int(v) if *v >= 1
    ));
    let tools = payload.get("tools").unwrap().as_array().unwrap();
    assert_eq!(tools[0].get("name").unwrap().as_str(), Some("good_tool"));
    assert_eq!(tools[1].get("name").unwrap().as_str(), Some("bad_tool"));
    assert_eq!(tools[0].get("violations").unwrap(), &JsonValue::Int(0));
    assert_eq!(tools[0].get("highest").unwrap(), &JsonValue::Null);
    assert_eq!(tools[1].get("violations").unwrap(), &JsonValue::Int(2));
}

#[test]
fn test_json_violation_fields() {
    let dir = TempDir::new("rt_fields");
    let report = mixed_report(dir.path());
    let payload = report_to_dict(&report);
    let violations = payload.get("violations").unwrap().as_array().unwrap();
    let violation = &violations[0];
    let keys: Vec<&str> = violation
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(
        keys,
        vec![
            "rule", "name", "severity", "category", "tool", "file", "location", "message",
            "evidence", "hint"
        ]
    );
    assert_eq!(violation.get("tool").unwrap().as_str(), Some("bad_tool"));
    assert!(!violation.get("hint").unwrap().as_str().unwrap().is_empty());
}

#[test]
fn test_json_lists_rule_counts() {
    let dir = TempDir::new("rt_rulecounts");
    let payload = report_to_dict(&mixed_report(dir.path()));
    let by_rule = payload
        .get("summary")
        .unwrap()
        .get("by_rule")
        .unwrap()
        .as_array()
        .unwrap();
    assert!(by_rule
        .iter()
        .any(|entry| entry.get("id").unwrap().as_str() == Some("TSL104")));
    assert_eq!(by_rule[0].get("severity").unwrap().as_str(), Some("high"));
}

#[test]
fn test_json_token_estimate_present() {
    let dir = TempDir::new("rt_tokens");
    let payload = report_to_dict(&mixed_report(dir.path()));
    let stats = payload
        .get("summary")
        .unwrap()
        .get("token_estimate")
        .unwrap();
    assert!(matches!(stats.get("total").unwrap(), JsonValue::Int(v) if *v > 0));
    assert_eq!(stats.get("over_budget").unwrap(), &JsonValue::Int(0));
}

#[test]
fn test_rules_text_lists_every_rule() {
    let rules = all_rules();
    let text = render_rules_text(&rules);
    for rule in &rules {
        assert!(text.contains(rule.id));
        assert!(text.contains(rule.name));
    }
    assert!(text.contains(&format!("{} rules", rules.len())));
}

#[test]
fn test_rules_markdown_is_a_table() {
    let rules = all_rules();
    let markdown = render_rules_markdown(&rules);
    assert!(markdown.starts_with(&format!("## tool-schema-lint rules ({})", rules.len())));
    assert_eq!(markdown.matches("\n| `TSL").count(), rules.len());
}

#[test]
fn test_rules_json_lists_every_rule() {
    let rules = all_rules();
    let payload = json::parse(&render_rules_json(&rules)).unwrap();
    assert_eq!(
        payload.get("tool").unwrap().as_str(),
        Some("tool-schema-lint")
    );
    let entries = payload.get("rules").unwrap().as_array().unwrap();
    let ids: Vec<&str> = entries
        .iter()
        .map(|e| e.get("id").unwrap().as_str().unwrap())
        .collect();
    let expected: Vec<&str> = rules.iter().map(|r| r.id).collect();
    assert_eq!(ids, expected);
    let keys: Vec<&str> = entries[0]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(
        keys,
        vec!["id", "name", "severity", "category", "summary", "why", "fix"]
    );
}

#[test]
fn test_rule_filtering_in_rules_renderers() {
    let high_rules: Vec<&tool_schema_lint::rules::Rule> = all_rules()
        .into_iter()
        .filter(|rule| rule.severity == "high")
        .collect();
    let text = render_rules_text(&high_rules);
    assert!(text.contains(&format!("{} rules", high_rules.len())));
    let payload = json::parse(&render_rules_json(&high_rules)).unwrap();
    assert!(payload
        .get("rules")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .all(|entry| entry.get("severity").unwrap().as_str() == Some("high")));
    assert!(render_rules_markdown(&high_rules).contains("TSL101"));
}
