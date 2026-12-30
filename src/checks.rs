//! The rule checks: walk every tool definition and emit violations.

use std::sync::LazyLock;

use regex::Regex;

use crate::config::LintConfig;
use crate::json::{self, JsonValue};
use crate::loader::{load_target, FileInfo, SchemaState, Tool};
use crate::pyre::validate_pattern;
use crate::pytext::{char_len, collapse_ws, py_str_value, py_strip, py_type_name, take_chars};
use crate::rules::{rule_by_id, severity_order, Rule};

const JSON_TYPES: [&str; 7] = [
    "string", "number", "integer", "boolean", "object", "array", "null",
];
const SNIPPET_LIMIT: usize = 120;

static PLACEHOLDER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:todo|tbd|fixme|xxx+|placeholder|lorem ipsum|wip|work in progress|coming soon|description here|your description|to be (?:done|defined|filled))\b",
    )
    .unwrap()
});
static USAGE_GUIDANCE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:use|uses|used|using|call|invoke|when|whenever)\b").unwrap()
});
static HANGUL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\u{ac00}-\u{d7a3}\u{3040}-\u{30ff}\u{4e00}-\u{9fff}]").unwrap());
static ASCII_ALNUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9]").unwrap());

static VAGUE_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?i)\b(?:do|does|doing|run|runs|handle|handles|process|processes|manage|manages|work on)\s+(?:some\s+|the\s+|any\s+)?(?:stuff|things?|something|anything)\b",
        r"(?i)\bstuff\b",
        r"(?i)\bvarious things\b",
        r"(?i)\b(?:helper|utility|generic|misc|miscellaneous)\s+(?:tool|function|script|command)\b",
        r"(?i)^(?:this|a|the)\s+(?:is\s+a\s+|just\s+a\s+)?(?:tool|function|helper|utility|command)(?:\s+(?:that|which|to))?\s+(?:helps?|does|handles?|manages?|works?)\b",
        r"(?i)^(?:just\s+)?(?:run|call|use)\s+(?:it|this|the tool)\.?$",
        r"(?i)\b(?:does|do)\s+(?:the\s+)?(?:job|work|magic)\b",
        r"(?i)\bworks?\s+as\s+expected\b",
    ]
    .into_iter()
    .map(|pattern| Regex::new(pattern).unwrap())
    .collect()
});

#[derive(Debug, Clone)]
pub struct Violation {
    pub rule_id: &'static str,
    pub tool: String,
    pub tool_index: usize,
    pub file: String,
    pub location: String,
    pub message: String,
    pub evidence: String,
    pub order: usize,
}

impl Violation {
    pub fn rule(&self) -> &'static Rule {
        rule_by_id(self.rule_id).expect("rule id must exist")
    }
}

#[derive(Debug, Clone, Default)]
pub struct TokenStats {
    pub total: i64,
    pub over_budget: i64,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub target: String,
    pub fail_on: String,
    pub files: Vec<FileInfo>,
    pub tools: Vec<Tool>,
    pub violations: Vec<Violation>,
    pub status: String,
    pub exit_code: i32,
    pub token_stats: TokenStats,
}

impl Report {
    pub fn violations_for(&self, tool_index: usize) -> Vec<&Violation> {
        self.violations
            .iter()
            .filter(|v| v.tool_index == tool_index)
            .collect()
    }
}

pub fn estimate_tokens(chars: i64, chars_per_token: i64) -> i64 {
    if chars <= 0 {
        return 0;
    }
    (chars + chars_per_token - 1) / chars_per_token
}

/// Load `target`, run every rule and build a sorted [`Report`].
pub fn analyze(target: &str, config: Option<&LintConfig>) -> Result<Report, String> {
    let default_cfg = LintConfig::default();
    let cfg = config.unwrap_or(&default_cfg);
    let loaded = load_target(target)?;

    let mut violations: Vec<Violation> = Vec::new();
    let mut token_total: i64 = 0;
    let mut token_over_budget: i64 = 0;

    for (index, tool) in loaded.tools.iter().enumerate() {
        let mut collector = Collector::new(tool, index, cfg);
        let compact = compact_json(&tool.raw);
        token_total += estimate_tokens(char_len(&compact) as i64, cfg.chars_per_token);
        token_over_budget += check_tool(tool, cfg, &mut collector);
        let mut tool_violations = collector.violations;
        tool_violations.sort_by_key(|v| (-severity_order(v.rule().severity), v.order));
        violations.extend(tool_violations);
    }

    for (position, violation) in violations.iter_mut().enumerate() {
        violation.order = position;
    }

    let threshold = severity_order(&cfg.fail_on);
    let failing = violations
        .iter()
        .filter(|v| severity_order(v.rule().severity) >= threshold)
        .count();
    let status = if failing > 0 { "fail" } else { "pass" };
    Ok(Report {
        target: target.to_string(),
        fail_on: cfg.fail_on.clone(),
        files: loaded.files,
        tools: loaded.tools,
        violations,
        status: status.to_string(),
        exit_code: if failing > 0 { 1 } else { 0 },
        token_stats: TokenStats {
            total: token_total,
            over_budget: token_over_budget,
        },
    })
}

