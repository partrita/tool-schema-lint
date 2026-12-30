//! Command-line interface: `tool-schema-lint scan|rules|version`
//! (argparse-compatible behaviour: same options, help texts, error messages
//! and exit codes as v0.1.0).
//! Deliberate difference: long options must be spelled out in full (argparse's
//! unambiguous-prefix abbreviation is not supported).

use std::fs;
use std::io::{IsTerminal, Write};

use crate::checks::analyze;
use crate::config::LintConfig;
use crate::helptext::{
    RULES_HELP, RULES_USAGE, SCAN_HELP, SCAN_USAGE, TOP_HELP, TOP_USAGE, VERSION_HELP,
    VERSION_USAGE,
};
use crate::pytext::{normalise_path, os_error_message, py_int_parse, py_repr_str, py_upper};
use crate::render::{
    all_rules, render_json, render_markdown, render_rules_json, render_rules_markdown,
    render_rules_text, render_text,
};
use crate::rules::{rule_by_id, severity_order, Rule};
use crate::{TOOL_NAME, VERSION};

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAIL: i32 = 1;
pub const EXIT_ERROR: i32 = 2;

const FORMAT_CHOICES: &[&str] = &["text", "json", "markdown"];
const SEVERITY_CHOICES: &[&str] = &["high", "medium", "low"];
const COMMAND_CHOICES: &[&str] = &["scan", "rules", "version"];

#[derive(Clone, Copy)]
enum OptKind {
    Flag,
    Value,
    Choice(&'static [&'static str]),
    Int,
    Append,
}

struct OptSpec {
    long: &'static str,
    display: &'static str,
    kind: OptKind,
}

const SCAN_OPTS: &[OptSpec] = &[
    OptSpec {
        long: "--format",
        display: "--format",
        kind: OptKind::Choice(FORMAT_CHOICES),
    },
    OptSpec {
        long: "--fail-on",
        display: "--fail-on",
        kind: OptKind::Choice(SEVERITY_CHOICES),
    },
    OptSpec {
        long: "--output",
        display: "--output",
        kind: OptKind::Value,
    },
    OptSpec {
        long: "--quiet",
        display: "--quiet",
        kind: OptKind::Flag,
    },
    OptSpec {
        long: "--no-color",
        display: "--no-color",
        kind: OptKind::Flag,
    },
    OptSpec {
        long: "--ignore",
        display: "--ignore",
        kind: OptKind::Append,
    },
    OptSpec {
        long: "--max-tool-desc-chars",
        display: "--max-tool-desc-chars",
        kind: OptKind::Int,
    },
    OptSpec {
        long: "--max-param-desc-chars",
        display: "--max-param-desc-chars",
        kind: OptKind::Int,
    },
    OptSpec {
        long: "--max-tool-tokens",
        display: "--max-tool-tokens",
        kind: OptKind::Int,
    },
    OptSpec {
        long: "--max-depth",
        display: "--max-depth",
        kind: OptKind::Int,
    },
    OptSpec {
        long: "--max-enum-values",
        display: "--max-enum-values",
        kind: OptKind::Int,
    },
    OptSpec {
        long: "--min-vague-words",
        display: "--min-vague-words",
        kind: OptKind::Int,
    },
];

const RULES_OPTS: &[OptSpec] = &[
    OptSpec {
        long: "--format",
        display: "--format",
        kind: OptKind::Choice(FORMAT_CHOICES),
    },
    OptSpec {
        long: "--severity",
        display: "--severity",
        kind: OptKind::Choice(SEVERITY_CHOICES),
    },
    OptSpec {
        long: "--output",
        display: "--output",
        kind: OptKind::Value,
    },
];

struct ScanArgs {
    target: Option<String>,
    format: String,
    fail_on: String,
    output: Option<String>,
    quiet: bool,
    no_color: bool,
    ignore: Vec<String>,
    max_tool_desc_chars: i64,
    max_param_desc_chars: i64,
    max_tool_tokens: i64,
    max_depth: i64,
    max_enum_values: i64,
    min_vague_words: i64,
}

