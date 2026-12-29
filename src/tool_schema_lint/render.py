"""Text, Markdown and JSON renderers for lint reports and the rule catalog."""

from __future__ import annotations

import json
from collections import Counter
from typing import Any

from . import __version__
from .checks import Report, Violation, estimate_tokens
from .rules import RULES, RULES_BY_ID, SEVERITY_ORDER

SEVERITY_ICON = {"high": "🔴", "medium": "🟠", "low": "🟡"}
ANSI = {
    "high": "\033[31m",
    "medium": "\033[33m",
    "low": "\033[36m",
    "pass": "\033[32m",
    "fail": "\033[31m",
    "bold": "\033[1m",
    "dim": "\033[2m",
    "reset": "\033[0m",
}


def _paint(text: str, color: str, enabled: bool) -> str:
    if not enabled:
        return text
    return f"{ANSI[color]}{text}{ANSI['reset']}"


def severity_counts(report: Report) -> dict[str, int]:
    counts = Counter(v.rule.severity for v in report.violations)
    return {severity: counts.get(severity, 0) for severity in ("high", "medium", "low")}


def rule_counts(report: Report) -> list[tuple[str, int]]:
    counts = Counter(v.rule_id for v in report.violations)
    return sorted(counts.items(), key=lambda item: (-SEVERITY_ORDER[RULES_BY_ID[item[0]].severity], item[0]))


def failing_count(report: Report) -> int:
    threshold = SEVERITY_ORDER[report.fail_on]
    return sum(1 for v in report.violations if SEVERITY_ORDER[v.rule.severity] >= threshold)


def _tool_tokens(raw: dict[str, Any]) -> int:
    compact = json.dumps(raw, ensure_ascii=False, separators=(",", ":"))
    return estimate_tokens(len(compact))


# --------------------------------------------------------------------------- text


def render_text(report: Report, color: bool = False) -> str:
    lines: list[str] = []
    active_files = [f for f in report.files if not f.skipped]
    skipped_files = [f for f in report.files if f.skipped]
    dialects = sorted({tool.dialect for tool in report.tools})
    lines.append(f"tool-schema-lint {__version__} · {report.target}")
    header = f"dialect: {'+'.join(dialects) or 'unknown'} · {len(report.tools)} tool(s) · {len(active_files)} file(s)"
    if skipped_files:
        header += f" · {len(skipped_files)} non-tool file(s) skipped"
    lines.append(header)
    lines.append("")

    counts = severity_counts(report)
    total = len(report.violations)
    status = _paint(report.status.upper(), report.status, color)
    if total == 0:
        lines.append(f"Summary: no violations · fail-on: {report.fail_on} → {status}")
    else:
        lines.append(
            f"Summary: {total} violation(s) — {counts['high']} high, {counts['medium']} medium, {counts['low']} low "
            f"· fail-on: {report.fail_on} → {status}"
        )
        lines.append("")
        for rule_id, count in rule_counts(report):
            rule = RULES_BY_ID[rule_id]
            label = _paint(f"{rule.severity:<6}", rule.severity, color)
            lines.append(f"  {rule_id} {rule.name:<36} {label} x{count}")

    for index, tool in enumerate(report.tools):
        label = tool.name or "(unnamed)"
        pointer = tool.pointer or "(root)"
        tool_violations = report.violations_for(index)
        lines.append("")
        if not tool_violations:
            lines.append(f'-- tool "{label}" · {pointer} · clean')
            continue
        mix = Counter(v.rule.severity for v in tool_violations)
        mix_text = ", ".join(f"{mix[sev]} {sev}" for sev in ("high", "medium", "low") if mix[sev])
        lines.append(f'-- tool "{label}" · {pointer} · {len(tool_violations)} violation(s) ({mix_text})')
        for violation in tool_violations:
            rule = violation.rule
            tag = _paint(f"[{rule.severity:<6}]", rule.severity, color)
            lines.append(f"  {tag} {violation.rule_id} {rule.name} · {violation.location}")
            lines.append(f"           {violation.message}")
            if violation.evidence:
                lines.append(f"           evidence: {violation.evidence}")
            lines.append(f"           fix: {rule.fix}")

    lines.append("")
    if report.exit_code == 1:
        lines.append(
            f"Result: FAIL — {failing_count(report)} violation(s) at or above '{report.fail_on}' (exit 1)"
        )
    else:
        lines.append(f"Result: PASS — 0 violation(s) at or above '{report.fail_on}' (exit 0)")
    return "\n".join(lines) + "\n"


# --------------------------------------------------------------------------- markdown


def _md_cell(text: str, limit: int = 90) -> str:
    collapsed = " ".join(str(text).split())
    if len(collapsed) > limit:
        collapsed = collapsed[: limit - 1] + "…"
    return collapsed.replace("|", "\\|").replace("`", "'")


