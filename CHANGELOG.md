# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-29

### Added

- `tool-schema-lint scan TARGET` with exit codes `0` (pass), `1` (violations at or above `--fail-on`) and `2` (input/usage error), plus `tool-schema-lint rules` and `tool-schema-lint version`.
- Loader for MCP `{"tools": [...]}`, OpenAI chat tools (`{"type": "function", "function": {...}}`), OpenAI Responses-style flat tools, Anthropic `input_schema`, generic `parameters`, name→body maps and JSONL/NDJSON — single files or recursive directory scans (hidden/vendored folders skipped, non-tool JSON files reported as skipped).
- 31 rules: tool header (`TSL101`–`TSL110`), types (`TSL201`, `TSL202`), property descriptions (`TSL203`–`TSL206`), enums (`TSL207`–`TSL210`), required lists (`TSL211`, `TSL212`) and schema structure (`TSL213`–`TSL221`: `additionalProperties`, nesting depth, array `items`, default type, property names, bound conflicts, invalid `pattern`, unresolved `$ref`, empty schema).
- Token-aware budgets: character limits for tool/property descriptions, a per-tool token budget, large-enum detection and token estimates (`ceil(chars / 4)`) in text, Markdown and JSON reports.
- Report formats: terminal text (ANSI only on a TTY, honors `NO_COLOR`), GitHub Step Summary-ready Markdown and JSON; `--output FILE`, `--quiet`, `--no-color`, `--ignore RULE_ID` (repeatable) and threshold flags.
- Examples: `examples/vulnerable_tools.json` (8 tools, 40 violations: 11 high / 19 medium / 10 low), `examples/clean_tools.json` (3 clean tools, 0 violations) and the committed real outputs `report.txt`, `report.md`, `report.json`, `clean_report.txt`.
- 145 pytest tests covering loaders, every rule, renderers and CLI exit codes.
- CI workflow template in `ci/ci.yml` (Python 3.10–3.13, ruff, pytest, build, dogfood run of the examples).

[0.1.0]: https://github.com/partrita/tool-schema-lint/releases/tag/v0.1.0
