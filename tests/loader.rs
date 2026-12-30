mod common;

use common::*;
use tool_schema_lint::json;
use tool_schema_lint::loader::{load_target, SchemaState};

fn write_json(dir: &std::path::Path, name: &str, payload: &str) -> std::path::PathBuf {
    write_file(dir, name, payload)
}

fn tool_json(name: &str, description: &str, key: &str, schema: &str) -> String {
    format!(
        r#"{{"name": "{}", "description": "{}", "{}": {}}}"#,
        name, description, key, schema
    )
}

#[test]
fn test_loads_mcp_container() {
    let dir = TempDir::new("ld_mcp");
    let path = write_json(
        dir.path(),
        "mcp.json",
        &format!(
            r#"{{"tools": [{}, {}]}}"#,
            tool_json(
                "a",
                "First tool. Use when A.",
                "inputSchema",
                r#"{"type": "object"}"#
            ),
            tool_json(
                "b",
                "Second tool. Use when B.",
                "inputSchema",
                r#"{"type": "object"}"#
            )
        ),
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(
        result
            .tools
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b"]
    );
    assert_eq!(
        result
            .tools
            .iter()
            .map(|t| t.pointer.as_str())
            .collect::<Vec<_>>(),
        vec!["tools[0]", "tools[1]"]
    );
    assert_eq!(result.tools[0].dialect, "mcp");
    assert_eq!(result.files[0].dialect, "mcp");
    assert_eq!(result.files[0].tools, 2);
}

#[test]
fn test_loads_openai_list() {
    let dir = TempDir::new("ld_openai");
    let path = write_json(
        dir.path(),
        "openai.json",
        r#"[{"type": "function", "function": {"name": "get_weather", "description": "Get weather. Use when asked.", "parameters": {"type": "object", "properties": {}}}}]"#,
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    let tool = &result.tools[0];
    assert_eq!(tool.name, "get_weather");
    assert_eq!(tool.pointer, "[0].function");
    assert_eq!(tool.dialect, "openai");
    assert_eq!(tool.schema_key.as_deref(), Some("parameters"));
    assert_eq!(
        tool.schema,
        Some(json::parse(r#"{"type": "object", "properties": {}}"#).unwrap())
    );
}

#[test]
fn test_loads_openai_chat_container() {
    let dir = TempDir::new("ld_chat");
    let path = write_json(
        dir.path(),
        "chat.json",
        r#"{"model": "gpt-x", "tools": [{"type": "function", "function": {"name": "ping", "description": "Ping the service. Use when checking health."}}]}"#,
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(result.tools.len(), 1);
    assert_eq!(result.tools[0].pointer, "tools[0].function");
    assert_eq!(result.tools[0].schema_state, SchemaState::Missing);
}

#[test]
fn test_loads_anthropic_single_tool() {
    let dir = TempDir::new("ld_anthropic");
    let path = write_json(
        dir.path(),
        "anthropic.json",
        r#"{"name": "lookup", "description": "Look up a record. Use when the user gives an ID.", "input_schema": {"type": "object", "properties": {}}}"#,
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    let tool = &result.tools[0];
    assert_eq!(tool.dialect, "anthropic");
    assert_eq!(tool.schema_key.as_deref(), Some("input_schema"));
    assert_eq!(tool.pointer, "");
    assert_eq!(result.files[0].dialect, "anthropic");
}

#[test]
fn test_loads_flat_tool_with_parameters() {
    let dir = TempDir::new("ld_flat");
    let path = write_json(
        dir.path(),
        "flat.json",
        r#"{"name": "search", "description": "Search documents. Use when the user asks a question.", "parameters": {"type": "object", "properties": {}}}"#,
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(result.tools[0].dialect, "flat");
    assert_eq!(result.tools[0].schema_key.as_deref(), Some("parameters"));
}

#[test]
fn test_loads_responses_style_tool() {
    let dir = TempDir::new("ld_resp");
    let path = write_json(
        dir.path(),
        "responses.json",
        r#"{"type": "function", "name": "calc", "description": "Calculate. Use when asked.", "parameters": {"type": "object"}}"#,
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(result.tools[0].dialect, "openai");
    assert_eq!(result.tools[0].name, "calc");
}

#[test]
fn test_loads_name_to_body_mapping() {
    let dir = TempDir::new("ld_map");
    let path = write_json(
        dir.path(),
        "map.json",
        r#"{"get_weather": {"description": "Get weather. Use when asked.", "inputSchema": {"type": "object"}}, "get_time": {"description": "Get time. Use when asked.", "inputSchema": {"type": "object"}}}"#,
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(
        result
            .tools
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["get_weather", "get_time"]
    );
    assert_eq!(result.tools[0].pointer, "get_weather");
    assert_eq!(result.files[0].dialect, "map");
}

#[test]
fn test_loads_jsonl() {
    let dir = TempDir::new("ld_jsonl");
    let content = concat!(
        "{\"name\": \"first\", \"description\": \"First tool. Use when A.\", \"inputSchema\": {\"type\": \"object\"}}\n",
        "\n",
        "{\"type\": \"function\", \"function\": {\"name\": \"second\", \"description\": \"Second tool. Use when B.\", \"parameters\": {\"type\": \"object\"}}}\n"
    );
    let path = write_file(dir.path(), "tools.jsonl", content);
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(
        result
            .tools
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["first", "second"]
    );
    assert_eq!(
        result
            .tools
            .iter()
            .map(|t| t.pointer.as_str())
            .collect::<Vec<_>>(),
        vec!["line 1", "line 3.function"]
    );
    assert_eq!(result.files[0].dialect, "mixed:mcp+openai");
}

#[test]
fn test_jsonl_skips_lines_that_are_not_tools() {
    let dir = TempDir::new("ld_jsonl_skip");
    let content = concat!(
        "{\"event\": \"heartbeat\"}\n",
        "{\"name\": \"first\", \"description\": \"First tool. Use when A.\", \"inputSchema\": {\"type\": \"object\"}}"
    );
    let path = write_file(dir.path(), "mixed.jsonl", content);
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(result.tools.len(), 1);
    assert_eq!(result.tools[0].name, "first");
}

#[test]
fn test_jsonl_with_no_tools_is_an_error() {
    let dir = TempDir::new("ld_jsonl_none");
    let path = write_file(
        dir.path(),
        "logs.jsonl",
        "{\"event\": \"start\"}\n{\"event\": \"stop\"}\n",
    );
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(err.contains("no tool definitions found"), "{}", err);
}

#[test]
fn test_jsonl_invalid_line_reports_line_number() {
    let dir = TempDir::new("ld_jsonl_bad");
    let path = write_file(
        dir.path(),
        "broken.jsonl",
        "{\"name\": \"ok\", \"inputSchema\": {\"type\": \"object\"}}\n{not json}\n",
    );
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(err.contains("line 2"), "{}", err);
    assert!(err.contains("invalid JSON on line 2"), "{}", err);
}

#[test]
fn test_utf8_bom_is_tolerated() {
    let dir = TempDir::new("ld_bom");
    let payload = r#"{"name": "bom", "description": "Tool with BOM. Use when testing.", "inputSchema": {"type": "object"}}"#;
    let mut bytes = vec![0xEFu8, 0xBB, 0xBF];
    bytes.extend_from_slice(payload.as_bytes());
    let path = write_bytes(dir.path(), "bom.json", &bytes);
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(result.tools[0].name, "bom");
}

#[test]
fn test_directory_scan_collects_json_and_jsonl() {
    let dir = TempDir::new("ld_dir");
    write_file(
        dir.path(),
        "a/tools.json",
        r#"{"tools": [{"name": "a", "description": "Tool A. Use when A.", "inputSchema": {"type": "object"}}]}"#,
    );
    write_file(
        dir.path(),
        "b/tools.jsonl",
        "{\"name\": \"b\", \"description\": \"Tool B. Use when B.\", \"inputSchema\": {\"type\": \"object\"}}\n",
    );
    write_file(dir.path(), "b/config.json", r#"{"unrelated": true}"#);
    write_file(dir.path(), "b/notes.md", "# not json");
    let result = load_target(dir.path().to_str().unwrap()).unwrap();
    assert_eq!(
        result
            .tools
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b"]
    );
    let skipped: Vec<&str> = result
        .files
        .iter()
        .filter(|f| f.skipped)
        .map(|f| f.path.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(skipped, vec!["config.json"]);
    assert_eq!(result.files.len(), 3);
    // order: a/tools.json, b/config.json, b/tools.jsonl
    let paths: Vec<String> = result
        .files
        .iter()
        .map(|f| {
            let p = dir.path().to_str().unwrap();
            f.path
                .strip_prefix(&format!("{}/", p))
                .unwrap_or(&f.path)
                .to_string()
        })
        .collect();
    assert_eq!(
        paths,
        vec!["a/tools.json", "b/config.json", "b/tools.jsonl"]
    );
}

#[test]
fn test_directory_scan_skips_vendored_and_hidden_dirs() {
    let dir = TempDir::new("ld_skip");
    write_file(
        dir.path(),
        "tools.json",
        r#"{"tools": [{"name": "kept", "description": "Kept tool. Use when kept.", "inputSchema": {"type": "object"}}]}"#,
    );
    write_file(
        dir.path(),
        "node_modules/pkg/tools.json",
        r#"{"tools": [{"name": "vendored", "inputSchema": {"type": "object"}}]}"#,
    );
    write_file(
        dir.path(),
        ".hidden/tools.json",
        r#"{"tools": [{"name": "hidden", "inputSchema": {"type": "object"}}]}"#,
    );
    write_file(
        dir.path(),
        "__pycache__/tools.json",
        r#"{"tools": [{"name": "cached", "inputSchema": {"type": "object"}}]}"#,
    );
    let result = load_target(dir.path().to_str().unwrap()).unwrap();
    assert_eq!(
        result
            .tools
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["kept"]
    );
}

#[test]
fn test_directory_scan_raises_on_malformed_json() {
    let dir = TempDir::new("ld_bad");
    write_file(
        dir.path(),
        "good.json",
        r#"{"tools": [{"name": "ok", "description": "Ok tool. Use when ok.", "inputSchema": {"type": "object"}}]}"#,
    );
    write_file(dir.path(), "bad.json", "{\"tools\": [");
    let err = load_target(dir.path().to_str().unwrap()).unwrap_err();
    assert!(err.contains("bad.json: invalid JSON"), "{}", err);
}

#[test]
fn test_directory_without_tool_files_is_an_error() {
    let dir = TempDir::new("ld_nofiles");
    write_file(dir.path(), "readme.md", "no json here");
    let err = load_target(dir.path().to_str().unwrap()).unwrap_err();
    assert!(err.contains("no .json"), "{}", err);
}

#[test]
fn test_directory_with_only_non_tool_json_is_an_error() {
    let dir = TempDir::new("ld_nontool");
    write_file(
        dir.path(),
        "package.json",
        r#"{"name": "pkg", "version": "1.0.0"}"#,
    );
    let err = load_target(dir.path().to_str().unwrap()).unwrap_err();
    assert!(err.contains("no tool definitions found under"), "{}", err);
}

#[test]
fn test_missing_path_is_an_error() {
    let dir = TempDir::new("ld_missing");
    let missing = dir.path().join("nope.json");
    let err = load_target(missing.to_str().unwrap()).unwrap_err();
    assert!(err.contains("path not found"), "{}", err);
}

#[test]
fn test_malformed_json_reports_position() {
    let dir = TempDir::new("ld_pos");
    let path = write_file(
        dir.path(),
        "broken.json",
        "{\n  \"tools\": [\n    {\"name\": }\n  ]\n}\n",
    );
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(
        err.contains("broken.json: invalid JSON at line 3, column 14"),
        "{}",
        err
    );
    assert!(err.contains("Expecting value"), "{}", err);
}

#[test]
fn test_non_tool_json_file_is_an_error() {
    let dir = TempDir::new("ld_pkg");
    let path = write_file(
        dir.path(),
        "package.json",
        r#"{"name": "pkg", "dependencies": {}}"#,
    );
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(err.contains("no tool definitions found"), "{}", err);
}

#[test]
fn test_schema_state_missing_and_not_object() {
    let dir = TempDir::new("ld_states");
    let path = write_file(
        dir.path(),
        "states.json",
        r#"{"tools": [{"name": "no_schema", "description": "No schema tool. Use when testing."}, {"name": "bad_schema", "description": "Bad schema tool. Use when testing.", "inputSchema": "not-an-object"}]}"#,
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(result.tools[0].schema_state, SchemaState::Missing);
    assert!(result.tools[0].schema.is_none());
    assert_eq!(result.tools[1].schema_state, SchemaState::NotObject);
    assert!(result.tools[1].schema.is_none());
}

#[test]
fn test_bare_name_only_dict_is_not_a_tool() {
    let dir = TempDir::new("ld_bare");
    let path = write_file(
        dir.path(),
        "tools.json",
        r#"{"tools": [{"name": "only_a_name"}]}"#,
    );
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(err.contains("no tool definitions found"), "{}", err);
}

#[test]
fn test_previous_lint_report_is_not_a_tool_file() {
    let dir = TempDir::new("ld_report");
    let path = write_file(
        dir.path(),
        "report.json",
        r#"{"tool": "tool-schema-lint", "version": "0.1.0", "status": "fail", "summary": {"tools": 1}, "tools": [{"name": "lookup", "pointer": "tools[0]", "violations": 3}], "violations": [{"rule": "TSL104"}]}"#,
    );
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(err.contains("no tool definitions found"), "{}", err);
}

#[test]
fn test_mixed_dialects_are_reported() {
    let dir = TempDir::new("ld_mixed");
    let path = write_file(
        dir.path(),
        "mixed.json",
        r#"{"tools": [{"name": "mcp_tool", "description": "MCP tool. Use when A.", "inputSchema": {"type": "object"}}, {"type": "function", "function": {"name": "openai_tool", "description": "OpenAI tool. Use when B.", "parameters": {"type": "object"}}}]}"#,
    );
    let result = load_target(path.to_str().unwrap()).unwrap();
    assert_eq!(
        result
            .tools
            .iter()
            .map(|t| t.dialect.as_str())
            .collect::<Vec<_>>(),
        vec!["mcp", "openai"]
    );
    assert_eq!(result.files[0].dialect, "mixed:mcp+openai");
}

#[test]
fn test_invalid_utf8_error_messages() {
    let dir = TempDir::new("ld_utf8");
    let path = write_bytes(dir.path(), "bad.json", b"{\"name\": \"\xff\"}");
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(
        err.contains("not valid UTF-8 ('utf-8' codec can't decode byte 0xff in position 10: invalid start byte)"),
        "{}",
        err
    );

    let path = write_bytes(dir.path(), "trunc.json", b"{\"name\": \"\xc2");
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(err.contains("unexpected end of data"), "{}", err);

    let path = write_bytes(dir.path(), "cont.json", b"{\"name\": \"\xc2 \"}");
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(err.contains("invalid continuation byte"), "{}", err);

    let path = write_bytes(dir.path(), "partial.json", b"{\"name\": \"\xe2\x82\"}");
    let err = load_target(path.to_str().unwrap()).unwrap_err();
    assert!(
        err.contains("can't decode bytes in position 10-11"),
        "{}",
        err
    );
}

#[test]
fn test_unreadable_file_reports_cannot_read_file() {
    let dir = TempDir::new("ld_oserr");
    // A broken symlink with a .json suffix inside a scanned directory: os.walk
    // lists it as a file, then reading it fails with ENOENT.
    #[cfg(unix)]
    {
        write_file(
            dir.path(),
            "tools.json",
            r#"{"tools": [{"name": "ok", "description": "Ok tool. Use when ok.", "inputSchema": {"type": "object"}}]}"#,
        );
        std::os::unix::fs::symlink(
            dir.path().join("missing-target.json"),
            dir.path().join("broken.json"),
        )
        .unwrap();
        let err = load_target(dir.path().to_str().unwrap()).unwrap_err();
        assert!(
            err.contains("broken.json: cannot read file ([Errno 2] No such file or directory: '"),
            "{}",
            err
        );
        assert!(err.contains("broken.json')"), "{}", err);

        // As a direct target, a broken symlink does not exist (Path.exists() is false).
        let direct = dir.path().join("broken.json");
        let err = load_target(direct.to_str().unwrap()).unwrap_err();
        assert!(err.starts_with("path not found: "), "{}", err);
    }
}

#[test]
fn test_pathlib_display_normalisation_in_errors() {
    let dir = TempDir::new("ld_norm");
    write_file(
        dir.path(),
        "sub/x.json",
        r#"{"name": "x", "description": "X tool. Use when x.", "inputSchema": {"type": "object"}}"#,
    );
    let weird = format!("{}/./sub//x.json", dir.path().to_str().unwrap());
    let result = load_target(&weird).unwrap();
    assert_eq!(result.tools[0].name, "x");
    assert_eq!(result.files[0].path, weird); // single-file display keeps the raw target

    let dir_arg = format!("{}/./sub/", dir.path().to_str().unwrap());
    let result = load_target(&dir_arg).unwrap();
    assert!(result.files[0].path.ends_with("/sub/x.json"));
    assert!(!result.files[0].path.contains("/./"));
    assert!(!result.files[0].path.contains("//"));
}
