"""The rule checks: walk every tool definition and emit violations."""

from __future__ import annotations

import json
import re
from dataclasses import dataclass, field
from typing import Any

from .config import LintConfig
from .loader import FileInfo, Tool, load_target
from .rules import RULES_BY_ID, SEVERITY_ORDER, Rule

TOOL_NAME_RE = re.compile(r"^[A-Za-z0-9_-]{1,64}$")
PROPERTY_NAME_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_-]*$")
JSON_TYPES: tuple[str, ...] = ("string", "number", "integer", "boolean", "object", "array", "null")
ALLOWED_TYPES = frozenset(JSON_TYPES)
PLACEHOLDER_RE = re.compile(
    r"\b(?:todo|tbd|fixme|xxx+|placeholder|lorem ipsum|wip|work in progress|coming soon|"
    r"description here|your description|to be (?:done|defined|filled))\b",
    re.IGNORECASE,
)
USAGE_GUIDANCE_RE = re.compile(r"\b(?:use|uses|used|using|call|invoke|when|whenever)\b", re.IGNORECASE)
HANGUL_RE = re.compile(r"[\uac00-\ud7a3\u3040-\u30ff\u4e00-\u9fff]")
VAGUE_PATTERNS: tuple[re.Pattern[str], ...] = tuple(
    re.compile(pattern, re.IGNORECASE)
    for pattern in (
        r"\b(?:do|does|doing|run|runs|handle|handles|process|processes|manage|manages|work on)\s+"
        r"(?:some\s+|the\s+|any\s+)?(?:stuff|things?|something|anything)\b",
        r"\bstuff\b",
        r"\bvarious things\b",
        r"\b(?:helper|utility|generic|misc|miscellaneous)\s+(?:tool|function|script|command)\b",
        r"^(?:this|a|the)\s+(?:is\s+a\s+|just\s+a\s+)?(?:tool|function|helper|utility|command)"
        r"(?:\s+(?:that|which|to))?\s+(?:helps?|does|handles?|manages?|works?)\b",
        r"^(?:just\s+)?(?:run|call|use)\s+(?:it|this|the tool)\.?$",
        r"\b(?:does|do)\s+(?:the\s+)?(?:job|work|magic)\b",
        r"\bworks?\s+as\s+expected\b",
    )
)
SNIPPET_LIMIT = 120
_MISSING = object()


@dataclass
class Violation:
    rule_id: str
    tool: str
    tool_index: int
    file: str
    location: str
    message: str
    evidence: str = ""
    order: int = 0

    @property
    def rule(self) -> Rule:
        return RULES_BY_ID[self.rule_id]


@dataclass
class Report:
    target: str
    fail_on: str
    files: list[FileInfo]
    tools: list[Tool]
    violations: list[Violation]
    status: str
    exit_code: int
    token_stats: dict[str, int] = field(default_factory=dict)

    def violations_for(self, tool_index: int) -> list[Violation]:
        return [v for v in self.violations if v.tool_index == tool_index]


def estimate_tokens(chars: int, chars_per_token: int = 4) -> int:
    if chars <= 0:
        return 0
    return (chars + chars_per_token - 1) // chars_per_token


def analyze(target: str, config: LintConfig | None = None) -> Report:
    """Load ``target``, run every rule and build a sorted :class:`Report`."""

    cfg = config or LintConfig()
    loaded = load_target(target)

    violations: list[Violation] = []
    token_total = 0
    token_over_budget = 0
    for index, tool in enumerate(loaded.tools):
        collector = _Collector(tool, index, cfg)
        token_total += estimate_tokens(len(_compact_json(tool.raw)), cfg.chars_per_token)
        token_over_budget += _check_tool(tool, cfg, collector)
        tool_violations = sorted(
            collector.violations, key=lambda v: (-SEVERITY_ORDER[v.rule.severity], v.order)
        )
        violations.extend(tool_violations)

    for position, violation in enumerate(violations):
        violation.order = position

    threshold = SEVERITY_ORDER[cfg.fail_on]
    failing = [v for v in violations if SEVERITY_ORDER[v.rule.severity] >= threshold]
    status = "fail" if failing else "pass"
    return Report(
        target=target,
        fail_on=cfg.fail_on,
        files=loaded.files,
        tools=loaded.tools,
        violations=violations,
        status=status,
        exit_code=1 if failing else 0,
        token_stats={"total": token_total, "over_budget": token_over_budget},
    )


