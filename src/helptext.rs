//! Verbatim `--help` texts and usage lines (argparse wording from v0.1.0).

pub const TOP_USAGE: &str = r####"usage: tool-schema-lint [-h] [--version] <command> ...
"####;

pub const TOP_HELP: &str = r####"usage: tool-schema-lint [-h] [--version] <command> ...

Lint MCP / OpenAI / Anthropic tool JSON Schemas: vague descriptions, missing
types, duplicate enums, required drift, token waste. Zero runtime
dependencies.

positional arguments:
  <command>
    scan      scan a tool definition file or a directory of them
    rules     list the built-in rules
    version   print the version

options:
  -h, --help  show this help message and exit
  --version   show program's version number and exit
"####;

pub const SCAN_USAGE: &str = r####"usage: tool-schema-lint scan [-h] [--format {text,json,markdown}]
                             [--fail-on {high,medium,low}] [--output FILE]
                             [--quiet] [--no-color] [--ignore RULE_ID]
                             [--max-tool-desc-chars MAX_TOOL_DESC_CHARS]
                             [--max-param-desc-chars MAX_PARAM_DESC_CHARS]
                             [--max-tool-tokens MAX_TOOL_TOKENS]
                             [--max-depth MAX_DEPTH]
                             [--max-enum-values MAX_ENUM_VALUES]
                             [--min-vague-words MIN_VAGUE_WORDS]
                             target
"####;

pub const SCAN_HELP: &str = r####"usage: tool-schema-lint scan [-h] [--format {text,json,markdown}]
                             [--fail-on {high,medium,low}] [--output FILE]
                             [--quiet] [--no-color] [--ignore RULE_ID]
                             [--max-tool-desc-chars MAX_TOOL_DESC_CHARS]
                             [--max-param-desc-chars MAX_PARAM_DESC_CHARS]
                             [--max-tool-tokens MAX_TOOL_TOKENS]
                             [--max-depth MAX_DEPTH]
                             [--max-enum-values MAX_ENUM_VALUES]
                             [--min-vague-words MIN_VAGUE_WORDS]
                             target

positional arguments:
  target                JSON / JSONL tool file, or a directory searched
                        recursively

options:
  -h, --help            show this help message and exit
  --format {text,json,markdown}
                        report format
  --fail-on {high,medium,low}
                        exit 1 when a violation at or above this severity is
                        found (default: high)
  --output FILE         also write the report to FILE
  --quiet               do not print the report to stdout
  --no-color            disable ANSI colors in text output
  --ignore RULE_ID      ignore a rule id, e.g. TSL210 (repeatable)
  --max-tool-desc-chars MAX_TOOL_DESC_CHARS
  --max-param-desc-chars MAX_PARAM_DESC_CHARS
  --max-tool-tokens MAX_TOOL_TOKENS
  --max-depth MAX_DEPTH
  --max-enum-values MAX_ENUM_VALUES
  --min-vague-words MIN_VAGUE_WORDS
"####;

pub const RULES_USAGE: &str = r####"usage: tool-schema-lint rules [-h] [--format {text,json,markdown}]
                              [--severity {high,medium,low}] [--output FILE]
"####;

pub const RULES_HELP: &str = r####"usage: tool-schema-lint rules [-h] [--format {text,json,markdown}]
                              [--severity {high,medium,low}] [--output FILE]

options:
  -h, --help            show this help message and exit
  --format {text,json,markdown}
  --severity {high,medium,low}
                        only show rules of this severity
  --output FILE
"####;

pub const VERSION_USAGE: &str = r####"usage: tool-schema-lint version [-h]
"####;

pub const VERSION_HELP: &str = r####"usage: tool-schema-lint version [-h]

options:
  -h, --help  show this help message and exit
"####;
