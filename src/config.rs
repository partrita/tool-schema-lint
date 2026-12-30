//! Thresholds and switches for a lint run.

#[derive(Debug, Clone)]
pub struct LintConfig {
    /// Threshold that decides the exit code.
    pub fail_on: String,
    pub max_tool_desc_chars: i64,
    pub max_param_desc_chars: i64,
    pub max_tool_tokens: i64,
    pub max_depth: i64,
    pub max_enum_values: i64,
    pub min_vague_words: i64,
    pub chars_per_token: i64,
    pub ignore: Vec<String>,
}

impl Default for LintConfig {
    fn default() -> Self {
        LintConfig {
            fail_on: "high".to_string(),
            max_tool_desc_chars: 600,
            max_param_desc_chars: 300,
            max_tool_tokens: 1500,
            max_depth: 5,
            max_enum_values: 50,
            min_vague_words: 3,
            chars_per_token: 4,
            ignore: Vec::new(),
        }
    }
}
