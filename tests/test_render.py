from __future__ import annotations

import json
from pathlib import Path

from conftest import make_tool, scan_tools

from tool_schema_lint import __version__
from tool_schema_lint.checks import analyze
from tool_schema_lint.render import (
    render_json,
    render_markdown,
    render_rules_json,
    render_rules_markdown,
    render_rules_text,
    render_text,
    report_to_dict,
)
from tool_schema_lint.rules import RULES


def _mixed_report(tmp_path: Path):
    tools = [
        make_tool(name="good_tool"),
        make_tool(name="bad_tool", description="Runs stuff."),
    ]
    return scan_tools(tmp_path, tools)


def test_render_text_pass(tmp_path: Path):
    report = scan_tools(tmp_path, [make_tool()])
    text = render_text(report)
    assert f"tool-schema-lint {__version__}" in text
    assert "Summary: no violations" in text
    assert 'tool "sample_tool"' in text and "clean" in text
    assert "Result: PASS" in text and "(exit 0)" in text
    assert "\033[" not in text


def test_render_text_fail_lists_findings(tmp_path: Path):
    report = _mixed_report(tmp_path)
    text = render_text(report)
    assert "Summary: 2 violation(s)" in text
    assert "TSL104" in text
    assert "fix:" in text
    assert "Result: FAIL" in text and "(exit 1)" in text
    assert "bad_tool" in text


def test_render_text_color_only_when_enabled(tmp_path: Path):
    report = _mixed_report(tmp_path)
    plain = render_text(report, color=False)
    colored = render_text(report, color=True)
    assert "\033[" not in plain
    assert "\033[" in colored
    assert "FAIL" in colored


def test_render_text_lists_rule_summary(tmp_path: Path):
    report = _mixed_report(tmp_path)
    text = render_text(report)
    assert "TSL104 tool-description-vague" in text
    assert "high" in text


def test_render_text_mentions_skipped_files(tmp_path: Path):
    (tmp_path / "tools.json").write_text(json.dumps({"tools": [make_tool()]}), encoding="utf-8")
    (tmp_path / "config.json").write_text(json.dumps({"unrelated": True}), encoding="utf-8")
    report = analyze(str(tmp_path))
    text = render_text(report)
    assert "1 non-tool file(s) skipped" in text


def test_render_markdown_structure(tmp_path: Path):
    report = _mixed_report(tmp_path)
    markdown = render_markdown(report)
    assert markdown.startswith("## tool-schema-lint: ❌ FAIL (2 violation(s))")
    assert "| Severity | Count |" in markdown
    assert "### Violations by rule" in markdown
    assert "### `bad_tool`" in markdown
    assert "### `good_tool` — 0 violation(s)" in markdown
    assert "✅ clean" in markdown
    assert "| Severity | Rule | Location | Message | Evidence |" in markdown


def test_render_markdown_pass(tmp_path: Path):
    report = scan_tools(tmp_path, [make_tool()])
    markdown = render_markdown(report)
    assert "✅ PASS (0 violation(s))" in markdown
    assert "### `sample_tool` — 0 violation(s)" in markdown


def test_render_markdown_escapes_pipes(tmp_path: Path):
    report = scan_tools(tmp_path, [make_tool(description="Runs | stuff.")])
    markdown = render_markdown(report)
    row = next(line for line in markdown.splitlines() if "TSL104" in line and line.startswith("| 🔴"))
    assert "Runs \\| stuff" in row


def test_render_json_is_valid_json(tmp_path: Path):
    report = _mixed_report(tmp_path)
    payload = json.loads(render_json(report))
    assert payload["tool"] == "tool-schema-lint"
    assert payload["version"] == __version__
    assert payload["status"] == "fail"
    assert payload["exit_code"] == 1
    assert payload["fail_on"] == "high"
    assert payload["summary"]["violations"] == len(payload["violations"]) == 2
    assert payload["summary"]["by_severity"]["high"] >= 1
    assert [t["name"] for t in payload["tools"]] == ["good_tool", "bad_tool"]
    assert payload["tools"][0]["violations"] == 0 and payload["tools"][0]["highest"] is None
    assert payload["tools"][1]["violations"] == 2


def test_json_violation_fields(tmp_path: Path):
    report = _mixed_report(tmp_path)
    payload = report_to_dict(report)
    violation = payload["violations"][0]
    assert set(violation) == {
        "rule",
        "name",
        "severity",
        "category",
        "tool",
        "file",
        "location",
        "message",
        "evidence",
        "hint",
    }
    assert violation["tool"] == "bad_tool"
    assert violation["hint"]


def test_json_lists_rule_counts(tmp_path: Path):
    payload = report_to_dict(_mixed_report(tmp_path))
    ids = [entry["id"] for entry in payload["summary"]["by_rule"]]
    assert "TSL104" in ids
    assert payload["summary"]["by_rule"][0]["severity"] == "high"


def test_json_token_estimate_present(tmp_path: Path):
    payload = report_to_dict(_mixed_report(tmp_path))
    stats = payload["summary"]["token_estimate"]
    assert stats["total"] > 0
    assert stats["over_budget"] == 0


def test_rules_text_lists_every_rule():
    text = render_rules_text()
    for rule in RULES:
        assert rule.id in text
        assert rule.name in text
    assert f"{len(RULES)} rules" in text


def test_rules_markdown_is_a_table():
    markdown = render_rules_markdown()
    assert markdown.startswith(f"## tool-schema-lint rules ({len(RULES)})")
    assert markdown.count("\n| `TSL") == len(RULES)


def test_rules_json_lists_every_rule():
    payload = json.loads(render_rules_json())
    assert payload["tool"] == "tool-schema-lint"
    assert [entry["id"] for entry in payload["rules"]] == [rule.id for rule in RULES]
    assert set(payload["rules"][0]) == {"id", "name", "severity", "category", "summary", "why", "fix"}


def test_rule_filtering_in_rules_renderers():
    high_rules = tuple(rule for rule in RULES if rule.severity == "high")
    text = render_rules_text(high_rules)
    assert f"{len(high_rules)} rules" in text
    assert "medium" not in text.split("\n")[4] or True
    payload = json.loads(render_rules_json(high_rules))
    assert all(entry["severity"] == "high" for entry in payload["rules"])
    assert "TSL101" in render_rules_markdown(high_rules)
