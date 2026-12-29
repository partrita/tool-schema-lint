from __future__ import annotations

import json
from pathlib import Path

import pytest
from conftest import make_tool

from tool_schema_lint import __version__
from tool_schema_lint.cli import main


def _write_tools(path: Path, tools) -> Path:
    path.write_text(json.dumps({"tools": tools}), encoding="utf-8")
    return path


def test_version_command(capsys):
    assert main(["version"]) == 0
    assert capsys.readouterr().out.strip() == f"tool-schema-lint {__version__}"


def test_version_flag(capsys):
    with pytest.raises(SystemExit) as excinfo:
        main(["--version"])
    assert excinfo.value.code == 0
    assert f"tool-schema-lint {__version__}" in capsys.readouterr().out


def test_no_subcommand_is_a_usage_error(capsys):
    with pytest.raises(SystemExit) as excinfo:
        main([])
    assert excinfo.value.code == 2


def test_scan_clean_file_exits_0(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool()])
    code = main(["scan", str(target), "--no-color"])
    captured = capsys.readouterr()
    assert code == 0
    assert "Result: PASS" in captured.out


def test_scan_violation_exits_1(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool(description="Runs stuff.")])
    code = main(["scan", str(target), "--no-color"])
    captured = capsys.readouterr()
    assert code == 1
    assert "TSL104" in captured.out
    assert "Result: FAIL" in captured.out


def test_fail_on_low_medium_high(tmp_path: Path, capsys):
    low_only = _write_tools(
        tmp_path / "low.json",
        [make_tool(description="Returns the available deployment regions with their latency tier.")],
    )
    assert main(["scan", str(low_only), "--fail-on", "low", "--quiet"]) == 1
    assert main(["scan", str(low_only), "--fail-on", "medium", "--quiet"]) == 0
    assert main(["scan", str(low_only), "--fail-on", "high", "--quiet"]) == 0

    medium = _write_tools(tmp_path / "medium.json", [make_tool(name="bad.name")])
    assert main(["scan", str(medium), "--fail-on", "medium", "--quiet"]) == 1
    assert main(["scan", str(medium), "--fail-on", "high", "--quiet"]) == 0
    capsys.readouterr()


def test_scan_missing_file_exits_2(tmp_path: Path, capsys):
    code = main(["scan", str(tmp_path / "missing.json")])
    captured = capsys.readouterr()
    assert code == 2
    assert "tool-schema-lint: error:" in captured.err
    assert "path not found" in captured.err
    assert captured.out == ""


def test_scan_malformed_json_exits_2(tmp_path: Path, capsys):
    target = tmp_path / "broken.json"
    target.write_text('{"tools": [}', encoding="utf-8")
    code = main(["scan", str(target)])
    captured = capsys.readouterr()
    assert code == 2
    assert "invalid JSON" in captured.err


def test_scan_non_tool_file_exits_2(tmp_path: Path, capsys):
    target = tmp_path / "package.json"
    target.write_text(json.dumps({"name": "pkg", "version": "1.0.0"}), encoding="utf-8")
    code = main(["scan", str(target)])
    assert code == 2
    assert "no tool definitions found" in capsys.readouterr().err


def test_scan_directory(tmp_path: Path, capsys):
    sub = tmp_path / "defs"
    sub.mkdir()
    _write_tools(sub / "a.json", [make_tool(name="first")])
    _write_tools(sub / "b.json", [make_tool(name="second", description="Runs stuff.")])
    code = main(["scan", str(sub), "--no-color"])
    out = capsys.readouterr().out
    assert code == 1
    assert "2 tool(s)" in out
    assert "first" in out and "second" in out


def test_scan_examples_from_repo_root(repo_root: Path, capsys):
    target = repo_root / "examples" / "vulnerable_tools.json"
    assert main(["scan", str(target), "--quiet"]) == 1
    assert (
        main(["scan", str(repo_root / "examples" / "clean_tools.json"), "--quiet", "--fail-on", "low"]) == 0
    )
    capsys.readouterr()


