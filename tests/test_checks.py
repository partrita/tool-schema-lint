from __future__ import annotations

import json
from pathlib import Path

from conftest import make_tool, rule_ids, scan_tools, tool_with_property

from tool_schema_lint.checks import analyze, estimate_tokens, vague_reason
from tool_schema_lint.config import LintConfig
from tool_schema_lint.rules import RULES_BY_ID, SEVERITY_ORDER


def _only(report) -> list[str]:
    return rule_ids(report)


# --------------------------------------------------------------------------- clean baseline


def test_clean_tool_has_no_violations(scan):
    report = scan([make_tool()])
    assert report.violations == []
    assert report.status == "pass"
    assert report.exit_code == 0


def test_clean_example_files_have_expected_counts(repo_root: Path):
    clean = analyze(str(repo_root / "examples" / "clean_tools.json"))
    assert clean.violations == []
    assert clean.exit_code == 0
    vulnerable = analyze(str(repo_root / "examples" / "vulnerable_tools.json"))
    assert len(vulnerable.violations) == 40
    assert vulnerable.exit_code == 1
    counts = {
        sev: sum(1 for v in vulnerable.violations if v.rule.severity == sev)
        for sev in ("high", "medium", "low")
    }
    assert counts == {"high": 11, "medium": 19, "low": 10}
    assert len(clean.tools) == 3
    assert len(vulnerable.tools) == 8


# --------------------------------------------------------------------------- tool header rules


def test_tsl101_missing_tool_name(scan):
    report = scan([make_tool(name="")])
    assert "TSL101" in _only(report)
    assert report.violations[0].tool == "(unnamed)"


def test_tsl101_missing_name_key(scan):
    tool = make_tool()
    del tool["name"]
    report = scan([tool])
    assert "TSL101" in _only(report)


def test_tsl102_invalid_tool_name(scan):
    report = scan([make_tool(name="fetch.url")])
    assert "TSL102" in _only(report)
    assert set(_only(report)) == {"TSL102"}


def test_tsl102_name_too_long(scan):
    report = scan([make_tool(name="a" * 65)])
    assert "TSL102" in _only(report)


def test_valid_tool_names_pass(scan):
    for name in ("lookup_customer", "Search-Orders", "v2"):
        report = scan([make_tool(name=name)])
        assert "TSL102" not in _only(report), name


def test_tsl103_missing_description(scan):
    report = scan([make_tool(description="  ")])
    assert set(_only(report)) == {"TSL103"}


def test_tsl104_vague_description_short(scan):
    report = scan([make_tool(description="Gets weather")])
    assert "TSL104" in _only(report)


def test_tsl104_vague_description_filler(scan):
    for text in (
        "Runs stuff.",
        "Does something with the data please",
        "A helper tool for the service",
        "Get data.",
    ):
        report = scan([make_tool(description=text)])
        assert "TSL104" in _only(report), text


def test_tsl104_not_triggered_by_specific_descriptions(scan):
    for text in (
        "Return the sample record. Use when the user asks for the sample record by ID.",
        "Search one-way flights between two airports. Use when the user compares departure times.",
    ):
        report = scan([make_tool(description=text)])
        assert "TSL104" not in _only(report), text


def test_tsl105_placeholder_description(scan):
    report = scan([make_tool(description="TODO: describe this tool")])
    assert "TSL105" in _only(report)


def test_tsl105_other_placeholders(scan):
    for text in (
        "TBD - fill this in later",
        "Placeholder description for the parser tool",
        "FIXME describe the lookup behaviour",
    ):
        report = scan([make_tool(description=text)])
        assert "TSL105" in _only(report), text


def test_tsl106_verbose_tool_description(scan):
    text = "Use when the user needs the record. " * 6
    report = scan([make_tool(description=text)], max_tool_desc_chars=100)
    assert "TSL106" in _only(report)
    message = next(v.message for v in report.violations if v.rule_id == "TSL106")
    assert "over the 100-char limit" in message


