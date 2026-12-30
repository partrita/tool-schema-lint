mod common;

use common::*;
use tool_schema_lint::checks::{analyze, estimate_tokens, vague_reason};
use tool_schema_lint::config::LintConfig;
use tool_schema_lint::json::{self, JsonValue};
use tool_schema_lint::rules::{rule_by_id, severity_order};

fn only(report: &tool_schema_lint::checks::Report) -> Vec<&'static str> {
    rule_ids(report)
}

fn config_with(f: impl FnOnce(&mut LintConfig)) -> LintConfig {
    let mut cfg = LintConfig::default();
    f(&mut cfg);
    cfg
}

fn scan(
    dir: &std::path::Path,
    tools: &[JsonValue],
    cfg: Option<&LintConfig>,
) -> tool_schema_lint::checks::Report {
    scan_tools(dir, tools, cfg)
}

// --------------------------------------------------------------------------- clean baseline

#[test]
fn test_clean_tool_has_no_violations() {
    let dir = TempDir::new("clean");
    let report = scan(dir.path(), &[make_tool()], None);
    assert!(report.violations.is_empty());
    assert_eq!(report.status, "pass");
    assert_eq!(report.exit_code, 0);
}

#[test]
fn test_clean_example_files_have_expected_counts() {
    let clean = analyze("examples/clean_tools.json", None).unwrap();
    assert!(clean.violations.is_empty());
    assert_eq!(clean.exit_code, 0);
    let vulnerable = analyze("examples/vulnerable_tools.json", None).unwrap();
    assert_eq!(vulnerable.violations.len(), 40);
    assert_eq!(vulnerable.exit_code, 1);
    let high = vulnerable
        .violations
        .iter()
        .filter(|v| v.rule().severity == "high")
        .count();
    let medium = vulnerable
        .violations
        .iter()
        .filter(|v| v.rule().severity == "medium")
        .count();
    let low = vulnerable
        .violations
        .iter()
        .filter(|v| v.rule().severity == "low")
        .count();
    assert_eq!((high, medium, low), (11, 19, 10));
    assert_eq!(clean.tools.len(), 3);
    assert_eq!(vulnerable.tools.len(), 8);
}

// --------------------------------------------------------------------------- tool header rules

