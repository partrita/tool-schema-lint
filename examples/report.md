## tool-schema-lint: ❌ FAIL (40 violation(s))

`examples/vulnerable_tools.json` · dialect `mcp+openai` · 8 tool(s) · 1 file(s) · fail-on `high` · exit `1`

| Severity | Count |
|---|---|
| 🔴 high | 11 |
| 🟠 medium | 19 |
| 🟡 low | 10 |

### Violations by rule

| Rule | Severity | Count | What it catches |
|---|---|---|---|
| `TSL101` tool-name-missing | 🔴 high | 1 | Tool has no name. |
| `TSL103` tool-description-missing | 🔴 high | 1 | Tool description is missing or empty. |
| `TSL104` tool-description-vague | 🔴 high | 1 | Tool description is too short or uses filler words ('Runs stuff', 'Get data'). |
| `TSL105` tool-description-placeholder | 🔴 high | 1 | Tool description still contains placeholder text (TODO, TBD, FIXME...). |
| `TSL109` tool-schema-not-object | 🔴 high | 1 | Input schema is not a JSON object (or its root type is not 'object'). |
| `TSL202` type-invalid | 🔴 high | 1 | 'type' is not a valid JSON Schema type. |
| `TSL208` enum-empty | 🔴 high | 1 | 'enum' is empty or not a list. |
| `TSL211` required-unknown | 🔴 high | 2 | 'required' names a property that is not defined in 'properties'. |
| `TSL219` pattern-invalid | 🔴 high | 1 | 'pattern' is not a valid regular expression. |
| `TSL220` ref-unresolved | 🔴 high | 1 | $ref points to a definition that does not exist. |
| `TSL102` tool-name-invalid | 🟠 medium | 1 | Tool name uses characters outside [A-Za-z0-9_-] or is too long. |
| `TSL106` tool-description-verbose | 🟠 medium | 1 | Tool description is longer than the character budget. |
| `TSL110` tool-token-budget | 🟠 medium | 1 | Whole tool definition exceeds the token budget. |
| `TSL201` type-missing | 🟠 medium | 1 | Schema node does not declare a 'type'. |
| `TSL203` property-description-missing | 🟠 medium | 3 | A property has no description. |
| `TSL204` property-description-vague | 🟠 medium | 2 | A property description is too short or uses filler words. |
| `TSL206` property-description-verbose | 🟠 medium | 1 | A property description is longer than the character budget. |
| `TSL207` enum-duplicate | 🟠 medium | 2 | 'enum' lists the same value more than once. |
| `TSL209` enum-type-mismatch | 🟠 medium | 1 | An enum value does not match the declared 'type'. |
| `TSL213` additional-properties-unset | 🟠 medium | 4 | Object schema does not close additionalProperties (or sets it to true). |
| `TSL214` nesting-depth | 🟠 medium | 1 | Schema nesting is deeper than the configured limit. |
| `TSL215` array-items-missing | 🟠 medium | 1 | Array schema does not declare 'items'. |
| `TSL107` tool-description-no-usage-guidance | 🟡 low | 3 | Tool description never says when to use it. |
| `TSL210` enum-large | 🟡 low | 1 | 'enum' has more values than the configured limit. |
| `TSL212` required-duplicate | 🟡 low | 1 | 'required' lists the same property more than once. |
| `TSL216` default-type-mismatch | 🟡 low | 2 | 'default' value does not match the declared type. |
| `TSL217` property-name-invalid | 🟡 low | 1 | Property name uses spaces or unusual characters. |
| `TSL218` constraint-bounds-conflict | 🟡 low | 1 | A minimum bound is greater than its maximum bound. |
| `TSL221` empty-schema | 🟡 low | 1 | Schema node is an empty object {}. |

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

### `search_orders` — 9 violation(s)

`tools[1]` · dialect `mcp` · ~354 tokens

| Severity | Rule | Location | Message | Evidence |
|---|---|---|---|---|
| 🔴 high | `TSL104` tool-description-vague | `tools[1].description` | tool description is vague (only 2 word(s)): "Runs stuff." | `Runs stuff.` |
| 🔴 high | `TSL202` type-invalid | `tools[1].inputSchema.properties.query.type` | invalid type "text" — allowed: string, number, integer, boolean, object, array, null | `"text"` |
| 🟠 medium | `TSL204` property-description-vague | `tools[1].inputSchema.properties.query.description` | property description is vague (only 2 word(s)): "Search query" | `Search query` |
| 🟠 medium | `TSL215` array-items-missing | `tools[1].inputSchema.properties.date_range` | array schema has no "items" — the model does not know the element shape | `{"type":"array"}` |
| 🟠 medium | `TSL207` enum-duplicate | `tools[1].inputSchema.properties.status.enum` | enum lists 1 value(s) more than once: "pending" x2 | `["pending","paid","shipped","delivered","cancelled","refund…` |
| 🟠 medium | `TSL203` property-description-missing | `tools[1].inputSchema.properties.page.description` | property "page" has no description — the model has to guess what to pass | — |
| 🟠 medium | `TSL214` nesting-depth | `tools[1].inputSchema.properties.scope.properties.deep.properties.leve…` | schema nesting depth 6 exceeds the limit of 5 | — |
| 🟠 medium | `TSL213` additional-properties-unset | `tools[1].inputSchema` | object schema does not set "additionalProperties": false — the model may send arbitrary keys | — |
| 🟡 low | `TSL107` tool-description-no-usage-guidance | `tools[1].description` | tool description never says when to use it (no "use", "call", "invoke" or "when") | `Runs stuff.` |