def test_tsl107_missing_usage_guidance(scan):
    report = scan(
        [make_tool(description="Returns the available deployment regions with their latency tier.")]
    )
    assert set(_only(report)) == {"TSL107"}


def test_tsl107_not_triggered_with_use_or_when(scan):
    report = scan(
        [
            make_tool(
                description="Returns the available deployment regions; when you need a region list call this."
            )
        ]
    )
    assert "TSL107" not in _only(report)


def test_tsl108_schema_missing(scan):
    report = scan([{"name": "no_schema", "description": "Tool without any schema. Use when testing."}])
    assert set(_only(report)) == {"TSL108"}


def test_tsl109_root_type_not_object(scan):
    tool = make_tool()
    tool["inputSchema"] = {"type": "array", "items": {"type": "string"}}
    report = scan([tool])
    assert "TSL109" in _only(report)


def test_tsl109_schema_not_an_object(scan):
    report = scan([make_tool(inputSchema="nope")])
    assert set(_only(report)) == {"TSL109"}


def test_tsl110_token_budget(scan):
    report = scan([make_tool()], max_tool_tokens=10)
    assert "TSL110" in _only(report)
    assert any(
        "token budget" in v.message or "token budget" in v.message
        for v in report.violations
        if v.rule_id == "TSL110"
    )


# --------------------------------------------------------------------------- type rules


def test_tsl201_type_missing(scan):
    report = scan(
        [
            tool_with_property(
                "status", {"description": "Order status filter value.", "enum": ["open", "closed"]}
            )
        ]
    )
    violations = [v for v in report.violations if v.rule_id == "TSL201"]
    assert len(violations) == 1
    assert "enum without a type" in violations[0].message


def test_tsl201_type_missing_for_object_with_properties(scan):
    prop = {
        "description": "Nested filter values for the search query.",
        "properties": {"a": {"type": "string", "description": "First nested filter value."}},
        "additionalProperties": False,
    }
    report = scan([tool_with_property("filters", prop)])
    assert "TSL201" in _only(report)


def test_tsl201_not_triggered_for_combinators_or_ref(scan):
    tool = make_tool()
    tool["inputSchema"] = {
        "type": "object",
        "additionalProperties": False,
        "properties": {
            "value": {
                "description": "Either a name or a number identifying the record.",
                "anyOf": [
                    {"type": "string", "description": "Name of the record."},
                    {"type": "integer", "description": "Numeric record identifier."},
                ],
            }
        },
    }
    report = scan([tool])
    assert "TSL201" not in _only(report)


def test_tsl202_invalid_type(scan):
    report = scan([tool_with_property("query", {"type": "text", "description": "Words to search for."})])
    assert "TSL202" in _only(report)
    message = next(v.message for v in report.violations if v.rule_id == "TSL202")
    assert '"text"' in message


def test_tsl202_invalid_entry_in_type_list(scan):
    report = scan(
        [tool_with_property("value", {"type": ["string", "str"], "description": "Value held as text."})]
    )
    assert "TSL202" in _only(report)


def test_valid_type_list_passes(scan):
    report = scan(
        [
            tool_with_property(
                "value",
                {"type": ["string", "null"], "description": "Value held as text, or null when unknown."},
            )
        ]
    )
    assert report.violations == []


# --------------------------------------------------------------------------- description rules


def test_tsl203_property_description_missing(scan):
    report = scan([tool_with_property("page", {"type": "integer"})])
    assert "TSL203" in _only(report)


def test_tsl204_property_description_vague(scan):
    report = scan([tool_with_property("limit", {"type": "integer", "description": "Max"})])
    assert "TSL204" in _only(report)


def test_tsl205_property_description_placeholder(scan):
    report = scan([tool_with_property("limit", {"type": "integer", "description": "TODO add units"})])
    assert "TSL205" in _only(report)


def test_tsl206_property_description_verbose(scan):
    description = "Maximum number of records to return in the page of results. " * 4
    report = scan(
        [tool_with_property("limit", {"type": "integer", "description": description})],
        max_param_desc_chars=60,
    )
    assert "TSL206" in _only(report)