struct Collector<'a> {
    tool_name: String,
    tool_index: usize,
    source: String,
    ignore: &'a [String],
    violations: Vec<Violation>,
}

impl<'a> Collector<'a> {
    fn new(tool: &Tool, tool_index: usize, config: &'a LintConfig) -> Collector<'a> {
        Collector {
            tool_name: tool.name.clone(),
            tool_index,
            source: tool.source.clone(),
            ignore: &config.ignore,
            violations: Vec::new(),
        }
    }

    fn add(&mut self, rule_id: &'static str, location: &str, message: String, evidence: &str) {
        if self.ignore.iter().any(|ignored| ignored == rule_id) {
            return;
        }
        self.violations.push(Violation {
            rule_id,
            tool: if self.tool_name.is_empty() {
                "(unnamed)".to_string()
            } else {
                self.tool_name.clone()
            },
            tool_index: self.tool_index,
            file: self.source.clone(),
            location: if location.is_empty() {
                "(root)".to_string()
            } else {
                location.to_string()
            },
            message,
            evidence: snippet(evidence, SNIPPET_LIMIT),
            order: self.violations.len(),
        });
    }
}

// --------------------------------------------------------------------------- helpers

fn compact_json(value: &JsonValue) -> String {
    json::dump_compact_sorted(value)
}

fn snippet(text: &str, limit: usize) -> String {
    let collapsed = collapse_ws(text);
    if char_len(&collapsed) <= limit {
        return collapsed;
    }
    format!("{}…", take_chars(&collapsed, limit - 1))
}

fn join(pointer: &str, key: &str) -> String {
    if pointer.is_empty() {
        key.to_string()
    } else {
        format!("{}.{}", pointer, key)
    }
}

fn root_or_pointer(pointer: &str) -> &str {
    if pointer.is_empty() {
        "(root)"
    } else {
        pointer
    }
}

fn word_count(text: &str) -> i64 {
    if HANGUL_RE.is_match(text) {
        let no_space: String = text
            .chars()
            .filter(|c| !crate::pytext::is_py_space(*c))
            .collect();
        return std::cmp::max(1, (char_len(&no_space) / 2) as i64);
    }
    let tokens: Vec<&str> = crate::pytext::py_split_ws(text)
        .into_iter()
        .filter(|tok| ASCII_ALNUM_RE.is_match(tok))
        .collect();
    tokens.len() as i64
}

/// Return why a description is vague, or `None` if it looks specific enough.
pub fn vague_reason(text: &str, min_words: i64) -> Option<String> {
    let stripped = py_strip(text);
    if stripped.is_empty() {
        return None;
    }
    let words = word_count(stripped);
    if words < min_words {
        return Some(format!("only {} word(s)", words));
    }
    for pattern in VAGUE_PATTERNS.iter() {
        if let Some(matched) = pattern.find(stripped) {
            return Some(format!("matches filler phrase \"{}\"", matched.as_str()));
        }
    }
    None
}

/// JSON Schema type name of a value (`_json_type_name` in v0.1.0).
fn json_type_name(value: &JsonValue) -> &'static str {
    match value {
        JsonValue::Null => "null",
        JsonValue::Bool(_) => "boolean",
        JsonValue::Int(_) | JsonValue::BigInt(_) => "integer",
        JsonValue::Float(_) => "number",
        JsonValue::Str(_) => "string",
        JsonValue::Array(_) => "array",
        JsonValue::Object(_) => "object",
    }
}

fn is_number(value: &JsonValue) -> bool {
    matches!(
        value,
        JsonValue::Int(_) | JsonValue::BigInt(_) | JsonValue::Float(_)
    )
}

