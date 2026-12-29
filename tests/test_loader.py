from __future__ import annotations

import json
from pathlib import Path

import pytest

from tool_schema_lint.loader import LintInputError, load_target


def _write(tmp_path: Path, name: str, payload) -> Path:
    path = tmp_path / name
    path.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(payload, str):
        path.write_text(payload, encoding="utf-8")
    else:
        path.write_text(json.dumps(payload), encoding="utf-8")
    return path


def test_loads_mcp_container(tmp_path: Path):
    path = _write(
        tmp_path,
        "mcp.json",
        {
            "tools": [
                {"name": "a", "description": "First tool. Use when A.", "inputSchema": {"type": "object"}},
                {"name": "b", "description": "Second tool. Use when B.", "inputSchema": {"type": "object"}},
            ]
        },
    )
    result = load_target(str(path))
    assert [t.name for t in result.tools] == ["a", "b"]
    assert [t.pointer for t in result.tools] == ["tools[0]", "tools[1]"]
    assert [t.dialect for t in result.tools] == ["mcp", "mcp"]
    assert result.files[0].dialect == "mcp"
    assert result.files[0].tools == 2


def test_loads_openai_list(tmp_path: Path):
    path = _write(
        tmp_path,
        "openai.json",
        [
            {
                "type": "function",
                "function": {
                    "name": "get_weather",
                    "description": "Get weather. Use when asked.",
                    "parameters": {"type": "object", "properties": {}},
                },
            }
        ],
    )
    result = load_target(str(path))
    tool = result.tools[0]
    assert tool.name == "get_weather"
    assert tool.pointer == "[0].function"
    assert tool.dialect == "openai"
    assert tool.schema_key == "parameters"
    assert tool.schema == {"type": "object", "properties": {}}


def test_loads_openai_chat_container(tmp_path: Path):
    path = _write(
        tmp_path,
        "chat.json",
        {
            "model": "gpt-x",
            "tools": [
                {
                    "type": "function",
                    "function": {
                        "name": "ping",
                        "description": "Ping the service. Use when checking health.",
                    },
                }
            ],
        },
    )
    result = load_target(str(path))
    assert len(result.tools) == 1
    assert result.tools[0].pointer == "tools[0].function"
    assert result.tools[0].schema_state == "missing"


def test_loads_anthropic_single_tool(tmp_path: Path):
    path = _write(
        tmp_path,
        "anthropic.json",
        {
            "name": "lookup",
            "description": "Look up a record. Use when the user gives an ID.",
            "input_schema": {"type": "object", "properties": {}},
        },
    )
    result = load_target(str(path))
    tool = result.tools[0]
    assert tool.dialect == "anthropic"
    assert tool.schema_key == "input_schema"
    assert tool.pointer == ""
    assert result.files[0].dialect == "anthropic"


def test_loads_flat_tool_with_parameters(tmp_path: Path):
    path = _write(
        tmp_path,
        "flat.json",
        {
            "name": "search",
            "description": "Search documents. Use when the user asks a question.",
            "parameters": {"type": "object", "properties": {}},
        },
    )
    result = load_target(str(path))
    tool = result.tools[0]
    assert tool.dialect == "flat"
    assert tool.schema_key == "parameters"


def test_loads_responses_style_tool(tmp_path: Path):
    path = _write(
        tmp_path,
        "responses.json",
        {
            "type": "function",
            "name": "calc",
            "description": "Calculate. Use when asked.",
            "parameters": {"type": "object"},
        },
    )
    result = load_target(str(path))
    assert result.tools[0].dialect == "openai"
    assert result.tools[0].name == "calc"


def test_loads_name_to_body_mapping(tmp_path: Path):
    path = _write(
        tmp_path,
        "map.json",
        {
            "get_weather": {"description": "Get weather. Use when asked.", "inputSchema": {"type": "object"}},
            "get_time": {"description": "Get time. Use when asked.", "inputSchema": {"type": "object"}},
        },
    )
    result = load_target(str(path))
    assert [t.name for t in result.tools] == ["get_weather", "get_time"]
    assert [t.pointer for t in result.tools] == ["get_weather", "get_time"]
    assert result.files[0].dialect == "map"


