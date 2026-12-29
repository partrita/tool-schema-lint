"""Load tool definitions from JSON / JSONL files in any common dialect.

Supported shapes
----------------
* MCP container:       ``{"tools": [{"name", "description", "inputSchema"}]}``
* OpenAI chat tools:   ``[{"type": "function", "function": {"name", "description", "parameters"}}]``
* OpenAI Responses:    ``{"type": "function", "name", "description", "parameters"}``
* Anthropic:           ``{"name", "description", "input_schema"}``
* Generic tool:        ``{"name", "description", "parameters"}``
* Name -> body map:    ``{"get_weather": {"description", "inputSchema"}}``
* JSONL / NDJSON:      one tool (or one container item) per line
"""

from __future__ import annotations

import json
import os
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

TOOL_FILE_SUFFIXES = (".json", ".jsonl", ".ndjson")
SKIP_DIRS = {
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
}
SCHEMA_KEYS = ("inputSchema", "input_schema", "parameters")
BODY_KEYS = ("description", "inputSchema", "input_schema", "parameters")
RESERVED_MAP_KEYS = frozenset(
    {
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
    }
)


class LintInputError(Exception):
    """Unreadable, malformed or non-tool input. The CLI maps this to exit code 2."""


@dataclass
class Tool:
    name: str
    description: str
    schema: dict[str, Any] | None
    schema_state: str  # "ok" | "missing" | "not-object"
    source: str
    pointer: str
    dialect: str
    schema_key: str | None
    raw: dict[str, Any]


@dataclass
class FileInfo:
    path: str
    dialect: str
    tools: int
    skipped: bool = False
    note: str = ""


@dataclass
class LoadResult:
    tools: list[Tool] = field(default_factory=list)
    files: list[FileInfo] = field(default_factory=list)


def load_target(target: str) -> LoadResult:
    """Load tools from a single file or a directory tree."""

    path = Path(target)
    if not path.exists():
        raise LintInputError(f"path not found: {target}")

    if path.is_dir():
        files = discover_files(path)
        if not files:
            raise LintInputError(f"no .json, .jsonl or .ndjson tool files found under {target}")
        result = LoadResult()
        for file_path in files:
            display = str(file_path)
            tools, dialect = _load_file(file_path, display)
            if not tools:
                result.files.append(
                    FileInfo(
                        path=display,
                        dialect="skipped",
                        tools=0,
                        skipped=True,
                        note="not a tool definition file",
                    )
                )
                continue
            result.tools.extend(tools)
            result.files.append(FileInfo(path=display, dialect=dialect, tools=len(tools)))
        if not result.tools:
            raise LintInputError(
                f"no tool definitions found under {target} — expected MCP, OpenAI, Anthropic or generic tool JSON"
            )
        return result

    tools, dialect = _load_file(path, target)
    if not tools:
        raise LintInputError(
            f'no tool definitions found in {target} — expected MCP {{"tools": [...]}}, '
            'OpenAI [{"type": "function", "function": {...}}], Anthropic {"name", "input_schema"} or JSONL of tools'
        )
    return LoadResult(tools=tools, files=[FileInfo(path=target, dialect=dialect, tools=len(tools))])


def discover_files(root: Path) -> list[Path]:
    """Recursively list candidate tool files, skipping vendored and hidden directories."""

    found: list[Path] = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(name for name in dirnames if name not in SKIP_DIRS and not name.startswith("."))
        for name in sorted(filenames):
            if name.lower().endswith(TOOL_FILE_SUFFIXES):
                found.append(Path(dirpath) / name)
    return found


def _load_file(path: Path, display: str) -> tuple[list[Tool], str]:
    try:
        text = path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError as exc:
        raise LintInputError(f"{display}: not valid UTF-8 ({exc})") from exc
    except OSError as exc:
        raise LintInputError(f"{display}: cannot read file ({exc})") from exc

    if path.suffix.lower() in (".jsonl", ".ndjson"):
        return _load_jsonl(text, display)

    try:
        data = json.loads(text)
    except json.JSONDecodeError as exc:
        raise LintInputError(
            f"{display}: invalid JSON at line {exc.lineno}, column {exc.colno}: {exc.msg}"
        ) from exc
    return _extract(data, display)


