//! Python `str` / `Path` semantics needed for byte-identical output: Unicode
//! whitespace, `splitlines()`, `strip()`, `repr()`, `str()` of JSON values,
//! pathlib path normalisation, `OSError` wording and UTF-8 (sig) decoding.

use crate::json::{py_float_repr, JsonValue};
use crate::printable_table::PRINTABLE;

/// Python `str.isspace()` / regex `\s` for `str` patterns (CPython 3.12).
pub fn is_py_space(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{1c}'..='\u{1f}')
}

fn is_line_break(ch: char) -> bool {
    matches!(
        ch,
        '\n' | '\r'
            | '\u{0b}'
            | '\u{0c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// Python `str.splitlines()` (keeps no line endings; `\r\n` is one break).
pub fn py_splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut iter = text.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        if !is_line_break(ch) {
            continue;
        }
        lines.push(&text[start..idx]);
        let mut end = idx + ch.len_utf8();
        if ch == '\r' {
            if let Some(&(next_idx, '\n')) = iter.peek() {
                iter.next();
                end = next_idx + 1;
            }
        }
        start = end;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// Python `str.strip()` (Unicode whitespace on both ends).
pub fn py_strip(text: &str) -> &str {
    text.trim_matches(is_py_space)
}

/// Python `str.split()` (no arguments): split on runs of Unicode whitespace, drop empties.
pub fn py_split_ws(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if is_py_space(ch) {
            if let Some(s) = start.take() {
                out.push(&text[s..idx]);
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        out.push(&text[s..]);
    }
    out
}

/// `re.sub(r"\s+", " ", text).strip()` from the Python code.
pub fn collapse_ws(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for ch in text.chars() {
        if is_py_space(ch) {
            if !out.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out
}

/// Python `str.lower()`.
pub fn py_lower(text: &str) -> String {
    text.chars().flat_map(|c| c.to_lowercase()).collect()
}

/// Python `str.upper()`.
pub fn py_upper(text: &str) -> String {
    text.chars().flat_map(|c| c.to_uppercase()).collect()
}

/// Number of Unicode code points (Python `len(str)`).
pub fn char_len(text: &str) -> usize {
    text.chars().count()
}

/// First `n` code points of `text` (Python `text[:n]`).
pub fn take_chars(text: &str, n: usize) -> &str {
    match text.char_indices().nth(n) {
        Some((idx, _)) => &text[..idx],
        None => text,
    }
}

/// Python `f"{text:<width}"` (left-justified, padded with spaces to `width` code points).
pub fn pad_right(text: &str, width: usize) -> String {
    let len = char_len(text);
    if len >= width {
        text.to_string()
    } else {
        let mut out = String::with_capacity(text.len() + (width - len));
        out.push_str(text);
        for _ in 0..(width - len) {
            out.push(' ');
        }
        out
    }
}

fn is_printable_py(c: char) -> bool {
    let cp = c as u32;
    PRINTABLE
        .binary_search_by(|&(lo, hi)| {
            if cp < lo {
                std::cmp::Ordering::Greater
            } else if cp > hi {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Python `repr(text)` for a `str`.
pub fn py_repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if is_printable_py(c) => out.push(c),
            c => {
                let code = c as u32;
                if code <= 0xFF {
                    out.push_str(&format!("\\x{:02x}", code));
                } else if code <= 0xFFFF {
                    out.push_str(&format!("\\u{:04x}", code));
                } else {
                    out.push_str(&format!("\\U{:08x}", code));
                }
            }
        }
    }
    out.push(quote);
    out
}

/// `type(value).__name__` for a JSON value.
pub fn py_type_name(value: &JsonValue) -> &'static str {
    match value {
        JsonValue::Null => "NoneType",
        JsonValue::Bool(_) => "bool",
        JsonValue::Int(_) | JsonValue::BigInt(_) => "int",
        JsonValue::Float(_) => "float",
        JsonValue::Str(_) => "str",
        JsonValue::Array(_) => "list",
        JsonValue::Object(_) => "dict",
    }
}

/// Python `repr(value)` for a JSON value.
pub fn py_repr_value(value: &JsonValue) -> String {
    match value {
        JsonValue::Null => "None".to_string(),
        JsonValue::Bool(b) => {
            if *b {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        JsonValue::Int(v) => v.to_string(),
        JsonValue::BigInt(digits) => digits.clone(),
        JsonValue::Float(v) => py_float_repr(*v),
        JsonValue::Str(s) => py_repr_str(s),
        JsonValue::Array(items) => {
            let parts: Vec<String> = items.iter().map(py_repr_value).collect();
            format!("[{}]", parts.join(", "))
        }
        JsonValue::Object(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}: {}", py_repr_str(k), py_repr_value(v)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

/// Python `str(value)` for a JSON value (`str` is itself, everything else uses `repr`).
pub fn py_str_value(value: &JsonValue) -> String {
    match value {
        JsonValue::Str(s) => s.clone(),
        other => py_repr_value(other),
    }
}

/// Python `int(text)` for argparse's `type=int` (whitespace, sign, underscores).
pub fn py_int_parse(text: &str) -> Option<i64> {
    let stripped = py_strip(text);
    if stripped.is_empty() {
        return None;
    }
    let (neg, body) = if let Some(rest) = stripped.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = stripped.strip_prefix('-') {
        (true, rest)
    } else {
        (false, stripped)
    };
    if body.is_empty() {
        return None;
    }
    let mut digits = String::new();
    let mut prev_underscore = false;
    for (i, ch) in body.chars().enumerate() {
        if ch == '_' {
            if i == 0 || prev_underscore {
                return None;
            }
            prev_underscore = true;
            continue;
        }
        let d = ch.to_digit(10)?;
        prev_underscore = false;
        digits.push(char::from_digit(d, 10)?);
    }
    if prev_underscore || digits.is_empty() {
        return None;
    }
    match digits.parse::<i128>() {
        Ok(v) => {
            let signed = if neg { -v } else { v };
            Some(signed.clamp(i64::MIN as i128, i64::MAX as i128) as i64)
        }
        Err(_) => Some(if neg { i64::MIN } else { i64::MAX }),
    }
}

/// `str(PurePosixPath(raw))`: collapse repeated slashes, drop `.` components,
/// strip a trailing slash and keep the rest (including `..`) verbatim.
pub fn normalise_path(raw: &str) -> String {
    if raw.is_empty() {
        return ".".to_string();
    }
    let (root, rest) = if let Some(stripped) = raw.strip_prefix('/') {
        if raw.starts_with("//") && !raw.starts_with("///") {
            ("//", stripped.strip_prefix('/').unwrap_or(stripped))
        } else {
            ("/", stripped)
        }
    } else {
        ("", raw)
    };
    let parts: Vec<&str> = rest
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.is_empty() {
        if root.is_empty() {
            ".".to_string()
        } else {
            root.to_string()
        }
    } else {
        format!("{}{}", root, parts.join("/"))
    }
}

/// Join a directory and a child name like `str(PurePosixPath(dir) / name)`.
pub fn join_display(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        normalise_path(name)
    } else if dir.ends_with('/') {
        normalise_path(&format!("{}{}", dir, name))
    } else {
        normalise_path(&format!("{}/{}", dir, name))
    }
}

/// `PurePosixPath(path).suffix` (lower-cased by the caller when needed).
pub fn path_suffix(path: &str) -> String {
    let normalised = normalise_path(path);
    let name = match normalised.rfind('/') {
        Some(idx) => &normalised[idx + 1..],
        None => normalised.as_str(),
    };
    match name.rfind('.') {
        Some(idx) if idx > 0 => name[idx..].to_string(),
        _ => String::new(),
    }
}

fn strerror_text(errno: i32) -> Option<&'static str> {
    Some(match errno {
        1 => "Operation not permitted",
        2 => "No such file or directory",
        5 => "Input/output error",
        13 => "Permission denied",
        17 => "File exists",
        20 => "Not a directory",
        21 => "Is a directory",
        22 => "Invalid argument",
        28 => "No space left on device",
        30 => "Read-only file system",
        36 => "File name too long",
        40 => "Too many levels of symbolic links",
        _ => return None,
    })
}

/// Python `str(exc)` for an `OSError` raised while reading/writing `path`.
pub fn os_error_message(err: &std::io::Error, path: &str) -> String {
    match err.raw_os_error() {
        Some(code) => {
            let text = strerror_text(code)
                .map(|s| s.to_string())
                .unwrap_or_else(|| err.to_string());
            format!("[Errno {}] {}: {}", code, text, py_repr_str(path))
        }
        None => err.to_string(),
    }
}

/// CPython's `bytes.decode("utf-8-sig")`, producing the same `UnicodeDecodeError`
/// message on invalid input (positions counted after an optional BOM).
pub fn decode_utf8_sig(bytes: &[u8]) -> Result<String, String> {
    let data = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &bytes[3..]
    } else {
        bytes
    };
    let n = data.len();
    let mut i = 0usize;
    while i < n {
        let b = data[i];
        if b < 0x80 {
            i += 1;
            continue;
        }
        let len: usize = if (0xC2..=0xDF).contains(&b) {
            2
        } else if (0xE0..=0xEF).contains(&b) {
            3
        } else if (0xF0..=0xF4).contains(&b) {
            4
        } else {
            return Err(format!(
                "'utf-8' codec can't decode byte 0x{:02x} in position {}: invalid start byte",
                b, i
            ));
        };
        let mut ok = true;
        let mut filled = 0usize;
        let mut j = 1usize;
        while j < len {
            if i + j >= n {
                break;
            }
            let c = data[i + j];
            let valid = if j == 1 {
                match b {
                    0xE0 => (0xA0..=0xBF).contains(&c),
                    0xED => (0x80..=0x9F).contains(&c),
                    0xF0 => (0x90..=0xBF).contains(&c),
                    0xF4 => (0x80..=0x8F).contains(&c),
                    _ => (0x80..=0xBF).contains(&c),
                }
            } else {
                (0x80..=0xBF).contains(&c)
            };
            if !valid {
                ok = false;
                break;
            }
            filled += 1;
            j += 1;
        }
        if !ok {
            if filled == 0 {
                return Err(format!(
                    "'utf-8' codec can't decode byte 0x{:02x} in position {}: invalid continuation byte",
                    b, i
                ));
            }
            return Err(format!(
                "'utf-8' codec can't decode bytes in position {}-{}: invalid continuation byte",
                i,
                i + filled
            ));
        }
        if j < len {
            if filled == 0 {
                return Err(format!(
                    "'utf-8' codec can't decode byte 0x{:02x} in position {}: unexpected end of data",
                    b, i
                ));
            }
            return Err(format!(
                "'utf-8' codec can't decode bytes in position {}-{}: unexpected end of data",
                i,
                i + filled
            ));
        }
        i += len;
    }
    std::str::from_utf8(data)
        .map(|s| s.to_string())
        .map_err(|_| "invalid utf-8".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitlines_handles_all_python_breaks() {
        assert_eq!(py_splitlines(""), Vec::<&str>::new());
        assert_eq!(py_splitlines("a\nb"), vec!["a", "b"]);
        assert_eq!(py_splitlines("a\n"), vec!["a"]);
        assert_eq!(py_splitlines("a\r\nb\rc"), vec!["a", "b", "c"]);
        assert_eq!(py_splitlines("a\u{2028}b\u{85}c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn strip_and_split_follow_python_whitespace() {
        assert_eq!(py_strip(" \t x \u{3000}"), "x");
        assert_eq!(py_strip("\u{00a0}"), "");
        assert_eq!(py_split_ws("  a  b\tc "), vec!["a", "b", "c"]);
        assert_eq!(collapse_ws("  a \n\t b  "), "a b");
    }

    #[test]
    fn repr_matches_python() {
        assert_eq!(py_repr_str("abc"), "'abc'");
        assert_eq!(py_repr_str("a'b"), "\"a'b\"");
        assert_eq!(py_repr_str("a'\"b"), "'a\\'\"b'");
        assert_eq!(py_repr_str("a\\b"), "'a\\\\b'");
        assert_eq!(py_repr_str("a\nb\tc"), "'a\\nb\\tc'");
        assert_eq!(py_repr_str(""), "''");
        assert_eq!(py_repr_str("한글"), "'한글'");
        assert_eq!(py_repr_str("a\u{00a0}b"), "'a\\xa0b'");
        assert_eq!(py_repr_str("\u{2028}"), "'\\u2028'");
    }

    #[test]
    fn py_str_and_type_names() {
        use crate::json::parse;
        assert_eq!(py_str_value(&parse("\"abc\"").unwrap()), "abc");
        assert_eq!(py_str_value(&parse("null").unwrap()), "None");
        assert_eq!(py_str_value(&parse("1.5").unwrap()), "1.5");
        assert_eq!(py_str_value(&parse("[1,\"a\"]").unwrap()), "[1, 'a']");
        assert_eq!(
            py_str_value(&parse("{\"a\": true}").unwrap()),
            "{'a': True}"
        );
        assert_eq!(py_type_name(&parse("null").unwrap()), "NoneType");
        assert_eq!(py_type_name(&parse("true").unwrap()), "bool");
        assert_eq!(py_type_name(&parse("1").unwrap()), "int");
        assert_eq!(py_type_name(&parse("1.0").unwrap()), "float");
        assert_eq!(py_type_name(&parse("\"x\"").unwrap()), "str");
        assert_eq!(py_type_name(&parse("[]").unwrap()), "list");
        assert_eq!(py_type_name(&parse("{}").unwrap()), "dict");
    }

    #[test]
    fn int_parsing_matches_python() {
        assert_eq!(py_int_parse("5"), Some(5));
        assert_eq!(py_int_parse(" 5 "), Some(5));
        assert_eq!(py_int_parse("+5"), Some(5));
        assert_eq!(py_int_parse("-1"), Some(-1));
        assert_eq!(py_int_parse("05"), Some(5));
        assert_eq!(py_int_parse("1_0"), Some(10));
        assert_eq!(py_int_parse(""), None);
        assert_eq!(py_int_parse("1.5"), None);
        assert_eq!(py_int_parse("0x5"), None);
        assert_eq!(py_int_parse("_1"), None);
        assert_eq!(py_int_parse("1_"), None);
        assert_eq!(py_int_parse("abc"), None);
    }

    #[test]
    fn path_normalisation_matches_pathlib() {
        assert_eq!(normalise_path("examples"), "examples");
        assert_eq!(normalise_path("examples/"), "examples");
        assert_eq!(normalise_path("./examples"), "examples");
        assert_eq!(normalise_path("a//b/./c/"), "a/b/c");
        assert_eq!(normalise_path(""), ".");
        assert_eq!(normalise_path("."), ".");
        assert_eq!(normalise_path("./"), ".");
        assert_eq!(normalise_path("a/../b"), "a/../b");
        assert_eq!(normalise_path("//a//b"), "//a/b");
        assert_eq!(normalise_path("/tmp/x/"), "/tmp/x");
        assert_eq!(normalise_path("///a"), "/a");
        assert_eq!(join_display(".", "x.json"), "x.json");
        assert_eq!(join_display("./b", "y.jsonl"), "b/y.jsonl");
        assert_eq!(path_suffix("tools.JSONL"), ".JSONL");
        assert_eq!(path_suffix("a/b.json"), ".json");
        assert_eq!(path_suffix(".jsonl"), "");
        assert_eq!(path_suffix("noext"), "");
    }

    #[test]
    fn utf8_sig_decoding_messages() {
        assert_eq!(decode_utf8_sig(b"abc").unwrap(), "abc");
        assert_eq!(decode_utf8_sig(&[0xEF, 0xBB, 0xBF, b'a']).unwrap(), "a");
        let err = decode_utf8_sig(&[0xff]).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode byte 0xff in position 0: invalid start byte"
        );
        let err = decode_utf8_sig(&[0xc2]).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode byte 0xc2 in position 0: unexpected end of data"
        );
        let err = decode_utf8_sig(&[0xe2, 0x82]).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode bytes in position 0-1: unexpected end of data"
        );
        let err = decode_utf8_sig(&[0xc2, b' ']).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode byte 0xc2 in position 0: invalid continuation byte"
        );
        let err = decode_utf8_sig(&[0xEF, 0xBB, 0xBF, 0xff]).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode byte 0xff in position 0: invalid start byte"
        );
        let err = decode_utf8_sig(&[b'a', 0x80]).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode byte 0x80 in position 1: invalid start byte"
        );
        let err = decode_utf8_sig(&[0xed, 0xa0, 0x80]).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode byte 0xed in position 0: invalid continuation byte"
        );
        let err = decode_utf8_sig(&[0xe2, 0x82, b'}']).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode bytes in position 0-1: invalid continuation byte"
        );
        let err = decode_utf8_sig(&[0xf0, 0x9f, 0x98, b' ']).unwrap_err();
        assert_eq!(
            err,
            "'utf-8' codec can't decode bytes in position 0-2: invalid continuation byte"
        );
    }
}