# --------------------------------------------------------------------------- enum rules


def test_tsl207_enum_duplicate(scan):
    prop = {"type": "string", "description": "Order status filter value.", "enum": ["open", "closed", "open"]}
    report = scan([tool_with_property("status", prop)])
    assert "TSL207" in _only(report)


def test_tsl208_enum_empty(scan):
    prop = {"type": "string", "description": "Order status filter value.", "enum": []}
    report = scan([tool_with_property("status", prop)])
    assert "TSL208" in _only(report)


def test_tsl208_enum_not_a_list(scan):
    prop = {"type": "string", "description": "Order status filter value.", "enum": "open"}
    report = scan([tool_with_property("status", prop)])
    assert "TSL208" in _only(report)


def test_tsl209_enum_type_mismatch(scan):
    prop = {"type": "integer", "description": "Maximum rows returned by the query.", "enum": ["10", "100"]}
    report = scan([tool_with_property("limit", prop)])
    assert "TSL209" in _only(report)


def test_tsl210_enum_large(scan):
    prop = {"type": "string", "description": "Warehouse table to query.", "enum": [f"t{i}" for i in range(6)]}
    report = scan([tool_with_property("table", prop)], max_enum_values=5)
    assert "TSL210" in _only(report)


def test_tsl210_not_triggered_under_limit(scan):
    prop = {"type": "string", "description": "Warehouse table to query.", "enum": [f"t{i}" for i in range(5)]}
    report = scan([tool_with_property("table", prop)], max_enum_values=5)
    assert "TSL210" not in _only(report)


# --------------------------------------------------------------------------- required rules


def test_tsl211_required_unknown(scan):
    report = scan(
        [
            tool_with_property(
                "email",
                {"type": "string", "description": "Customer email address."},
                required=["email", "org_id"],
            )
        ]
    )
    assert "TSL211" in _only(report)
    message = next(v.message for v in report.violations if v.rule_id == "TSL211")
    assert '"org_id"' in message


def test_tsl211_required_not_a_list(scan):
    report = scan(
        [
            tool_with_property(
                "email", {"type": "string", "description": "Customer email address."}, required="email"
            )
        ]
    )
    assert "TSL211" in _only(report)


def test_tsl211_all_unknown_when_no_properties(scan):
    tool = make_tool()
    tool["inputSchema"] = {"type": "object", "additionalProperties": False, "required": ["q"]}
    report = scan([tool])
    assert "TSL211" in _only(report)


def test_tsl212_required_duplicate(scan):
    report = scan(
        [
            tool_with_property(
                "email",
                {"type": "string", "description": "Customer email address."},
                required=["email", "email"],
            )
        ]
    )
    assert "TSL212" in _only(report)


# --------------------------------------------------------------------------- structural rules


def test_tsl213_additional_properties_unset(scan):
    tool = make_tool()
    tool["inputSchema"] = {"type": "object", "properties": {}}
    report = scan([tool])
    assert set(_only(report)) == {"TSL213"}


def test_tsl213_additional_properties_true(scan):
    tool = make_tool()
    tool["inputSchema"] = {"type": "object", "additionalProperties": True, "properties": {}}
    report = scan([tool])
    assert set(_only(report)) == {"TSL213"}


def test_tsl213_additional_properties_schema_is_allowed(scan):
    tool = make_tool()
    tool["inputSchema"] = {
        "type": "object",
        "additionalProperties": {"type": "string"},
        "properties": {},
    }
    report = scan([tool])
    assert "TSL213" not in _only(report)


def _chain(levels: int) -> dict:
    """Nested object layers ending in one string leaf, for depth tests."""

    node: dict = {"type": "string", "description": "Deepest leaf value in the nested filter."}
    for level in range(levels):
        node = {
            "type": "object",
            "description": f"Nested filter layer {level} for the query.",
            "additionalProperties": False,
            "properties": {f"layer_{level}": node},
        }
    return node