impl Default for ScanArgs {
    fn default() -> Self {
        ScanArgs {
            target: None,
            format: "text".to_string(),
            fail_on: "high".to_string(),
            output: None,
            quiet: false,
            no_color: false,
            ignore: Vec::new(),
            max_tool_desc_chars: 600,
            max_param_desc_chars: 300,
            max_tool_tokens: 1500,
            max_depth: 5,
            max_enum_values: 50,
            min_vague_words: 3,
        }
    }
}

struct RulesArgs {
    format: String,
    severity: Option<String>,
    output: Option<String>,
}

impl Default for RulesArgs {
    fn default() -> Self {
        RulesArgs {
            format: "text".to_string(),
            severity: None,
            output: None,
        }
    }
}

fn is_negative_number(tok: &str) -> bool {
    let Some(body) = tok.strip_prefix('-') else {
        return false;
    };
    if !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    if let Some((int_part, frac)) = body.split_once('.') {
        return int_part.bytes().all(|b| b.is_ascii_digit())
            && !frac.is_empty()
            && frac.bytes().all(|b| b.is_ascii_digit());
    }
    false
}

fn is_option_like(tok: &str) -> bool {
    tok.starts_with('-') && tok != "-" && !is_negative_number(tok) && !tok.contains(' ')
}

fn find_option(arg: &str, specs: &[OptSpec]) -> Option<Option<(usize, Option<String>)>> {
    // Returns Some((idx, explicit value)) for a known option, Some(None) for
    // -h/--help, None for "not a known option".
    if arg == "-h" || arg == "--help" {
        return Some(None);
    }
    let (name, explicit) = match arg.split_once('=') {
        Some((left, right)) => (left, Some(right.to_string())),
        None => (arg, None),
    };
    if name == "-h" || name == "--help" {
        return Some(None);
    }
    for (idx, spec) in specs.iter().enumerate() {
        if name == spec.long {
            return Some(Some((idx, explicit)));
        }
    }
    None
}