fn number_greater(low: &JsonValue, high: &JsonValue) -> bool {
    match (low, high) {
        (JsonValue::Int(a), JsonValue::Int(b)) => a > b,
        (JsonValue::Int(a), JsonValue::Float(b)) => (*a as f64) > *b,
        (JsonValue::Float(a), JsonValue::Int(b)) => *a > (*b as f64),
        (JsonValue::Float(a), JsonValue::Float(b)) => a > b,
        _ => match (low.as_f64(), high.as_f64()) {
            (Some(a), Some(b)) => a > b,
            _ => false,
        },
    }
}

fn parse_type(type_value: &JsonValue) -> (Vec<String>, Vec<String>) {
    if let JsonValue::Str(text) = type_value {
        if JSON_TYPES.contains(&text.as_str()) {
            return (vec![text.clone()], Vec::new());
        }
        return (Vec::new(), vec![text.clone()]);
    }
    if let JsonValue::Array(entries) = type_value {
        let mut valid = Vec::new();
        let mut invalid = Vec::new();
        for entry in entries {
            if let JsonValue::Str(text) = entry {
                if JSON_TYPES.contains(&text.as_str()) {
                    valid.push(text.clone());
                    continue;
                }
            }
            invalid.push(py_str_value(entry));
        }
        return (valid, invalid);
    }
    (Vec::new(), vec![py_type_name(type_value).to_string()])
}

fn matches_type(value: &JsonValue, json_type: &str) -> bool {
    match json_type {
        "null" => matches!(value, JsonValue::Null),
        "boolean" => matches!(value, JsonValue::Bool(_)),
        "integer" => matches!(value, JsonValue::Int(_) | JsonValue::BigInt(_)),
        "number" => is_number(value),
        "string" => matches!(value, JsonValue::Str(_)),
        "array" => matches!(value, JsonValue::Array(_)),
        "object" => matches!(value, JsonValue::Object(_)),
        _ => false,
    }
}

fn matches_any_type(value: &JsonValue, allowed: &[String]) -> bool {
    allowed.iter().any(|t| matches_type(value, t))
}

fn resolve_pointer<'a>(root: &'a JsonValue, reference: &str) -> Option<&'a JsonValue> {
    if reference == "#" {
        return Some(root);
    }
    let rest = reference.strip_prefix("#/")?;
    let mut current = root;
    for raw_token in rest.split('/') {
        let token = raw_token.replace("~1", "/").replace("~0", "~");
        match current {
            JsonValue::Object(entries) => {
                let (_, value) = entries.iter().find(|(key, _)| *key == token)?;
                current = value;
            }
            JsonValue::Array(items) => {
                let index = crate::pytext::py_int_parse(&token)?;
                let len = items.len() as i64;
                let mut idx = index;
                if idx < 0 {
                    idx += len;
                }
                if idx < 0 || idx >= len {
                    return None;
                }
                current = &items[idx as usize];
            }
            _ => return None,
        }
    }
    Some(current)
}

// --------------------------------------------------------------------------- tool level

