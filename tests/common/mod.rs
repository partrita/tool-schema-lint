//! Shared helpers for the integration tests.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use tool_schema_lint::checks::{analyze, Report};
use tool_schema_lint::config::LintConfig;
use tool_schema_lint::json::{self, JsonValue};

pub const GOOD_DESCRIPTION: &str =
    "Return the sample record. Use when the user asks for the sample record by ID.";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A fresh temporary directory, removed when `TempDir` is dropped.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(name: &str) -> TempDir {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("tsl_test_{}_{}_{}", name, std::process::id(), n));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn write_file(dir: &Path, rel: &str, content: &str) -> PathBuf {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, content).unwrap();
    path
}

pub fn write_bytes(dir: &Path, rel: &str, content: &[u8]) -> PathBuf {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, content).unwrap();
    path
}

/// A minimal tool definition that passes every rule.
pub fn make_tool() -> JsonValue {
    json::parse(&format!(
        r#"{{"name": "sample_tool", "description": "{}", "inputSchema": {{"type": "object", "additionalProperties": false, "properties": {{}}}}}}"#,
        GOOD_DESCRIPTION
    ))
    .unwrap()
}

/// Start from the clean tool and override top-level keys (value is JSON text).
pub fn make_tool_with(overrides: &[(&str, &str)]) -> JsonValue {
    let mut entries = match make_tool() {
        JsonValue::Object(entries) => entries,
        _ => unreachable!(),
    };
    for (key, value_text) in overrides {
        let value = json::parse(value_text).unwrap();
        json::obj_set(&mut entries, key, value);
    }
    JsonValue::Object(entries)
}

/// A valid tool whose schema holds exactly one property (JSON text for the property schema).
pub fn tool_with_property(prop_name: &str, prop_schema_json: &str) -> JsonValue {
    let prop = json::parse(prop_schema_json).unwrap();
    let schema = JsonValue::obj(vec![
        ("type", JsonValue::str("object")),
        ("additionalProperties", JsonValue::Bool(false)),
        (
            "properties",
            JsonValue::Object(vec![(prop_name.to_string(), prop)]),
        ),
    ]);
    let mut base = match make_tool() {
        JsonValue::Object(entries) => entries,
        _ => unreachable!(),
    };
    json::obj_set(&mut base, "inputSchema", schema);
    JsonValue::Object(base)
}

pub fn tool_with_property_required(
    prop_name: &str,
    prop_schema_json: &str,
    required_json: &str,
) -> JsonValue {
    let prop = json::parse(prop_schema_json).unwrap();
    let schema = JsonValue::obj(vec![
        ("type", JsonValue::str("object")),
        ("additionalProperties", JsonValue::Bool(false)),
        (
            "properties",
            JsonValue::Object(vec![(prop_name.to_string(), prop)]),
        ),
        ("required", json::parse(required_json).unwrap()),
    ]);
    let mut base = match make_tool() {
        JsonValue::Object(entries) => entries,
        _ => unreachable!(),
    };
    json::obj_set(&mut base, "inputSchema", schema);
    JsonValue::Object(base)
}

/// Write a `{"tools": [...]}` document and analyze it.
pub fn scan_tools(dir: &Path, tools: &[JsonValue], config: Option<&LintConfig>) -> Report {
    let payload = JsonValue::obj(vec![("tools", JsonValue::Array(tools.to_vec()))]);
    let path = write_file(dir, "tools.json", &json::dump_compact(&payload));
    analyze(path.to_str().unwrap(), config).unwrap()
}

pub fn scan_tools_with_ignores(
    dir: &Path,
    tools: &[JsonValue],
    fail_on: &str,
    ignore: &[&str],
) -> Report {
    let config = LintConfig {
        fail_on: fail_on.to_string(),
        ignore: ignore.iter().map(|s| s.to_string()).collect(),
        ..LintConfig::default()
    };
    scan_tools(dir, tools, Some(&config))
}

pub fn rule_ids(report: &Report) -> Vec<&'static str> {
    report.violations.iter().map(|v| v.rule_id).collect()
}

/// Run the compiled binary with args in `cwd`.
pub fn run_cli(args: &[&str], cwd: &Path) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .current_dir(cwd)
        .env_remove("COLUMNS")
        .env_remove("NO_COLOR")
        .output()
        .unwrap()
}

pub fn run_cli_env(args: &[&str], cwd: &Path, envs: &[(&str, &str)]) -> std::process::Output {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .current_dir(cwd)
        .env_remove("COLUMNS")
        .env_remove("NO_COLOR")
        .env_remove("TERM");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_tool-schema-lint")
}

pub fn stdout_text(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr_text(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