enum SubOutcome<T> {
    Parsed { state: T, extras: Vec<String> },
    Help(&'static str),
    Error(String),
}

#[allow(clippy::too_many_arguments)]
fn parse_sub<T>(
    args: &[String],
    specs: &[OptSpec],
    has_positional: bool,
    help_text: &'static str,
    mut apply: impl FnMut(&mut T, usize, Option<String>) -> Result<(), String>,
    mut state: T,
    target_of: impl Fn(&mut T, String),
    target_missing: impl Fn(&T) -> bool,
) -> SubOutcome<T> {
    let mut extras: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut after_double_dash = false;
    while i < args.len() {
        let tok = args[i].as_str();
        if after_double_dash {
            if has_positional && target_missing(&state) {
                target_of(&mut state, tok.to_string());
            } else {
                extras.push(tok.to_string());
            }
            i += 1;
            continue;
        }
        if tok == "--" {
            if has_positional {
                after_double_dash = true;
                i += 1;
                continue;
            }
            // No positionals: argparse leaves the marker and the rest in extras.
            extras.extend(args[i..].iter().cloned());
            break;
        }
        match find_option(tok, specs) {
            Some(None) => {
                let explicit = tok.split_once('=').map(|(_, right)| right);
                if let Some(exp) = explicit {
                    if !exp.is_empty() {
                        return SubOutcome::Error(format!(
                            "argument -h/--help: ignored explicit argument {}",
                            py_repr_str(exp)
                        ));
                    }
                }
                return SubOutcome::Help(help_text);
            }
            Some(Some((idx, explicit))) => {
                let spec = &specs[idx];
                match spec.kind {
                    OptKind::Flag => {
                        if let Some(exp) = explicit {
                            return SubOutcome::Error(format!(
                                "argument {}: ignored explicit argument {}",
                                spec.display,
                                py_repr_str(&exp)
                            ));
                        }
                        if let Err(msg) = apply(&mut state, idx, None) {
                            return SubOutcome::Error(msg);
                        }
                        i += 1;
                    }
                    _ => {
                        let (value, next_i) = match explicit {
                            Some(v) => (v, i + 1),
                            None => match args.get(i + 1) {
                                Some(next) if !is_option_like(next) => (next.clone(), i + 2),
                                _ => {
                                    return SubOutcome::Error(format!(
                                        "argument {}: expected one argument",
                                        spec.display
                                    ));
                                }
                            },
                        };
                        if let Err(msg) = validate_value(spec, &value) {
                            return SubOutcome::Error(msg);
                        }
                        if let Err(msg) = apply(&mut state, idx, Some(value)) {
                            return SubOutcome::Error(msg);
                        }
                        i = next_i;
                    }
                }
            }
            None => {
                if is_option_like(tok) {
                    extras.push(tok.to_string());
                } else if has_positional && target_missing(&state) {
                    target_of(&mut state, tok.to_string());
                } else {
                    extras.push(tok.to_string());
                }
                i += 1;
            }
        }
    }
    if has_positional && target_missing(&state) {
        return SubOutcome::Error("the following arguments are required: target".to_string());
    }
    SubOutcome::Parsed { state, extras }
}

fn validate_value(spec: &OptSpec, value: &str) -> Result<(), String> {
    match spec.kind {
        OptKind::Choice(choices) => {
            if choices.contains(&value) {
                Ok(())
            } else {
                Err(format!(
                    "argument {}: invalid choice: {} (choose from {})",
                    spec.display,
                    py_repr_str(value),
                    choices.join(", ")
                ))
            }
        }
        OptKind::Int => {
            if py_int_parse(value).is_some() {
                Ok(())
            } else {
                Err(format!(
                    "argument {}: invalid int value: {}",
                    spec.display,
                    py_repr_str(value)
                ))
            }
        }
        _ => Ok(()),
    }
}

fn apply_scan(args: &mut ScanArgs, idx: usize, value: Option<String>) -> Result<(), String> {
    let value = value.unwrap_or_default();
    match idx {
        0 => args.format = value,
        1 => args.fail_on = value,
        2 => args.output = Some(value),
        3 => args.quiet = true,
        4 => args.no_color = true,
        5 => args.ignore.push(value),
        6 => args.max_tool_desc_chars = py_int_parse(&value).unwrap_or(0),
        7 => args.max_param_desc_chars = py_int_parse(&value).unwrap_or(0),
        8 => args.max_tool_tokens = py_int_parse(&value).unwrap_or(0),
        9 => args.max_depth = py_int_parse(&value).unwrap_or(0),
        10 => args.max_enum_values = py_int_parse(&value).unwrap_or(0),
        11 => args.min_vague_words = py_int_parse(&value).unwrap_or(0),
        _ => {}
    }
    Ok(())
}

fn apply_rules(args: &mut RulesArgs, idx: usize, value: Option<String>) -> Result<(), String> {
    let value = value.unwrap_or_default();
    match idx {
        0 => args.format = value,
        1 => args.severity = Some(value),
        2 => args.output = Some(value),
        _ => {}
    }
    Ok(())
}

fn stdout_supports_color() -> bool {
    if let Some(no_color) = std::env::var_os("NO_COLOR") {
        if !no_color.is_empty() {
            return false;
        }
    }
    if std::env::var("TERM").map(|t| t == "dumb").unwrap_or(false) {
        return false;
    }
    std::io::stdout().is_terminal()
}

fn top_error(msg: &str) -> i32 {
    eprintln!("{}{}: error: {}", TOP_USAGE, TOOL_NAME, msg);
    EXIT_ERROR
}

fn sub_error(usage: &str, prog: &str, msg: &str) -> i32 {
    eprintln!("{}{}: error: {}", usage, prog, msg);
    EXIT_ERROR
}

fn write_stdout(text: &str) {
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(text.as_bytes());
    let _ = stdout.flush();
}

fn select_rules(severity: Option<&str>) -> Vec<&'static Rule> {
    match severity {
        None => all_rules(),
        Some(sev) => {
            let threshold = severity_order(sev);
            all_rules()
                .into_iter()
                .filter(|rule| severity_order(rule.severity) >= threshold)
                .collect()
        }
    }
}