/// Run every check for one tool. Returns the estimated over-budget tokens.
fn check_tool(tool: &Tool, cfg: &LintConfig, out: &mut Collector) -> i64 {
    let pointer = tool.pointer.as_str();
    let mut over_budget: i64 = 0;

    if tool.name.is_empty() {
        out.add(
            "TSL101",
            &join(pointer, "name"),
            "tool name is missing or empty — the model cannot choose an unnamed tool".to_string(),
            "",
        );
    } else if !tool_name_valid(&tool.name) {
        out.add(
            "TSL102",
            &join(pointer, "name"),
            format!(
                "tool name \"{}\" is not valid — use 1-64 characters from letters, digits, \"_\" or \"-\"",
                tool.name
            ),
            &tool.name,
        );
    }

    let description = tool.description.as_str();
    let desc_location = join(pointer, "description");
    if description.is_empty() {
        out.add(
            "TSL103",
            &desc_location,
            "tool description is missing — the model has to guess what this tool does".to_string(),
            "",
        );
    } else {
        over_budget += check_description(description, "tool", &desc_location, cfg, out);
        if !USAGE_GUIDANCE_RE.is_match(description) {
            out.add(
                "TSL107",
                &desc_location,
                "tool description never says when to use it (no \"use\", \"call\", \"invoke\" or \"when\")"
                    .to_string(),
                description,
            );
        }
    }

    let schema_location = join(pointer, tool.schema_key.as_deref().unwrap_or("inputSchema"));
    match tool.schema_state {
        SchemaState::Missing => out.add(
            "TSL108",
            root_or_pointer(pointer),
            "no input schema — expected \"inputSchema\", \"parameters\" or \"input_schema\" so the model knows the arguments"
                .to_string(),
            "",
        ),
        SchemaState::NotObject => out.add(
            "TSL109",
            &schema_location,
            "input schema is not a JSON object — tool arguments must be described by a JSON Schema object"
                .to_string(),
            "",
        ),
        SchemaState::Ok => {}
    }

    let compact = compact_json(&tool.raw);
    let compact_len = char_len(&compact) as i64;
    let tokens = estimate_tokens(compact_len, cfg.chars_per_token);
    if tokens > cfg.max_tool_tokens {
        out.add(
            "TSL110",
            root_or_pointer(pointer),
            format!(
                "tool definition is ~{} tokens ({} chars), over the {}-token budget — trim descriptions or split the tool",
                tokens, compact_len, cfg.max_tool_tokens
            ),
            &format!("{} chars", compact_len),
        );
    }

    if let Some(schema) = &tool.schema {
        let mut refs: Vec<(String, String)> = Vec::new();
        check_node(schema, &schema_location, 1, None, cfg, out, &mut refs);
        for (reference, location) in refs {
            if reference.starts_with('#') && resolve_pointer(schema, &reference).is_none() {
                out.add(
                    "TSL220",
                    &location,
                    format!(
                        "$ref \"{}\" does not resolve inside this tool schema",
                        reference
                    ),
                    &reference,
                );
            }
        }
    }
    over_budget
}

