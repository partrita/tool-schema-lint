//! Bundled examples must reproduce the committed reports byte-for-byte.

use std::fs;

use tool_schema_lint::checks::analyze;
use tool_schema_lint::render::{render_json, render_markdown, render_text};

#[test]
fn test_vulnerable_example_matches_committed_text_report() {
    let report = analyze("examples/vulnerable_tools.json", None).unwrap();
    let expected = fs::read_to_string("examples/report.txt").unwrap();
    assert_eq!(render_text(&report, false), expected);
    assert_eq!(report.exit_code, 1);
    assert_eq!(report.violations.len(), 40);
}

#[test]
fn test_vulnerable_example_matches_committed_markdown_report() {
    let report = analyze("examples/vulnerable_tools.json", None).unwrap();
    let expected = fs::read_to_string("examples/report.md").unwrap();
    assert_eq!(render_markdown(&report), expected);
}

#[test]
fn test_vulnerable_example_matches_committed_json_report() {
    let report = analyze("examples/vulnerable_tools.json", None).unwrap();
    let expected = fs::read_to_string("examples/report.json").unwrap();
    assert_eq!(render_json(&report), expected);
}

#[test]
fn test_clean_example_matches_committed_report() {
    let report = analyze("examples/clean_tools.json", None).unwrap();
    let expected = fs::read_to_string("examples/clean_report.txt").unwrap();
    assert_eq!(render_text(&report, false), expected);
    assert_eq!(report.exit_code, 0);
    assert_eq!(report.tools.len(), 3);
    assert!(report.violations.is_empty());
}

#[test]
fn test_example_json_report_is_valid_and_consistent() {
    let report = analyze("examples/vulnerable_tools.json", None).unwrap();
    let text = render_json(&report);
    let payload = tool_schema_lint::json::parse(&text).unwrap();
    assert_eq!(
        payload.get("version").unwrap().as_str(),
        Some(tool_schema_lint::VERSION)
    );
    assert_eq!(
        payload.get("summary").unwrap().get("violations").unwrap(),
        &tool_schema_lint::json::JsonValue::Int(40)
    );
    assert_eq!(payload.get("tools").unwrap().as_array().unwrap().len(), 8);
}