def _load_jsonl(text: str, display: str) -> tuple[list[Tool], str]:
    tools: list[Tool] = []
    dialects: list[str] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        stripped = line.strip()
        if not stripped:
            continue
        try:
            item = json.loads(stripped)
        except json.JSONDecodeError as exc:
            raise LintInputError(f"{display}: invalid JSON on line {lineno}: {exc.msg}") from exc
        pointer = f"line {lineno}"
        tool = _tool_from_item(item, display, pointer)
        if tool is None and isinstance(item, dict):
            for key in ("tools", "functions"):
                seq = item.get(key)
                if isinstance(seq, list):
                    nested, _ = _tools_from_sequence(seq, display, f"{pointer}.{key}")
                    tools.extend(nested)
                    dialects.extend(t.dialect for t in nested)
        elif tool is not None:
            tools.append(tool)
            dialects.append(tool.dialect)
    return tools, _combine_dialects(dialects)


def _extract(data: Any, display: str) -> tuple[list[Tool], str]:
    if isinstance(data, list):
        return _tools_from_sequence(data, display, None)
    if isinstance(data, dict):
        for key in ("tools", "functions"):
            seq = data.get(key)
            if isinstance(seq, list):
                tools, dialect = _tools_from_sequence(seq, display, key)
                if tools:
                    return tools, dialect
        single = _tool_from_item(data, display, "")
        if single is not None:
            return [single], single.dialect
        mapping = _tools_from_mapping(data, display)
        if mapping:
            return mapping, "map"
    return [], "unknown"


def _tools_from_sequence(seq: list[Any], display: str, container_key: str | None) -> tuple[list[Tool], str]:
    tools: list[Tool] = []
    dialects: list[str] = []
    for index, item in enumerate(seq):
        prefix = f"{container_key}[{index}]" if container_key else f"[{index}]"
        tool = _tool_from_item(item, display, prefix)
        if tool is None:
            continue
        tools.append(tool)
        dialects.append(tool.dialect)
    return tools, _combine_dialects(dialects)


def _tools_from_mapping(data: dict[str, Any], display: str) -> list[Tool]:
    if not data or any(key in RESERVED_MAP_KEYS for key in data):
        return []
    for body in data.values():
        if not isinstance(body, dict) or not any(key in body for key in BODY_KEYS):
            return []
    return [
        _build_tool(body, name=name, pointer=str(name), dialect="map", source=display)
        for name, body in data.items()
    ]


def _tool_from_item(item: Any, display: str, pointer: str) -> Tool | None:
    """Build a Tool from one raw item.

    A dict only counts as a tool when it points at content: a schema key
    (``inputSchema`` / ``input_schema`` / ``parameters``), a ``description`` next
    to a ``name``, or an OpenAI ``function`` wrapper. Plain data such as
    ``package.json`` or a previous lint report (``{"name": ..., "violations": ...}``)
    therefore never gets mistaken for a tool definition.
    """

    if not isinstance(item, dict):
        return None
    function = item.get("function")
    if isinstance(function, dict):
        if "name" in function or "description" in function or any(key in function for key in SCHEMA_KEYS):
            child = f"{pointer}.function" if pointer else "function"
            return _build_tool(
                function, name=function.get("name"), pointer=child, dialect="openai", source=display
            )
        return None
    has_schema = any(key in item for key in SCHEMA_KEYS)
    has_named_description = "name" in item and "description" in item
    if has_schema or has_named_description:
        if "inputSchema" in item:
            dialect = "mcp"
        elif "input_schema" in item:
            dialect = "anthropic"
        elif item.get("type") == "function":
            dialect = "openai"
        else:
            dialect = "flat"
        return _build_tool(item, name=item.get("name"), pointer=pointer, dialect=dialect, source=display)
    return None


def _build_tool(obj: dict[str, Any], *, name: Any, pointer: str, dialect: str, source: str) -> Tool:
    schema_key = next((key for key in SCHEMA_KEYS if key in obj), None)
    raw_schema = obj.get(schema_key) if schema_key is not None else None
    if schema_key is None:
        schema: dict[str, Any] | None = None
        schema_state = "missing"
    elif isinstance(raw_schema, dict):
        schema = raw_schema
        schema_state = "ok"
    else:
        schema = None
        schema_state = "not-object"

    description = obj.get("description")
    description_text = description.strip() if isinstance(description, str) else ""
    return Tool(
        name=name.strip() if isinstance(name, str) else "",
        description=description_text,
        schema=schema,
        schema_state=schema_state,
        source=source,
        pointer=pointer,
        dialect=dialect,
        schema_key=schema_key,
        raw=obj,
    )


def _combine_dialects(dialects: list[str]) -> str:
    unique: list[str] = []
    for dialect in dialects:
        if dialect not in unique:
            unique.append(dialect)
    if not unique:
        return "unknown"
    if len(unique) == 1:
        return unique[0]
    return "mixed:" + "+".join(unique)
