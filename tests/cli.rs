mod common;

use common::*;
use std::fs;
use std::path::Path;
use tool_schema_lint::json;
use tool_schema_lint::VERSION;

fn tools_doc(tools: &[tool_schema_lint::json::JsonValue]) -> String {
    json::dump_compact(&json::JsonValue::obj(vec![(
        "tools",
        json::JsonValue::Array(tools.to_vec()),
    )]))
}

fn write_tools(dir: &Path, tools: &[tool_schema_lint::json::JsonValue]) -> String {
    write_file(dir, "tools.json", &tools_doc(tools));
    "tools.json".to_string()
}

#[test]
fn test_version_command() {
    let dir = TempDir::new("cli_version");
    let out = run_cli(&["version"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout_text(&out).trim(),
        format!("tool-schema-lint {}", VERSION)
    );
}

#[test]
fn test_version_flag() {
    let dir = TempDir::new("cli_version_flag");
    let out = run_cli(&["--version"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_text(&out).contains(&format!("tool-schema-lint {}", VERSION)));
}

#[test]
fn test_no_subcommand_is_a_usage_error() {
    let dir = TempDir::new("cli_no_cmd");
    let out = run_cli(&[], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("the following arguments are required: <command>"));
    assert!(
        stderr_text(&out).starts_with("usage: tool-schema-lint [-h] [--version] <command> ...\n")
    );
    assert!(stdout_text(&out).is_empty());
}

#[test]
fn test_scan_clean_file_exits_0() {
    let dir = TempDir::new("cli_clean");
    let target = write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(&["scan", &target, "--no-color"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let text = stdout_text(&out);
    assert!(text.contains("Result: PASS"));
}

#[test]
fn test_scan_violation_exits_1() {
    let dir = TempDir::new("cli_viol");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(&["scan", &target, "--no-color"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    let text = stdout_text(&out);
    assert!(text.contains("TSL104"));
    assert!(text.contains("Result: FAIL"));
}

#[test]
fn test_fail_on_low_medium_high() {
    let dir = TempDir::new("cli_failon");
    let low_only = json::dump_compact(
        &json::parse(
            r#"{"tools": [{"name": "sample_tool", "description": "Returns the available deployment regions with their latency tier.", "inputSchema": {"type": "object", "additionalProperties": false, "properties": {}}}]}"#,
        )
        .unwrap(),
    );
    write_file(dir.path(), "low.json", &low_only);
    assert_eq!(
        run_cli(
            &["scan", "low.json", "--fail-on", "low", "--quiet"],
            dir.path()
        )
        .status
        .code(),
        Some(1)
    );
    assert_eq!(
        run_cli(
            &["scan", "low.json", "--fail-on", "medium", "--quiet"],
            dir.path()
        )
        .status
        .code(),
        Some(0)
    );
    assert_eq!(
        run_cli(
            &["scan", "low.json", "--fail-on", "high", "--quiet"],
            dir.path()
        )
        .status
        .code(),
        Some(0)
    );

    let medium = write_tools(dir.path(), &[make_tool_with(&[("name", r#""bad.name""#)])]);
    assert_eq!(
        run_cli(
            &["scan", &medium, "--fail-on", "medium", "--quiet"],
            dir.path()
        )
        .status
        .code(),
        Some(1)
    );
    assert_eq!(
        run_cli(
            &["scan", &medium, "--fail-on", "high", "--quiet"],
            dir.path()
        )
        .status
        .code(),
        Some(0)
    );
}

#[test]
fn test_scan_missing_file_exits_2() {
    let dir = TempDir::new("cli_missing");
    let out = run_cli(&["scan", "missing.json"], dir.path());
    let err = stderr_text(&out);
    assert_eq!(out.status.code(), Some(2));
    assert!(err.contains("tool-schema-lint: error:"));
    assert!(err.contains("path not found"));
    assert!(stdout_text(&out).is_empty());
}

#[test]
fn test_scan_malformed_json_exits_2() {
    let dir = TempDir::new("cli_broken");
    write_file(dir.path(), "broken.json", "{\"tools\": [}");
    let out = run_cli(&["scan", "broken.json"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("invalid JSON"));
}

#[test]
fn test_scan_non_tool_file_exits_2() {
    let dir = TempDir::new("cli_nontool");
    write_file(
        dir.path(),
        "package.json",
        r#"{"name": "pkg", "version": "1.0.0"}"#,
    );
    let out = run_cli(&["scan", "package.json"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("no tool definitions found"));
}

#[test]
fn test_scan_directory() {
    let dir = TempDir::new("cli_dir");
    write_file(
        dir.path(),
        "defs/a.json",
        &tools_doc(&[make_tool_with(&[("name", r#""first""#)])]),
    );
    write_file(
        dir.path(),
        "defs/b.json",
        &tools_doc(&[make_tool_with(&[
            ("name", r#""second""#),
            ("description", r#""Runs stuff.""#),
        ])]),
    );
    let out = run_cli(&["scan", "defs", "--no-color"], dir.path());
    let text = stdout_text(&out);
    assert_eq!(out.status.code(), Some(1));
    assert!(text.contains("2 tool(s)"));
    assert!(text.contains("first") && text.contains("second"));
}

#[test]
fn test_output_file_gets_plain_report() {
    let dir = TempDir::new("cli_output");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(&["scan", &target, "--output", "report.txt"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    let content = fs::read_to_string(dir.path().join("report.txt")).unwrap();
    assert!(content.contains("TSL104"));
    assert!(!content.contains("\u{1b}["));
    assert!(content.contains("Result: FAIL"));
    assert_eq!(content, stdout_text(&out));
}

#[test]
fn test_quiet_suppresses_stdout() {
    let dir = TempDir::new("cli_quiet");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(&["scan", &target, "--quiet"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout_text(&out).is_empty());
}

#[test]
fn test_quiet_with_output_still_writes_file() {
    let dir = TempDir::new("cli_quiet_output");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(
        &[
            "scan", &target, "--quiet", "--format", "markdown", "--output", "out.md",
        ],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout_text(&out).is_empty());
    let content = fs::read_to_string(dir.path().join("out.md")).unwrap();
    assert!(content.starts_with("## tool-schema-lint: ❌ FAIL"));
}

#[test]
fn test_json_format_output() {
    let dir = TempDir::new("cli_json");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(&["scan", &target, "--format", "json"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    let payload = json::parse(&stdout_text(&out)).unwrap();
    assert_eq!(payload.get("status").unwrap().as_str(), Some("fail"));
    assert_eq!(
        payload.get("violations").unwrap().as_array().unwrap()[0]
            .get("rule")
            .unwrap()
            .as_str(),
        Some("TSL104")
    );
}

#[test]
fn test_markdown_format_output() {
    let dir = TempDir::new("cli_md");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(&["scan", &target, "--format", "markdown"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout_text(&out).contains("## tool-schema-lint: ❌ FAIL"));
}

#[test]
fn test_ignore_flag() {
    let dir = TempDir::new("cli_ignore");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(
        &[
            "scan", &target, "--ignore", "TSL104", "--ignore", "TSL107", "--quiet",
        ],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn test_ignore_flag_is_case_insensitive() {
    let dir = TempDir::new("cli_ignore_case");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(
        &[
            "scan", &target, "--ignore", "tsl104", "--ignore", "tsl107", "--quiet",
        ],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn test_unknown_ignore_rule_exits_2() {
    let dir = TempDir::new("cli_ignore_bad");
    let target = write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(&["scan", &target, "--ignore", "TSL999"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    let err = stderr_text(&out);
    assert_eq!(
        err,
        "tool-schema-lint: error: unknown rule id(s): TSL999 (see `tool-schema-lint rules`)\n"
    );
}

#[test]
fn test_threshold_flags_are_passed_through() {
    let dir = TempDir::new("cli_threshold");
    let text = "Use when the user needs the record. ".repeat(6);
    let tool = make_tool_with(&[("description", &format!("\"{}\"", text))]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(
        &["scan", &target, "--max-tool-desc-chars", "100", "--quiet"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    let out = run_cli(
        &[
            "scan",
            &target,
            "--max-tool-desc-chars",
            "100",
            "--fail-on",
            "medium",
            "--quiet",
        ],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn test_rules_command_text() {
    let dir = TempDir::new("cli_rules_text");
    let out = run_cli(&["rules"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let text = stdout_text(&out);
    assert!(text.contains("TSL101"));
    assert!(text.contains("31 rules"));
}

#[test]
fn test_rules_command_json() {
    let dir = TempDir::new("cli_rules_json");
    let out = run_cli(&["rules", "--format", "json"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let payload = json::parse(&stdout_text(&out)).unwrap();
    assert_eq!(payload.get("rules").unwrap().as_array().unwrap().len(), 31);
}

#[test]
fn test_rules_command_markdown_and_severity() {
    let dir = TempDir::new("cli_rules_md");
    let out = run_cli(
        &["rules", "--format", "markdown", "--severity", "high"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    let text = stdout_text(&out);
    assert!(text.starts_with("## tool-schema-lint rules"));
    assert!(text.contains("TSL101"));
    assert!(!text.contains("TSL102"));
    assert!(text.contains("(12)"));
}

#[test]
fn test_rules_output_file() {
    let dir = TempDir::new("cli_rules_output");
    let out = run_cli(
        &["rules", "--format", "markdown", "--output", "rules.md"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    let content = fs::read_to_string(dir.path().join("rules.md")).unwrap();
    assert!(content.starts_with("## tool-schema-lint rules"));
    assert_eq!(content, stdout_text(&out));
}

#[test]
fn test_output_to_unwritable_path_exits_2() {
    let dir = TempDir::new("cli_unwritable");
    let target = write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(
        &["scan", &target, "--output", "no-such-dir/report.txt"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(2));
    let err = stderr_text(&out);
    assert!(
        err.contains("cannot write no-such-dir/report.txt"),
        "{}",
        err
    );
    assert!(
        err.contains("[Errno 2] No such file or directory"),
        "{}",
        err
    );
    assert!(stdout_text(&out).is_empty());
}

// --------------------------------------------------------------------------- argparse behaviour

#[test]
fn test_argparse_no_args_matches_python() {
    let dir = TempDir::new("ap_noargs");
    let out = run_cli(&[], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr_text(&out),
        "usage: tool-schema-lint [-h] [--version] <command> ...\ntool-schema-lint: error: the following arguments are required: <command>\n"
    );
}

#[test]
fn test_argparse_invalid_subcommand() {
    let dir = TempDir::new("ap_badcmd");
    let out = run_cli(&["bogus"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr_text(&out),
        "usage: tool-schema-lint [-h] [--version] <command> ...\ntool-schema-lint: error: argument <command>: invalid choice: 'bogus' (choose from scan, rules, version)\n"
    );
}

#[test]
fn test_argparse_missing_target() {
    let dir = TempDir::new("ap_notarget");
    let out = run_cli(&["scan"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    let err = stderr_text(&out);
    assert!(err.starts_with("usage: tool-schema-lint scan [-h] [--format {text,json,markdown}]\n"));
    assert!(err
        .ends_with("tool-schema-lint scan: error: the following arguments are required: target\n"));
}

#[test]
fn test_argparse_bad_choice() {
    let dir = TempDir::new("ap_choice");
    write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(&["scan", "tools.json", "--format", "yaml"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).ends_with(
        "tool-schema-lint scan: error: argument --format: invalid choice: 'yaml' (choose from text, json, markdown)\n"
    ));
}

#[test]
fn test_argparse_bad_int() {
    let dir = TempDir::new("ap_int");
    write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(&["scan", "tools.json", "--max-depth", "abc"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).ends_with(
        "tool-schema-lint scan: error: argument --max-depth: invalid int value: 'abc'\n"
    ));
}

#[test]
fn test_argparse_unknown_argument_uses_top_usage() {
    let dir = TempDir::new("ap_unknown");
    write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(&["scan", "tools.json", "--bogus"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr_text(&out),
        "usage: tool-schema-lint [-h] [--version] <command> ...\ntool-schema-lint: error: unrecognized arguments: --bogus\n"
    );
}

#[test]
fn test_argparse_expected_one_argument() {
    let dir = TempDir::new("ap_expected");
    write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(&["scan", "tools.json", "--format"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out)
        .ends_with("tool-schema-lint scan: error: argument --format: expected one argument\n"));
}

#[test]
fn test_argparse_negative_number_as_value_and_target() {
    let dir = TempDir::new("ap_neg");
    write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(
        &["scan", "tools.json", "--max-depth", "-1", "--quiet"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    let out = run_cli(&["scan", "-5"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("path not found: -5"));
}

#[test]
fn test_argparse_double_dash_marks_end_of_options() {
    let dir = TempDir::new("ap_dd");
    write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(&["scan", "--", "tools.json", "--quiet"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("unrecognized arguments: --quiet"));
    let out = run_cli(&["scan", "--", "--max-depth"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("path not found: --max-depth"));
}

#[test]
fn test_argparse_equals_and_repeats() {
    let dir = TempDir::new("ap_eq");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(
        &[
            "scan",
            &target,
            "--format=json",
            "--format=markdown",
            "--fail-on=low",
        ],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout_text(&out).starts_with("## tool-schema-lint: ❌ FAIL"));
    let out = run_cli(&["scan", &target, "--quiet=1"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).ends_with(
        "tool-schema-lint scan: error: argument --quiet: ignored explicit argument '1'\n"
    ));
}

#[test]
fn test_argparse_help_and_version_short_circuit() {
    let dir = TempDir::new("ap_help");
    let out = run_cli(&["--help"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(
        stdout_text(&out).starts_with("usage: tool-schema-lint [-h] [--version] <command> ...\n")
    );
    assert!(stdout_text(&out).contains("Lint MCP / OpenAI / Anthropic tool JSON Schemas"));
    let out = run_cli(&["-h", "extra"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    let out = run_cli(&["scan", "-h"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_text(&out).starts_with("usage: tool-schema-lint scan"));
    let out = run_cli(&["rules", "-h"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_text(&out).starts_with("usage: tool-schema-lint rules"));
    let out = run_cli(&["version", "-h"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert!(stdout_text(&out).contains("usage: tool-schema-lint version [-h]"));
    let out = run_cli(&["--version", "extra"], dir.path());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout_text(&out).trim(),
        format!("tool-schema-lint {}", VERSION)
    );
    let out = run_cli(&["--version=1"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out)
        .ends_with("tool-schema-lint: error: argument --version: ignored explicit argument '1'\n"));
}

#[test]
fn test_argparse_no_abbreviation() {
    let dir = TempDir::new("ap_abbrev");
    write_tools(dir.path(), &[make_tool()]);
    let out = run_cli(
        &["scan", "tools.json", "--form", "json", "--quiet"],
        dir.path(),
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr_text(&out).contains("unrecognized arguments: --form json"));
}

#[test]
fn test_color_is_not_emitted_when_not_a_tty() {
    let dir = TempDir::new("cli_color");
    let tool = make_tool_with(&[("description", r#""Runs stuff.""#)]);
    let target = write_tools(dir.path(), &[tool]);
    let out = run_cli(&["scan", &target], dir.path());
    assert!(!stdout_text(&out).contains("\u{1b}["));
}