class _Collector:
    def __init__(self, tool: Tool, tool_index: int, config: LintConfig) -> None:
        self.tool = tool
        self.tool_index = tool_index
        self.config = config
        self.violations: list[Violation] = []

    def add(self, rule_id: str, location: str, message: str, evidence: str = "") -> None:
        if rule_id in self.config.ignore:
            return
        self.violations.append(
            Violation(
                rule_id=rule_id,
                tool=self.tool.name or "(unnamed)",
                tool_index=self.tool_index,
                file=self.tool.source,
                location=location or "(root)",
                message=message,
                evidence=_snippet(evidence),
                order=len(self.violations),
            )
        )


# --------------------------------------------------------------------------- helpers


def _compact_json(value: Any) -> str:
    try:
        return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    except (TypeError, ValueError):
        return str(value)


def _snippet(text: Any, limit: int = SNIPPET_LIMIT) -> str:
    if not isinstance(text, str):
        text = _compact_json(text)
    collapsed = re.sub(r"\s+", " ", text).strip()
    if len(collapsed) <= limit:
        return collapsed
    return collapsed[: limit - 1] + "…"


def _join(pointer: str, key: str) -> str:
    if pointer:
        return f"{pointer}.{key}"
    return key


def _word_count(text: str) -> int:
    if HANGUL_RE.search(text):
        # Counting whitespace tokens under-counts Korean/CJK text; use ~2 chars per word.
        return max(1, len(re.sub(r"\s+", "", text)) // 2)
    tokens = [tok for tok in text.split() if re.search(r"[A-Za-z0-9]", tok)]
    return len(tokens)


def vague_reason(text: str, min_words: int = 3) -> str | None:
    """Return why a description is vague, or ``None`` if it looks specific enough."""

    stripped = text.strip()
    if not stripped:
        return None
    words = _word_count(stripped)
    if words < min_words:
        return f"only {words} word(s)"
    for pattern in VAGUE_PATTERNS:
        match = pattern.search(stripped)
        if match:
            return f'matches filler phrase "{match.group(0)}"'
    return None


def _json_type_name(value: Any) -> str:
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "boolean"
    if isinstance(value, int):
        return "integer"
    if isinstance(value, float):
        return "number"
    if isinstance(value, str):
        return "string"
    if isinstance(value, list):
        return "array"
    if isinstance(value, dict):
        return "object"
    return type(value).__name__


def _is_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _parse_type(type_value: Any) -> tuple[list[str], list[str]]:
    """Return ``(valid_types, invalid_entries)`` for a JSON Schema ``type`` value."""

    if isinstance(type_value, str):
        if type_value in ALLOWED_TYPES:
            return [type_value], []
        return [], [type_value]
    if isinstance(type_value, list):
        valid: list[str] = []
        invalid: list[str] = []
        for entry in type_value:
            if isinstance(entry, str) and entry in ALLOWED_TYPES:
                valid.append(entry)
            else:
                invalid.append(str(entry))
        return valid, invalid
    return [], [type(type_value).__name__]


def _matches_type(value: Any, json_type: str) -> bool:
    if json_type == "null":
        return value is None
    if json_type == "boolean":
        return isinstance(value, bool)
    if json_type == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    if json_type == "number":
        return isinstance(value, (int, float)) and not isinstance(value, bool)
    if json_type == "string":
        return isinstance(value, str)
    if json_type == "array":
        return isinstance(value, list)
    if json_type == "object":
        return isinstance(value, dict)
    return False


def _matches_any_type(value: Any, allowed: list[str]) -> bool:
    return any(_matches_type(value, json_type) for json_type in allowed)


def _resolve_pointer(root: Any, ref: str) -> Any:
    if ref == "#":
        return root
    if not ref.startswith("#/"):
        return _MISSING
    current = root
    for raw_token in ref[2:].split("/"):
        token = raw_token.replace("~1", "/").replace("~0", "~")
        if isinstance(current, dict):
            if token not in current:
                return _MISSING
            current = current[token]
        elif isinstance(current, list):
            try:
                current = current[int(token)]
            except (ValueError, IndexError):
                return _MISSING
        else:
            return _MISSING
    return current


# --------------------------------------------------------------------------- tool level


def _check_tool(tool: Tool, cfg: LintConfig, out: _Collector) -> int:
    """Run every check for one tool. Returns the estimated over-budget tokens."""

    pointer = tool.pointer
    over_budget = 0

    if not tool.name:
        out.add(
            "TSL101",
            _join(pointer, "name"),
            "tool name is missing or empty — the model cannot choose an unnamed tool",
        )
    elif not TOOL_NAME_RE.match(tool.name):
        out.add(
            "TSL102",
            _join(pointer, "name"),
            f'tool name "{tool.name}" is not valid — use 1-64 characters from letters, digits, "_" or "-"',
            tool.name,
        )

    description = tool.description
    desc_location = _join(pointer, "description")
    if not description:
        out.add(
            "TSL103",
            desc_location,
            "tool description is missing — the model has to guess what this tool does",
        )
    else:
        over_budget += _check_description(description, scope="tool", location=desc_location, cfg=cfg, out=out)
        if not USAGE_GUIDANCE_RE.search(description):
            out.add(
                "TSL107",
                desc_location,
                'tool description never says when to use it (no "use", "call", "invoke" or "when")',
                description,
            )

    schema_location = _join(pointer, tool.schema_key or "inputSchema")
    if tool.schema_state == "missing":
        out.add(
            "TSL108",
            pointer or "(root)",
            'no input schema — expected "inputSchema", "parameters" or "input_schema" so the model knows the arguments',
        )
    elif tool.schema_state == "not-object":
        out.add(
            "TSL109",
            schema_location,
            "input schema is not a JSON object — tool arguments must be described by a JSON Schema object",
        )

    compact = _compact_json(tool.raw)
    tokens = estimate_tokens(len(compact), cfg.chars_per_token)
    if tokens > cfg.max_tool_tokens:
        out.add(
            "TSL110",
            pointer or "(root)",
            f"tool definition is ~{tokens} tokens ({len(compact)} chars), over the {cfg.max_tool_tokens}-token budget "
            "— trim descriptions or split the tool",
            f"{len(compact)} chars",
        )

    if tool.schema is not None:
        refs: list[tuple[str, str]] = []
        _check_node(tool.schema, schema_location, 1, None, cfg, out, tool.schema, refs)
        for ref, location in refs:
            if ref.startswith("#") and _resolve_pointer(tool.schema, ref) is _MISSING:
                out.add(
                    "TSL220",
                    location,
                    f'$ref "{ref}" does not resolve inside this tool schema',
                    ref,
                )
    return over_budget


def _check_description(text: str, *, scope: str, location: str, cfg: LintConfig, out: _Collector) -> int:
    """Description checks shared by tool and property descriptions. Returns over-budget tokens."""

    placeholder = PLACEHOLDER_RE.search(text)
    if placeholder:
        rule_id = "TSL105" if scope == "tool" else "TSL205"
        out.add(
            rule_id,
            location,
            f'{scope} description still contains placeholder text "{placeholder.group(0).strip()}"',
            text,
        )

    reason = vague_reason(text, cfg.min_vague_words)
    if reason:
        rule_id = "TSL104" if scope == "tool" else "TSL204"
        out.add(rule_id, location, f'{scope} description is vague ({reason}): "{_snippet(text, 80)}"', text)

    limit = cfg.max_tool_desc_chars if scope == "tool" else cfg.max_param_desc_chars
    if len(text) > limit:
        rule_id = "TSL106" if scope == "tool" else "TSL206"
        tokens = estimate_tokens(len(text), cfg.chars_per_token)
        excess = len(text) - limit
        excess_tokens = estimate_tokens(excess, cfg.chars_per_token)
        out.add(
            rule_id,
            location,
            f"{scope} description is {len(text)} chars (~{tokens} tokens), over the {limit}-char limit "
            f"— trim {excess} chars (~{excess_tokens} tokens)",
            text,
        )
        return excess_tokens
    return 0


# --------------------------------------------------------------------------- schema nodes


def _check_node(
    node: Any,
    path: str,
    depth: int,
    prop_name: str | None,
    cfg: LintConfig,
    out: _Collector,
    root: dict[str, Any],
    refs: list[tuple[str, str]],
) -> None:
    if not isinstance(node, dict):
        return
    if not node:
        out.add("TSL221", path, 'empty schema {} accepts any value — declare "type" and its properties', "{}")
        return
    if depth > cfg.max_depth:
        out.add(
            "TSL214",
            path,
            f"schema nesting depth {depth} exceeds the limit of {cfg.max_depth}",
        )
        return

    ref = node.get("$ref")
    if isinstance(ref, str):
        refs.append((ref, path))

    # ---- type
    valid_types: list[str] = []
    if "type" in node:
        type_value = node.get("type")
        valid_types, invalid_types = _parse_type(type_value)
        if invalid_types:
            shown = ", ".join(f'"{entry}"' for entry in invalid_types[:3])
            out.add(
                "TSL202",
                _join(path, "type"),
                f"invalid type {shown} — allowed: {', '.join(JSON_TYPES)}",
                _compact_json(type_value),
            )
        elif depth == 1 and valid_types and "object" not in valid_types:
            out.add(
                "TSL109",
                _join(path, "type"),
                f'input schema root type is "{valid_types[0]}", expected "object" — tool arguments must be a JSON object',
                _compact_json(type_value),
            )
    else:
        combinators = [key for key in ("anyOf", "oneOf", "allOf") if isinstance(node.get(key), list)]
        if not combinators and "$ref" not in node:
            hint = " (enum without a type is ambiguous)" if "enum" in node else ""
            out.add(
                "TSL201",
                path,
                f'schema has no "type"{hint} — the model cannot tell what value shape is expected',
                _compact_json(node),
            )

    # ---- combinators
    for key in ("anyOf", "oneOf", "allOf"):
        branches = node.get(key)
        if isinstance(branches, list):
            for index, branch in enumerate(branches):
                _check_node(branch, f"{path}.{key}[{index}]", depth + 1, None, cfg, out, root, refs)

    # ---- description (only named properties are required to carry one)
    if prop_name is not None:
        desc = node.get("description")
        desc_text = desc.strip() if isinstance(desc, str) else ""
        if not desc_text:
            out.add(
                "TSL203",
                _join(path, "description"),
                f'property "{prop_name}" has no description — the model has to guess what to pass',
            )
        else:
            _check_description(
                desc_text, scope="property", location=_join(path, "description"), cfg=cfg, out=out
            )

    # ---- enum
    if "enum" in node:
        _check_enum(node["enum"], node, valid_types, path, cfg, out)

    # ---- object keywords
    properties = node.get("properties")
    props: dict[str, Any] = properties if isinstance(properties, dict) else {}
    is_object = "object" in valid_types or isinstance(properties, dict)

    if isinstance(properties, dict):
        for name, child in props.items():
            child_path = f"{path}.properties.{name}"
            if not PROPERTY_NAME_RE.match(str(name)):
                out.add(
                    "TSL217",
                    child_path,
                    f'property name "{name}" uses characters many LLMs handle poorly — prefer snake_case',
                    str(name),
                )
            _check_node(child, child_path, depth + 1, str(name), cfg, out, root, refs)

    if is_object:
        if "additionalProperties" not in node:
            out.add(
                "TSL213",
                path,
                'object schema does not set "additionalProperties": false — the model may send arbitrary keys',
            )
        else:
            additional = node["additionalProperties"]
            if additional is True:
                out.add(
                    "TSL213",
                    _join(path, "additionalProperties"),
                    '"additionalProperties": true lets the model send arbitrary keys — set it to false or to a schema',
                    "true",
                )
            elif isinstance(additional, dict):
                _check_node(
                    additional, _join(path, "additionalProperties"), depth + 1, None, cfg, out, root, refs
                )

    if "required" in node:
        _check_required(node["required"], props, _join(path, "required"), out)

    # ---- array keywords
    if "array" in valid_types:
        if "items" not in node and "prefixItems" not in node:
            out.add(
                "TSL215",
                path,
                'array schema has no "items" — the model does not know the element shape',
                _compact_json({"type": node.get("type")}),
            )
        else:
            items = node.get("items")
            if isinstance(items, dict):
                _check_node(items, _join(path, "items"), depth + 1, None, cfg, out, root, refs)
            elif isinstance(items, list):
                for index, item_schema in enumerate(items):
                    _check_node(item_schema, f"{path}.items[{index}]", depth + 1, None, cfg, out, root, refs)

    # ---- scalar keywords
    _check_bounds(node, path, out)

    pattern = node.get("pattern")
    if isinstance(pattern, str):
        try:
            re.compile(pattern)
        except re.error as exc:
            out.add(
                "TSL219",
                _join(path, "pattern"),
                f'pattern "{_snippet(pattern, 40)}" is not a valid regular expression ({exc})',
                pattern,
            )

    if "default" in node and valid_types:
        default = node["default"]
        if not _matches_any_type(default, valid_types):
            out.add(
                "TSL216",
                _join(path, "default"),
                f'default {_compact_json(default)} ({_json_type_name(default)}) does not match "type": '
                f"{_compact_json(node.get('type'))}",
                _compact_json(default),
            )


def _check_enum(
    enum_value: Any,
    node: dict[str, Any],
    valid_types: list[str],
    path: str,
    cfg: LintConfig,
    out: _Collector,
) -> None:
    location = _join(path, "enum")
    if not isinstance(enum_value, list):
        out.add(
            "TSL208",
            location,
            f'"enum" must be a list of allowed values, got {type(enum_value).__name__}',
            _compact_json(enum_value),
        )
        return
    if not enum_value:
        out.add("TSL208", location, "enum is an empty list — no value can ever validate", "[]")
        return

    seen: dict[str, int] = {}
    for value in enum_value:
        key = _compact_json(value)
        seen[key] = seen.get(key, 0) + 1
    duplicates = [key for key, count in seen.items() if count > 1]
    if duplicates:
        shown = ", ".join(f"{key} x{seen[key]}" for key in duplicates[:3])
        more = f" (+{len(duplicates) - 3} more)" if len(duplicates) > 3 else ""
        out.add(
            "TSL207",
            location,
            f"enum lists {len(duplicates)} value(s) more than once: {shown}{more}",
            _compact_json(enum_value),
        )

    if valid_types:
        mismatched = [value for value in enum_value if not _matches_any_type(value, valid_types)]
        if mismatched:
            shown = ", ".join(
                f"{_compact_json(value)} ({_json_type_name(value)})" for value in mismatched[:3]
            )
            more = f" (+{len(mismatched) - 3} more)" if len(mismatched) > 3 else ""
            out.add(
                "TSL209",
                location,
                f'enum value(s) do not match "type": {_compact_json(node.get("type"))}: {shown}{more}',
                _compact_json(enum_value),
            )

    if len(enum_value) > cfg.max_enum_values:
        tokens = estimate_tokens(len(_compact_json(enum_value)), cfg.chars_per_token)
        out.add(
            "TSL210",
            location,
            f"enum lists {len(enum_value)} values (~{tokens} tokens), over the {cfg.max_enum_values}-value limit "
            "— consider a shorter set or a separate lookup tool",
            f"{len(enum_value)} values",
        )


def _check_required(required: Any, props: dict[str, Any], location: str, out: _Collector) -> None:
    if not isinstance(required, list):
        out.add("TSL211", location, '"required" must be a list of property names', _compact_json(required))
        return
    unknown = [name for name in required if not isinstance(name, str) or name not in props]
    if unknown:
        shown = ", ".join(_compact_json(name) for name in unknown[:3])
        more = f" (+{len(unknown) - 3} more)" if len(unknown) > 3 else ""
        out.add(
            "TSL211",
            location,
            f"required lists {len(unknown)} name(s) that are not defined in properties: {shown}{more}",
            _compact_json(required),
        )
    seen: dict[str, int] = {}
    for name in required:
        if isinstance(name, str):
            seen[name] = seen.get(name, 0) + 1
    duplicates = [name for name, count in seen.items() if count > 1]
    if duplicates:
        out.add(
            "TSL212",
            location,
            f"required lists {', '.join(duplicates[:3])} more than once",
            _compact_json(required),
        )


def _check_bounds(node: dict[str, Any], path: str, out: _Collector) -> None:
    pairs = (
        ("minimum", "maximum"),
        ("exclusiveMinimum", "exclusiveMaximum"),
        ("minLength", "maxLength"),
        ("minItems", "maxItems"),
        ("minProperties", "maxProperties"),
    )
    for low_key, high_key in pairs:
        low = node.get(low_key)
        high = node.get(high_key)
        if _is_number(low) and _is_number(high) and low > high:
            out.add(
                "TSL218",
                _join(path, low_key),
                f"{low_key} ({low}) is greater than {high_key} ({high}) — no value can satisfy both",
                _compact_json({low_key: low, high_key: high}),
            )