fn tool_name_valid(name: &str) -> bool {
    let body = name.strip_suffix('\n').unwrap_or(name);
    let len = char_len(body);
    (1..=64).contains(&len)
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn property_name_valid(name: &str) -> bool {
    let body = name.strip_suffix('\n').unwrap_or(name);
    let mut chars = body.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Description checks shared by tool and property descriptions. Returns over-budget tokens.
fn check_description(
    text: &str,
    scope: &str,
    location: &str,
    cfg: &LintConfig,
    out: &mut Collector,
) -> i64 {
    if let Some(placeholder) = PLACEHOLDER_RE.find(text) {
        let rule_id = if scope == "tool" { "TSL105" } else { "TSL205" };
        out.add(
            rule_id,
            location,
            format!(
                "{} description still contains placeholder text \"{}\"",
                scope,
                py_strip(placeholder.as_str())
            ),
            text,
        );
    }

    if let Some(reason) = vague_reason(text, cfg.min_vague_words) {
        let rule_id = if scope == "tool" { "TSL104" } else { "TSL204" };
        out.add(
            rule_id,
            location,
            format!(
                "{} description is vague ({}): \"{}\"",
                scope,
                reason,
                snippet(text, 80)
            ),
            text,
        );
    }

    let limit = if scope == "tool" {
        cfg.max_tool_desc_chars
    } else {
        cfg.max_param_desc_chars
    };
    let len = char_len(text) as i64;
    if len > limit {
        let rule_id = if scope == "tool" { "TSL106" } else { "TSL206" };
        let tokens = estimate_tokens(len, cfg.chars_per_token);
        let excess = len - limit;
        let excess_tokens = estimate_tokens(excess, cfg.chars_per_token);
        out.add(
            rule_id,
            location,
            format!(
                "{} description is {} chars (~{} tokens), over the {}-char limit — trim {} chars (~{} tokens)",
                scope, len, tokens, limit, excess, excess_tokens
            ),
            text,
        );
        return excess_tokens;
    }
    0
}

// --------------------------------------------------------------------------- schema nodes

#[allow(clippy::too_many_arguments)]
fn check_node(
    node: &JsonValue,
    path: &str,
    depth: i64,
    prop_name: Option<&str>,
    cfg: &LintConfig,
    out: &mut Collector,
    refs: &mut Vec<(String, String)>,
) {
    if !node.is_dict() {
        return;
    }
    let Some(entries) = node.as_object() else {
        return;
    };
    if entries.is_empty() {
        out.add(
            "TSL221",
            path,
            "empty schema {} accepts any value — declare \"type\" and its properties".to_string(),
            "{}",
        );
        return;
    }
    if depth > cfg.max_depth {
        out.add(
            "TSL214",
            path,
            format!(
                "schema nesting depth {} exceeds the limit of {}",
                depth, cfg.max_depth
            ),
            "",
        );
        return;
    }

    if let Some(JsonValue::Str(reference)) = node.get("$ref") {
        refs.push((reference.clone(), path.to_string()));
    }

    // ---- type
    let mut valid_types: Vec<String> = Vec::new();
    if let Some(type_value) = node.get("type") {
        let (valid, invalid) = parse_type(type_value);
        valid_types = valid;
        if !invalid.is_empty() {
            let shown = invalid
                .iter()
                .take(3)
                .map(|entry| format!("\"{}\"", entry))
                .collect::<Vec<_>>()
                .join(", ");
            out.add(
                "TSL202",
                &join(path, "type"),
                format!(
                    "invalid type {} — allowed: {}",
                    shown,
                    JSON_TYPES.join(", ")
                ),
                &compact_json(type_value),
            );
        } else if depth == 1
            && !valid_types.is_empty()
            && !valid_types.iter().any(|t| t == "object")
        {
            out.add(
                "TSL109",
                &join(path, "type"),
                format!(
                    "input schema root type is \"{}\", expected \"object\" — tool arguments must be a JSON object",
                    valid_types[0]
                ),
                &compact_json(type_value),
            );
        }
    } else {
        let combinators: Vec<&str> = ["anyOf", "oneOf", "allOf"]
            .iter()
            .filter(|key| matches!(node.get(key), Some(JsonValue::Array(_))))
            .cloned()
            .collect();
        if combinators.is_empty() && !node.contains_key("$ref") {
            let hint = if node.contains_key("enum") {
                " (enum without a type is ambiguous)"
            } else {
                ""
            };
            out.add(
                "TSL201",
                path,
                format!(
                    "schema has no \"type\"{} — the model cannot tell what value shape is expected",
                    hint
                ),
                &compact_json(node),
            );
        }
    }

    // ---- combinators
    for key in ["anyOf", "oneOf", "allOf"] {
        if let Some(JsonValue::Array(branches)) = node.get(key) {
            for (index, branch) in branches.iter().enumerate() {
                check_node(
                    branch,
                    &format!("{}.{}[{}]", path, key, index),
                    depth + 1,
                    None,
                    cfg,
                    out,
                    refs,
                );
            }
        }
    }

    // ---- description (only named properties are required to carry one)
    if let Some(name) = prop_name {
        let desc_text = match node.get("description") {
            Some(JsonValue::Str(text)) => py_strip(text),
            _ => "",
        };
        if desc_text.is_empty() {
            out.add(
                "TSL203",
                &join(path, "description"),
                format!(
                    "property \"{}\" has no description — the model has to guess what to pass",
                    name
                ),
                "",
            );
        } else {
            check_description(desc_text, "property", &join(path, "description"), cfg, out);
        }
    }

    // ---- enum
    if let Some(enum_value) = node.get("enum") {
        check_enum(enum_value, node, &valid_types, path, cfg, out);
    }

    // ---- object keywords
    let properties = node.get("properties");
    let props: &[(String, JsonValue)] = match properties {
        Some(JsonValue::Object(items)) => items,
        _ => &[],
    };
    let is_object = valid_types.iter().any(|t| t == "object")
        || matches!(properties, Some(JsonValue::Object(_)));

    if let Some(JsonValue::Object(items)) = properties {
        for (name, child) in items {
            let child_path = format!("{}.properties.{}", path, name);
            if !property_name_valid(name) {
                out.add(
                    "TSL217",
                    &child_path,
                    format!(
                        "property name \"{}\" uses characters many LLMs handle poorly — prefer snake_case",
                        name
                    ),
                    name,
                );
            }
            check_node(child, &child_path, depth + 1, Some(name), cfg, out, refs);
        }
    }

    if is_object {
        match node.get("additionalProperties") {
            None => out.add(
                "TSL213",
                path,
                "object schema does not set \"additionalProperties\": false — the model may send arbitrary keys"
                    .to_string(),
                "",
            ),
            Some(value) if value.is_true() => out.add(
                "TSL213",
                &join(path, "additionalProperties"),
                "\"additionalProperties\": true lets the model send arbitrary keys — set it to false or to a schema"
                    .to_string(),
                "true",
            ),
            Some(value) if value.is_dict() => check_node(
                value,
                &join(path, "additionalProperties"),
                depth + 1,
                None,
                cfg,
                out,
                refs,
            ),
            _ => {}
        }
    }

    if let Some(required) = node.get("required") {
        check_required(required, props, &join(path, "required"), out);
    }

    // ---- array keywords
    if valid_types.iter().any(|t| t == "array") {
        if !node.contains_key("items") && !node.contains_key("prefixItems") {
            let evidence = JsonValue::obj(vec![(
                "type",
                node.get("type").cloned().unwrap_or(JsonValue::Null),
            )]);
            out.add(
                "TSL215",
                path,
                "array schema has no \"items\" — the model does not know the element shape"
                    .to_string(),
                &compact_json(&evidence),
            );
        } else if let Some(items) = node.get("items") {
            if items.is_dict() {
                check_node(items, &join(path, "items"), depth + 1, None, cfg, out, refs);
            } else if let JsonValue::Array(list) = items {
                for (index, item_schema) in list.iter().enumerate() {
                    check_node(
                        item_schema,
                        &format!("{}.items[{}]", path, index),
                        depth + 1,
                        None,
                        cfg,
                        out,
                        refs,
                    );
                }
            }
        }
    }

    // ---- scalar keywords
    check_bounds(node, path, out);

    if let Some(JsonValue::Str(pattern)) = node.get("pattern") {
        if let Err(error) = validate_pattern(pattern) {
            out.add(
                "TSL219",
                &join(path, "pattern"),
                format!(
                    "pattern \"{}\" is not a valid regular expression ({})",
                    snippet(pattern, 40),
                    error
                ),
                pattern,
            );
        }
    }

    if node.contains_key("default") && !valid_types.is_empty() {
        let default = node.get("default").unwrap();
        if !matches_any_type(default, &valid_types) {
            out.add(
                "TSL216",
                &join(path, "default"),
                format!(
                    "default {} ({}) does not match \"type\": {}",
                    compact_json(default),
                    json_type_name(default),
                    compact_json(node.get("type").unwrap_or(&JsonValue::Null))
                ),
                &compact_json(default),
            );
        }
    }
}

fn check_enum(
    enum_value: &JsonValue,
    node: &JsonValue,
    valid_types: &[String],
    path: &str,
    cfg: &LintConfig,
    out: &mut Collector,
) {
    let location = join(path, "enum");
    let Some(values) = enum_value.as_array() else {
        out.add(
            "TSL208",
            &location,
            format!(
                "\"enum\" must be a list of allowed values, got {}",
                py_type_name(enum_value)
            ),
            &compact_json(enum_value),
        );
        return;
    };
    if values.is_empty() {
        out.add(
            "TSL208",
            &location,
            "enum is an empty list — no value can ever validate".to_string(),
            "[]",
        );
        return;
    }

    let mut seen: Vec<(String, usize)> = Vec::new();
    for value in values {
        let key = compact_json(value);
        match seen.iter_mut().find(|(k, _)| *k == key) {
            Some((_, count)) => *count += 1,
            None => seen.push((key, 1)),
        }
    }
    let duplicates: Vec<(String, usize)> = seen
        .iter()
        .filter(|(_, count)| *count > 1)
        .cloned()
        .collect();
    if !duplicates.is_empty() {
        let shown = duplicates
            .iter()
            .take(3)
            .map(|(key, count)| format!("{} x{}", key, count))
            .collect::<Vec<_>>()
            .join(", ");
        let more = if duplicates.len() > 3 {
            format!(" (+{} more)", duplicates.len() - 3)
        } else {
            String::new()
        };
        out.add(
            "TSL207",
            &location,
            format!(
                "enum lists {} value(s) more than once: {}{}",
                duplicates.len(),
                shown,
                more
            ),
            &compact_json(enum_value),
        );
    }

    if !valid_types.is_empty() {
        let mismatched: Vec<&JsonValue> = values
            .iter()
            .filter(|value| !matches_any_type(value, valid_types))
            .collect();
        if !mismatched.is_empty() {
            let shown = mismatched
                .iter()
                .take(3)
                .map(|value| format!("{} ({})", compact_json(value), json_type_name(value)))
                .collect::<Vec<_>>()
                .join(", ");
            let more = if mismatched.len() > 3 {
                format!(" (+{} more)", mismatched.len() - 3)
            } else {
                String::new()
            };
            out.add(
                "TSL209",
                &location,
                format!(
                    "enum value(s) do not match \"type\": {}: {}{}",
                    compact_json(node.get("type").unwrap_or(&JsonValue::Null)),
                    shown,
                    more
                ),
                &compact_json(enum_value),
            );
        }
    }

    if values.len() as i64 > cfg.max_enum_values {
        let compact = compact_json(enum_value);
        let tokens = estimate_tokens(char_len(&compact) as i64, cfg.chars_per_token);
        out.add(
            "TSL210",
            &location,
            format!(
                "enum lists {} values (~{} tokens), over the {}-value limit — consider a shorter set or a separate lookup tool",
                values.len(),
                tokens,
                cfg.max_enum_values
            ),
            &format!("{} values", values.len()),
        );
    }
}

fn check_required(
    required: &JsonValue,
    props: &[(String, JsonValue)],
    location: &str,
    out: &mut Collector,
) {
    let Some(names) = required.as_array() else {
        out.add(
            "TSL211",
            location,
            "\"required\" must be a list of property names".to_string(),
            &compact_json(required),
        );
        return;
    };
    let unknown: Vec<&JsonValue> = names
        .iter()
        .filter(|name| match name {
            JsonValue::Str(text) => !props.iter().any(|(key, _)| key == text),
            _ => true,
        })
        .collect();
    if !unknown.is_empty() {
        let shown = unknown
            .iter()
            .take(3)
            .map(|name| compact_json(name))
            .collect::<Vec<_>>()
            .join(", ");
        let more = if unknown.len() > 3 {
            format!(" (+{} more)", unknown.len() - 3)
        } else {
            String::new()
        };
        out.add(
            "TSL211",
            location,
            format!(
                "required lists {} name(s) that are not defined in properties: {}{}",
                unknown.len(),
                shown,
                more
            ),
            &compact_json(required),
        );
    }

    let mut seen: Vec<(String, usize)> = Vec::new();
    for name in names {
        if let JsonValue::Str(text) = name {
            match seen.iter_mut().find(|(k, _)| k == text) {
                Some((_, count)) => *count += 1,
                None => seen.push((text.clone(), 1)),
            }
        }
    }
    let duplicates: Vec<String> = seen
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(name, _)| name)
        .collect();
    if !duplicates.is_empty() {
        out.add(
            "TSL212",
            location,
            format!(
                "required lists {} more than once",
                duplicates
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            &compact_json(required),
        );
    }
}

fn check_bounds(node: &JsonValue, path: &str, out: &mut Collector) {
    let pairs = [
        ("minimum", "maximum"),
        ("exclusiveMinimum", "exclusiveMaximum"),
        ("minLength", "maxLength"),
        ("minItems", "maxItems"),
        ("minProperties", "maxProperties"),
    ];
    for (low_key, high_key) in pairs {
        let Some(low) = node.get(low_key) else {
            continue;
        };
        let Some(high) = node.get(high_key) else {
            continue;
        };
        if is_number(low) && is_number(high) && number_greater(low, high) {
            let evidence = JsonValue::Object(vec![
                (low_key.to_string(), low.clone()),
                (high_key.to_string(), high.clone()),
            ]);
            out.add(
                "TSL218",
                &join(path, low_key),
                format!(
                    "{} ({}) is greater than {} ({}) — no value can satisfy both",
                    low_key,
                    py_str_value(low),
                    high_key,
                    py_str_value(high)
                ),
                &compact_json(&evidence),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    #[test]
    fn estimate_tokens_rounds_up() {
        assert_eq!(estimate_tokens(0, 4), 0);
        assert_eq!(estimate_tokens(1, 4), 1);
        assert_eq!(estimate_tokens(4, 4), 1);
        assert_eq!(estimate_tokens(5, 4), 2);
    }

    #[test]
    fn vague_reason_handles_korean_text() {
        assert!(vague_reason("날씨 조회", 3).is_some());
        assert!(vague_reason("도시 이름으로 현재 날씨를 조회합니다", 3).is_none());
    }

    #[test]
    fn vague_reason_filler_phrases() {
        assert_eq!(
            vague_reason("Runs stuff.", 3).as_deref(),
            Some("only 2 word(s)")
        );
        assert_eq!(
            vague_reason("Runs stuff for me", 3).as_deref(),
            Some("matches filler phrase \"Runs stuff\"")
        );
        assert_eq!(
            vague_reason("Does something with the data please", 3).as_deref(),
            Some("matches filler phrase \"Does something\"")
        );
        assert!(vague_reason("A helper tool for the service", 3)
            .unwrap()
            .starts_with("matches filler phrase \"helper tool\""));
        assert_eq!(
            vague_reason("Get data.", 3).as_deref(),
            Some("only 2 word(s)")
        );
        assert!(vague_reason(
            "Return the sample record. Use when the user asks for the sample record by ID.",
            3
        )
        .is_none());
        assert!(vague_reason(
            "Search one-way flights between two airports. Use when the user compares departure times.",
            3
        )
        .is_none());
        assert_eq!(
            vague_reason("Just run it.", 3).as_deref(),
            Some("matches filler phrase \"Just run it.\"")
        );
        assert!(vague_reason("Just run it. x", 3).is_none());
    }

    #[test]
    fn type_parsing_and_matching() {
        let (valid, invalid) = parse_type(&parse(r#""string""#).unwrap());
        assert_eq!(valid, vec!["string".to_string()]);
        assert!(invalid.is_empty());
        let (valid, invalid) = parse_type(&parse(r#"["string","str"]"#).unwrap());
        assert_eq!(valid, vec!["string".to_string()]);
        assert_eq!(invalid, vec!["str".to_string()]);
        let (valid, invalid) = parse_type(&parse("null").unwrap());
        assert!(valid.is_empty());
        assert_eq!(invalid, vec!["NoneType".to_string()]);
        let (_, invalid) = parse_type(&parse("[1, true, null, [\"a\"]]").unwrap());
        assert_eq!(invalid, vec!["1", "True", "None", "['a']"]);

        assert!(matches_type(&parse("1").unwrap(), "integer"));
        assert!(!matches_type(&parse("true").unwrap(), "integer"));
        assert!(matches_type(&parse("1").unwrap(), "number"));
        assert!(matches_type(&parse("1.5").unwrap(), "number"));
        assert!(matches_type(&parse("null").unwrap(), "null"));
        assert!(matches_type(&parse("[]").unwrap(), "array"));
        assert!(matches_type(&parse("{}").unwrap(), "object"));
    }

    #[test]
    fn pointer_resolution() {
        let root = parse(
            r#"{"$defs": {"A": {"type": "string"}}, "items": [{"type": "integer"}, {"type": "string"}], "a/b": 1, "t~x": 2}"#,
        )
        .unwrap();
        assert!(resolve_pointer(&root, "#").is_some());
        assert_eq!(
            resolve_pointer(&root, "#/$defs/A/type"),
            Some(&JsonValue::str("string"))
        );
        assert_eq!(
            resolve_pointer(&root, "#/items/1/type"),
            Some(&JsonValue::str("string"))
        );
        assert_eq!(
            resolve_pointer(&root, "#/items/-1/type"),
            Some(&JsonValue::str("string"))
        );
        assert_eq!(resolve_pointer(&root, "#/a~1b"), Some(&JsonValue::Int(1)));
        assert_eq!(resolve_pointer(&root, "#/t~0x"), Some(&JsonValue::Int(2)));
        assert!(resolve_pointer(&root, "#/$defs/Missing").is_none());
        assert!(resolve_pointer(&root, "#/items/5").is_none());
        assert!(resolve_pointer(&root, "#/items/x").is_none());
        assert!(resolve_pointer(&root, "https://example.com/schema.json").is_none());
        assert!(resolve_pointer(&root, "#foo").is_none());
    }

    #[test]
    fn tool_and_property_name_validity() {
        assert!(tool_name_valid("lookup_customer"));
        assert!(tool_name_valid("Search-Orders"));
        assert!(tool_name_valid("v2"));
        assert!(!tool_name_valid("fetch.url"));
        assert!(!tool_name_valid(&"a".repeat(65)));
        assert!(!tool_name_valid(""));
        assert!(property_name_valid("customer_email"));
        assert!(property_name_valid("_x"));
        assert!(property_name_valid("a-b"));
        assert!(!property_name_valid("order by"));
        assert!(!property_name_valid("2fa"));
        assert!(!property_name_valid(""));
        // Python `$` matches before a single trailing newline
        assert!(property_name_valid("email\n"));
    }
}
