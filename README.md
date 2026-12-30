# tool-schema-lint

[![CI](https://github.com/partrita/tool-schema-lint/actions/workflows/ci.yml/badge.svg)](https://github.com/partrita/tool-schema-lint/actions/workflows/ci.yml)
[![GitHub release](https://img.shields.io/github/release/partrita/tool-schema-lint?color=blue)](https://github.com/partrita/tool-schema-lint/releases)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust&logoColor=white)](Cargo.toml)
[![pure Rust](https://img.shields.io/badge/pure%20Rust-single%20binary-brightgreen.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow.svg)](LICENSE)

**Your agent has 40 tools. Can the model actually tell them apart?**

Tool calling fails for boring reasons: a description that says `"Runs stuff."`, a `type: "text"` that no validator accepts, `required: ["org_id"]` with no such property, an `enum` with `"active"` twice, an object that never closes `additionalProperties`, a 5,900-character description resent on every request. `tool-schema-lint` scans **MCP**, **OpenAI function-calling** and **Anthropic** tool definitions (JSON or JSONL), reports **31 rules** with JSON-path locations, evidence and a concrete fix, and **exits 1** the moment a violation at or above your threshold is found.

`tool-schema-lint` **v0.2.0 is a pure Rust rewrite (single static binary)**: same 31 rules, same reports, same exit codes and byte-identical output to v0.1.0 (version string aside), verified by a 323-case Python-vs-Rust parity harness (318/323 byte-identical + 5 documented differences).

<sub>v0.2.0 is a pure Rust rewrite of the v0.1.0 Python CLI (the zero-dependency Python 3.10+ baseline is preserved at git tag `v0.1.0`). The only crate dependency is `regex` (pure Rust, no C compiler, no Python runtime, no libc needed); the release asset is a statically linked x86_64 Linux musl binary (2.11 MB).</sub>

- **Zero runtime dependencies** — one static binary; no Python, no libc, no config files
- **Any dialect** — MCP `{"tools": [...]}`, OpenAI `{"type": "function", "function": {...}}`, Responses-style flat tools, Anthropic `input_schema`, generic `parameters`, name→body maps, JSONL
- **Token-aware** — estimates prompt tokens per description and per tool, flags verbose descriptions and oversized enums, and reports the estimated over-budget tokens
- **Three report formats** — terminal text (ANSI only on a TTY), GitHub Step Summary-ready Markdown, machine-readable JSON

## What it catches

| Area | Rule IDs | Examples |
|---|---|---|
| Tool header | `TSL101`–`TSL110` | missing/invalid tool name, missing/vague/placeholder/verbose description, missing usage guidance, missing schema, non-object root schema, whole-tool token budget |
| Types | `TSL201`, `TSL202` | `type` missing, `type: "text"` / `"str"` / `"int"` (invalid JSON Schema type) |
| Property descriptions | `TSL203`–`TSL206` | property without a description, `"Max"`, `TODO`, a 828-char description on a 300-char budget |
| Enums | `TSL207`–`TSL210` | duplicate enum values, empty enum, `"10"` inside an `integer` enum, 60-value enums |
| Required lists | `TSL211`, `TSL212` | `required` names a property that does not exist, duplicate entries |
| Schema structure | `TSL213`–`TSL221` | `additionalProperties` not closed, nesting deeper than 5, array without `items`, `default` of the wrong type, `"order by"` as a property name, `minimum > maximum`, invalid regex in `pattern`, unresolved `$ref`, empty schema `{}` |

## Install

**Prebuilt static binary (Linux x86_64, musl — no libc, no Python):** download the
`tool-schema-lint-x86_64-unknown-linux-musl` asset from the
[v0.2.0 release](https://github.com/partrita/tool-schema-lint/releases/tag/v0.2.0), `chmod +x` it and run it:

```bash
curl -LO https://github.com/partrita/tool-schema-lint/releases/download/v0.2.0/tool-schema-lint-x86_64-unknown-linux-musl
chmod +x tool-schema-lint-x86_64-unknown-linux-musl
mv tool-schema-lint-x86_64-unknown-linux-musl ~/.local/bin/tool-schema-lint
tool-schema-lint version
```

**From source** (Rust 1.80+):

```bash
git clone https://github.com/partrita/tool-schema-lint && cd tool-schema-lint
cargo build --release                                   # target/release/tool-schema-lint
# or install into ~/.cargo/bin:
cargo install --path .
# or a static musl build:
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

## Quick start

Try it on the bundled example file — 8 tool definitions written the way an over-eager agent generates them:

```bash
tool-schema-lint scan examples/vulnerable_tools.json
# exit code 1 — 40 violations (11 high, 19 medium, 10 low)

tool-schema-lint scan examples/vulnerable_tools.json --format markdown --output report.md
tool-schema-lint scan examples/clean_tools.json --fail-on low   # exit 0 — 0 violations
```

### In CI (GitHub Actions)

```yaml
- name: Lint the tool schemas
  run: |
    curl -sSLO https://github.com/partrita/tool-schema-lint/releases/download/v0.2.0/tool-schema-lint-x86_64-unknown-linux-musl
    chmod +x tool-schema-lint-x86_64-unknown-linux-musl
    ./tool-schema-lint-x86_64-unknown-linux-musl scan mcp/tools \
      --fail-on high --format markdown --output schema-lint.md

- name: Publish the lint report
  if: always()
  run: cat schema-lint.md >> "$GITHUB_STEP_SUMMARY"
```

The step fails (exit 1) as soon as a high-severity rule fires, and the Markdown report lists each tool, rule, JSON-path location, message and evidence. Keep a `ci/ci.yml` template in this repository: **copy [`ci/ci.yml`](ci/ci.yml) to `.github/workflows/ci.yml`** to enable CI (Rust fmt, clippy, 211 tests, release build, static musl build, CLI exit-code smoke tests and a dogfood diff of the committed example reports).

## The example file

`examples/vulnerable_tools.json` is one MCP-style container (`{"tools": [...]}`) holding 8 tools: six MCP-shaped and two OpenAI-shaped, so the loader's dialect detection is exercised too.

- `lookup_customer` — `required` names a missing `org_id` (twice `customer_email`), `limit` has `default: "ten"` on an `integer`, an `include_orders` property without a description, an `enum`-only property with a duplicate `"active"`
- `search_orders` — description `"Runs stuff."`, `type: "text"`, array without `items`, 6-level nested filter, open root object
- `run_sql` — description `TODO: describe this tool`, 828-char parameter description, pattern `SELECT .*(` (invalid regex), 60-value enum, empty enum, `["10","100","unlimited"]` in an integer enum, `minimum: 1000 > maximum: 10`, default `"30"` on an integer, `"order by"` as a property name, `$ref` to a missing `$defs/ConnectionConfig`, `{}` property, `required: ["sql", "schema"]`
- `fetch.url` — invalid tool name, nested object without `additionalProperties`
- `delete_records` — no description, root schema `type: "array"`
- a tool with **no name**
- `bulk_upsert_records` — 5,900-char description (~1,610 tokens for the whole tool)
- `list_regions` — clean except it never says when to use it

`examples/clean_tools.json` holds 3 hand-written clean tools (`get_weather`, `search_flights`, `create_calendar_event` with `$defs`/`$ref`, nested objects, enums, patterns) that produce **zero** violations at `--fail-on low`.

### Actual terminal output

```text
$ tool-schema-lint scan examples/vulnerable_tools.json
tool-schema-lint 0.2.0 · examples/vulnerable_tools.json
dialect: mcp+openai · 8 tool(s) · 1 file(s)

Summary: 40 violation(s) — 11 high, 19 medium, 10 low · fail-on: high → FAIL

  TSL101 tool-name-missing                    high   x1
  TSL103 tool-description-missing             high   x1
  TSL104 tool-description-vague               high   x1
  TSL105 tool-description-placeholder         high   x1
  TSL109 tool-schema-not-object               high   x1
  TSL202 type-invalid                         high   x1
  TSL208 enum-empty                           high   x1
  TSL211 required-unknown                     high   x2
  TSL219 pattern-invalid                      high   x1
  TSL220 ref-unresolved                       high   x1
  TSL102 tool-name-invalid                    medium x1
  TSL106 tool-description-verbose             medium x1
  TSL110 tool-token-budget                    medium x1
  TSL201 type-missing                         medium x1
  TSL203 property-description-missing         medium x3
  TSL204 property-description-vague           medium x2
  TSL206 property-description-verbose         medium x1
  TSL207 enum-duplicate                       medium x2
  TSL209 enum-type-mismatch                   medium x1
  TSL213 additional-properties-unset          medium x4
  TSL214 nesting-depth                        medium x1
  TSL215 array-items-missing                  medium x1
  TSL107 tool-description-no-usage-guidance   low    x3
  TSL210 enum-large                           low    x1
  TSL212 required-duplicate                   low    x1
  TSL216 default-type-mismatch                low    x2
  TSL217 property-name-invalid                low    x1
  TSL218 constraint-bounds-conflict           low    x1
  TSL221 empty-schema                         low    x1

-- tool "lookup_customer" · tools[0] · 9 violation(s) (1 high, 6 medium, 2 low)
  [high  ] TSL211 required-unknown · tools[0].inputSchema.required
           required lists 1 name(s) that are not defined in properties: "org_id"
           evidence: ["customer_email","org_id","customer_email"]
           fix: Add the missing property under 'properties', or remove the name from 'required'.
  [medium] TSL204 property-description-vague · tools[0].inputSchema.properties.limit.description
           property description is vague (only 1 word(s)): "Max"
           evidence: Max
           fix: State the meaning, unit/format and an example (e.g. 'Maximum number of orders to return (1-100, default 20)').
  [medium] TSL203 property-description-missing · tools[0].inputSchema.properties.include_orders.description
           property "include_orders" has no description — the model has to guess what to pass
           fix: Add a one-line description with format and an example value for the property.
  [medium] TSL201 type-missing · tools[0].inputSchema.properties.filters.properties.status
           schema has no "type" (enum without a type is ambiguous) — the model cannot tell what value shape is expected
           evidence: {"description":"Order status filter, for example active or inactive.","enum":["active","inactive","active","pending"]}
           fix: Add `"type"` ("string", "integer", "boolean", "object", "array"...) to the node.
  [medium] TSL207 enum-duplicate · tools[0].inputSchema.properties.filters.properties.status.enum
           enum lists 1 value(s) more than once: "active" x2
           evidence: ["active","inactive","active","pending"]
           fix: Remove duplicate enum entries.
  [medium] TSL213 additional-properties-unset · tools[0].inputSchema.properties.filters
           object schema does not set "additionalProperties": false — the model may send arbitrary keys
           fix: Add `"additionalProperties": false` (or a schema for the values) to the object.
  [medium] TSL213 additional-properties-unset · tools[0].inputSchema
           object schema does not set "additionalProperties": false — the model may send arbitrary keys
           fix: Add `"additionalProperties": false` (or a schema for the values) to the object.
  [low   ] TSL216 default-type-mismatch · tools[0].inputSchema.properties.limit.default
           default "ten" (string) does not match "type": "integer"
           evidence: "ten"
           fix: Make 'default' match the type, or fix the type to match the default.
  [low   ] TSL212 required-duplicate · tools[0].inputSchema.required
           required lists customer_email more than once
           evidence: ["customer_email","org_id","customer_email"]
           fix: Deduplicate the 'required' array.

-- tool "search_orders" · tools[1] · 9 violation(s) (2 high, 6 medium, 1 low)
  [high  ] TSL104 tool-description-vague · tools[1].description
           tool description is vague (only 2 word(s)): "Runs stuff."
           evidence: Runs stuff.
           fix: Describe the action, the object and the result (e.g. 'Look up a customer by email and return profile, order count and last login').
  [high  ] TSL202 type-invalid · tools[1].inputSchema.properties.query.type
           invalid type "text" — allowed: string, number, integer, boolean, object, array, null
           evidence: "text"
           fix: Use one of: string, number, integer, boolean, object, array, null (or a list of them).
  [medium] TSL204 property-description-vague · tools[1].inputSchema.properties.query.description
           property description is vague (only 2 word(s)): "Search query"
           evidence: Search query
           fix: State the meaning, unit/format and an example (e.g. 'Maximum number of orders to return (1-100, default 20)').
  [medium] TSL215 array-items-missing · tools[1].inputSchema.properties.date_range
           array schema has no "items" — the model does not know the element shape
           evidence: {"type":"array"}
           fix: Add `"items": {"type": ...}` (and a description of the element) to the array.
  [medium] TSL207 enum-duplicate · tools[1].inputSchema.properties.status.enum
           enum lists 1 value(s) more than once: "pending" x2
           evidence: ["pending","paid","shipped","delivered","cancelled","refunded","pending"]
           fix: Remove duplicate enum entries.
  [medium] TSL203 property-description-missing · tools[1].inputSchema.properties.page.description
           property "page" has no description — the model has to guess what to pass
           fix: Add a one-line description with format and an example value for the property.
  [medium] TSL214 nesting-depth · tools[1].inputSchema.properties.scope.properties.deep.properties.level_a.properties.level_b.properties.level_c
           schema nesting depth 6 exceeds the limit of 5
           fix: Flatten the object (dot-separated strings, a flat list, or a separate tool).
  [medium] TSL213 additional-properties-unset · tools[1].inputSchema
           object schema does not set "additionalProperties": false — the model may send arbitrary keys
           fix: Add `"additionalProperties": false` (or a schema for the values) to the object.
  [low   ] TSL107 tool-description-no-usage-guidance · tools[1].description
           tool description never says when to use it (no "use", "call", "invoke" or "when")
           evidence: Runs stuff.
           fix: Add a trigger sentence such as 'Use when the user asks about an existing customer'.

-- tool "run_sql" · tools[2] · 14 violation(s) (5 high, 3 medium, 6 low)
  [high  ] TSL105 tool-description-placeholder · tools[2].description
           tool description still contains placeholder text "TODO"
           evidence: TODO: describe this tool
           fix: Replace the placeholder with a real description before shipping the tool.
  [high  ] TSL219 pattern-invalid · tools[2].inputSchema.properties.sql.pattern
           pattern "SELECT .*(" is not a valid regular expression (missing ), unterminated subpattern at position 9)
           evidence: SELECT .*(
           fix: Fix the regex so it compiles (test it with a regex tester first).
  [high  ] TSL208 enum-empty · tools[2].inputSchema.properties.output_format.enum
           enum is an empty list — no value can ever validate
           evidence: []
           fix: List the allowed values, or drop 'enum' and use 'type' plus a description.
  [high  ] TSL211 required-unknown · tools[2].inputSchema.required
           required lists 1 name(s) that are not defined in properties: "schema"
           evidence: ["sql","schema"]
           fix: Add the missing property under 'properties', or remove the name from 'required'.
  [high  ] TSL220 ref-unresolved · tools[2].inputSchema.properties.connection
           $ref "#/$defs/ConnectionConfig" does not resolve inside this tool schema
           evidence: #/$defs/ConnectionConfig
           fix: Add the referenced entry under $defs/definitions or correct the JSON pointer.
  [medium] TSL206 property-description-verbose · tools[2].inputSchema.properties.sql.description
           property description is 828 chars (~207 tokens), over the 300-char limit — trim 528 chars (~132 tokens)
           evidence: The SQL statement to execute against the warehouse connection. It must be a read-only SELECT statement and must not con…
           fix: Trim the description to meaning, format and constraints; move long examples elsewhere.
  [medium] TSL203 property-description-missing · tools[2].inputSchema.properties.connection.description
           property "connection" has no description — the model has to guess what to pass
           fix: Add a one-line description with format and an example value for the property.
  [medium] TSL209 enum-type-mismatch · tools[2].inputSchema.properties.row_limit.enum
           enum value(s) do not match "type": "integer": "10" (string), "100" (string), "unlimited" (string)
           evidence: ["10","100","unlimited"]
           fix: Make every enum value match the declared type (or add the missing type to 'type').
  [low   ] TSL107 tool-description-no-usage-guidance · tools[2].description
           tool description never says when to use it (no "use", "call", "invoke" or "when")
           evidence: TODO: describe this tool
           fix: Add a trigger sentence such as 'Use when the user asks about an existing customer'.
  [low   ] TSL210 enum-large · tools[2].inputSchema.properties.tables.enum
           enum lists 60 values (~166 tokens), over the 50-value limit — consider a shorter set or a separate lookup tool
           evidence: 60 values
           fix: Shrink the enum, or expose a lookup/list tool so the model fetches valid values on demand.
  [low   ] TSL218 constraint-bounds-conflict · tools[2].inputSchema.properties.row_limit.minimum
           minimum (1000) is greater than maximum (10) — no value can satisfy both
           evidence: {"maximum":10,"minimum":1000}
           fix: Swap or correct minimum/maximum, minLength/maxLength, minItems/maxItems.
  [low   ] TSL216 default-type-mismatch · tools[2].inputSchema.properties.timeout_s.default
           default "30" (string) does not match "type": "integer"
           evidence: "30"
           fix: Make 'default' match the type, or fix the type to match the default.
  [low   ] TSL217 property-name-invalid · tools[2].inputSchema.properties.order by
           property name "order by" uses characters many LLMs handle poorly — prefer snake_case
           evidence: order by
           fix: Rename the property to snake_case (letters, digits, underscore).
  [low   ] TSL221 empty-schema · tools[2].inputSchema.properties.options
           empty schema {} accepts any value — declare "type" and its properties
           evidence: {}
           fix: Declare the type and (for objects) its properties.

-- tool "fetch.url" · tools[3].function · 2 violation(s) (2 medium)
  [medium] TSL102 tool-name-invalid · tools[3].function.name
           tool name "fetch.url" is not valid — use 1-64 characters from letters, digits, "_" or "-"
           evidence: fetch.url
           fix: Rename the tool to match ^[A-Za-z0-9_-]{1,64}$ (e.g. `lookup_customer`).
  [medium] TSL213 additional-properties-unset · tools[3].function.parameters.properties.headers
           object schema does not set "additionalProperties": false — the model may send arbitrary keys
           fix: Add `"additionalProperties": false` (or a schema for the values) to the object.

-- tool "delete_records" · tools[4].function · 2 violation(s) (2 high)
  [high  ] TSL103 tool-description-missing · tools[4].function.description
           tool description is missing — the model has to guess what this tool does
           fix: Write 1-2 sentences: what the tool does, what it returns, and when to call it.
  [high  ] TSL109 tool-schema-not-object · tools[4].function.parameters.type
           input schema root type is "array", expected "object" — tool arguments must be a JSON object
           evidence: "array"
           fix: Make the root schema `{"type": "object", "properties": {...}}`.

-- tool "(unnamed)" · tools[5] · 1 violation(s) (1 high)
  [high  ] TSL101 tool-name-missing · tools[5].name
           tool name is missing or empty — the model cannot choose an unnamed tool
           fix: Give the tool a unique, descriptive name such as `search_orders`.

-- tool "bulk_upsert_records" · tools[6] · 2 violation(s) (2 medium)
  [medium] TSL106 tool-description-verbose · tools[6].description
           tool description is 5900 chars (~1475 tokens), over the 600-char limit — trim 5300 chars (~1325 tokens)
           evidence: Use this tool when the user wants to upsert a batch of customer records into the CRM in a single call; each record is m…
           fix: Trim to the essentials: what it does, when to use it, what it returns. Move examples to the tool's own docs.
  [medium] TSL110 tool-token-budget · tools[6]
           tool definition is ~1610 tokens (6440 chars), over the 1500-token budget — trim descriptions or split the tool
           evidence: 6440 chars
           fix: Shorten descriptions, shrink enums, or split the tool into smaller focused tools.

-- tool "list_regions" · tools[7] · 1 violation(s) (1 low)
  [low   ] TSL107 tool-description-no-usage-guidance · tools[7].description
           tool description never says when to use it (no "use", "call", "invoke" or "when")
           evidence: Returns the available deployment regions with their latency tier and current maintenance window.
           fix: Add a trigger sentence such as 'Use when the user asks about an existing customer'.

Result: FAIL — 11 violation(s) at or above 'high' (exit 1)
```

The exact files produced by the command above are committed as [`examples/report.txt`](examples/report.txt), [`examples/report.md`](examples/report.md) and [`examples/report.json`](examples/report.json).

### Clean file → exit 0

```text
$ tool-schema-lint scan examples/clean_tools.json --fail-on low
tool-schema-lint 0.2.0 · examples/clean_tools.json
dialect: mcp · 3 tool(s) · 1 file(s)

Summary: no violations · fail-on: high → PASS

-- tool "get_weather" · tools[0] · clean

-- tool "search_flights" · tools[1] · clean

-- tool "create_calendar_event" · tools[2] · clean

Result: PASS — 0 violation(s) at or above 'high' (exit 0)
```

### Markdown output (`--format markdown`)

Ideal for `$GITHUB_STEP_SUMMARY` or a PR comment (excerpt — the committed [`examples/report.md`](examples/report.md) has all 8 tools):

```markdown
## tool-schema-lint: ❌ FAIL (40 violation(s))

`examples/vulnerable_tools.json` · dialect `mcp+openai` · 8 tool(s) · 1 file(s) · fail-on `high` · exit `1`

| Severity | Count |
|---|---|
| 🔴 high | 11 |
| 🟠 medium | 19 |
…
### `lookup_customer` — 9 violation(s)

`tools[0]` · dialect `mcp` · ~189 tokens

| Severity | Rule | Location | Message | Evidence |
|---|---|---|---|---|
| 🔴 high | `TSL211` required-unknown | `tools[0].inputSchema.required` | required lists 1 name(s) that are not defined in properties: "org_id" | `["customer_email","org_id","customer_email"]` |
| 🟠 medium | `TSL204` property-description-vague | `tools[0].inputSchema.properties.limit.description` | property description is vague (only 1 word(s)): "Max" | `Max` |
| 🟠 medium | `TSL203` property-description-missing | `tools[0].inputSchema.properties.include_orders.description` | property "include_orders" has no description — the model has to guess what to pass | — |
| 🟠 medium | `TSL201` type-missing | `tools[0].inputSchema.properties.filters.properties.status` | schema has no "type" (enum without a type is ambiguous) — the model cannot tell what value shape is expected | `{"description":"Order status filter, for example active or …` |
| 🟠 medium | `TSL207` enum-duplicate | `tools[0].inputSchema.properties.filters.properties.status.enum` | enum lists 1 value(s) more than once: "active" x2 | `["active","inactive","active","pending"]` |
| 🟠 medium | `TSL213` additional-properties-unset | `tools[0].inputSchema.properties.filters` | object schema does not set "additionalProperties": false — the model may send arbitrary keys | — |
| 🟠 medium | `TSL213` additional-properties-unset | `tools[0].inputSchema` | object schema does not set "additionalProperties": false — the model may send arbitrary keys | — |
| 🟡 low | `TSL216` default-type-mismatch | `tools[0].inputSchema.properties.limit.default` | default "ten" (string) does not match "type": "integer" | `"ten"` |
| 🟡 low | `TSL212` required-duplicate | `tools[0].inputSchema.required` | required lists customer_email more than once | `["customer_email","org_id","customer_email"]` |
```

### JSON output (`--format json`)

Excerpt — the real [`examples/report.json`](examples/report.json) has all 40 violations, every rule count and every tool:

```json
{
  "tool": "tool-schema-lint",
  "version": "0.2.0",
  "target": "examples/vulnerable_tools.json",
  "fail_on": "high",
  "status": "fail",
  "exit_code": 1,
  "summary": {
    "files": 1,
    "files_skipped": 0,
    "tools": 8,
    "violations": 40,
    "failing": 11,
    "by_severity": {
      "high": 11,
      "medium": 19,
      "low": 10
    },
    "by_rule": [
      {
        "id": "TSL101",
        "name": "tool-name-missing",
        "severity": "high",
        "count": 1
      },
      {
        "id": "TSL103",
        "name": "tool-description-missing",
        "severity": "high",
        "count": 1
      },
      {
        "id": "TSL104",
        "name": "tool-description-vague",
        "severity": "high",
        "count": 1
      },
      "… (29 more; full list in examples/report.json)"
    ],
    "token_estimate": {
      "total": 3044,
      "over_budget": 1325
    }
  },
  "tools": [
    {
      "name": "lookup_customer",
      "pointer": "tools[0]",
      "file": "examples/vulnerable_tools.json",
      "dialect": "mcp",
      "violations": 9,
      "highest": "high",
      "tokens": 189
    },
    {
      "name": "search_orders",
      "pointer": "tools[1]",
      "file": "examples/vulnerable_tools.json",
      "dialect": "mcp",
      "violations": 9,
      "highest": "high",
      "tokens": 354
    },
    {
      "name": "run_sql",
      "pointer": "tools[2]",
      "file": "examples/vulnerable_tools.json",
      "dialect": "mcp",
      "violations": 14,
      "highest": "high",
      "tokens": 589
    },
    {
      "name": "fetch.url",
      "pointer": "tools[3].function",
      "file": "examples/vulnerable_tools.json",
      "dialect": "openai",
      "violations": 2,
      "highest": "medium",
      "tokens": 126
    },
    {
      "name": "delete_records",
      "pointer": "tools[4].function",
      "file": "examples/vulnerable_tools.json",
      "dialect": "openai",
      "violations": 2,
      "highest": "high",
      "tokens": 33
    },
    {
      "name": "",
      "pointer": "tools[5]",
      "file": "examples/vulnerable_tools.json",
      "dialect": "mcp",
      "violations": 1,
      "highest": "high",
      "tokens": 89
    },
    {
      "name": "bulk_upsert_records",
      "pointer": "tools[6]",
      "file": "examples/vulnerable_tools.json",
      "dialect": "mcp",
      "violations": 2,
      "highest": "medium",
      "tokens": 1610
    },
    {
      "name": "list_regions",
      "pointer": "tools[7]",
      "file": "examples/vulnerable_tools.json",
      "dialect": "mcp",
      "violations": 1,
      "highest": "low",
      "tokens": 54
    }
  ],
  "violations": [
    {
      "rule": "TSL211",
      "name": "required-unknown",
      "severity": "high",
      "category": "required",
      "tool": "lookup_customer",
      "file": "examples/vulnerable_tools.json",
      "location": "tools[0].inputSchema.required",
      "message": "required lists 1 name(s) that are not defined in properties: \"org_id\"",
      "evidence": "[\"customer_email\",\"org_id\",\"customer_email\"]",
      "hint": "Add the missing property under 'properties', or remove the name from 'required'."
    },
    {
      "rule": "TSL204",
      "name": "property-description-vague",
      "severity": "medium",
      "category": "description",
      "tool": "lookup_customer",
      "file": "examples/vulnerable_tools.json",
      "location": "tools[0].inputSchema.properties.limit.description",
      "message": "property description is vague (only 1 word(s)): \"Max\"",
      "evidence": "Max",
      "hint": "State the meaning, unit/format and an example (e.g. 'Maximum number of orders to return (1-100, default 20)')."
    },
    "… (38 more; full list in examples/report.json)"
  ]
}
```

## Rules

Run `tool-schema-lint rules` (or `--format json|markdown`, `--severity high`) to print this catalog from the binary.

| ID | Severity | Category | Rule | What it catches |
|---|---|---|---|---|
| `TSL101` | 🔴 high | tool | tool-name-missing | Tool has no name. |
| `TSL102` | 🟠 medium | tool | tool-name-invalid | Tool name uses characters outside [A-Za-z0-9_-] or is too long. |
| `TSL103` | 🔴 high | description | tool-description-missing | Tool description is missing or empty. |
| `TSL104` | 🔴 high | description | tool-description-vague | Tool description is too short or uses filler words ('Runs stuff', 'Get data'). |
| `TSL105` | 🔴 high | description | tool-description-placeholder | Tool description still contains placeholder text (TODO, TBD, FIXME...). |
| `TSL106` | 🟠 medium | description | tool-description-verbose | Tool description is longer than the character budget. |
| `TSL107` | 🟡 low | description | tool-description-no-usage-guidance | Tool description never says when to use it. |
| `TSL108` | 🔴 high | schema | tool-schema-missing | Tool has no input schema (inputSchema / parameters / input_schema). |
| `TSL109` | 🔴 high | schema | tool-schema-not-object | Input schema is not a JSON object (or its root type is not 'object'). |
| `TSL110` | 🟠 medium | budget | tool-token-budget | Whole tool definition exceeds the token budget. |
| `TSL201` | 🟠 medium | type | type-missing | Schema node does not declare a 'type'. |
| `TSL202` | 🔴 high | type | type-invalid | 'type' is not a valid JSON Schema type. |
| `TSL203` | 🟠 medium | description | property-description-missing | A property has no description. |
| `TSL204` | 🟠 medium | description | property-description-vague | A property description is too short or uses filler words. |
| `TSL205` | 🔴 high | description | property-description-placeholder | A property description still contains placeholder text. |
| `TSL206` | 🟠 medium | description | property-description-verbose | A property description is longer than the character budget. |
| `TSL207` | 🟠 medium | enum | enum-duplicate | 'enum' lists the same value more than once. |
| `TSL208` | 🔴 high | enum | enum-empty | 'enum' is empty or not a list. |
| `TSL209` | 🟠 medium | enum | enum-type-mismatch | An enum value does not match the declared 'type'. |
| `TSL210` | 🟡 low | enum | enum-large | 'enum' has more values than the configured limit. |
| `TSL211` | 🔴 high | required | required-unknown | 'required' names a property that is not defined in 'properties'. |
| `TSL212` | 🟡 low | required | required-duplicate | 'required' lists the same property more than once. |
| `TSL213` | 🟠 medium | schema | additional-properties-unset | Object schema does not close additionalProperties (or sets it to true). |
| `TSL214` | 🟠 medium | schema | nesting-depth | Schema nesting is deeper than the configured limit. |
| `TSL215` | 🟠 medium | schema | array-items-missing | Array schema does not declare 'items'. |
| `TSL216` | 🟡 low | schema | default-type-mismatch | 'default' value does not match the declared type. |
| `TSL217` | 🟡 low | schema | property-name-invalid | Property name uses spaces or unusual characters. |
| `TSL218` | 🟡 low | schema | constraint-bounds-conflict | A minimum bound is greater than its maximum bound. |
| `TSL219` | 🔴 high | schema | pattern-invalid | 'pattern' is not a valid regular expression. |
| `TSL220` | 🔴 high | schema | ref-unresolved | $ref points to a definition that does not exist. |
| `TSL221` | 🟡 low | schema | empty-schema | Schema node is an empty object {}. |

## CLI reference

```text
tool-schema-lint scan TARGET [options]
tool-schema-lint rules [--format text|json|markdown] [--severity high|medium|low] [--output FILE]
tool-schema-lint version
```

| Option | Default | Description |
|---|---|---|
| `TARGET` | — | A `.json` / `.jsonl` / `.ndjson` tool file, or a directory searched recursively (hidden and vendored folders such as `node_modules`, `.venv`, `__pycache__` are skipped) |
| `--format text\|json\|markdown` | `text` | Report format |
| `--fail-on high\|medium\|low` | `high` | Exit 1 when at least one violation at or above this severity exists |
| `--output FILE` | — | Also write the report to `FILE` (always plain, never ANSI-colored) |
| `--quiet` | off | Do not print the report to stdout (useful with `--output` in CI) |
| `--no-color` | off | Disable ANSI colors in text output (also honors `NO_COLOR` and `TERM=dumb`) |
| `--ignore RULE_ID` | — | Ignore a rule, e.g. `--ignore TSL210` (repeatable, case-insensitive) |
| `--max-tool-desc-chars N` | `600` | Character budget for a tool description (`TSL106`) |
| `--max-param-desc-chars N` | `300` | Character budget for a property description (`TSL206`) |
| `--max-tool-tokens N` | `1500` | Token budget for a whole tool definition (`TSL110`) |
| `--max-depth N` | `5` | Maximum schema nesting depth, root schema = depth 1 (`TSL214`) |
| `--max-enum-values N` | `50` | Maximum number of enum values (`TSL210`) |
| `--min-vague-words N` | `3` | Descriptions shorter than this many words are vague (`TSL104`/`TSL204`) |
| `--version` | — | Print the version |

**Exit codes:** `0` no violation at or above `--fail-on` · `1` violations found · `2` input/usage error (missing path, malformed JSON, no tool definitions, unknown rule id, unwritable `--output`).

## Input formats

| Dialect | Shape | Pointer used in reports |
|---|---|---|
| `mcp` | `{"tools": [{"name", "description", "inputSchema"}]}` (also `"functions"`) | `tools[0]` |
| `openai` | `[{"type": "function", "function": {"name", "description", "parameters"}}]` or `{"tools": [...]}` | `[0].function` / `tools[0].function` |
| `openai` (Responses) | `{"type": "function", "name", "description", "parameters"}` | *(root)* |
| `anthropic` | `{"name", "description", "input_schema"}` | *(root)* |
| `flat` | `{"name", "description", "parameters"}` | *(root)* |
| `map` | `{"get_weather": {"description", "inputSchema"}}` | `get_weather` |
| `jsonl` / `ndjson` | one tool (or one container item) per line | `line 4` |

- A directory scan reads every `.json`, `.jsonl` and `.ndjson` file; files that are valid JSON but not tool definitions (e.g. `package.json`) are listed as *skipped* instead of failing the run. **Malformed JSON is always exit 2**, with the file, line and column.
- A dict only counts as a tool when it carries a schema key, a `name` plus `description`, or a `function` wrapper — so `package.json` or a previous `report.json` from this linter is skipped, never linted as a tool.
- A single file must contain at least one tool definition, otherwise exit 2 with the list of accepted shapes.
- `tools[n].inputSchema.properties.foo` style locations work for every dialect (the property name is appended verbatim, e.g. `properties.order by`).

## How each rule is computed

- **Vagueness (`TSL104`, `TSL204`)** — a description is vague when it has fewer than `--min-vague-words` words (default 3) *or* matches a filler phrase such as `Runs stuff`, `does something`, `a helper tool`, `works as expected`. Korean/CJK descriptions are counted at ~2 characters per word instead of whitespace tokens, so `"날씨 조회"` is flagged while `"도시 이름으로 현재 날씨를 조회합니다"` is not.
- **Placeholders (`TSL105`, `TSL205`)** — word-boundary match for `TODO`, `TBD`, `FIXME`, `XXX`, `placeholder`, `lorem ipsum`, `WIP`, `work in progress`, `coming soon`, `description here`, `your description`, `to be done/defined/filled` (case-insensitive).
- **Usage guidance (`TSL107`)** — the tool description must contain one of `use`, `uses`, `used`, `using`, `call`, `invoke`, `when`, `whenever`.
- **Verbosity (`TSL106`, `TSL206`, `TSL110`, `TSL210`)** — character/token limits are **exclusive**: a description of exactly 600 chars passes `--max-tool-desc-chars 600`. Tokens are estimated as `ceil(chars / 4)` over the compact JSON of the description or the whole tool definition; reports show both the measured value and the excess to trim.
- **Types (`TSL201`, `TSL202`, `TSL209`, `TSL216`)** — valid types are `string`, `number`, `integer`, `boolean`, `object`, `array`, `null` (a list of them is allowed). Enum values and `default` are checked against the declared type with JSON typing (`true` is not an integer, `1` is a number, etc.).
- **Nesting depth (`TSL214`)** — the root `inputSchema` is depth 1; each `properties.*`, `items`, `additionalProperties` schema and `anyOf/oneOf/allOf` branch adds 1. The first node past the limit is reported and its subtree is not walked again.
- **`additionalProperties` (`TSL213`)** — applies to every object node (`type: "object"` or a node with `properties`). Unset → flagged; `true` → flagged; `false` or a schema → accepted.
- **`$ref` (`TSL220`)** — local JSON pointers (`#/...`) are resolved against the tool's own schema root; external refs (`https://…`) are ignored because the lint runs offline.
- **Severity ordering** — within a tool, findings are sorted high → medium → low, then by discovery order; tools keep file order. `--fail-on` sets the exit-code threshold only (`high` is the default), all findings are still reported.

## Benchmarks (Python v0.1.0 → Rust v0.2.0)

Warm median of 3 runs per workload, byte-identical stdout/exit codes (version string normalised); scripts and
raw results in the migration workspace (`bench_batch9_tsl.py`, `bench_results_tool_schema_lint.json`).
Synthetic deterministic dataset (seed 20261230): `big_tools.json` — 2,500 mixed MCP/OpenAI/Anthropic tool
definitions, 6.37 MB; `big_tools.jsonl` — 6,000 compact tool lines, 8.19 MB; `tools_dir/` — 300 files,
2,400 tools, 5.07 MB.

| Workload | Python v0.1.0 | Rust v0.2.0 | Speed-up |
|---|---:|---:|---:|
| `scan big_tools.json` text (7.0 MB out) | 1.453 s | 0.313 s | **4.6×** |
| `scan big_tools.json --format json` (12.3 MB out) | 1.577 s | 0.354 s | **4.5×** |
| `scan big_tools.json --format markdown` (4.7 MB out) | 1.425 s | 0.335 s | **4.3×** |
| `scan big_tools.json --fail-on low --quiet` | 1.393 s | 0.295 s | **4.7×** |
| `scan big_tools.json --ignore TSL107 --ignore TSL210 --format json` | 1.483 s | 0.347 s | **4.3×** |
| `scan tools_dir --format json` (300 files, 12.1 MB out) | 1.452 s | 0.329 s | **4.4×** |
| `scan tools_dir` text (6.5 MB out) | 1.252 s | 0.264 s | **4.8×** |
| `scan big_tools.jsonl --format json` (6,000 lines, 29.2 MB out) | 7.002 s | 0.947 s | **7.4×** |
| `rules --format json` | 0.0384 s | 0.0007 s | **55.5×** |
| `version` (process startup) | 0.0392 s | 0.0005 s | **80.4×** |

## Parity with v0.1.0

The Python-vs-Rust parity harness ran **323 cases: 318 byte-identical** (stdout, stderr, exit codes and
generated files) and 5 documented differences:

- **Deliberate (3 cases):** long options must be spelled out in full (argparse's unambiguous-prefix
  abbreviation, e.g. `--form json`, `--max-d 2`, `--fail low`, is not supported → `unrecognized arguments`).
- **Known (1 case):** `\N{...}` regex character names are accepted without the Unicode name database
  (CPython rejects unknown names with `undefined character name`; `TSL219` message differs only for bogus names).
- **Known (1 case):** JSON nested beyond 512 levels returns a clean JSON error (exit 2) instead of a Python
  `RecursionError` traceback (exit 1).

One further input-level detail outside those cases: lone UTF-16 surrogate escapes in JSON strings decode to
U+FFFD (Rust strings are UTF-8; paired surrogates combine normally like Python).

Everything else — including every rule message, evidence and fix hint, the text/Markdown/JSON reports,
`rules` output, argparse help/usage/error wording (verbatim 80-column help), `JSONDecodeError`
messages/positions, `UnicodeDecodeError`/`OSError` wording, ANSI color on a pseudo-TTY (and `NO_COLOR` /
`TERM=dumb` / `--output`), `re.compile` error messages for invalid `pattern` values, CRLF/BOM/Unicode
files, symlinked/hidden/vendored directories and `--output` file contents — matches byte-for-byte.

`pattern` validation (`TSL219`) is a small in-crate CPython-compatible `re` syntax validator (`src/pyre.rs`)
so Python-only constructs (look-around, backreferences, conditionals) are accepted like Python does and
invalid patterns print the same `re.error` text, e.g. `missing ), unterminated subpattern at position 9`.

## Development

```bash
git clone https://github.com/partrita/tool-schema-lint && cd tool-schema-lint
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test                                  # 211 tests
cargo build --release --target x86_64-unknown-linux-musl

# regenerate the committed example reports (dogfood)
BIN=target/x86_64-unknown-linux-musl/release/tool-schema-lint
$BIN scan examples/vulnerable_tools.json --quiet --output examples/report.txt
$BIN scan examples/vulnerable_tools.json --format markdown --quiet --output examples/report.md
$BIN scan examples/vulnerable_tools.json --format json --quiet --output examples/report.json
$BIN scan examples/clean_tools.json --quiet --output examples/clean_report.txt

# regenerate examples/vulnerable_tools.json + clean_tools.json (optional, Python 3 stdlib only)
python3 scripts/make_examples.py
```

GitHub Actions CI is defined in [`ci/ci.yml`](ci/ci.yml) — copy it to `.github/workflows/ci.yml` to enable the workflow (and the badge at the top of this README).

Layout:

```text
src/
  lib.rs          crate root + VERSION
  main.rs         binary entry point
  cli.rs          argparse-compatible CLI (scan, rules, version), thresholds, exit codes
  helptext.rs     verbatim --help texts and usage lines
  config.rs       LintConfig thresholds and defaults
  loader.rs       file discovery, dialect detection, JSON/JSONL parsing -> Tool objects
  rules.rs        the 31-rule catalog (id, name, severity, summary, why, fix)
  checks.rs       rule implementations, schema walker, report assembly
  render.rs       text / Markdown / JSON renderers for reports and the rule catalog
  json.rs         in-crate Python-compatible JSON parser/serializer (JSONDecodeError wording, float repr)
  pytext.rs       Python str/Path/UTF-8/OSError semantics
  pyre.rs         CPython-compatible `re` pattern syntax validator (TSL219)
  printable_table.rs  Unicode printable ranges for Python repr(str)
examples/         vulnerable_tools.json, clean_tools.json + committed report.txt/.md/.json
scripts/          make_examples.py (deterministic example JSON generator)
tests/            cargo integration suite (checks, loader, render, cli, examples; 211 tests total)
```

## Roadmap

- [x] Single static binary releases (v0.2.0, Rust — x86_64 Linux musl)
- [ ] `--config tool-schema-lint.toml` for per-repository budgets and rule ignores
- [ ] Follow `$ref` into `$defs` to lint the referenced schemas themselves
- [ ] YAML input (OpenAPI-style tool files)
- [ ] `--baseline` to ratchet: fail only on *new* violations
- [ ] Diff-friendly `--format github` annotations (`::error file=…,line=…`)
- [ ] Publish to crates.io (`cargo install tool-schema-lint`) and a reusable GitHub Action

## License

MIT © 2026 Taeyoon Kim — see [LICENSE](LICENSE).
