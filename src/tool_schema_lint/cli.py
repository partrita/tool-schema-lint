"""Command line interface: ``tool-schema-lint scan|rules|version``."""

from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path
from typing import TextIO

from . import __version__
from .checks import analyze
from .config import LintConfig
from .loader import LintInputError
from .render import (
    render_json,
    render_markdown,
    render_rules_json,
    render_rules_markdown,
    render_rules_text,
    render_text,
)
from .rules import RULES, RULES_BY_ID, SEVERITY_ORDER

EXIT_OK = 0
EXIT_FAIL = 1
EXIT_ERROR = 2


def _stdout_supports_color(stream: TextIO) -> bool:
    if os.environ.get("NO_COLOR"):
        return False
    if os.environ.get("TERM", "") == "dumb":
        return False
    return bool(getattr(stream, "isatty", lambda: False)())


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="tool-schema-lint",
        description="Lint MCP / OpenAI / Anthropic tool JSON Schemas: vague descriptions, missing types, "
        "duplicate enums, required drift, token waste. Zero runtime dependencies.",
    )
    parser.add_argument("--version", action="version", version=f"tool-schema-lint {__version__}")
    sub = parser.add_subparsers(dest="command", metavar="<command>", required=True)

    scan = sub.add_parser("scan", help="scan a tool definition file or a directory of them")
    scan.add_argument("target", help="JSON / JSONL tool file, or a directory searched recursively")
    scan.add_argument("--format", choices=("text", "json", "markdown"), default="text", help="report format")
    scan.add_argument(
        "--fail-on",
        choices=("high", "medium", "low"),
        default="high",
        help="exit 1 when a violation at or above this severity is found (default: high)",
    )
    scan.add_argument("--output", metavar="FILE", help="also write the report to FILE")
    scan.add_argument("--quiet", action="store_true", help="do not print the report to stdout")
    scan.add_argument("--no-color", action="store_true", help="disable ANSI colors in text output")
    scan.add_argument(
        "--ignore",
        metavar="RULE_ID",
        action="append",
        default=[],
        help="ignore a rule id, e.g. TSL210 (repeatable)",
    )
    scan.add_argument("--max-tool-desc-chars", type=int, default=600)
    scan.add_argument("--max-param-desc-chars", type=int, default=300)
    scan.add_argument("--max-tool-tokens", type=int, default=1500)
    scan.add_argument("--max-depth", type=int, default=5)
    scan.add_argument("--max-enum-values", type=int, default=50)
    scan.add_argument("--min-vague-words", type=int, default=3)

    rules = sub.add_parser("rules", help="list the built-in rules")
    rules.add_argument("--format", choices=("text", "json", "markdown"), default="text")
    rules.add_argument(
        "--severity", choices=("high", "medium", "low"), help="only show rules of this severity"
    )
    rules.add_argument("--output", metavar="FILE")

    sub.add_parser("version", help="print the version")
    return parser


def _select_rules(severity: str | None) -> tuple:
    if severity is None:
        return RULES
    threshold = SEVERITY_ORDER[severity]
    return tuple(rule for rule in RULES if SEVERITY_ORDER[rule.severity] >= threshold)


def _cmd_rules(args: argparse.Namespace) -> int:
    rules = _select_rules(args.severity)
    if args.format == "json":
        text = render_rules_json(rules)
    elif args.format == "markdown":
        text = render_rules_markdown(rules)
    else:
        text = render_rules_text(rules)
    if args.output:
        try:
            Path(args.output).write_text(text, encoding="utf-8")
        except OSError as exc:
            print(f"tool-schema-lint: error: cannot write {args.output}: {exc}", file=sys.stderr)
            return EXIT_ERROR
    sys.stdout.write(text)
    return EXIT_OK


def _cmd_scan(args: argparse.Namespace) -> int:
    ignore = tuple(dict.fromkeys(rule_id.upper() for rule_id in args.ignore))
    unknown = [rule_id for rule_id in ignore if rule_id not in RULES_BY_ID]
    if unknown:
        print(
            f"tool-schema-lint: error: unknown rule id(s): {', '.join(unknown)} (see `tool-schema-lint rules`)",
            file=sys.stderr,
        )
        return EXIT_ERROR

    config = LintConfig(
        fail_on=args.fail_on,
        max_tool_desc_chars=args.max_tool_desc_chars,
        max_param_desc_chars=args.max_param_desc_chars,
        max_tool_tokens=args.max_tool_tokens,
        max_depth=args.max_depth,
        max_enum_values=args.max_enum_values,
        min_vague_words=args.min_vague_words,
        ignore=ignore,
    )
    try:
        report = analyze(args.target, config)
    except LintInputError as exc:
        print(f"tool-schema-lint: error: {exc}", file=sys.stderr)
        return EXIT_ERROR

    use_color = not args.no_color and not args.output and _stdout_supports_color(sys.stdout)
    if args.format == "json":
        text = render_json(report)
    elif args.format == "markdown":
        text = render_markdown(report)
    else:
        text = render_text(report, color=use_color)

    if args.output:
        try:
            Path(args.output).write_text(text, encoding="utf-8")
        except OSError as exc:
            print(f"tool-schema-lint: error: cannot write {args.output}: {exc}", file=sys.stderr)
            return EXIT_ERROR
    if not args.quiet:
        sys.stdout.write(text)
    return report.exit_code


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command == "version":
        print(f"tool-schema-lint {__version__}")
        return EXIT_OK
    if args.command == "rules":
        return _cmd_rules(args)
    return _cmd_scan(args)


if __name__ == "__main__":  # pragma: no cover
    sys.exit(main())