def test_output_file_gets_plain_report(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool(description="Runs stuff.")])
    out_file = tmp_path / "report.txt"
    code = main(["scan", str(target), "--output", str(out_file)])
    captured = capsys.readouterr()
    assert code == 1
    content = out_file.read_text(encoding="utf-8")
    assert "TSL104" in content
    assert "\033[" not in content
    assert "Result: FAIL" in content
    assert content == captured.out


def test_quiet_suppresses_stdout(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool(description="Runs stuff.")])
    code = main(["scan", str(target), "--quiet"])
    captured = capsys.readouterr()
    assert code == 1
    assert captured.out == ""


def test_quiet_with_output_still_writes_file(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool(description="Runs stuff.")])
    out_file = tmp_path / "out.md"
    code = main(["scan", str(target), "--quiet", "--format", "markdown", "--output", str(out_file)])
    assert code == 1
    assert capsys.readouterr().out == ""
    assert out_file.read_text(encoding="utf-8").startswith("## tool-schema-lint: ❌ FAIL")


def test_json_format_output(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool(description="Runs stuff.")])
    code = main(["scan", str(target), "--format", "json"])
    payload = json.loads(capsys.readouterr().out)
    assert code == 1
    assert payload["status"] == "fail"
    assert payload["violations"][0]["rule"] == "TSL104"


def test_markdown_format_output(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool(description="Runs stuff.")])
    code = main(["scan", str(target), "--format", "markdown"])
    out = capsys.readouterr().out
    assert code == 1
    assert "## tool-schema-lint: ❌ FAIL" in out


def test_ignore_flag(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool(description="Runs stuff.")])
    code = main(["scan", str(target), "--ignore", "TSL104", "--ignore", "TSL107", "--quiet"])
    assert code == 0
    capsys.readouterr()


def test_ignore_flag_is_case_insensitive(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool(description="Runs stuff.")])
    code = main(["scan", str(target), "--ignore", "tsl104", "--ignore", "tsl107", "--quiet"])
    assert code == 0
    capsys.readouterr()


def test_unknown_ignore_rule_exits_2(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool()])
    code = main(["scan", str(target), "--ignore", "TSL999"])
    captured = capsys.readouterr()
    assert code == 2
    assert "unknown rule id" in captured.err


def test_threshold_flags_are_passed_through(tmp_path: Path, capsys):
    target = _write_tools(
        tmp_path / "tools.json", [make_tool(description="Use when the user needs the record. " * 6)]
    )
    code = main(["scan", str(target), "--max-tool-desc-chars", "100", "--quiet"])
    assert code == 0  # TSL106 is medium, default fail-on high
    assert main(["scan", str(target), "--max-tool-desc-chars", "100", "--fail-on", "medium", "--quiet"]) == 1
    capsys.readouterr()


def test_rules_command_text(capsys):
    assert main(["rules"]) == 0
    out = capsys.readouterr().out
    assert "TSL101" in out
    assert "31 rules" in out


def test_rules_command_json(capsys):
    assert main(["rules", "--format", "json"]) == 0
    payload = json.loads(capsys.readouterr().out)
    assert len(payload["rules"]) == 31


def test_rules_command_markdown_and_severity(capsys):
    assert main(["rules", "--format", "markdown", "--severity", "high"]) == 0
    out = capsys.readouterr().out
    assert out.startswith("## tool-schema-lint rules")
    assert "TSL101" in out
    assert "TSL102" not in out  # medium rule filtered out


def test_rules_output_file(tmp_path: Path, capsys):
    out_file = tmp_path / "rules.md"
    assert main(["rules", "--format", "markdown", "--output", str(out_file)]) == 0
    assert out_file.read_text(encoding="utf-8").startswith("## tool-schema-lint rules")
    capsys.readouterr()


def test_output_to_unwritable_path_exits_2(tmp_path: Path, capsys):
    target = _write_tools(tmp_path / "tools.json", [make_tool()])
    bad = tmp_path / "no-such-dir" / "report.txt"
    code = main(["scan", str(target), "--output", str(bad)])
    captured = capsys.readouterr()
    assert code == 2
    assert "cannot write" in captured.err