#[test]
fn test_tsl101_missing_tool_name() {
    let dir = TempDir::new("t101");
    let report = scan(dir.path(), &[make_tool_with(&[("name", r##""""##)])], None);
    assert!(only(&report).contains(&"TSL101"));
    assert_eq!(report.violations[0].tool, "(unnamed)");
}

#[test]
fn test_tsl101_missing_name_key() {
    let dir = TempDir::new("t101b");
    let tool = json::parse(&format!(
        r##"{{"description": "{}", "inputSchema": {{"type": "object", "additionalProperties": false, "properties": {{}}}}}}"##,
        GOOD_DESCRIPTION
    ))
    .unwrap();
    let report = scan(dir.path(), &[tool], None);
    assert!(only(&report).contains(&"TSL101"));
}

#[test]
fn test_tsl102_invalid_tool_name() {
    let dir = TempDir::new("t102");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[("name", r##""fetch.url""##)])],
        None,
    );
    assert!(only(&report).contains(&"TSL102"));
    assert_eq!(only(&report), vec!["TSL102"]);
}

#[test]
fn test_tsl102_name_too_long() {
    let dir = TempDir::new("t102b");
    let long = format!("\"{}\"", "a".repeat(65));
    let report = scan(dir.path(), &[make_tool_with(&[("name", &long)])], None);
    assert!(only(&report).contains(&"TSL102"));
}

#[test]
fn test_valid_tool_names_pass() {
    let dir = TempDir::new("t102c");
    for name in ["lookup_customer", "Search-Orders", "v2"] {
        let report = scan(
            dir.path(),
            &[make_tool_with(&[("name", &format!("\"{}\"", name))])],
            None,
        );
        assert!(!only(&report).contains(&"TSL102"), "{}", name);
    }
}

#[test]
fn test_tsl103_missing_description() {
    let dir = TempDir::new("t103");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[("description", r##""  ""##)])],
        None,
    );
    assert_eq!(only(&report), vec!["TSL103"]);
}

#[test]
fn test_tsl104_vague_description_short() {
    let dir = TempDir::new("t104");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[("description", r##""Gets weather""##)])],
        None,
    );
    assert!(only(&report).contains(&"TSL104"));
}

#[test]
fn test_tsl104_vague_description_filler() {
    let dir = TempDir::new("t104b");
    for text in [
        "Runs stuff.",
        "Does something with the data please",
        "A helper tool for the service",
        "Get data.",
    ] {
        let report = scan(
            dir.path(),
            &[make_tool_with(&[("description", &format!("\"{}\"", text))])],
            None,
        );
        assert!(only(&report).contains(&"TSL104"), "{}", text);
    }
}

#[test]
fn test_tsl104_not_triggered_by_specific_descriptions() {
    let dir = TempDir::new("t104c");
    for text in [
        "Return the sample record. Use when the user asks for the sample record by ID.",
        "Search one-way flights between two airports. Use when the user compares departure times.",
    ] {
        let report = scan(
            dir.path(),
            &[make_tool_with(&[("description", &format!("\"{}\"", text))])],
            None,
        );
        assert!(!only(&report).contains(&"TSL104"), "{}", text);
    }
}

#[test]
fn test_tsl105_placeholder_description() {
    let dir = TempDir::new("t105");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[(
            "description",
            r##""TODO: describe this tool""##,
        )])],
        None,
    );
    assert!(only(&report).contains(&"TSL105"));
}

#[test]
fn test_tsl105_other_placeholders() {
    let dir = TempDir::new("t105b");
    for text in [
        "TBD - fill this in later",
        "Placeholder description for the parser tool",
        "FIXME describe the lookup behaviour",
    ] {
        let report = scan(
            dir.path(),
            &[make_tool_with(&[("description", &format!("\"{}\"", text))])],
            None,
        );
        assert!(only(&report).contains(&"TSL105"), "{}", text);
    }
}

#[test]
fn test_tsl106_verbose_tool_description() {
    let dir = TempDir::new("t106");
    let text = "Use when the user needs the record. ".repeat(6);
    let cfg = config_with(|c| c.max_tool_desc_chars = 100);
    let report = scan(
        dir.path(),
        &[make_tool_with(&[("description", &format!("\"{}\"", text))])],
        Some(&cfg),
    );
    assert!(only(&report).contains(&"TSL106"));
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL106")
        .unwrap()
        .message
        .clone();
    assert!(message.contains("over the 100-char limit"), "{}", message);
}

#[test]
fn test_tsl107_missing_usage_guidance() {
    let dir = TempDir::new("t107");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[(
            "description",
            r##""Returns the available deployment regions with their latency tier.""##,
        )])],
        None,
    );
    assert_eq!(only(&report), vec!["TSL107"]);
}

#[test]
fn test_tsl107_not_triggered_with_use_or_when() {
    let dir = TempDir::new("t107b");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[(
            "description",
            r##""Returns the available deployment regions; when you need a region list call this.""##,
        )])],
        None,
    );
    assert!(!only(&report).contains(&"TSL107"));
}

#[test]
fn test_tsl108_schema_missing() {
    let dir = TempDir::new("t108");
    let tool = json::parse(
        r##"{"name": "no_schema", "description": "Tool without any schema. Use when testing."}"##,
    )
    .unwrap();
    let report = scan(dir.path(), &[tool], None);
    assert_eq!(only(&report), vec!["TSL108"]);
}

#[test]
fn test_tsl109_root_type_not_object() {
    let dir = TempDir::new("t109");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[(
            "inputSchema",
            r##"{"type": "array", "items": {"type": "string"}}"##,
        )])],
        None,
    );
    assert!(only(&report).contains(&"TSL109"));
}