fn run_rules(args: &RulesArgs) -> i32 {
    let rules = select_rules(args.severity.as_deref());
    let text = match args.format.as_str() {
        "json" => render_rules_json(&rules),
        "markdown" => render_rules_markdown(&rules),
        _ => render_rules_text(&rules),
    };
    if let Some(output) = &args.output {
        if let Err(err) = fs::write(normalise_path(output), text.as_bytes()) {
            eprintln!(
                "{}: error: cannot write {}: {}",
                TOOL_NAME,
                output,
                os_error_message(&err, &normalise_path(output))
            );
            return EXIT_ERROR;
        }
    }
    write_stdout(&text);
    EXIT_OK
}

fn run_scan(args: &ScanArgs) -> i32 {
    let mut ignore: Vec<String> = Vec::new();
    for rule_id in &args.ignore {
        let upper = py_upper(rule_id);
        if !ignore.contains(&upper) {
            ignore.push(upper);
        }
    }
    let unknown: Vec<String> = ignore
        .iter()
        .filter(|rule_id| rule_by_id(rule_id).is_none())
        .cloned()
        .collect();
    if !unknown.is_empty() {
        eprintln!(
            "{}: error: unknown rule id(s): {} (see `{} rules`)",
            TOOL_NAME,
            unknown.join(", "),
            TOOL_NAME
        );
        return EXIT_ERROR;
    }

    let config = LintConfig {
        fail_on: args.fail_on.clone(),
        max_tool_desc_chars: args.max_tool_desc_chars,
        max_param_desc_chars: args.max_param_desc_chars,
        max_tool_tokens: args.max_tool_tokens,
        max_depth: args.max_depth,
        max_enum_values: args.max_enum_values,
        min_vague_words: args.min_vague_words,
        chars_per_token: 4,
        ignore: ignore.clone(),
    };
    let target = args.target.clone().unwrap_or_default();
    let report = match analyze(&target, Some(&config)) {
        Ok(report) => report,
        Err(message) => {
            eprintln!("{}: error: {}", TOOL_NAME, message);
            return EXIT_ERROR;
        }
    };

    let use_color = !args.no_color && args.output.is_none() && stdout_supports_color();
    let text = match args.format.as_str() {
        "json" => render_json(&report),
        "markdown" => render_markdown(&report),
        _ => render_text(&report, use_color),
    };

    if let Some(output) = &args.output {
        if let Err(err) = fs::write(normalise_path(output), text.as_bytes()) {
            eprintln!(
                "{}: error: cannot write {}: {}",
                TOOL_NAME,
                output,
                os_error_message(&err, &normalise_path(output))
            );
            return EXIT_ERROR;
        }
    }
    if !args.quiet {
        write_stdout(&text);
    }
    report.exit_code
}

enum ParsedSub {
    Scan(ScanArgs),
    Rules(RulesArgs),
    Version,
}