### `run_sql` — 14 violation(s)

`tools[2]` · dialect `mcp` · ~589 tokens

| Severity | Rule | Location | Message | Evidence |
|---|---|---|---|---|
| 🔴 high | `TSL105` tool-description-placeholder | `tools[2].description` | tool description still contains placeholder text "TODO" | `TODO: describe this tool` |
| 🔴 high | `TSL219` pattern-invalid | `tools[2].inputSchema.properties.sql.pattern` | pattern "SELECT .*(" is not a valid regular expression (missing ), unterminated subpattern at position 9) | `SELECT .*(` |
| 🔴 high | `TSL208` enum-empty | `tools[2].inputSchema.properties.output_format.enum` | enum is an empty list — no value can ever validate | `[]` |
| 🔴 high | `TSL211` required-unknown | `tools[2].inputSchema.required` | required lists 1 name(s) that are not defined in properties: "schema" | `["sql","schema"]` |
| 🔴 high | `TSL220` ref-unresolved | `tools[2].inputSchema.properties.connection` | $ref "#/$defs/ConnectionConfig" does not resolve inside this tool schema | `#/$defs/ConnectionConfig` |
| 🟠 medium | `TSL206` property-description-verbose | `tools[2].inputSchema.properties.sql.description` | property description is 828 chars (~207 tokens), over the 300-char limit — trim 528 chars (~132 tokens) | `The SQL statement to execute against the warehouse connecti…` |
| 🟠 medium | `TSL203` property-description-missing | `tools[2].inputSchema.properties.connection.description` | property "connection" has no description — the model has to guess what to pass | — |
| 🟠 medium | `TSL209` enum-type-mismatch | `tools[2].inputSchema.properties.row_limit.enum` | enum value(s) do not match "type": "integer": "10" (string), "100" (string), "unlimited" (string) | `["10","100","unlimited"]` |
| 🟡 low | `TSL107` tool-description-no-usage-guidance | `tools[2].description` | tool description never says when to use it (no "use", "call", "invoke" or "when") | `TODO: describe this tool` |
| 🟡 low | `TSL210` enum-large | `tools[2].inputSchema.properties.tables.enum` | enum lists 60 values (~166 tokens), over the 50-value limit — consider a shorter set or a separate lookup tool | `60 values` |
| 🟡 low | `TSL218` constraint-bounds-conflict | `tools[2].inputSchema.properties.row_limit.minimum` | minimum (1000) is greater than maximum (10) — no value can satisfy both | `{"maximum":10,"minimum":1000}` |
| 🟡 low | `TSL216` default-type-mismatch | `tools[2].inputSchema.properties.timeout_s.default` | default "30" (string) does not match "type": "integer" | `"30"` |
| 🟡 low | `TSL217` property-name-invalid | `tools[2].inputSchema.properties.order by` | property name "order by" uses characters many LLMs handle poorly — prefer snake_case | `order by` |
| 🟡 low | `TSL221` empty-schema | `tools[2].inputSchema.properties.options` | empty schema {} accepts any value — declare "type" and its properties | `{}` |

### `fetch.url` — 2 violation(s)

`tools[3].function` · dialect `openai` · ~126 tokens

| Severity | Rule | Location | Message | Evidence |
|---|---|---|---|---|
| 🟠 medium | `TSL102` tool-name-invalid | `tools[3].function.name` | tool name "fetch.url" is not valid — use 1-64 characters from letters, digits, "_" or "-" | `fetch.url` |
| 🟠 medium | `TSL213` additional-properties-unset | `tools[3].function.parameters.properties.headers` | object schema does not set "additionalProperties": false — the model may send arbitrary keys | — |

### `delete_records` — 2 violation(s)

`tools[4].function` · dialect `openai` · ~33 tokens

| Severity | Rule | Location | Message | Evidence |
|---|---|---|---|---|
| 🔴 high | `TSL103` tool-description-missing | `tools[4].function.description` | tool description is missing — the model has to guess what this tool does | — |
| 🔴 high | `TSL109` tool-schema-not-object | `tools[4].function.parameters.type` | input schema root type is "array", expected "object" — tool arguments must be a JSON object | `"array"` |

### `(unnamed)` — 1 violation(s)

`tools[5]` · dialect `mcp` · ~89 tokens

| Severity | Rule | Location | Message | Evidence |
|---|---|---|---|---|
| 🔴 high | `TSL101` tool-name-missing | `tools[5].name` | tool name is missing or empty — the model cannot choose an unnamed tool | — |

### `bulk_upsert_records` — 2 violation(s)

`tools[6]` · dialect `mcp` · ~1610 tokens

| Severity | Rule | Location | Message | Evidence |
|---|---|---|---|---|
| 🟠 medium | `TSL106` tool-description-verbose | `tools[6].description` | tool description is 5900 chars (~1475 tokens), over the 600-char limit — trim 5300 chars (~1325 tokens) | `Use this tool when the user wants to upsert a batch of cust…` |
| 🟠 medium | `TSL110` tool-token-budget | `tools[6]` | tool definition is ~1610 tokens (6440 chars), over the 1500-token budget — trim descriptions or split the tool | `6440 chars` |

### `list_regions` — 1 violation(s)

`tools[7]` · dialect `mcp` · ~54 tokens

| Severity | Rule | Location | Message | Evidence |
|---|---|---|---|---|
| 🟡 low | `TSL107` tool-description-no-usage-guidance | `tools[7].description` | tool description never says when to use it (no "use", "call", "invoke" or "when") | `Returns the available deployment regions with their latency…` |
