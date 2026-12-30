# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-30

### Changed

- **Rewritten in pure Rust** — the CLI is now a single statically linked binary (x86_64 Linux musl,
  2,106,584 B / 2.11 MB, stripped, static-pie) with only one pure-Rust dependency (`regex =1.13.2`;
  5 crates in `Cargo.lock`; no C compiler, no Python runtime, no libc needed). The v0.1.0 Python
  implementation (zero dependencies) remains in git history at tag `v0.1.0`.
- CLI parity preserved 1:1: `scan` (`--format text|json|markdown`, `--fail-on`, `--output`, `--quiet`,
  `--no-color`, repeatable `--ignore`, `--max-tool-desc-chars`, `--max-param-desc-chars`,
  `--max-tool-tokens`, `--max-depth`, `--max-enum-values`, `--min-vague-words`), `rules`
  (`--format`, `--severity`, `--output`), `version`, `--version`, `--help`, verbatim argparse help/usage
  texts, argparse error messages and exit codes (`0` pass · `1` violations at/above `--fail-on` ·
  `2` input/usage error), ANSI colors only on a TTY (honoring `NO_COLOR` and `TERM=dumb`).
- All **31 rules** (`TSL101`–`TSL110`, `TSL201`–`TSL221`) and every rule message/evidence/fix hint are
  unchanged; all loaders (MCP, OpenAI chat tools, OpenAI Responses, Anthropic, flat, name→body maps,
  JSONL/NDJSON, directory walks with hidden/vendored dirs skipped) behave identically — verified by a
  **323-case Python-vs-Rust parity harness: 318/323 byte-identical** and 5 documented deliberate/known
  differences (stdout, stderr, exit codes and generated files; includes CRLF/BOM/Unicode files, symlinks,
  invalid UTF-8, malformed JSON positions, a 161-pattern `re.compile` battery and pseudo-TTY color runs).
  The 5 cases: long options must be spelled out in full (3 cases — argparse's unambiguous-prefix abbreviation
  is not supported); `\N{...}` regex names are accepted without the Unicode name database (CPython rejects
  unknown names, 1 case); JSON nested beyond 512 levels returns a clean JSON error (exit 2) instead of a
  `RecursionError` traceback (exit 1, 1 case). Outside the harness: lone UTF-16 surrogate escapes decode to
  U+FFFD (Rust strings are UTF-8).
- `pattern` validation (`TSL219`) now uses an in-crate CPython-compatible `re` syntax validator
  (`src/pyre.rs`): same `re.error` messages and positions for unbalanced groups/classes, bad escapes,
  invalid/repeated/conflicting quantifiers, octal out-of-range, look-behind fixed-width checks, inline
  flags, group names/backreferences and `(line L, column C)` suffixes for multi-line patterns. Python-only
  constructs (look-around, backreferences, conditionals) are accepted like Python does.
- In-crate Python-compatible JSON parser/serializer (`src/json.rs`): `JSONDecodeError` messages/positions
  (line, column), unbounded ints, Python `repr(float)` (`1e+16`, `1e-05`, `-0.0`, `NaN`, `Infinity`,
  `-Infinity`), insertion-order objects (duplicate keys: last wins, first position kept),
  `ensure_ascii=False`, `sort_keys` compact dumps, `indent=2` reports.
- In-crate Python semantics for byte-identical output: `str.splitlines`, `strip`, whitespace collapsing,
  code-point lengths/truncation (`…`), `repr(str)`, `str(value)`, `type(value).__name__`, `PurePosixPath`
  path normalisation and `OSError`/`UnicodeDecodeError` wording.
- Obsolete Python packaging (`pyproject.toml`, `src/tool_schema_lint/`, pytest suite, `dist/`, caches)
  removed; crate layout is `Cargo.toml`, `src/lib.rs` + `src/main.rs` + modules, and `tests/{checks,cli,
  examples,loader,render}.rs`. `examples/` outputs were regenerated for `0.2.0` (version line/field only);
  `scripts/make_examples.py` (the deterministic example JSON generator) is kept.
- `ci/ci.yml` rewritten for Rust CI: `cargo fmt --check`, `cargo clippy --all-targets -D warnings`,
  `cargo test --locked`, release build, CLI exit-code smoke tests, example-report dogfood `diff`, and a
  static `x86_64-unknown-linux-musl` build job that uploads the binary as an artifact.

### Added

- **211 Rust tests** (47 unit: JSON parser/serializer, Python float repr, Python `re` syntax validator,
  Python text/path/UTF-8 helpers, rule catalog, check helpers; 79 checks tests ported from pytest; 27
  loader tests; 16 renderer tests; 37 CLI end-to-end tests incl. argparse error wording; 5 bundled
  example byte-reproduction tests).
- **Benchmarks (Python v0.1.0 → Rust v0.2.0, warm median of 3 runs, byte-identical output; version string
  normalised):** synthetic dataset (seed 20261230) — `big_tools.json` 2,500 mixed-dialect tools (6.37 MB),
  `big_tools.jsonl` 6,000 compact tool lines (8.19 MB), `tools_dir/` 300 files / 2,400 tools (5.07 MB).
  - `scan big_tools.json` text (7.0 MB out): **1.453 s → 0.313 s (4.6×)**
  - `scan big_tools.json --format json` (12.3 MB out): **1.577 s → 0.354 s (4.5×)**
  - `scan big_tools.json --format markdown` (4.7 MB out): **1.425 s → 0.335 s (4.3×)**
  - `scan big_tools.json --fail-on low --quiet`: **1.393 s → 0.295 s (4.7×)**
  - `scan big_tools.json --ignore TSL107 --ignore TSL210 --format json`: **1.483 s → 0.347 s (4.3×)**
  - `scan tools_dir --format json` (300 files, 12.1 MB out): **1.452 s → 0.329 s (4.4×)**
  - `scan tools_dir` text: **1.252 s → 0.264 s (4.8×)**
  - `scan big_tools.jsonl --format json` (6,000 lines, 29.2 MB out): **7.002 s → 0.947 s (7.4×)**
  - `rules --format json`: **0.0384 s → 0.0007 s (55.5×)**
  - `version` (process startup): **0.0392 s → 0.0005 s (80.4×)**
- Prebuilt static binary asset attached to the GitHub Release:
  `tool-schema-lint-x86_64-unknown-linux-musl`.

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
[0.2.0]: https://github.com/partrita/tool-schema-lint/releases/tag/v0.2.0