def test_tsl214_nesting_depth(scan):
    report = scan([tool_with_property("deep", _chain(3))], max_depth=4)
    depth_violations = [v for v in report.violations if v.rule_id == "TSL214"]
    assert len(depth_violations) == 1
    assert "depth 5" in depth_violations[0].message
    assert depth_violations[0].location.endswith(
        ".properties.deep.properties.layer_2.properties.layer_1.properties.layer_0"
    )


def test_tsl214_not_triggered_within_limit(scan):
    report = scan([tool_with_property("deep", _chain(2))], max_depth=4)
    assert "TSL214" not in _only(report)


def test_tsl215_array_items_missing(scan):
    report = scan(
        [tool_with_property("tags", {"type": "array", "description": "List of tag names to filter by."})]
    )
    assert "TSL215" in _only(report)


def test_tsl215_prefix_items_is_accepted(scan):
    prop = {
        "type": "array",
        "description": "Pair of coordinates as numbers.",
        "prefixItems": [{"type": "number"}, {"type": "number"}],
    }
    report = scan([tool_with_property("point", prop)])
    assert "TSL215" not in _only(report)


def test_tsl216_default_type_mismatch(scan):
    report = scan(
        [
            tool_with_property(
                "limit", {"type": "integer", "description": "Maximum rows returned.", "default": "10"}
            )
        ]
    )
    assert "TSL216" in _only(report)


def test_tsl216_default_matching_type_passes(scan):
    report = scan(
        [
            tool_with_property(
                "limit", {"type": "integer", "description": "Maximum rows returned.", "default": 10}
            )
        ]
    )
    assert report.violations == []


def test_tsl217_property_name_invalid(scan):
    report = scan(
        [tool_with_property("order by", {"type": "string", "description": "Column used to sort the rows."})]
    )
    assert "TSL217" in _only(report)


def test_tsl218_bounds_conflict(scan):
    prop = {"type": "integer", "description": "Maximum rows returned.", "minimum": 100, "maximum": 10}
    report = scan([tool_with_property("limit", prop)])
    assert "TSL218" in _only(report)


def test_tsl218_length_bounds_conflict(scan):
    prop = {"type": "string", "description": "Airport code letters.", "minLength": 5, "maxLength": 3}
    report = scan([tool_with_property("code", prop)])
    assert "TSL218" in _only(report)


def test_tsl219_invalid_pattern(scan):
    prop = {"type": "string", "description": "Date in ISO format.", "pattern": "("}
    report = scan([tool_with_property("date", prop)])
    assert "TSL219" in _only(report)


def test_tsl219_valid_pattern_passes(scan):
    prop = {"type": "string", "description": "Date in ISO format.", "pattern": r"^\d{4}-\d{2}-\d{2}$"}
    report = scan([tool_with_property("date", prop)])
    assert report.violations == []


def test_tsl220_ref_unresolved(scan):
    tool = make_tool()
    tool["inputSchema"] = {
        "type": "object",
        "additionalProperties": False,
        "properties": {"when": {"$ref": "#/$defs/Missing", "description": "Point in time for the event."}},
    }
    report = scan([tool])
    assert "TSL220" in _only(report)


def test_tsl220_ref_resolved_passes(scan):
    tool = make_tool()
    tool["inputSchema"] = {
        "type": "object",
        "additionalProperties": False,
        "$defs": {"Stamp": {"type": "string", "description": "ISO date and time of the event."}},
        "properties": {"when": {"$ref": "#/$defs/Stamp", "description": "Point in time for the event."}},
    }
    report = scan([tool])
    assert "TSL220" not in _only(report)


def test_tsl220_external_ref_is_ignored(scan):
    tool = make_tool()
    tool["inputSchema"] = {
        "type": "object",
        "additionalProperties": False,
        "properties": {
            "when": {"$ref": "https://example.com/schema.json", "description": "Point in time for the event."}
        },
    }
    report = scan([tool])
    assert "TSL220" not in _only(report)


def test_tsl221_empty_schema(scan):
    report = scan([tool_with_property("options", {})])
    assert "TSL221" in _only(report)


# --------------------------------------------------------------------------- cross-cutting


