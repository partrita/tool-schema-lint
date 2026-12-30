//! Rule catalog for tool-schema-lint.
//!
//! Every rule has a stable ID (``TSL###``), a fixed severity and a short
//! explanation of why it matters, plus a concrete fix hint that is printed with
//! each finding.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub id: &'static str,
    pub name: &'static str,
    pub severity: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub why: &'static str,
    pub fix: &'static str,
}

/// Severity rank: `low` = 1, `medium` = 2, `high` = 3.
pub fn severity_order(severity: &str) -> i32 {
    match severity {
        "low" => 1,
        "medium" => 2,
        "high" => 3,
        _ => 0,
    }
}

pub const SEVERITIES: [&str; 3] = ["high", "medium", "low"];

pub const RULES: &[Rule] = &[
    // ------------------------------------------------------------------ tool header
    Rule {
        id: "TSL101",
        name: "tool-name-missing",
        severity: "high",
        category: "tool",
        summary: "Tool has no name.",
        why: "A tool without a name cannot be selected or called reliably by an LLM.",
        fix: "Give the tool a unique, descriptive name such as `search_orders`.",
    },
    Rule {
        id: "TSL102",
        name: "tool-name-invalid",
        severity: "medium",
        category: "tool",
        summary: "Tool name uses characters outside [A-Za-z0-9_-] or is too long.",
        why: "OpenAI and Anthropic both require tool names to be 1-64 characters of letters, digits, '_' or '-'.",
        fix: "Rename the tool to match ^[A-Za-z0-9_-]{1,64}$ (e.g. `lookup_customer`).",
    },
    Rule {
        id: "TSL103",
        name: "tool-description-missing",
        severity: "high",
        category: "description",
        summary: "Tool description is missing or empty.",
        why: "The description is the model's only clue for when to pick this tool; without it selection is guesswork.",
        fix: "Write 1-2 sentences: what the tool does, what it returns, and when to call it.",
    },
    Rule {
        id: "TSL104",
        name: "tool-description-vague",
        severity: "high",
        category: "description",
        summary: "Tool description is too short or uses filler words ('Runs stuff', 'Get data').",
        why: "Vague descriptions make models pick the wrong tool or invent arguments.",
        fix: "Describe the action, the object and the result (e.g. 'Look up a customer by email and return profile, order count and last login').",
    },
    Rule {
        id: "TSL105",
        name: "tool-description-placeholder",
        severity: "high",
        category: "description",
        summary: "Tool description still contains placeholder text (TODO, TBD, FIXME...).",
        why: "A placeholder is worse than no description: the model treats the word 'TODO' as guidance.",
        fix: "Replace the placeholder with a real description before shipping the tool.",
    },
    Rule {
        id: "TSL106",
        name: "tool-description-verbose",
        severity: "medium",
        category: "description",
        summary: "Tool description is longer than the character budget.",
        why: "Every tool description is sent on every request; long prose burns prompt tokens and dilutes attention.",
        fix: "Trim to the essentials: what it does, when to use it, what it returns. Move examples to the tool's own docs.",
    },
    Rule {
        id: "TSL107",
        name: "tool-description-no-usage-guidance",
        severity: "low",
        category: "description",
        summary: "Tool description never says when to use it.",
        why: "Descriptions that state 'Use when ...' measurably improve tool-selection accuracy.",
        fix: "Add a trigger sentence such as 'Use when the user asks about an existing customer'.",
    },
    Rule {
        id: "TSL108",
        name: "tool-schema-missing",
        severity: "high",
        category: "schema",
        summary: "Tool has no input schema (inputSchema / parameters / input_schema).",
        why: "Without an argument schema the model guesses parameter names and types.",
        fix: "Add `\"inputSchema\": {\"type\": \"object\", \"properties\": {...}, \"additionalProperties\": false}`.",
    },
    Rule {
        id: "TSL109",
        name: "tool-schema-not-object",
        severity: "high",
        category: "schema",
        summary: "Input schema is not a JSON object (or its root type is not 'object').",
        why: "Tool-call arguments are always a JSON object; array or scalar roots are rejected by most runtimes.",
        fix: "Make the root schema `{\"type\": \"object\", \"properties\": {...}}`.",
    },
    Rule {
        id: "TSL110",
        name: "tool-token-budget",
        severity: "medium",
        category: "budget",
        summary: "Whole tool definition exceeds the token budget.",
        why: "Tool definitions are resent with every request; oversized tools crowd out the conversation.",
        fix: "Shorten descriptions, shrink enums, or split the tool into smaller focused tools.",
    },
    // ------------------------------------------------------------------ schema nodes
    Rule {
        id: "TSL201",
        name: "type-missing",
        severity: "medium",
        category: "type",
        summary: "Schema node does not declare a 'type'.",
        why: "Without 'type' the model cannot tell whether to send a string, a number, a list or an object.",
        fix: "Add `\"type\"` (\"string\", \"integer\", \"boolean\", \"object\", \"array\"...) to the node.",
    },
    Rule {
        id: "TSL202",
        name: "type-invalid",
        severity: "high",
        category: "type",
        summary: "'type' is not a valid JSON Schema type.",
        why: "Values like 'str', 'int', 'text' or 'bool' are ignored or rejected by validators, so the constraint is lost.",
        fix: "Use one of: string, number, integer, boolean, object, array, null (or a list of them).",
    },
    Rule {
        id: "TSL203",
        name: "property-description-missing",
        severity: "medium",
        category: "description",
        summary: "A property has no description.",
        why: "Models fill undescribed properties with plausible but wrong values.",
        fix: "Add a one-line description with format and an example value for the property.",
    },
    Rule {
        id: "TSL204",
        name: "property-description-vague",
        severity: "medium",
        category: "description",
        summary: "A property description is too short or uses filler words.",
        why: "'Max' or 'Query string' leaves the format, units and allowed values undefined.",
        fix: "State the meaning, unit/format and an example (e.g. 'Maximum number of orders to return (1-100, default 20)').",
    },
    Rule {
        id: "TSL205",
        name: "property-description-placeholder",
        severity: "high",
        category: "description",
        summary: "A property description still contains placeholder text.",
        why: "Placeholders such as TODO or TBD are read as instructions by the model.",
        fix: "Replace the placeholder with a real description.",
    },
    Rule {
        id: "TSL206",
        name: "property-description-verbose",
        severity: "medium",
        category: "description",
        summary: "A property description is longer than the character budget.",
        why: "Long parameter prose is repeated on every request and costs tokens.",
        fix: "Trim the description to meaning, format and constraints; move long examples elsewhere.",
    },
    Rule {
        id: "TSL207",
        name: "enum-duplicate",
        severity: "medium",
        category: "enum",
        summary: "'enum' lists the same value more than once.",
        why: "Duplicates waste tokens, signal a copy/paste bug and confuse constrained decoding.",
        fix: "Remove duplicate enum entries.",
    },
    Rule {
        id: "TSL208",
        name: "enum-empty",
        severity: "high",
        category: "enum",
        summary: "'enum' is empty or not a list.",
        why: "An empty enum can never validate, so the property becomes unusable.",
        fix: "List the allowed values, or drop 'enum' and use 'type' plus a description.",
    },
    Rule {
        id: "TSL209",
        name: "enum-type-mismatch",
        severity: "medium",
        category: "enum",
        summary: "An enum value does not match the declared 'type'.",
        why: "Enums that mix strings and numbers produce tool calls that fail schema validation.",
        fix: "Make every enum value match the declared type (or add the missing type to 'type').",
    },
    Rule {
        id: "TSL210",
        name: "enum-large",
        severity: "low",
        category: "enum",
        summary: "'enum' has more values than the configured limit.",
        why: "Hundreds of enum values are expensive to send and hard for models to choose from.",
        fix: "Shrink the enum, or expose a lookup/list tool so the model fetches valid values on demand.",
    },
    Rule {
        id: "TSL211",
        name: "required-unknown",
        severity: "high",
        category: "required",
        summary: "'required' names a property that is not defined in 'properties'.",
        why: "Validators reject the schema itself and the model gets a requirement it cannot satisfy.",
        fix: "Add the missing property under 'properties', or remove the name from 'required'.",
    },
    Rule {
        id: "TSL212",
        name: "required-duplicate",
        severity: "low",
        category: "required",
        summary: "'required' lists the same property more than once.",
        why: "Duplicates are noise and a sign the list was generated carelessly.",
        fix: "Deduplicate the 'required' array.",
    },
    Rule {
        id: "TSL213",
        name: "additional-properties-unset",
        severity: "medium",
        category: "schema",
        summary: "Object schema does not close additionalProperties (or sets it to true).",
        why: "Open objects invite the model to invent extra keys, which strict validators then reject.",
        fix: "Add `\"additionalProperties\": false` (or a schema for the values) to the object.",
    },
    Rule {
        id: "TSL214",
        name: "nesting-depth",
        severity: "medium",
        category: "schema",
        summary: "Schema nesting is deeper than the configured limit.",
        why: "Deeply nested arguments are hard for models to fill correctly and cost many tokens.",
        fix: "Flatten the object (dot-separated strings, a flat list, or a separate tool).",
    },
    Rule {
        id: "TSL215",
        name: "array-items-missing",
        severity: "medium",
        category: "schema",
        summary: "Array schema does not declare 'items'.",
        why: "Without 'items' the model has no idea what each element should look like.",
        fix: "Add `\"items\": {\"type\": ...}` (and a description of the element) to the array.",
    },
    Rule {
        id: "TSL216",
        name: "default-type-mismatch",
        severity: "low",
        category: "schema",
        summary: "'default' value does not match the declared type.",
        why: "Servers or validators that apply the default will produce an invalid value.",
        fix: "Make 'default' match the type, or fix the type to match the default.",
    },
    Rule {
        id: "TSL217",
        name: "property-name-invalid",
        severity: "low",
        category: "schema",
        summary: "Property name uses spaces or unusual characters.",
        why: "Names with spaces or dots are error-prone in JSON paths and model output.",
        fix: "Rename the property to snake_case (letters, digits, underscore).",
    },
    Rule {
        id: "TSL218",
        name: "constraint-bounds-conflict",
        severity: "low",
        category: "schema",
        summary: "A minimum bound is greater than its maximum bound.",
        why: "No value can satisfy both, so the parameter is impossible to fill.",
        fix: "Swap or correct minimum/maximum, minLength/maxLength, minItems/maxItems.",
    },
    Rule {
        id: "TSL219",
        name: "pattern-invalid",
        severity: "high",
        category: "schema",
        summary: "'pattern' is not a valid regular expression.",
        why: "An invalid pattern crashes or rejects every value during validation.",
        fix: "Fix the regex so it compiles (test it with a regex tester first).",
    },
    Rule {
        id: "TSL220",
        name: "ref-unresolved",
        severity: "high",
        category: "schema",
        summary: "$ref points to a definition that does not exist.",
        why: "An unresolvable reference breaks schema validation and leaves the model without a shape.",
        fix: "Add the referenced entry under $defs/definitions or correct the JSON pointer.",
    },
    Rule {
        id: "TSL221",
        name: "empty-schema",
        severity: "low",
        category: "schema",
        summary: "Schema node is an empty object {}.",
        why: "An empty schema accepts any JSON value, so the model has no constraint to follow.",
        fix: "Declare the type and (for objects) its properties.",
    },
];