#[test]
fn test_tsl109_schema_not_an_object() {
    let dir = TempDir::new("t109b");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[("inputSchema", r##""nope""##)])],
        None,
    );
    assert_eq!(only(&report), vec!["TSL109"]);
}

#[test]
fn test_tsl110_token_budget() {
    let dir = TempDir::new("t110");
    let cfg = config_with(|c| c.max_tool_tokens = 10);
    let report = scan(dir.path(), &[make_tool()], Some(&cfg));
    assert!(only(&report).contains(&"TSL110"));
    assert!(report
        .violations
        .iter()
        .any(|v| v.rule_id == "TSL110" && v.message.contains("token budget")));
}

// --------------------------------------------------------------------------- type rules

#[test]
fn test_tsl201_type_missing() {
    let dir = TempDir::new("t201");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "status",
            r##"{"description": "Order status filter value.", "enum": ["open", "closed"]}"##,
        )],
        None,
    );
    let violations: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.rule_id == "TSL201")
        .collect();
    assert_eq!(violations.len(), 1);
    assert!(violations[0].message.contains("enum without a type"));
}

#[test]
fn test_tsl201_type_missing_for_object_with_properties() {
    let dir = TempDir::new("t201b");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "filters",
            r##"{"description": "Nested filter values for the search query.", "properties": {"a": {"type": "string", "description": "First nested filter value."}}, "additionalProperties": false}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL201"));
}

#[test]
fn test_tsl201_not_triggered_for_combinators_or_ref() {
    let dir = TempDir::new("t201c");
    let tool = json::parse(
        r##"{"name": "sample_tool", "description": "Return the sample record. Use when the user asks for the sample record by ID.", "inputSchema": {"type": "object", "additionalProperties": false, "properties": {"value": {"description": "Either a name or a number identifying the record.", "anyOf": [{"type": "string", "description": "Name of the record."}, {"type": "integer", "description": "Numeric record identifier."}]}}}}"##,
    )
    .unwrap();
    let report = scan(dir.path(), &[tool], None);
    assert!(!only(&report).contains(&"TSL201"));
}

#[test]
fn test_tsl202_invalid_type() {
    let dir = TempDir::new("t202");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "query",
            r##"{"type": "text", "description": "Words to search for."}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL202"));
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL202")
        .unwrap()
        .message
        .clone();
    assert!(message.contains("\"text\""), "{}", message);
}

#[test]
fn test_tsl202_invalid_entry_in_type_list() {
    let dir = TempDir::new("t202b");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "value",
            r##"{"type": ["string", "str"], "description": "Value held as text."}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL202"));
}

#[test]
fn test_valid_type_list_passes() {
    let dir = TempDir::new("t202c");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "value",
            r##"{"type": ["string", "null"], "description": "Value held as text, or null when unknown."}"##,
        )],
        None,
    );
    assert!(report.violations.is_empty());
}

// --------------------------------------------------------------------------- description rules

#[test]
fn test_tsl203_property_description_missing() {
    let dir = TempDir::new("t203");
    let report = scan(
        dir.path(),
        &[tool_with_property("page", r##"{"type": "integer"}"##)],
        None,
    );
    assert!(only(&report).contains(&"TSL203"));
}

#[test]
fn test_tsl204_property_description_vague() {
    let dir = TempDir::new("t204");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Max"}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL204"));
}

#[test]
fn test_tsl205_property_description_placeholder() {
    let dir = TempDir::new("t205");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "TODO add units"}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL205"));
}

#[test]
fn test_tsl206_property_description_verbose() {
    let dir = TempDir::new("t206");
    let description = "Maximum number of records to return in the page of results. ".repeat(4);
    let cfg = config_with(|c| c.max_param_desc_chars = 60);
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            &format!(
                r##"{{"type": "integer", "description": "{}"}}"##,
                description.trim_end()
            ),
        )],
        Some(&cfg),
    );
    assert!(only(&report).contains(&"TSL206"));
}

// --------------------------------------------------------------------------- enum rules

#[test]
fn test_tsl207_enum_duplicate() {
    let dir = TempDir::new("t207");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "status",
            r##"{"type": "string", "description": "Order status filter value.", "enum": ["open", "closed", "open"]}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL207"));
}

#[test]
fn test_tsl208_enum_empty() {
    let dir = TempDir::new("t208");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "status",
            r##"{"type": "string", "description": "Order status filter value.", "enum": []}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL208"));
}

#[test]
fn test_tsl208_enum_not_a_list() {
    let dir = TempDir::new("t208b");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "status",
            r##"{"type": "string", "description": "Order status filter value.", "enum": "open"}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL208"));
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL208")
        .unwrap()
        .message
        .clone();
    assert!(message.contains("got str"));
}

