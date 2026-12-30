//! Load tool definitions from JSON / JSONL files in any common dialect.
//!
//! Supported shapes
//! ----------------
//! * MCP container:       `{"tools": [{"name", "description", "inputSchema"}]}`
//! * OpenAI chat tools:   `[{"type": "function", "function": {"name", "description", "parameters"}}]`
//! * OpenAI Responses:    `{"type": "function", "name", "description", "parameters"}`
//! * Anthropic:           `{"name", "description", "input_schema"}`
//! * Generic tool:        `{"name", "description", "parameters"}`
//! * Name -> body map:    `{"get_weather": {"description", "inputSchema"}}`
//! * JSONL / NDJSON:      one tool (or one container item) per line

use std::fs;

use crate::json::{self, JsonValue};
use crate::pytext::{
    decode_utf8_sig, join_display, normalise_path, os_error_message, path_suffix, py_lower,
    py_splitlines, py_strip,
};

pub const TOOL_FILE_SUFFIXES: [&str; 3] = [".json", ".jsonl", ".ndjson"];

pub const SKIP_DIRS: [&str; 17] = [
    ".git",
    ".hg",
    ".svn",
    ".venv",
    "venv",
    "env",
    "node_modules",
    "__pycache__",
    ".tox",
    ".nox",
    "dist",
    "build",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".idea",
    ".vscode",
];