/// Look up a rule by ID.
pub fn rule_by_id(id: &str) -> Option<&'static Rule> {
    RULES.iter().find(|rule| rule.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_31_unique_rules() {
        assert_eq!(RULES.len(), 31);
        for (i, rule) in RULES.iter().enumerate() {
            assert!(rule_by_id(rule.id).is_some());
            for other in &RULES[i + 1..] {
                assert_ne!(rule.id, other.id);
                assert_ne!(rule.name, other.name);
            }
        }
    }

    #[test]
    fn severities_and_ids_are_well_formed() {
        for rule in RULES {
            assert!(matches!(rule.severity, "high" | "medium" | "low"));
            assert!(rule.id.starts_with("TSL"));
            assert!(!rule.summary.is_empty());
            assert!(!rule.why.is_empty());
            assert!(!rule.fix.is_empty());
        }
        assert_eq!(severity_order("high"), 3);
        assert_eq!(severity_order("medium"), 2);
        assert_eq!(severity_order("low"), 1);
    }

    #[test]
    fn severity_counts_of_the_catalog() {
        let high = RULES.iter().filter(|r| r.severity == "high").count();
        let medium = RULES.iter().filter(|r| r.severity == "medium").count();
        let low = RULES.iter().filter(|r| r.severity == "low").count();
        assert_eq!((high, medium, low), (12, 12, 7));
    }
}