#[test]
fn test_tsl209_enum_type_mismatch() {
    let dir = TempDir::new("t209");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Maximum rows returned by the query.", "enum": ["10", "100"]}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL209"));
}

#[test]
fn test_tsl210_enum_large() {
    let dir = TempDir::new("t210");
    let values: Vec<String> = (0..6).map(|i| format!("\"t{}\"", i)).collect();
    let cfg = config_with(|c| c.max_enum_values = 5);
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "table",
            &format!(
                r##"{{"type": "string", "description": "Warehouse table to query.", "enum": [{}]}}"##,
                values.join(", ")
            ),
        )],
        Some(&cfg),
    );
    assert!(only(&report).contains(&"TSL210"));
}

#[test]
fn test_tsl210_not_triggered_under_limit() {
    let dir = TempDir::new("t210b");
    let values: Vec<String> = (0..5).map(|i| format!("\"t{}\"", i)).collect();
    let cfg = config_with(|c| c.max_enum_values = 5);
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "table",
            &format!(
                r##"{{"type": "string", "description": "Warehouse table to query.", "enum": [{}]}}"##,
                values.join(", ")
            ),
        )],
        Some(&cfg),
    );
    assert!(!only(&report).contains(&"TSL210"));
}

// --------------------------------------------------------------------------- required rules