pub fn run(args: &[String]) -> i32 {
    let mut top_extras: Vec<String> = Vec::new();
    let mut command: Option<String> = None;
    let mut sub_args: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let tok = args[i].as_str();
        if tok == "--" {
            if i + 1 < args.len() {
                command = Some(args[i + 1].clone());
                sub_args = args[i + 2..].to_vec();
            }
            break;
        }
        if tok == "-h" || tok == "--help" {
            write_stdout(TOP_HELP);
            return EXIT_OK;
        }
        if let Some(rest) = tok.strip_prefix("--help=") {
            return top_error(&format!(
                "argument -h/--help: ignored explicit argument {}",
                py_repr_str(rest)
            ));
        }
        if tok == "--version" {
            println!("{} {}", TOOL_NAME, VERSION);
            return EXIT_OK;
        }
        if let Some(rest) = tok.strip_prefix("--version=") {
            return top_error(&format!(
                "argument --version: ignored explicit argument {}",
                py_repr_str(rest)
            ));
        }
        if is_option_like(tok) {
            top_extras.push(tok.to_string());
            i += 1;
            continue;
        }
        command = Some(tok.to_string());
        sub_args = args[i + 1..].to_vec();
        break;
    }

    let Some(command) = command else {
        return top_error("the following arguments are required: <command>");
    };
    if !COMMAND_CHOICES.contains(&command.as_str()) {
        return top_error(&format!(
            "argument <command>: invalid choice: {} (choose from scan, rules, version)",
            py_repr_str(&command)
        ));
    }

    let (usage, prog) = match command.as_str() {
        "scan" => (SCAN_USAGE, "tool-schema-lint scan"),
        "rules" => (RULES_USAGE, "tool-schema-lint rules"),
        _ => (VERSION_USAGE, "tool-schema-lint version"),
    };

    let outcome: SubOutcome<ParsedSub> = match command.as_str() {
        "scan" => match parse_sub::<ScanArgs>(
            &sub_args,
            SCAN_OPTS,
            true,
            SCAN_HELP,
            apply_scan,
            ScanArgs::default(),
            |state, target| state.target = Some(target),
            |state| state.target.is_none(),
        ) {
            SubOutcome::Parsed { state, extras } => SubOutcome::Parsed {
                state: ParsedSub::Scan(state),
                extras,
            },
            SubOutcome::Help(text) => SubOutcome::Help(text),
            SubOutcome::Error(msg) => SubOutcome::Error(msg),
        },
        "rules" => match parse_sub::<RulesArgs>(
            &sub_args,
            RULES_OPTS,
            false,
            RULES_HELP,
            apply_rules,
            RulesArgs::default(),
            |_, _| {},
            |_| false,
        ) {
            SubOutcome::Parsed { state, extras } => SubOutcome::Parsed {
                state: ParsedSub::Rules(state),
                extras,
            },
            SubOutcome::Help(text) => SubOutcome::Help(text),
            SubOutcome::Error(msg) => SubOutcome::Error(msg),
        },
        _ => match parse_sub::<()>(
            &sub_args,
            &[],
            false,
            VERSION_HELP,
            |_, _, _| Ok(()),
            (),
            |_, _| {},
            |_| false,
        ) {
            SubOutcome::Parsed { state: _, extras } => SubOutcome::Parsed {
                state: ParsedSub::Version,
                extras,
            },
            SubOutcome::Help(text) => SubOutcome::Help(text),
            SubOutcome::Error(msg) => SubOutcome::Error(msg),
        },
    };

    match outcome {
        SubOutcome::Help(text) => {
            write_stdout(text);
            EXIT_OK
        }
        SubOutcome::Error(msg) => sub_error(usage, prog, &msg),
        SubOutcome::Parsed { state, extras } => {
            let mut all_extras = top_extras;
            all_extras.extend(extras);
            if !all_extras.is_empty() {
                return top_error(&format!("unrecognized arguments: {}", all_extras.join(" ")));
            }
            match state {
                ParsedSub::Scan(args) => run_scan(&args),
                ParsedSub::Rules(args) => run_rules(&args),
                ParsedSub::Version => {
                    println!("{} {}", TOOL_NAME, VERSION);
                    EXIT_OK
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_number_and_option_detection() {
        assert!(is_negative_number("-1"));
        assert!(is_negative_number("-1.5"));
        assert!(!is_negative_number("-a"));
        assert!(!is_negative_number("-"));
        assert!(is_option_like("--quiet"));
        assert!(is_option_like("-x"));
        assert!(!is_option_like("-"));
        assert!(!is_option_like("-5"));
        assert!(!is_option_like("--has space"));
        assert!(!is_option_like("target.json"));
    }

    #[test]
    fn rule_selection_by_severity() {
        assert_eq!(select_rules(None).len(), 31);
        let high = select_rules(Some("high"));
        assert_eq!(high.len(), 12);
        assert!(high.iter().all(|r| r.severity == "high"));
        let medium = select_rules(Some("medium"));
        assert_eq!(medium.len(), 24);
        assert!(medium.iter().all(|r| r.severity != "low"));
        assert_eq!(select_rules(Some("low")).len(), 31);
    }
}