def test_loads_jsonl(tmp_path: Path):
    lines = [
        json.dumps(
            {"name": "first", "description": "First tool. Use when A.", "inputSchema": {"type": "object"}}
        ),
        "",
        json.dumps(
            {
                "type": "function",
                "function": {
                    "name": "second",
                    "description": "Second tool. Use when B.",
                    "parameters": {"type": "object"},
                },
            }
        ),
    ]
    path = _write(tmp_path, "tools.jsonl", "\n".join(lines) + "\n")
    result = load_target(str(path))
    assert [t.name for t in result.tools] == ["first", "second"]
    assert [t.pointer for t in result.tools] == ["line 1", "line 3.function"]
    assert result.files[0].dialect == "mixed:mcp+openai"


def test_jsonl_skips_lines_that_are_not_tools(tmp_path: Path):
    lines = [
        json.dumps({"event": "heartbeat"}),
        json.dumps(
            {"name": "first", "description": "First tool. Use when A.", "inputSchema": {"type": "object"}}
        ),
    ]
    path = _write(tmp_path, "mixed.jsonl", "\n".join(lines))
    result = load_target(str(path))
    assert [t.name for t in result.tools] == ["first"]


def test_jsonl_with_no_tools_is_an_error(tmp_path: Path):
    path = _write(tmp_path, "logs.jsonl", '{"event": "start"}\n{"event": "stop"}\n')
    with pytest.raises(LintInputError, match="no tool definitions found"):
        load_target(str(path))


def test_jsonl_invalid_line_reports_line_number(tmp_path: Path):
    path = _write(tmp_path, "broken.jsonl", '{"name": "ok", "inputSchema": {"type": "object"}}\n{not json}\n')
    with pytest.raises(LintInputError, match="line 2"):
        load_target(str(path))


def test_utf8_bom_is_tolerated(tmp_path: Path):
    path = tmp_path / "bom.json"
    payload = json.dumps(
        {"name": "bom", "description": "Tool with BOM. Use when testing.", "inputSchema": {"type": "object"}}
    )
    path.write_text(payload, encoding="utf-8-sig")
    result = load_target(str(path))
    assert result.tools[0].name == "bom"


def test_directory_scan_collects_json_and_jsonl(tmp_path: Path):
    _write(
        tmp_path,
        "a/tools.json",
        {"tools": [{"name": "a", "description": "Tool A. Use when A.", "inputSchema": {"type": "object"}}]},
    )
    _write(
        tmp_path,
        "b/tools.jsonl",
        json.dumps({"name": "b", "description": "Tool B. Use when B.", "inputSchema": {"type": "object"}})
        + "\n",
    )
    _write(tmp_path, "b/config.json", {"unrelated": True})
    _write(tmp_path, "b/notes.md", "# not json")
    result = load_target(str(tmp_path))
    assert [t.name for t in result.tools] == ["a", "b"]
    skipped = [f for f in result.files if f.skipped]
    assert [Path(f.path).name for f in skipped] == ["config.json"]
    assert len(result.files) == 3


def test_directory_scan_skips_vendored_and_hidden_dirs(tmp_path: Path):
    _write(
        tmp_path,
        "tools.json",
        {
            "tools": [
                {
                    "name": "kept",
                    "description": "Kept tool. Use when kept.",
                    "inputSchema": {"type": "object"},
                }
            ]
        },
    )
    _write(
        tmp_path,
        "node_modules/pkg/tools.json",
        {"tools": [{"name": "vendored", "inputSchema": {"type": "object"}}]},
    )
    _write(tmp_path, ".hidden/tools.json", {"tools": [{"name": "hidden", "inputSchema": {"type": "object"}}]})
    _write(
        tmp_path, "__pycache__/tools.json", {"tools": [{"name": "cached", "inputSchema": {"type": "object"}}]}
    )
    result = load_target(str(tmp_path))
    assert [t.name for t in result.tools] == ["kept"]


