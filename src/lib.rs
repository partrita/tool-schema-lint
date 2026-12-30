//! tool-schema-lint (Rust v0.2.0): lint MCP, OpenAI and Anthropic tool JSON Schemas.
//!
//! Pure Rust rewrite of the v0.1.0 Python CLI — same 31 rules, same reports,
//! same exit codes and byte-identical output (with the version string bumped).

pub mod checks;
pub mod cli;
pub mod config;
pub mod helptext;
pub mod json;
pub mod loader;
pub mod printable_table;
pub mod pyre;
pub mod pytext;
pub mod render;
pub mod rules;

pub const VERSION: &str = "0.2.0";
pub const TOOL_NAME: &str = "tool-schema-lint";