def render_markdown(report: Report) -> str:
    counts = severity_counts(report)
    total = len(report.violations)
    active_files = [f for f in report.files if not f.skipped]
    dialects = sorted({tool.dialect for tool in report.tools})
    headline = "❌ FAIL" if report.status == "fail" else "✅ PASS"
    lines: list[str] = [
        f"## tool-schema-lint: {headline} ({total} violation(s))",
        "",
        f"`{report.target}` · dialect `{'+'.join(dialects) or 'unknown'}` · {len(report.tools)} tool(s) · "
        f"{len(active_files)} file(s) · fail-on `{report.fail_on}` · exit `{report.exit_code}`",
        "",
        "| Severity | Count |",
        "|---|---|",
        f"| 🔴 high | {counts['high']} |",
        f"| 🟠 medium | {counts['medium']} |",
        f"| 🟡 low | {counts['low']} |",
    ]
    if total:
        lines += [
            "",
            "### Violations by rule",
            "",
            "| Rule | Severity | Count | What it catches |",
            "|---|---|---|---|",
        ]
        for rule_id, count in rule_counts(report):
            rule = RULES_BY_ID[rule_id]
            lines.append(
                f"| `{rule_id}` {rule.name} | {SEVERITY_ICON[rule.severity]} {rule.severity} | {count} | {_md_cell(rule.summary)} |"
            )

    for index, tool in enumerate(report.tools):
        label = tool.name or "(unnamed)"
        pointer = tool.pointer or "(root)"
        tool_violations = report.violations_for(index)
        lines += ["", f"### `{label}` — {len(tool_violations)} violation(s)", ""]
        if not tool_violations:
            lines.append("✅ clean")
            continue
        lines += [
            f"`{pointer}` · dialect `{tool.dialect}` · ~{_tool_tokens(tool.raw)} tokens",
            "",
            "| Severity | Rule | Location | Message | Evidence |",
            "|---|---|---|---|---|",
        ]
        for violation in tool_violations:
            rule = violation.rule
            evidence = f"`{_md_cell(violation.evidence, 60)}`" if violation.evidence else "—"
            lines.append(
                f"| {SEVERITY_ICON[rule.severity]} {rule.severity} | `{violation.rule_id}` {rule.name} "
                f"| `{_md_cell(violation.location, 70)}` | {_md_cell(violation.message, 140)} | {evidence} |"
            )
    lines.append("")
    return "\n".join(lines)


# --------------------------------------------------------------------------- json


def report_to_dict(report: Report) -> dict[str, Any]:
    counts = severity_counts(report)
    failing = failing_count(report)
    tools_payload = []
    for index, tool in enumerate(report.tools):
        tool_violations = report.violations_for(index)
        highest = None
        if tool_violations:
            highest = max((v.rule.severity for v in tool_violations), key=lambda s: SEVERITY_ORDER[s])
        tools_payload.append(
            {
                "name": tool.name,
                "pointer": tool.pointer,
                "file": tool.source,
                "dialect": tool.dialect,
                "violations": len(tool_violations),
                "highest": highest,
                "tokens": _tool_tokens(tool.raw),
            }
        )
    return {
        "tool": "tool-schema-lint",
        "version": __version__,
        "target": report.target,
        "fail_on": report.fail_on,
        "status": report.status,
        "exit_code": report.exit_code,
        "summary": {
            "files": len([f for f in report.files if not f.skipped]),
            "files_skipped": len([f for f in report.files if f.skipped]),
            "tools": len(report.tools),
            "violations": len(report.violations),
            "failing": failing,
            "by_severity": counts,
            "by_rule": [
                {
                    "id": rule_id,
                    "name": RULES_BY_ID[rule_id].name,
                    "severity": RULES_BY_ID[rule_id].severity,
                    "count": count,
                }
                for rule_id, count in rule_counts(report)
            ],
            "token_estimate": {
                "total": report.token_stats.get("total", 0),
                "over_budget": report.token_stats.get("over_budget", 0),
            },
        },
        "files": [
            {"path": info.path, "dialect": info.dialect, "tools": info.tools, "skipped": info.skipped}
            for info in report.files
        ],
        "tools": tools_payload,
        "violations": [_violation_to_dict(v) for v in report.violations],
    }


def _violation_to_dict(violation: Violation) -> dict[str, Any]:
    rule = violation.rule
    return {
        "rule": violation.rule_id,
        "name": rule.name,
        "severity": rule.severity,
        "category": rule.category,
        "tool": violation.tool,
        "file": violation.file,
        "location": violation.location,
        "message": violation.message,
        "evidence": violation.evidence,
        "hint": rule.fix,
    }


def render_json(report: Report) -> str:
    return json.dumps(report_to_dict(report), ensure_ascii=False, indent=2) + "\n"


# --------------------------------------------------------------------------- rule catalog


def render_rules_text(rules: tuple | list = RULES) -> str:
    lines = [f"tool-schema-lint {__version__} · {len(rules)} rules", ""]
    lines.append(f"{'ID':<7} {'Severity':<8} {'Category':<12} {'Name':<38} Summary")
    lines.append(f"{'-' * 7} {'-' * 8} {'-' * 12} {'-' * 38} {'-' * 40}")
    for rule in rules:
        lines.append(f"{rule.id:<7} {rule.severity:<8} {rule.category:<12} {rule.name:<38} {rule.summary}")
    lines.append("")
    lines.append(
        "Every finding prints a fix hint from the rule's `fix` text; scan with --ignore <ID> to silence one."
    )
    return "\n".join(lines) + "\n"


def render_rules_markdown(rules: tuple | list = RULES) -> str:
    lines = [
        f"## tool-schema-lint rules ({len(rules)})",
        "",
        "| ID | Severity | Category | Rule | What it catches |",
        "|---|---|---|---|---|",
    ]
    for rule in rules:
        lines.append(
            f"| `{rule.id}` | {SEVERITY_ICON[rule.severity]} {rule.severity} | {rule.category} | {rule.name} | {_md_cell(rule.summary)} |"
        )
    lines.append("")
    return "\n".join(lines)


def rules_to_list(rules: tuple | list = RULES) -> list[dict[str, str]]:
    return [
        {
            "id": rule.id,
            "name": rule.name,
            "severity": rule.severity,
            "category": rule.category,
            "summary": rule.summary,
            "why": rule.why,
            "fix": rule.fix,
        }
        for rule in rules
    ]


def render_rules_json(rules: tuple | list = RULES) -> str:
    payload = {"tool": "tool-schema-lint", "version": __version__, "rules": rules_to_list(rules)}
    return json.dumps(payload, ensure_ascii=False, indent=2) + "\n"
