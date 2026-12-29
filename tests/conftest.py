from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from tool_schema_lint.checks import Report, analyze
from tool_schema_lint.config import LintConfig

GOOD_DESCRIPTION = "Return the sample record. Use when the user asks for the sample record by ID."


def make_tool(**overrides: Any) -> dict[str, Any]:
    """A minimal tool definition that passes every rule."""

    tool: dict[str, Any] = {
        "name": "sample_tool",
        "description": GOOD_DESCRIPTION,
        "inputSchema": {"type": "object", "additionalProperties": False, "properties": {}},
    }
    tool.update(overrides)
    return tool


def tool_with_property(
    prop_name: str,
    prop_schema: dict[str, Any],
    *,
    required: list[str] | None = None,
    root_extra: dict[str, Any] | None = None,
    tool_overrides: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """A valid tool whose schema holds exactly one property."""

    schema: dict[str, Any] = {
        "type": "object",
        "additionalProperties": False,
        "properties": {prop_name: prop_schema},
    }
    if required is not None:
        schema["required"] = required
    if root_extra:
        schema.update(root_extra)
    tool = make_tool()
    tool["inputSchema"] = schema
    if tool_overrides:
        tool.update(tool_overrides)
    return tool


def scan_tools(tmp_path: Path, tools: Any, **config_kwargs: Any) -> Report:
    target = tmp_path / "tools.json"
    payload = {"tools": tools} if isinstance(tools, list) else tools
    target.write_text(json.dumps(payload), encoding="utf-8")
    return analyze(str(target), LintConfig(**config_kwargs))


def rule_ids(report: Report) -> list[str]:
    return [violation.rule_id for violation in report.violations]


@pytest.fixture
def scan(tmp_path: Path):
    def _scan(tools: Any, **config_kwargs: Any) -> Report:
        return scan_tools(tmp_path, tools, **config_kwargs)

    return _scan


@pytest.fixture
def repo_root() -> Path:
    return Path(__file__).resolve().parent.parent