def test_directory_scan_raises_on_malformed_json(tmp_path: Path):
    _write(
        tmp_path,
        "good.json",
        {
            "tools": [
                {"name": "ok", "description": "Ok tool. Use when ok.", "inputSchema": {"type": "object"}}
            ]
        },
    )
    _write(tmp_path, "bad.json", '{"tools": [')
    with pytest.raises(LintInputError, match="bad.json: invalid JSON"):
        load_target(str(tmp_path))


def test_directory_without_tool_files_is_an_error(tmp_path: Path):
    _write(tmp_path, "readme.md", "no json here")
    with pytest.raises(LintInputError, match="no .json"):
        load_target(str(tmp_path))


def test_directory_with_only_non_tool_json_is_an_error(tmp_path: Path):
    _write(tmp_path, "package.json", {"name": "pkg", "version": "1.0.0"})
    with pytest.raises(LintInputError, match="no tool definitions found under"):
        load_target(str(tmp_path))


def test_missing_path_is_an_error(tmp_path: Path):
    with pytest.raises(LintInputError, match="path not found"):
        load_target(str(tmp_path / "nope.json"))


def test_malformed_json_reports_position(tmp_path: Path):
    path = _write(tmp_path, "broken.json", '{\n  "tools": [\n    {"name": }\n  ]\n}\n')
    with pytest.raises(LintInputError, match=r"broken\.json: invalid JSON at line 3, column 14"):
        load_target(str(path))


def test_non_tool_json_file_is_an_error(tmp_path: Path):
    path = _write(tmp_path, "package.json", {"name": "pkg", "dependencies": {}})
    with pytest.raises(LintInputError, match="no tool definitions found"):
        load_target(str(path))


def test_schema_state_missing_and_not_object(tmp_path: Path):
    path = _write(
        tmp_path,
        "states.json",
        {
            "tools": [
                {"name": "no_schema", "description": "No schema tool. Use when testing."},
                {
                    "name": "bad_schema",
                    "description": "Bad schema tool. Use when testing.",
                    "inputSchema": "not-an-object",
                },
            ]
        },
    )
    result = load_target(str(path))
    assert result.tools[0].schema_state == "missing"
    assert result.tools[0].schema is None
    assert result.tools[1].schema_state == "not-object"
    assert result.tools[1].schema is None


def test_bare_name_only_dict_is_not_a_tool(tmp_path: Path):
    path = _write(tmp_path, "tools.json", {"tools": [{"name": "only_a_name"}]})
    with pytest.raises(LintInputError, match="no tool definitions found"):
        load_target(str(path))


def test_previous_lint_report_is_not_a_tool_file(tmp_path: Path):
    report = {
        "tool": "tool-schema-lint",
        "version": "0.1.0",
        "status": "fail",
        "summary": {"tools": 1},
        "tools": [{"name": "lookup", "pointer": "tools[0]", "violations": 3}],
        "violations": [{"rule": "TSL104"}],
    }
    path = _write(tmp_path, "report.json", report)
    with pytest.raises(LintInputError, match="no tool definitions found"):
        load_target(str(path))


def test_mixed_dialects_are_reported(tmp_path: Path):
    path = _write(
        tmp_path,
        "mixed.json",
        {
            "tools": [
                {
                    "name": "mcp_tool",
                    "description": "MCP tool. Use when A.",
                    "inputSchema": {"type": "object"},
                },
                {
                    "type": "function",
                    "function": {
                        "name": "openai_tool",
                        "description": "OpenAI tool. Use when B.",
                        "parameters": {"type": "object"},
                    },
                },
            ]
        },
    )
    result = load_target(str(path))
    assert [t.dialect for t in result.tools] == ["mcp", "openai"]
    assert result.files[0].dialect == "mixed:mcp+openai"