#[test]
fn test_tsl211_required_unknown() {
    let dir = TempDir::new("t211");
    let report = scan(
        dir.path(),
        &[tool_with_property_required(
            "email",
            r##"{"type": "string", "description": "Customer email address."}"##,
            r##"["email", "org_id"]"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL211"));
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL211")
        .unwrap()
        .message
        .clone();
    assert!(message.contains("\"org_id\""), "{}", message);
}

#[test]
fn test_tsl211_required_not_a_list() {
    let dir = TempDir::new("t211b");
    let report = scan(
        dir.path(),
        &[tool_with_property_required(
            "email",
            r##"{"type": "string", "description": "Customer email address."}"##,
            r##""email""##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL211"));
}

#[test]
fn test_tsl211_all_unknown_when_no_properties() {
    let dir = TempDir::new("t211c");
    let tool = make_tool_with(&[(
        "inputSchema",
        r##"{"type": "object", "additionalProperties": false, "required": ["q"]}"##,
    )]);
    let report = scan(dir.path(), &[tool], None);
    assert!(only(&report).contains(&"TSL211"));
}

#[test]
fn test_tsl212_required_duplicate() {
    let dir = TempDir::new("t212");
    let report = scan(
        dir.path(),
        &[tool_with_property_required(
            "email",
            r##"{"type": "string", "description": "Customer email address."}"##,
            r##"["email", "email"]"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL212"));
}

// --------------------------------------------------------------------------- structural rules

#[test]
fn test_tsl213_additional_properties_unset() {
    let dir = TempDir::new("t213");
    let tool = make_tool_with(&[("inputSchema", r##"{"type": "object", "properties": {}}"##)]);
    let report = scan(dir.path(), &[tool], None);
    assert_eq!(only(&report), vec!["TSL213"]);
}

#[test]
fn test_tsl213_additional_properties_true() {
    let dir = TempDir::new("t213b");
    let tool = make_tool_with(&[(
        "inputSchema",
        r##"{"type": "object", "additionalProperties": true, "properties": {}}"##,
    )]);
    let report = scan(dir.path(), &[tool], None);
    assert_eq!(only(&report), vec!["TSL213"]);
}

#[test]
fn test_tsl213_additional_properties_schema_is_allowed() {
    let dir = TempDir::new("t213c");
    let tool = make_tool_with(&[(
        "inputSchema",
        r##"{"type": "object", "additionalProperties": {"type": "string"}, "properties": {}}"##,
    )]);
    let report = scan(dir.path(), &[tool], None);
    assert!(!only(&report).contains(&"TSL213"));
}

fn chain(levels: usize) -> String {
    let mut node =
        r##"{"type": "string", "description": "Deepest leaf value in the nested filter."}"##
            .to_string();
    for level in 0..levels {
        node = format!(
            r##"{{"type": "object", "description": "Nested filter layer {} for the query.", "additionalProperties": false, "properties": {{"layer_{}": {}}}}}"##,
            level, level, node
        );
    }
    node
}

#[test]
fn test_tsl214_nesting_depth() {
    let dir = TempDir::new("t214");
    let cfg = config_with(|c| c.max_depth = 4);
    let report = scan(
        dir.path(),
        &[tool_with_property("deep", &chain(3))],
        Some(&cfg),
    );
    let depth_violations: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.rule_id == "TSL214")
        .collect();
    assert_eq!(depth_violations.len(), 1);
    assert!(depth_violations[0].message.contains("depth 5"));
    assert!(depth_violations[0]
        .location
        .ends_with(".properties.deep.properties.layer_2.properties.layer_1.properties.layer_0"));
}

#[test]
fn test_tsl214_not_triggered_within_limit() {
    let dir = TempDir::new("t214b");
    let cfg = config_with(|c| c.max_depth = 4);
    let report = scan(
        dir.path(),
        &[tool_with_property("deep", &chain(2))],
        Some(&cfg),
    );
    assert!(!only(&report).contains(&"TSL214"));
}

#[test]
fn test_tsl215_array_items_missing() {
    let dir = TempDir::new("t215");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "tags",
            r##"{"type": "array", "description": "List of tag names to filter by."}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL215"));
}

#[test]
fn test_tsl215_prefix_items_is_accepted() {
    let dir = TempDir::new("t215b");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "point",
            r##"{"type": "array", "description": "Pair of coordinates as numbers.", "prefixItems": [{"type": "number"}, {"type": "number"}]}"##,
        )],
        None,
    );
    assert!(!only(&report).contains(&"TSL215"));
}

#[test]
fn test_tsl216_default_type_mismatch() {
    let dir = TempDir::new("t216");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Maximum rows returned.", "default": "10"}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL216"));
}

#[test]
fn test_tsl216_default_matching_type_passes() {
    let dir = TempDir::new("t216b");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Maximum rows returned.", "default": 10}"##,
        )],
        None,
    );
    assert!(report.violations.is_empty());
}

#[test]
fn test_tsl217_property_name_invalid() {
    let dir = TempDir::new("t217");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "order by",
            r##"{"type": "string", "description": "Column used to sort the rows."}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL217"));
}

#[test]
fn test_tsl218_bounds_conflict() {
    let dir = TempDir::new("t218");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Maximum rows returned.", "minimum": 100, "maximum": 10}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL218"));
}

#[test]
fn test_tsl218_length_bounds_conflict() {
    let dir = TempDir::new("t218b");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "code",
            r##"{"type": "string", "description": "Airport code letters.", "minLength": 5, "maxLength": 3}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL218"));
}

#[test]
fn test_tsl219_invalid_pattern() {
    let dir = TempDir::new("t219");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "date",
            r##"{"type": "string", "description": "Date in ISO format.", "pattern": "("}"##,
        )],
        None,
    );
    assert!(only(&report).contains(&"TSL219"));
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL219")
        .unwrap()
        .message
        .clone();
    assert!(
        message.contains("missing ), unterminated subpattern at position 0"),
        "{}",
        message
    );
}

#[test]
fn test_tsl219_valid_pattern_passes() {
    let dir = TempDir::new("t219b");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "date",
            r##"{"type": "string", "description": "Date in ISO format.", "pattern": "^\\d{4}-\\d{2}-\\d{2}$"}"##,
        )],
        None,
    );
    assert!(report.violations.is_empty());
}

#[test]
fn test_tsl220_ref_unresolved() {
    let dir = TempDir::new("t220");
    let tool = make_tool_with(&[(
        "inputSchema",
        r##"{"type": "object", "additionalProperties": false, "properties": {"when": {"$ref": "#/$defs/Missing", "description": "Point in time for the event."}}}"##,
    )]);
    let report = scan(dir.path(), &[tool], None);
    assert!(only(&report).contains(&"TSL220"));
}

#[test]
fn test_tsl220_ref_resolved_passes() {
    let dir = TempDir::new("t220b");
    let tool = make_tool_with(&[(
        "inputSchema",
        r##"{"type": "object", "additionalProperties": false, "$defs": {"Stamp": {"type": "string", "description": "ISO date and time of the event."}}, "properties": {"when": {"$ref": "#/$defs/Stamp", "description": "Point in time for the event."}}}"##,
    )]);
    let report = scan(dir.path(), &[tool], None);
    assert!(!only(&report).contains(&"TSL220"));
}