def test_ignore_removes_rules(scan):
    report = scan([make_tool(description="Runs stuff.")], ignore=("TSL104", "TSL107"))
    assert "TSL104" not in _only(report)
    assert "TSL107" not in _only(report)


def test_violations_sorted_by_severity_within_tool(scan):
    tool = tool_with_property(
        "limit", {"type": "integer", "description": "Max", "default": "ten", "minimum": 5, "maximum": 1}
    )
    report = scan([tool])
    severities = [SEVERITY_ORDER[v.rule.severity] for v in report.violations]
    assert severities == sorted(severities, reverse=True)
    # low severity findings exist at the end
    assert report.violations[-1].rule.severity == "low"


def test_violations_keep_tool_order_across_tools(scan):
    tools = [
        make_tool(name="first", description="Runs stuff."),
        make_tool(name="second", description="Does stuff."),
    ]
    report = scan(tools)
    assert [t.name for t in report.tools] == ["first", "second"]
    assert {v.tool_index for v in report.violations} == {0, 1}
    assert [v.tool for v in report.violations][0] == "first"


def test_fail_on_thresholds_control_exit_code(scan):
    tools = [make_tool(description="Returns the available deployment regions with their latency tier.")]
    report_low = scan(tools, fail_on="low")
    report_high = scan(tools, fail_on="high")
    assert report_low.status == "fail" and report_low.exit_code == 1
    assert report_high.status == "pass" and report_high.exit_code == 0


def test_fail_on_medium_catches_medium(scan):
    report = scan([tool_with_property("page", {"type": "integer"})], fail_on="medium")
    assert report.exit_code == 1


def test_token_stats_are_reported(scan):
    report = scan(
        [make_tool(description="Use when the user needs the record. " * 6)], max_tool_desc_chars=100
    )
    assert report.token_stats["total"] > 0
    assert report.token_stats["over_budget"] > 0


def test_estimate_tokens_rounds_up():
    assert estimate_tokens(0) == 0
    assert estimate_tokens(1) == 1
    assert estimate_tokens(4) == 1
    assert estimate_tokens(5) == 2


def test_vague_reason_handles_korean_text():
    assert vague_reason("날씨 조회") is not None
    assert vague_reason("도시 이름으로 현재 날씨를 조회합니다") is None


def test_report_locations_are_json_paths(scan):
    report = scan([tool_with_property("limit", {"type": "integer", "description": "Max"})])
    location = next(v.location for v in report.violations if v.rule_id == "TSL204")
    assert location == "tools[0].inputSchema.properties.limit.description"


def test_rule_catalog_severity_matches_violation(scan):
    report = scan([make_tool(description="Runs stuff.")])
    for violation in report.violations:
        assert violation.rule.severity == RULES_BY_ID[violation.rule_id].severity
        assert violation.rule.id == violation.rule_id


def test_scan_directory_of_examples(repo_root: Path):
    report = analyze(str(repo_root / "examples"))
    active = [f for f in report.files if not f.skipped]
    skipped = [f for f in report.files if f.skipped]
    assert [Path(f.path).name for f in active] == ["clean_tools.json", "vulnerable_tools.json"]
    assert [Path(f.path).name for f in skipped] == ["report.json"]
    assert len(report.tools) == 11
    assert report.exit_code == 1


def test_analyze_accepts_jsonl_path(tmp_path: Path):
    path = tmp_path / "tools.jsonl"
    path.write_text(json.dumps(make_tool(name="from_jsonl")) + "\n", encoding="utf-8")
    report = analyze(str(path))
    assert report.tools[0].name == "from_jsonl"
    assert report.exit_code == 0


def test_config_object_can_be_reused(tmp_path: Path):
    config = LintConfig(max_depth=3)
    target = tmp_path / "t.json"
    target.write_text(json.dumps({"tools": [make_tool()]}), encoding="utf-8")
    first = scan_tools(tmp_path, [make_tool()])
    second = analyze(str(tmp_path / "tools.json"), config)
    assert first.exit_code == second.exit_code == 0
    assert target.exists()