pub const SCHEMA_KEYS: [&str; 3] = ["inputSchema", "input_schema", "parameters"];
pub const BODY_KEYS: [&str; 4] = ["description", "inputSchema", "input_schema", "parameters"];
pub const RESERVED_MAP_KEYS: [&str; 10] = [
    "name",
    "description",
    "inputSchema",
    "input_schema",
    "parameters",
    "tools",
    "functions",
    "properties",
    "type",
    "required",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaState {
    Ok,
    Missing,
    NotObject,
}

impl SchemaState {
    pub fn as_str(&self) -> &'static str {
        match self {
            SchemaState::Ok => "ok",
            SchemaState::Missing => "missing",
            SchemaState::NotObject => "not-object",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Option<JsonValue>,
    pub schema_state: SchemaState,
    pub source: String,
    pub pointer: String,
    pub dialect: String,
    pub schema_key: Option<String>,
    pub raw: JsonValue,
}

#[derive(Debug, Clone)]
pub struct FileInfo {
    pub path: String,
    pub dialect: String,
    pub tools: usize,
    pub skipped: bool,
    pub note: String,
}

#[derive(Debug, Clone, Default)]
pub struct LoadResult {
    pub tools: Vec<Tool>,
    pub files: Vec<FileInfo>,
}

/// Load tools from a single file or a directory tree.
pub fn load_target(target: &str) -> Result<LoadResult, String> {
    let meta = fs::metadata(target);
    if meta.is_err() {
        return Err(format!("path not found: {}", target));
    }
    let meta = meta.unwrap();
    if meta.is_dir() {
        let files = discover_files(target);
        if files.is_empty() {
            return Err(format!(
                "no .json, .jsonl or .ndjson tool files found under {}",
                target
            ));
        }
        let mut result = LoadResult::default();
        for display in files {
            let (tools, dialect) = load_file(&display, &display)?;
            if tools.is_empty() {
                result.files.push(FileInfo {
                    path: display,
                    dialect: "skipped".to_string(),
                    tools: 0,
                    skipped: true,
                    note: "not a tool definition file".to_string(),
                });
                continue;
            }
            result.files.push(FileInfo {
                path: display,
                dialect,
                tools: tools.len(),
                skipped: false,
                note: String::new(),
            });
            result.tools.extend(tools);
        }
        if result.tools.is_empty() {
            return Err(format!(
                "no tool definitions found under {} — expected MCP, OpenAI, Anthropic or generic tool JSON",
                target
            ));
        }
        return Ok(result);
    }

    let normalised = normalise_path(target);
    let (tools, dialect) = load_file(&normalised, target)?;
    if tools.is_empty() {
        return Err(format!(
            "no tool definitions found in {} — expected MCP {{\"tools\": [...]}}, OpenAI [{{\"type\": \"function\", \"function\": {{...}}}}], Anthropic {{\"name\", \"input_schema\"}} or JSONL of tools",
            target
        ));
    }
    Ok(LoadResult {
        files: vec![FileInfo {
            path: target.to_string(),
            dialect,
            tools: tools.len(),
            skipped: false,
            note: String::new(),
        }],
        tools,
    })
}

/// Recursively list candidate tool files, skipping vendored and hidden directories.
pub fn discover_files(root: &str) -> Vec<String> {
    let mut found = Vec::new();
    walk(root, &normalise_path(root), &mut found);
    found
}

fn walk(fs_dir: &str, display_dir: &str, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(fs_dir) else {
        return;
    };
    let mut dirs: Vec<(String, bool)> = Vec::new(); // (name, is_symlink)
    let mut files: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ftype = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        let is_symlink = ftype.is_symlink();
        let is_dir = if ftype.is_dir() {
            true
        } else if is_symlink {
            fs::metadata(entry.path())
                .map(|m| m.is_dir())
                .unwrap_or(false)
        } else {
            false
        };
        if is_dir {
            dirs.push((name, is_symlink));
        } else {
            files.push(name);
        }
    }
    files.sort();
    for name in &files {
        let lower = py_lower(name);
        if TOOL_FILE_SUFFIXES
            .iter()
            .any(|suffix| lower.ends_with(suffix))
        {
            found.push(join_display(display_dir, name));
        }
    }
    dirs.retain(|(name, _)| !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.'));
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, is_symlink) in dirs {
        if is_symlink {
            continue;
        }
        let child_fs = join_fs(fs_dir, &name);
        let child_display = join_display(display_dir, &name);
        walk(&child_fs, &child_display, found);
    }
}

fn join_fs(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir == "." {
        name.to_string()
    } else if dir.ends_with('/') {
        format!("{}{}", dir, name)
    } else {
        format!("{}/{}", dir, name)
    }
}

/// Read and parse one file. `fs_path` is the normalised path on disk (`str(Path(...))`);
/// `display` is the string shown in reports and error messages.
fn load_file(fs_path: &str, display: &str) -> Result<(Vec<Tool>, String), String> {
    let bytes = fs::read(fs_path).map_err(|err| {
        format!(
            "{}: cannot read file ({})",
            display,
            os_error_message(&err, fs_path)
        )
    })?;
    let text =
        decode_utf8_sig(&bytes).map_err(|err| format!("{}: not valid UTF-8 ({})", display, err))?;

    let suffix = py_lower(&path_suffix(fs_path));
    if suffix == ".jsonl" || suffix == ".ndjson" {
        return load_jsonl(&text, display);
    }
    let data = json::parse(&text).map_err(|err| {
        format!(
            "{}: invalid JSON at line {}, column {}: {}",
            display, err.line, err.col, err.msg
        )
    })?;
    Ok(extract(&data, display))
}

fn load_jsonl(text: &str, display: &str) -> Result<(Vec<Tool>, String), String> {
    let mut tools: Vec<Tool> = Vec::new();
    let mut dialects: Vec<String> = Vec::new();
    for (idx, line) in py_splitlines(text).iter().enumerate() {
        let lineno = idx + 1;
        let stripped = py_strip(line);
        if stripped.is_empty() {
            continue;
        }
        let item = json::parse(stripped)
            .map_err(|err| format!("{}: invalid JSON on line {}: {}", display, lineno, err.msg))?;
        let pointer = format!("line {}", lineno);
        let tool = tool_from_item(&item, display, &pointer);
        if tool.is_none() && item.is_dict() {
            for key in ["tools", "functions"] {
                if let Some(JsonValue::Array(seq)) = item.get(key) {
                    let nested_key = format!("{}.{}", pointer, key);
                    let (nested, _) = tools_from_sequence(seq, display, Some(&nested_key));
                    for nested_tool in nested {
                        dialects.push(nested_tool.dialect.clone());
                        tools.push(nested_tool);
                    }
                }
            }
        } else if let Some(t) = tool {
            dialects.push(t.dialect.clone());
            tools.push(t);
        }
    }
    Ok((tools, combine_dialects(&dialects)))
}

fn extract(data: &JsonValue, display: &str) -> (Vec<Tool>, String) {
    if data.is_list() {
        return tools_from_sequence(data.as_array().unwrap(), display, None);
    }
    if data.is_dict() {
        for key in ["tools", "functions"] {
            if let Some(JsonValue::Array(seq)) = data.get(key) {
                let (tools, dialect) = tools_from_sequence(seq, display, Some(key));
                if !tools.is_empty() {
                    return (tools, dialect);
                }
            }
        }
        if let Some(single) = tool_from_item(data, display, "") {
            let dialect = single.dialect.clone();
            return (vec![single], dialect);
        }
        let mapping = tools_from_mapping(data, display);
        if !mapping.is_empty() {
            return (mapping, "map".to_string());
        }
    }
    (Vec::new(), "unknown".to_string())
}

fn tools_from_sequence(
    seq: &[JsonValue],
    display: &str,
    container_key: Option<&str>,
) -> (Vec<Tool>, String) {
    let mut tools: Vec<Tool> = Vec::new();
    let mut dialects: Vec<String> = Vec::new();
    for (index, item) in seq.iter().enumerate() {
        let prefix = match container_key {
            Some(key) => format!("{}[{}]", key, index),
            None => format!("[{}]", index),
        };
        if let Some(tool) = tool_from_item(item, display, &prefix) {
            dialects.push(tool.dialect.clone());
            tools.push(tool);
        }
    }
    let dialect = combine_dialects(&dialects);
    (tools, dialect)
}

fn tools_from_mapping(data: &JsonValue, display: &str) -> Vec<Tool> {
    let Some(entries) = data.as_object() else {
        return Vec::new();
    };
    if entries.is_empty()
        || entries
            .iter()
            .any(|(key, _)| RESERVED_MAP_KEYS.contains(&key.as_str()))
    {
        return Vec::new();
    }
    for (_, body) in entries {
        if !body.is_dict() || !BODY_KEYS.iter().any(|key| body.contains_key(key)) {
            return Vec::new();
        }
    }
    entries
        .iter()
        .map(|(name, body)| {
            let name_value = JsonValue::Str(name.clone());
            build_tool(body, Some(&name_value), name, "map", display)
        })
        .collect()
}

/// Build a Tool from one raw item.
///
/// A dict only counts as a tool when it points at content: a schema key
/// (`inputSchema` / `input_schema` / `parameters`), a `description` next to a
/// `name`, or an OpenAI `function` wrapper. Plain data such as `package.json`
/// or a previous lint report therefore never gets mistaken for a tool definition.
fn tool_from_item(item: &JsonValue, display: &str, pointer: &str) -> Option<Tool> {
    if !item.is_dict() {
        return None;
    }
    if let Some(function) = item.get("function") {
        if function.is_dict() {
            let interesting = function.contains_key("name")
                || function.contains_key("description")
                || SCHEMA_KEYS.iter().any(|key| function.contains_key(key));
            if interesting {
                let child = if pointer.is_empty() {
                    "function".to_string()
                } else {
                    format!("{}.function", pointer)
                };
                return Some(build_tool(
                    function,
                    function.get("name"),
                    &child,
                    "openai",
                    display,
                ));
            }
            return None;
        }
    }
    let has_schema = SCHEMA_KEYS.iter().any(|key| item.contains_key(key));
    let has_named_description = item.contains_key("name") && item.contains_key("description");
    if has_schema || has_named_description {
        let dialect = if item.contains_key("inputSchema") {
            "mcp"
        } else if item.contains_key("input_schema") {
            "anthropic"
        } else if matches!(item.get("type"), Some(JsonValue::Str(t)) if t == "function") {
            "openai"
        } else {
            "flat"
        };
        return Some(build_tool(
            item,
            item.get("name"),
            pointer,
            dialect,
            display,
        ));
    }
    None
}

fn build_tool(
    obj: &JsonValue,
    name: Option<&JsonValue>,
    pointer: &str,
    dialect: &str,
    source: &str,
) -> Tool {
    let schema_key = SCHEMA_KEYS
        .iter()
        .find(|key| obj.contains_key(key))
        .map(|key| key.to_string());
    let raw_schema = schema_key.as_deref().and_then(|key| obj.get(key));
    let (schema, schema_state) = match (&schema_key, raw_schema) {
        (None, _) => (None, SchemaState::Missing),
        (Some(_), Some(value)) if value.is_dict() => (Some(value.clone()), SchemaState::Ok),
        (Some(_), _) => (None, SchemaState::NotObject),
    };
    let description = match obj.get("description") {
        Some(JsonValue::Str(text)) => py_strip(text).to_string(),
        _ => String::new(),
    };
    let name_text = match name {
        Some(JsonValue::Str(text)) => py_strip(text).to_string(),
        _ => String::new(),
    };
    Tool {
        name: name_text,
        description,
        schema,
        schema_state,
        source: source.to_string(),
        pointer: pointer.to_string(),
        dialect: dialect.to_string(),
        schema_key,
        raw: obj.clone(),
    }
}

fn combine_dialects(dialects: &[String]) -> String {
    let mut unique: Vec<&str> = Vec::new();
    for dialect in dialects {
        if !unique.contains(&dialect.as_str()) {
            unique.push(dialect.as_str());
        }
    }
    if unique.is_empty() {
        return "unknown".to_string();
    }
    if unique.len() == 1 {
        return unique[0].to_string();
    }
    format!("mixed:{}", unique.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;
    use std::path::Path;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = env::temp_dir().join(format!("tsl_loader_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, rel: &str, text: &str) -> String {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn loads_mcp_container() {
        let dir = temp_dir("mcp");
        let path = write(
            &dir,
            "mcp.json",
            r#"{"tools": [{"name": "a", "description": "First tool. Use when A.", "inputSchema": {"type": "object"}}, {"name": "b", "description": "Second tool. Use when B.", "inputSchema": {"type": "object"}}]}"#,
        );
        let result = load_target(&path).unwrap();
        assert_eq!(
            result
                .tools
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
        assert_eq!(result.tools[0].pointer, "tools[0]");
        assert_eq!(result.tools[1].pointer, "tools[1]");
        assert_eq!(result.tools[0].dialect, "mcp");
        assert_eq!(result.files[0].dialect, "mcp");
        assert_eq!(result.files[0].tools, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_openai_list_and_chat_container() {
        let dir = temp_dir("openai");
        let path = write(
            &dir,
            "openai.json",
            r#"[{"type": "function", "function": {"name": "get_weather", "description": "Get weather. Use when asked.", "parameters": {"type": "object", "properties": {}}}}]"#,
        );
        let result = load_target(&path).unwrap();
        let tool = &result.tools[0];
        assert_eq!(tool.name, "get_weather");
        assert_eq!(tool.pointer, "[0].function");
        assert_eq!(tool.dialect, "openai");
        assert_eq!(tool.schema_key.as_deref(), Some("parameters"));
        assert_eq!(
            tool.schema,
            Some(json::parse(r#"{"type": "object", "properties": {}}"#).unwrap())
        );

        let chat = write(
            &dir,
            "chat.json",
            r#"{"model": "gpt-x", "tools": [{"type": "function", "function": {"name": "ping", "description": "Ping the service. Use when checking health."}}]}"#,
        );
        let result = load_target(&chat).unwrap();
        assert_eq!(result.tools.len(), 1);
        assert_eq!(result.tools[0].pointer, "tools[0].function");
        assert_eq!(result.tools[0].schema_state, SchemaState::Missing);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_anthropic_flat_and_responses_tools() {
        let dir = temp_dir("dialects");
        let anthropic = write(
            &dir,
            "anthropic.json",
            r#"{"name": "lookup", "description": "Look up a record. Use when the user gives an ID.", "input_schema": {"type": "object", "properties": {}}}"#,
        );
        let result = load_target(&anthropic).unwrap();
        assert_eq!(result.tools[0].dialect, "anthropic");
        assert_eq!(result.tools[0].schema_key.as_deref(), Some("input_schema"));
        assert_eq!(result.tools[0].pointer, "");
        assert_eq!(result.files[0].dialect, "anthropic");

        let flat = write(
            &dir,
            "flat.json",
            r#"{"name": "search", "description": "Search documents. Use when the user asks a question.", "parameters": {"type": "object", "properties": {}}}"#,
        );
        let result = load_target(&flat).unwrap();
        assert_eq!(result.tools[0].dialect, "flat");
        assert_eq!(result.tools[0].schema_key.as_deref(), Some("parameters"));

        let responses = write(
            &dir,
            "responses.json",
            r#"{"type": "function", "name": "calc", "description": "Calculate. Use when asked.", "parameters": {"type": "object"}}"#,
        );
        let result = load_target(&responses).unwrap();
        assert_eq!(result.tools[0].dialect, "openai");
        assert_eq!(result.tools[0].name, "calc");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_name_to_body_mapping() {
        let dir = temp_dir("map");
        let path = write(
            &dir,
            "map.json",
            r#"{"get_weather": {"description": "Get weather. Use when asked.", "inputSchema": {"type": "object"}}, "get_time": {"description": "Get time. Use when asked.", "inputSchema": {"type": "object"}}}"#,
        );
        let result = load_target(&path).unwrap();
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
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_jsonl_with_blocks_and_mixed_dialects() {
        let dir = temp_dir("jsonl");
        let content = concat!(
            "{\"name\": \"first\", \"description\": \"First tool. Use when A.\", \"inputSchema\": {\"type\": \"object\"}}\n",
            "\n",
            "{\"type\": \"function\", \"function\": {\"name\": \"second\", \"description\": \"Second tool. Use when B.\", \"parameters\": {\"type\": \"object\"}}}\n"
        );
        let path = write(&dir, "tools.jsonl", content);
        let result = load_target(&path).unwrap();
        assert_eq!(result.tools.len(), 2);
        assert_eq!(result.tools[0].name, "first");
        assert_eq!(result.tools[1].name, "second");
        assert_eq!(result.tools[0].pointer, "line 1");
        assert_eq!(result.tools[1].pointer, "line 3.function");
        assert_eq!(result.files[0].dialect, "mixed:mcp+openai");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn jsonl_skips_non_tools_and_reports_errors() {
        let dir = temp_dir("jsonl_err");
        let mixed = write(
            &dir,
            "mixed.jsonl",
            "{\"event\": \"heartbeat\"}\n{\"name\": \"first\", \"description\": \"First tool. Use when A.\", \"inputSchema\": {\"type\": \"object\"}}",
        );
        let result = load_target(&mixed).unwrap();
        assert_eq!(result.tools.len(), 1);
        assert_eq!(result.tools[0].name, "first");

        let logs = write(
            &dir,
            "logs.jsonl",
            "{\"event\": \"start\"}\n{\"event\": \"stop\"}\n",
        );
        let err = load_target(&logs).unwrap_err();
        assert!(err.contains("no tool definitions found"), "{}", err);

        let broken = write(
            &dir,
            "broken.jsonl",
            "{\"name\": \"ok\", \"inputSchema\": {\"type\": \"object\"}}\n{not json}\n",
        );
        let err = load_target(&broken).unwrap_err();
        assert!(err.contains("line 2"), "{}", err);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn utf8_bom_and_directory_discovery() {
        let dir = temp_dir("dirwalk");
        let bom_path = dir.join("bom.json");
        let payload = "{\"name\": \"bom\", \"description\": \"Tool with BOM. Use when testing.\", \"inputSchema\": {\"type\": \"object\"}}";
        let mut bytes = vec![0xEFu8, 0xBB, 0xBF];
        bytes.extend_from_slice(payload.as_bytes());
        fs::write(&bom_path, bytes).unwrap();
        let result = load_target(&bom_path.to_string_lossy()).unwrap();
        assert_eq!(result.tools[0].name, "bom");
        fs::remove_file(&bom_path).unwrap();

        write(
            &dir,
            "a/tools.json",
            r#"{"tools": [{"name": "a", "description": "Tool A. Use when A.", "inputSchema": {"type": "object"}}]}"#,
        );
        write(
            &dir,
            "b/tools.jsonl",
            "{\"name\": \"b\", \"description\": \"Tool B. Use when B.\", \"inputSchema\": {\"type\": \"object\"}}\n",
        );
        write(&dir, "b/config.json", r#"{"unrelated": true}"#);
        write(&dir, "b/notes.md", "# not json");
        let result = load_target(&dir.to_string_lossy()).unwrap();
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
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn directory_scan_skips_vendored_hidden_and_symlinked_dirs() {
        let dir = temp_dir("skipdirs");
        write(
            &dir,
            "tools.json",
            r#"{"tools": [{"name": "kept", "description": "Kept tool. Use when kept.", "inputSchema": {"type": "object"}}]}"#,
        );
        write(
            &dir,
            "node_modules/pkg/tools.json",
            r#"{"tools": [{"name": "vendored", "inputSchema": {"type": "object"}}]}"#,
        );
        write(
            &dir,
            ".hidden/tools.json",
            r#"{"tools": [{"name": "hidden", "inputSchema": {"type": "object"}}]}"#,
        );
        write(
            &dir,
            "__pycache__/tools.json",
            r#"{"tools": [{"name": "cached", "inputSchema": {"type": "object"}}]}"#,
        );
        #[cfg(unix)]
        {
            let outside = temp_dir("skipdirs_target");
            fs::write(
                outside.join("tools.json"),
                r#"{"tools": [{"name": "linked", "inputSchema": {"type": "object"}}]}"#,
            )
            .unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("linkdir")).unwrap();
        }
        let result = load_target(&dir.to_string_lossy()).unwrap();
        assert_eq!(
            result
                .tools
                .iter()
                .map(|t| t.name.as_str())
                .collect::<Vec<_>>(),
            vec!["kept"]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn error_cases_match_python_wording() {
        let dir = temp_dir("errors");
        let missing = dir.join("nope.json");
        let err = load_target(&missing.to_string_lossy()).unwrap_err();
        assert!(err.starts_with("path not found: "), "{}", err);

        let broken = write(
            &dir,
            "broken.json",
            "{\n  \"tools\": [\n    {\"name\": }\n  ]\n}\n",
        );
        let err = load_target(&broken).unwrap_err();
        assert!(
            err.contains("broken.json: invalid JSON at line 3, column 14: Expecting value"),
            "{}",
            err
        );

        let package = write(
            &dir,
            "package.json",
            r#"{"name": "pkg", "dependencies": {}}"#,
        );
        let err = load_target(&package).unwrap_err();
        assert!(err.contains("no tool definitions found"), "{}", err);

        let only_name = write(&dir, "bare.json", r#"{"tools": [{"name": "only_a_name"}]}"#);
        let err = load_target(&only_name).unwrap_err();
        assert!(err.contains("no tool definitions found"), "{}", err);

        let report = write(
            &dir,
            "report.json",
            r#"{"tool": "tool-schema-lint", "version": "0.1.0", "status": "fail", "summary": {"tools": 1}, "tools": [{"name": "lookup", "pointer": "tools[0]", "violations": 3}], "violations": [{"rule": "TSL104"}]}"#,
        );
        let err = load_target(&report).unwrap_err();
        assert!(err.contains("no tool definitions found"), "{}", err);

        let empty_dir = dir.join("emptydir");
        fs::create_dir_all(&empty_dir).unwrap();
        fs::write(empty_dir.join("readme.md"), "no json").unwrap();
        let err = load_target(&empty_dir.to_string_lossy()).unwrap_err();
        assert!(err.contains("no .json"), "{}", err);

        let non_tool_dir = dir.join("nontool");
        fs::create_dir_all(&non_tool_dir).unwrap();
        fs::write(
            non_tool_dir.join("package.json"),
            r#"{"name": "pkg", "version": "1.0.0"}"#,
        )
        .unwrap();
        let err = load_target(&non_tool_dir.to_string_lossy()).unwrap_err();
        assert!(err.contains("no tool definitions found under"), "{}", err);

        let bad_dir = dir.join("baddir");
        fs::create_dir_all(&bad_dir).unwrap();
        fs::write(bad_dir.join("bad.json"), "{\"tools\": [").unwrap();
        let err = load_target(&bad_dir.to_string_lossy()).unwrap_err();
        assert!(err.contains("bad.json: invalid JSON"), "{}", err);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_states_and_mixed_dialects() {
        let dir = temp_dir("states");
        let path = write(
            &dir,
            "states.json",
            r#"{"tools": [{"name": "no_schema", "description": "No schema tool. Use when testing."}, {"name": "bad_schema", "description": "Bad schema tool. Use when testing.", "inputSchema": "not-an-object"}]}"#,
        );
        let result = load_target(&path).unwrap();
        assert_eq!(result.tools[0].schema_state, SchemaState::Missing);
        assert!(result.tools[0].schema.is_none());
        assert_eq!(result.tools[1].schema_state, SchemaState::NotObject);
        assert!(result.tools[1].schema.is_none());

        let mixed = write(
            &dir,
            "mixed.json",
            r#"{"tools": [{"name": "mcp_tool", "description": "MCP tool. Use when A.", "inputSchema": {"type": "object"}}, {"type": "function", "function": {"name": "openai_tool", "description": "OpenAI tool. Use when B.", "parameters": {"type": "object"}}}]}"#,
        );
        let result = load_target(&mixed).unwrap();
        assert_eq!(result.tools[0].dialect, "mcp");
        assert_eq!(result.tools[1].dialect, "openai");
        assert_eq!(result.files[0].dialect, "mixed:mcp+openai");
        let _ = fs::remove_dir_all(&dir);
    }
}