#[test]
fn test_tsl220_external_ref_is_ignored() {
    let dir = TempDir::new("t220c");
    let tool = make_tool_with(&[(
        "inputSchema",
        r##"{"type": "object", "additionalProperties": false, "properties": {"when": {"$ref": "https://example.com/schema.json", "description": "Point in time for the event."}}}"##,
    )]);
    let report = scan(dir.path(), &[tool], None);
    assert!(!only(&report).contains(&"TSL220"));
}

#[test]
fn test_tsl221_empty_schema() {
    let dir = TempDir::new("t221");
    let report = scan(
        dir.path(),
        &[tool_with_property("options", r##"{}"##)],
        None,
    );
    assert!(only(&report).contains(&"TSL221"));
}

// --------------------------------------------------------------------------- cross-cutting

#[test]
fn test_ignore_removes_rules() {
    let dir = TempDir::new("ignore");
    let tool = make_tool_with(&[("description", r##""Runs stuff.""##)]);
    let cfg = config_with(|c| c.ignore = vec!["TSL104".to_string(), "TSL107".to_string()]);
    let report = scan(dir.path(), &[tool], Some(&cfg));
    assert!(!only(&report).contains(&"TSL104"));
    assert!(!only(&report).contains(&"TSL107"));
}

#[test]
fn test_violations_sorted_by_severity_within_tool() {
    let dir = TempDir::new("sort");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Max", "default": "ten", "minimum": 5, "maximum": 1}"##,
        )],
        None,
    );
    let severities: Vec<i32> = report
        .violations
        .iter()
        .map(|v| severity_order(v.rule().severity))
        .collect();
    let mut sorted = severities.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(severities, sorted);
    assert_eq!(report.violations.last().unwrap().rule().severity, "low");
}

#[test]
fn test_violations_keep_tool_order_across_tools() {
    let dir = TempDir::new("order");
    let tools = [
        make_tool_with(&[
            ("name", r##""first""##),
            ("description", r##""Runs stuff.""##),
        ]),
        make_tool_with(&[
            ("name", r##""second""##),
            ("description", r##""Does stuff.""##),
        ]),
    ];
    let report = scan(dir.path(), &tools, None);
    assert_eq!(
        report
            .tools
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        vec!["first", "second"]
    );
    let indices: std::collections::BTreeSet<usize> =
        report.violations.iter().map(|v| v.tool_index).collect();
    assert_eq!(indices.len(), 2);
    assert_eq!(report.violations[0].tool, "first");
}

#[test]
fn test_fail_on_thresholds_control_exit_code() {
    let dir = TempDir::new("failon");
    let tools = [make_tool_with(&[(
        "description",
        r##""Returns the available deployment regions with their latency tier.""##,
    )])];
    let low = scan(
        dir.path(),
        &tools,
        Some(&config_with(|c| c.fail_on = "low".to_string())),
    );
    let high = scan(
        dir.path(),
        &tools,
        Some(&config_with(|c| c.fail_on = "high".to_string())),
    );
    assert_eq!(low.status, "fail");
    assert_eq!(low.exit_code, 1);
    assert_eq!(high.status, "pass");
    assert_eq!(high.exit_code, 0);
}

#[test]
fn test_fail_on_medium_catches_medium() {
    let dir = TempDir::new("failonm");
    let report = scan(
        dir.path(),
        &[tool_with_property("page", r##"{"type": "integer"}"##)],
        Some(&config_with(|c| c.fail_on = "medium".to_string())),
    );
    assert_eq!(report.exit_code, 1);
}

#[test]
fn test_token_stats_are_reported() {
    let dir = TempDir::new("tokens");
    let cfg = config_with(|c| c.max_tool_desc_chars = 100);
    let report = scan(
        dir.path(),
        &[make_tool_with(&[(
            "description",
            &format!("\"{}\"", "Use when the user needs the record. ".repeat(6)),
        )])],
        Some(&cfg),
    );
    assert!(report.token_stats.total > 0);
    assert!(report.token_stats.over_budget > 0);
}

#[test]
fn test_estimate_tokens_rounds_up() {
    assert_eq!(estimate_tokens(0, 4), 0);
    assert_eq!(estimate_tokens(1, 4), 1);
    assert_eq!(estimate_tokens(4, 4), 1);
    assert_eq!(estimate_tokens(5, 4), 2);
}

#[test]
fn test_vague_reason_handles_korean_text() {
    assert!(vague_reason("날씨 조회", 3).is_some());
    assert!(vague_reason("도시 이름으로 현재 날씨를 조회합니다", 3).is_none());
}

#[test]
fn test_report_locations_are_json_paths() {
    let dir = TempDir::new("loc");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Max"}"##,
        )],
        None,
    );
    let location = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL204")
        .unwrap()
        .location
        .clone();
    assert_eq!(
        location,
        "tools[0].inputSchema.properties.limit.description"
    );
}

#[test]
fn test_rule_catalog_severity_matches_violation() {
    let dir = TempDir::new("catalog");
    let report = scan(
        dir.path(),
        &[make_tool_with(&[("description", r##""Runs stuff.""##)])],
        None,
    );
    for violation in &report.violations {
        let rule = rule_by_id(violation.rule_id).unwrap();
        assert_eq!(violation.rule().severity, rule.severity);
        assert_eq!(violation.rule().id, violation.rule_id);
    }
}

#[test]
fn test_scan_directory_of_examples() {
    let report = analyze("examples", None).unwrap();
    let active: Vec<&str> = report
        .files
        .iter()
        .filter(|f| !f.skipped)
        .map(|f| f.path.rsplit('/').next().unwrap())
        .collect();
    let skipped: Vec<&str> = report
        .files
        .iter()
        .filter(|f| f.skipped)
        .map(|f| f.path.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(active, vec!["clean_tools.json", "vulnerable_tools.json"]);
    assert!(skipped.contains(&"report.json"));
    assert_eq!(report.tools.len(), 11);
    assert_eq!(report.exit_code, 1);
}

#[test]
fn test_analyze_accepts_jsonl_path() {
    let dir = TempDir::new("jsonl");
    let path = write_file(
        dir.path(),
        "tools.jsonl",
        &format!(
            "{}\n",
            json::dump_compact(&make_tool_with(&[("name", r##""from_jsonl""##)]))
        ),
    );
    let report = analyze(path.to_str().unwrap(), None).unwrap();
    assert_eq!(report.tools[0].name, "from_jsonl");
    assert_eq!(report.exit_code, 0);
}

#[test]
fn test_config_object_can_be_reused() {
    let dir = TempDir::new("reuse");
    let cfg = LintConfig {
        max_depth: 3,
        ..LintConfig::default()
    };
    let path = write_file(
        dir.path(),
        "tools.json",
        &json::dump_compact(&JsonValue::obj(vec![(
            "tools",
            JsonValue::Array(vec![make_tool()]),
        )])),
    );
    let first = scan_tools(dir.path(), &[make_tool()], None);
    let second = analyze(path.to_str().unwrap(), Some(&cfg)).unwrap();
    assert_eq!(first.exit_code, 0);
    assert_eq!(second.exit_code, 0);
    assert!(path.exists());
}

// --------------------------------------------------------------------------- extra checks

#[test]
fn test_enum_more_than_three_duplicates_and_mismatches() {
    let dir = TempDir::new("enum_more");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "status",
            r##"{"type": "string", "description": "Order status filter value.", "enum": ["a", "a", "b", "b", "c", "c", "d", "d"]}"##,
        )],
        None,
    );
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL207")
        .unwrap()
        .message
        .clone();
    assert!(message.contains("(+1 more)"), "{}", message);
    assert!(message.contains("\"a\" x2"));
}

#[test]
fn test_required_unknown_more_than_three() {
    let dir = TempDir::new("req_more");
    let report = scan(
        dir.path(),
        &[tool_with_property_required(
            "email",
            r##"{"type": "string", "description": "Customer email address."}"##,
            r##"["email", "z1", "z2", "z3", "z4"]"##,
        )],
        None,
    );
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL211")
        .unwrap()
        .message
        .clone();
    assert!(message.contains("(+1 more)"), "{}", message);
    assert!(message.contains("4 name(s)"));
}

#[test]
fn test_required_non_string_entries_are_unknown() {
    let dir = TempDir::new("req_nonstr");
    let report = scan(
        dir.path(),
        &[tool_with_property_required(
            "email",
            r##"{"type": "string", "description": "Customer email address."}"##,
            r##"[1, null, ["a"], "email"]"##,
        )],
        None,
    );
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL211")
        .unwrap()
        .message
        .clone();
    assert!(message.contains("1, null, [\"a\"]"), "{}", message);
}

#[test]
fn test_default_type_names_in_message() {
    let dir = TempDir::new("defmsg");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Maximum rows returned.", "default": "ten"}"##,
        )],
        None,
    );
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL216")
        .unwrap()
        .message
        .clone();
    assert_eq!(
        message,
        r##"default "ten" (string) does not match "type": "integer""##
    );
}

#[test]
fn test_bounds_evidence_sorted_and_floats() {
    let dir = TempDir::new("bounds");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "limit",
            r##"{"type": "integer", "description": "Maximum rows returned.", "minimum": 1000, "maximum": 10}"##,
        )],
        None,
    );
    let violation = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL218")
        .unwrap();
    assert_eq!(violation.evidence, r##"{"maximum":10,"minimum":1000}"##);
    assert!(violation
        .message
        .contains("minimum (1000) is greater than maximum (10)"));
}

#[test]
fn test_duplicate_json_keys_last_wins_in_evidence() {
    let dir = TempDir::new("dupkeys");
    let path = write_file(
        dir.path(),
        "dup.json",
        r##"{"tools": [{"name": "first", "name": "second", "description": "Duplicate keys tool. Use when testing.", "inputSchema": {"type": "object", "additionalProperties": false, "properties": {}}}]}"##,
    );
    let report = analyze(path.to_str().unwrap(), None).unwrap();
    assert_eq!(report.tools[0].name, "second");
    assert_eq!(report.exit_code, 0);
}

#[test]
fn test_large_enum_and_large_default_numbers_serialise_like_python() {
    let dir = TempDir::new("numbers");
    let path = write_file(
        dir.path(),
        "numbers.json",
        r##"{"tools": [{"name": "nums", "description": "Numbers tool. Use when testing numeric JSON forms.", "inputSchema": {"type": "object", "additionalProperties": false, "properties": {"a": {"type": "integer", "description": "Float value large exponent.", "default": 1e+16}, "b": {"type": "integer", "description": "Float value huge exponent.", "default": 1e+20}, "c": {"type": "string", "description": "Big integer value beyond i64.", "default": 123456789012345678901234567890}, "d": {"type": "integer", "description": "Float value NaN marker here.", "default": NaN}, "e": {"type": "integer", "description": "Small float exponent value here.", "default": 1e-05}, "f": {"type": "integer", "description": "Float with max double value.", "default": 1.7976931348623157e+308}}}}]}"##,
    );
    let report = analyze(path.to_str().unwrap(), None).unwrap();
    let evidence: Vec<&str> = report
        .violations
        .iter()
        .filter(|v| v.rule_id == "TSL216")
        .map(|v| v.evidence.as_str())
        .collect();
    assert!(evidence.contains(&"1e+16"), "{:?}", evidence);
    assert!(evidence.contains(&"1e-05"));
    assert!(evidence.contains(&"NaN"));
    assert!(evidence.contains(&"123456789012345678901234567890"));
    assert!(
        evidence.contains(&"1.7976931348623157e+308"),
        "{:?}",
        evidence
    );
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL216" && v.evidence == "NaN")
        .unwrap()
        .message
        .clone();
    assert!(message.contains("(number)"), "{}", message);
}

#[test]
fn test_pattern_with_newline_reports_line_and_column() {
    let dir = TempDir::new("patnewline");
    let report = scan(
        dir.path(),
        &[tool_with_property(
            "x",
            r##"{"type": "string", "description": "Value field for pattern test.", "pattern": "a\nb("}"##,
        )],
        None,
    );
    let message = report
        .violations
        .iter()
        .find(|v| v.rule_id == "TSL219")
        .unwrap()
        .message
        .clone();
    assert!(
        message.contains("missing ), unterminated subpattern at position 3 (line 2, column 2)"),
        "{}",
        message
    );
}
