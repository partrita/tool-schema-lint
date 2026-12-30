//! Python `re.compile(pattern)` syntax validation with CPython-style error
//! messages ("missing ), unterminated subpattern at position 9", ...).
//!
//! `tool-schema-lint` only needs to know whether a JSON Schema `pattern` is a
//! valid Python regular expression and, when not, print the same message as
//! `re.error`. Python supports constructs the Rust `regex` crate does not
//! (look-around, backreferences, conditionals), so this is a small standalone
//! parser of CPython 3.12's pattern syntax rather than a `regex` compile call.
//! It also computes pattern widths to reproduce Python's fixed-width rule for
//! look-behinds.

use crate::pytext::py_repr_str;

const INF: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Width {
    min: u64,
    max: u64,
}

impl Width {
    const ZERO: Width = Width { min: 0, max: 0 };

    fn fixed(n: u64) -> Width {
        Width { min: n, max: n }
    }

    fn add(self, other: Width) -> Width {
        Width {
            min: self.min.saturating_add(other.min),
            max: if self.max == INF || other.max == INF {
                INF
            } else {
                self.max.saturating_add(other.max)
            },
        }
    }

    fn union(self, other: Width) -> Width {
        Width {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    fn unbounded_max(self) -> u64 {
        if self.max == 0 {
            0
        } else {
            INF
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RepeatState {
    NotRepeatable,
    Atom,
    Quantified,
    QuantifiedModified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClassAtom {
    Char(char),
    Set,
    Opaque,
}

#[derive(Debug, Clone)]
struct OpenGroup {
    paren_pos: usize,
    group_index: Option<usize>,
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    num_groups: usize,
    stack: Vec<OpenGroup>,
    group_widths: Vec<Width>,
    names: Vec<(String, usize)>,
    pending_conditional_refs: Vec<(usize, usize)>,
    seen_content: bool,
}

enum GroupOutcome {
    Atom(Width),
    NoAtom,
}

type Res<T> = Result<T, String>;

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// The token CPython's Tokenizer would yield at `self.pos`: a backslash
    /// escape is a two-character token (e.g. `\[`).
    fn token_at(&self, pos: usize) -> String {
        match self.chars.get(pos) {
            Some('\\') => match self.chars.get(pos + 1) {
                Some(next) => format!("\\{}", next),
                None => "\\".to_string(),
            },
            Some(c) => c.to_string(),
            None => String::new(),
        }
    }

    fn slice(&self, start: usize, end: usize) -> String {
        self.chars[start..end.min(self.chars.len())]
            .iter()
            .collect()
    }

    fn parse_alternation(&mut self) -> Res<Width> {
        let mut width = self.parse_branch()?;
        while self.peek() == Some('|') {
            self.pos += 1;
            let branch = self.parse_branch()?;
            width = width.union(branch);
        }
        Ok(width)
    }

    fn parse_branch(&mut self) -> Res<Width> {
        let mut base = Width::ZERO;
        let mut state = RepeatState::NotRepeatable;
        let mut last_atom = Width::ZERO;
        while self.pos < self.chars.len() {
            let ch = self.chars[self.pos];
            if ch == ')' || ch == '|' {
                break;
            }
            match ch {
                '^' | '$' => {
                    self.seen_content = true;
                    self.pos += 1;
                    base = base.add(last_atom);
                    last_atom = Width::ZERO;
                    state = RepeatState::NotRepeatable;
                }
                '.' => {
                    self.seen_content = true;
                    self.pos += 1;
                    base = base.add(last_atom);
                    last_atom = Width::fixed(1);
                    state = RepeatState::Atom;
                }
                '[' => {
                    self.seen_content = true;
                    let w = self.parse_class()?;
                    base = base.add(last_atom);
                    last_atom = w;
                    state = RepeatState::Atom;
                }
                '(' => match self.parse_group()? {
                    GroupOutcome::Atom(w) => {
                        base = base.add(last_atom);
                        last_atom = w;
                        state = RepeatState::Atom;
                    }
                    GroupOutcome::NoAtom => {}
                },
                '\\' => {
                    self.seen_content = true;
                    let (w, repeatable) = self.parse_escape()?;
                    base = base.add(last_atom);
                    if repeatable {
                        last_atom = w;
                        state = RepeatState::Atom;
                    } else {
                        base = base.add(w);
                        last_atom = Width::ZERO;
                        state = RepeatState::NotRepeatable;
                    }
                }
                '*' | '+' | '?' => {
                    self.seen_content = true;
                    self.note_quantifier(ch, None, None, &mut state, &mut last_atom)?;
                    self.pos += 1;
                }
                '{' => {
                    if let Some((end, min, max)) = self.try_brace_quantifier() {
                        if let (Some(lo), Some(hi)) = (min, max) {
                            if lo > hi {
                                return Err(format!(
                                    "min repeat greater than max repeat at position {}",
                                    self.pos + 1
                                ));
                            }
                        }
                        self.seen_content = true;
                        self.note_quantifier('{', min, max, &mut state, &mut last_atom)?;
                        self.pos = end;
                    } else {
                        self.seen_content = true;
                        self.pos += 1;
                        base = base.add(last_atom);
                        last_atom = Width::fixed(1);
                        state = RepeatState::Atom;
                    }
                }
                _ => {
                    self.seen_content = true;
                    self.pos += 1;
                    base = base.add(last_atom);
                    last_atom = Width::fixed(1);
                    state = RepeatState::Atom;
                }
            }
        }
        Ok(base.add(last_atom))
    }

    fn note_quantifier(
        &self,
        token: char,
        min: Option<u64>,
        max: Option<u64>,
        state: &mut RepeatState,
        last_atom: &mut Width,
    ) -> Res<()> {
        match *state {
            RepeatState::NotRepeatable => {
                Err(format!("nothing to repeat at position {}", self.pos))
            }
            RepeatState::Quantified => {
                if token == '?' || token == '+' {
                    *state = RepeatState::QuantifiedModified;
                    Ok(())
                } else {
                    Err(format!("multiple repeat at position {}", self.pos))
                }
            }
            RepeatState::QuantifiedModified => {
                Err(format!("multiple repeat at position {}", self.pos))
            }
            RepeatState::Atom => {
                *last_atom = self.quantified_width(token, min, max, *last_atom);
                *state = RepeatState::Quantified;
                Ok(())
            }
        }
    }

    fn quantified_width(
        &self,
        token: char,
        min: Option<u64>,
        max: Option<u64>,
        atom: Width,
    ) -> Width {
        match token {
            '?' => Width {
                min: 0,
                max: atom.max,
            },
            '*' => Width {
                min: 0,
                max: atom.unbounded_max(),
            },
            '+' => Width {
                min: atom.min,
                max: atom.unbounded_max(),
            },
            '{' => {
                let lo = min.unwrap_or(0);
                match max {
                    Some(hi) => Width {
                        min: atom.min.saturating_mul(lo),
                        max: if atom.max == 0 {
                            0
                        } else {
                            atom.max.saturating_mul(hi)
                        },
                    },
                    None => Width {
                        min: atom.min.saturating_mul(lo),
                        max: if atom.max == 0 { 0 } else { INF },
                    },
                }
            }
            _ => atom,
        }
    }

    /// If the `{` at `self.pos` starts a repeat quantifier, return
    /// `(end_position_after_brace, min, max)`; `max == None` means unbounded.
    fn try_brace_quantifier(&self) -> Option<(usize, Option<u64>, Option<u64>)> {
        let n = self.chars.len();
        let mut i = self.pos + 1;
        let digits_start = i;
        while i < n && self.chars[i].is_ascii_digit() {
            i += 1;
        }
        let has_min = i > digits_start;
        let min = if has_min {
            Some(self.slice(digits_start, i).parse::<u64>().unwrap_or(INF))
        } else {
            None
        };
        if i < n && self.chars[i] == '}' {
            if !has_min {
                return None; // "{}" is literal
            }
            return Some((i + 1, min, min));
        }
        if i < n && self.chars[i] == ',' {
            i += 1;
            let max_start = i;
            while i < n && self.chars[i].is_ascii_digit() {
                i += 1;
            }
            let has_max = i > max_start;
            if i < n && self.chars[i] == '}' {
                let max = if has_max {
                    Some(self.slice(max_start, i).parse::<u64>().unwrap_or(INF))
                } else {
                    None
                };
                return Some((i + 1, Some(min.unwrap_or(0)), max));
            }
        }
        None
    }

    fn parse_group(&mut self) -> Res<GroupOutcome> {
        let paren_pos = self.pos;
        self.pos += 1; // '('
        let Some(next) = self.peek() else {
            // plain "(" at end of pattern: capture group left open
            self.seen_content = true;
            self.num_groups += 1;
            let idx = self.num_groups;
            self.group_widths.push(Width::ZERO);
            self.stack.push(OpenGroup {
                paren_pos,
                group_index: Some(idx),
            });
            return Ok(GroupOutcome::Atom(Width::ZERO));
        };
        if next != '?' {
            self.seen_content = true;
            self.num_groups += 1;
            let idx = self.num_groups;
            self.group_widths.push(Width::ZERO);
            self.stack.push(OpenGroup {
                paren_pos,
                group_index: Some(idx),
            });
            let inner = self.parse_alternation()?;
            if self.peek() == Some(')') {
                self.pos += 1;
                self.stack.pop();
                self.group_widths[idx] = inner;
            }
            return Ok(GroupOutcome::Atom(inner));
        }
        // "(?..."
        self.pos += 1;
        let Some(kind_char) = self.peek() else {
            return Err(format!(
                "unexpected end of pattern at position {}",
                self.pos
            ));
        };
        match kind_char {
            ':' | '>' => {
                self.seen_content = true;
                self.pos += 1;
                self.stack.push(OpenGroup {
                    paren_pos,
                    group_index: None,
                });
                let inner = self.parse_alternation()?;
                if self.peek() == Some(')') {
                    self.pos += 1;
                    self.stack.pop();
                }
                Ok(GroupOutcome::Atom(inner))
            }
            '=' | '!' => {
                self.seen_content = true;
                self.pos += 1;
                self.stack.push(OpenGroup {
                    paren_pos,
                    group_index: None,
                });
                let _inner = self.parse_alternation()?;
                if self.peek() == Some(')') {
                    self.pos += 1;
                    self.stack.pop();
                }
                Ok(GroupOutcome::Atom(Width::ZERO))
            }
            '<' => {
                self.seen_content = true;
                self.pos += 1;
                let Some(sign) = self.peek() else {
                    return Err(format!(
                        "unexpected end of pattern at position {}",
                        self.pos
                    ));
                };
                if sign != '=' && sign != '!' {
                    return Err(format!(
                        "unknown extension ?<{} at position {}",
                        self.token_at(self.pos),
                        paren_pos + 1
                    ));
                }
                self.pos += 1;
                self.stack.push(OpenGroup {
                    paren_pos,
                    group_index: None,
                });
                let inner = self.parse_alternation()?;
                if self.peek() == Some(')') {
                    self.pos += 1;
                    self.stack.pop();
                    if inner.min != inner.max {
                        return Err("look-behind requires fixed-width pattern".to_string());
                    }
                }
                Ok(GroupOutcome::Atom(Width::ZERO))
            }
            '#' => {
                self.seen_content = true;
                self.pos += 1;
                while self.pos < self.chars.len() && self.chars[self.pos] != ')' {
                    self.pos += 1;
                }
                if self.pos < self.chars.len() {
                    self.pos += 1;
                    Ok(GroupOutcome::NoAtom)
                } else {
                    Err(format!(
                        "missing ), unterminated comment at position {}",
                        paren_pos
                    ))
                }
            }
            'P' => {
                self.seen_content = true;
                self.pos += 1;
                let Some(p_char) = self.peek() else {
                    return Err(format!(
                        "unexpected end of pattern at position {}",
                        self.pos
                    ));
                };
                match p_char {
                    '<' => {
                        self.pos += 1;
                        if self.pos >= self.chars.len() {
                            return Err(format!("missing group name at position {}", self.pos));
                        }
                        let name_start = self.pos;
                        while self.pos < self.chars.len() && self.chars[self.pos] != '>' {
                            self.pos += 1;
                        }
                        if self.pos >= self.chars.len() {
                            return Err(format!(
                                "missing >, unterminated name at position {}",
                                name_start
                            ));
                        }
                        let name = self.slice(name_start, self.pos);
                        let gt_pos = self.pos;
                        self.pos += 1; // '>'
                        if name.is_empty() {
                            return Err(format!("missing group name at position {}", gt_pos));
                        }
                        if !is_group_name(&name) {
                            return Err(format!(
                                "bad character in group name {} at position {}",
                                py_repr_str(&name),
                                name_start
                            ));
                        }
                        if let Some((_, old_index)) =
                            self.names.iter().find(|(existing, _)| *existing == name)
                        {
                            return Err(format!(
                                "redefinition of group name {} as group {}; was group {} at position {}",
                                py_repr_str(&name),
                                self.num_groups + 1,
                                old_index,
                                name_start
                            ));
                        }
                        self.num_groups += 1;
                        let idx = self.num_groups;
                        self.names.push((name.clone(), idx));
                        self.group_widths.push(Width::ZERO);
                        self.stack.push(OpenGroup {
                            paren_pos,
                            group_index: Some(idx),
                        });
                        let inner = self.parse_alternation()?;
                        if self.peek() == Some(')') {
                            self.pos += 1;
                            self.stack.pop();
                            self.group_widths[idx] = inner;
                        }
                        Ok(GroupOutcome::Atom(inner))
                    }
                    '=' => {
                        self.pos += 1;
                        let name_start = self.pos;
                        while self.pos < self.chars.len() && self.chars[self.pos] != ')' {
                            self.pos += 1;
                        }
                        if self.pos >= self.chars.len() {
                            return Err(format!(
                                "missing ), unterminated name at position {}",
                                name_start
                            ));
                        }
                        let name = self.slice(name_start, self.pos);
                        self.pos += 1; // ')'
                        if name.is_empty() {
                            return Err(format!("missing group name at position {}", name_start));
                        }
                        if !is_group_name(&name) {
                            return Err(format!(
                                "bad character in group name {} at position {}",
                                py_repr_str(&name),
                                name_start
                            ));
                        }
                        match self.names.iter().find(|(existing, _)| *existing == name) {
                            Some((_, idx)) => {
                                if self.stack.iter().any(|g| g.group_index == Some(*idx)) {
                                    return Err(format!(
                                        "cannot refer to an open group at position {}",
                                        name_start
                                    ));
                                }
                                let w = self.group_widths.get(*idx).copied().unwrap_or(Width::ZERO);
                                Ok(GroupOutcome::Atom(w))
                            }
                            None => Err(format!(
                                "unknown group name {} at position {}",
                                py_repr_str(&name),
                                name_start
                            )),
                        }
                    }
                    _ => Err(format!(
                        "unknown extension ?P{} at position {}",
                        self.token_at(self.pos),
                        paren_pos + 1
                    )),
                }
            }
            '(' => {
                // Conditional group: (?(id)yes-pattern|no-pattern)
                self.seen_content = true;
                self.pos += 1;
                let cond_start = self.pos;
                while self.pos < self.chars.len() && self.chars[self.pos] != ')' {
                    self.pos += 1;
                }
                if self.pos >= self.chars.len() {
                    return Err(format!(
                        "missing ), unterminated subpattern at position {}",
                        paren_pos
                    ));
                }
                let cond = self.slice(cond_start, self.pos);
                self.pos += 1; // ')'
                if !cond.is_empty() {
                    if cond.chars().all(|c| c.is_ascii_digit()) {
                        let num: usize = cond.parse().unwrap_or(usize::MAX);
                        self.pending_conditional_refs.push((num, cond_start));
                    } else if is_group_name(&cond) {
                        if !self.names.iter().any(|(existing, _)| *existing == cond) {
                            return Err(format!(
                                "unknown group name {} at position {}",
                                py_repr_str(&cond),
                                cond_start
                            ));
                        }
                    } else {
                        return Err(format!(
                            "bad character in group name {} at position {}",
                            py_repr_str(&cond),
                            cond_start
                        ));
                    }
                }
                self.stack.push(OpenGroup {
                    paren_pos,
                    group_index: None,
                });
                let inner = self.parse_alternation()?;
                if self.peek() == Some(')') {
                    self.pos += 1;
                    self.stack.pop();
                }
                Ok(GroupOutcome::Atom(inner))
            }
            c if c == '-' || matches!(c, 'a' | 'i' | 'L' | 'm' | 's' | 'u' | 'x') => {
                self.parse_flags_group(paren_pos)
            }
            _ => Err(format!(
                "unknown extension ?{} at position {}",
                self.token_at(self.pos),
                paren_pos + 1
            )),
        }
    }

    fn parse_flags_group(&mut self, paren_pos: usize) -> Res<GroupOutcome> {
        let mut flags = String::new();
        let mut off_flags = String::new();
        let mut in_off = false;
        loop {
            let Some(c) = self.peek() else {
                return Err(format!("missing -, : or ) at position {}", self.pos));
            };
            match c {
                'a' | 'i' | 'L' | 'm' | 's' | 'u' | 'x' => {
                    if in_off {
                        off_flags.push(c);
                    } else {
                        flags.push(c);
                    }
                    self.pos += 1;
                }
                '-' => {
                    if in_off {
                        return Err(format!(
                            "unknown extension ?- at position {}",
                            paren_pos + 1
                        ));
                    }
                    in_off = true;
                    self.pos += 1;
                }
                ':' => {
                    if in_off && off_flags.is_empty() {
                        return Err(format!("missing flag at position {}", self.pos));
                    }
                    if off_flags.chars().any(|f| matches!(f, 'a' | 'u' | 'L')) {
                        return Err(format!(
                            "bad inline flags: cannot turn off flags 'a', 'u' and 'L' at position {}",
                            self.pos
                        ));
                    }
                    if flags.contains('L') {
                        return Err(format!(
                            "bad inline flags: cannot use 'L' flag with a str pattern at position {}",
                            self.pos
                        ));
                    }
                    self.seen_content = true;
                    self.pos += 1;
                    self.stack.push(OpenGroup {
                        paren_pos,
                        group_index: None,
                    });
                    let inner = self.parse_alternation()?;
                    if self.peek() == Some(')') {
                        self.pos += 1;
                        self.stack.pop();
                    }
                    return Ok(GroupOutcome::Atom(inner));
                }
                ')' => {
                    if in_off {
                        if off_flags.is_empty() {
                            return Err(format!("missing flag at position {}", self.pos));
                        }
                        return Err(format!("missing : at position {}", self.pos));
                    }
                    if self.seen_content {
                        return Err(format!(
                            "global flags not at the start of the expression at position {}",
                            paren_pos
                        ));
                    }
                    let close_pos = self.pos;
                    self.pos += 1;
                    if flags.contains('L') {
                        return Err(format!(
                            "bad inline flags: cannot use 'L' flag with a str pattern at position {}",
                            close_pos
                        ));
                    }
                    return Ok(GroupOutcome::NoAtom);
                }
                other => {
                    if other.is_alphabetic() {
                        return Err(format!("unknown flag at position {}", self.pos));
                    }
                    return Err(format!("missing -, : or ) at position {}", self.pos));
                }
            }
        }
    }

    fn parse_escape(&mut self) -> Res<(Width, bool)> {
        let backslash = self.pos;
        self.pos += 1;
        let Some(c) = self.peek() else {
            return Err(format!(
                "bad escape (end of pattern) at position {}",
                backslash
            ));
        };
        match c {
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => {
                self.pos += 1;
                Ok((Width::fixed(1), true))
            }
            'b' | 'B' | 'A' | 'Z' => {
                self.pos += 1;
                Ok((Width::ZERO, false))
            }
            'a' | 'f' | 'n' | 'r' | 't' | 'v' => {
                self.pos += 1;
                Ok((Width::fixed(1), true))
            }
            'x' => {
                let _ = self.parse_hex_escape(backslash, 2)?;
                Ok((Width::fixed(1), true))
            }
            'u' => {
                let _ = self.parse_hex_escape(backslash, 4)?;
                Ok((Width::fixed(1), true))
            }
            'U' => {
                let _ = self.parse_hex_escape(backslash, 8)?;
                Ok((Width::fixed(1), true))
            }
            'N' => {
                self.parse_named_escape(backslash)?;
                Ok((Width::fixed(1), true))
            }
            '0'..='9' => self.parse_digit_escape(backslash, c),
            c if c.is_ascii_alphabetic() => {
                Err(format!("bad escape \\{} at position {}", c, backslash))
            }
            _ => {
                self.pos += 1;
                Ok((Width::fixed(1), true))
            }
        }
    }

    fn parse_hex_escape(&mut self, backslash: usize, count: usize) -> Res<char> {
        // self.pos is at the escape letter
        let digit_start = self.pos + 1;
        let mut i = digit_start;
        let mut taken = 0usize;
        while taken < count && i < self.chars.len() && self.chars[i].is_ascii_hexdigit() {
            i += 1;
            taken += 1;
        }
        if taken < count {
            let raw: String = self.chars[backslash..i].iter().collect();
            return Err(format!(
                "incomplete escape {} at position {}",
                raw, backslash
            ));
        }
        let hex = self.slice(digit_start, i);
        self.pos = i;
        let value = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
        Ok(char::from_u32(value).unwrap_or('\u{FFFD}'))
    }

    fn parse_named_escape(&mut self, backslash: usize) -> Res<()> {
        self.pos += 1; // 'N'
        if self.pos >= self.chars.len() {
            return Err(format!("missing {{ at position {}", self.pos));
        }
        if self.chars[self.pos] != '{' {
            return Err(format!("missing {{ at position {}", self.pos));
        }
        let brace_pos = self.pos;
        self.pos += 1;
        let name_start = self.pos;
        while self.pos < self.chars.len() && self.chars[self.pos] != '}' {
            self.pos += 1;
        }
        if self.pos >= self.chars.len() {
            return Err(format!(
                "missing }}, unterminated name at position {}",
                brace_pos
            ));
        }
        let close_pos = self.pos;
        if self.pos == name_start {
            return Err(format!("missing character name at position {}", close_pos));
        }
        self.pos += 1;
        let _ = backslash;
        // Without the Unicode character-name database any non-empty name is
        // accepted; CPython would reject unknown names ("undefined character name").
        Ok(())
    }

    fn parse_digit_escape(&mut self, backslash: usize, first: char) -> Res<(Width, bool)> {
        let n = self.chars.len();
        if first == '0' {
            // octal escape: \0 plus up to two more octal digits
            let mut i = self.pos + 1;
            let mut count = 0;
            while count < 2 && i < n && ('0'..='7').contains(&self.chars[i]) {
                i += 1;
                count += 1;
            }
            self.pos = i;
            return Ok((Width::fixed(1), true));
        }
        // three octal digits form an octal escape
        if ('1'..='7').contains(&first) {
            let mut i = self.pos;
            let mut count = 0;
            while count < 3 && i < n && ('0'..='7').contains(&self.chars[i]) {
                i += 1;
                count += 1;
            }
            if count == 3 {
                let raw = self.slice(self.pos, i);
                let value = u32::from_str_radix(&raw, 8).unwrap_or(0);
                if value > 0o377 {
                    return Err(format!(
                        "octal escape value \\{} outside of range 0-0o377 at position {}",
                        raw, backslash
                    ));
                }
                self.pos = i;
                return Ok((Width::fixed(1), true));
            }
        }
        // group reference: one or two digits
        let digit_pos = self.pos;
        let mut i = self.pos + 1;
        if i < n && self.chars[i].is_ascii_digit() {
            i += 1;
        }
        let number: usize = self.slice(self.pos, i).parse().unwrap_or(usize::MAX);
        self.pos = i;
        if number <= self.num_groups {
            if self.stack.iter().any(|g| g.group_index == Some(number)) {
                return Err(format!(
                    "cannot refer to an open group at position {}",
                    backslash
                ));
            }
            let w = self
                .group_widths
                .get(number)
                .copied()
                .unwrap_or(Width::ZERO);
            Ok((w, true))
        } else {
            Err(format!(
                "invalid group reference {} at position {}",
                number, digit_pos
            ))
        }
    }

    fn parse_class(&mut self) -> Res<Width> {
        let start = self.pos;
        self.pos += 1; // '['
        if self.peek() == Some('^') {
            self.pos += 1;
        }
        let mut first = true;
        loop {
            if self.pos >= self.chars.len() {
                return Err(format!("unterminated character set at position {}", start));
            }
            let c = self.chars[self.pos];
            if c == ']' && !first {
                self.pos += 1;
                return Ok(Width::fixed(1));
            }
            first = false;
            let item_start = self.pos;
            let left = self.parse_class_item()?;
            let item_end = self.pos;
            if self.peek() == Some('-')
                && self.pos + 1 < self.chars.len()
                && self.chars[self.pos + 1] != ']'
            {
                self.pos += 1;
                let right_start = self.pos;
                if self.pos >= self.chars.len() {
                    return Err(format!("unterminated character set at position {}", start));
                }
                let right = self.parse_class_item()?;
                let right_end = self.pos;
                let raw_left = self.slice(item_start, item_end);
                let raw_right = self.slice(right_start, right_end);
                let bad = match (left, right) {
                    (ClassAtom::Set, _) | (_, ClassAtom::Set) => true,
                    (ClassAtom::Char(l), ClassAtom::Char(r)) => l > r,
                    _ => false,
                };
                if bad {
                    return Err(format!(
                        "bad character range {}-{} at position {}",
                        raw_left, raw_right, item_start
                    ));
                }
            }
        }
    }

    /// Parse one character or class escape inside `[...]`.
    fn parse_class_item(&mut self) -> Res<ClassAtom> {
        let c = self.chars[self.pos];
        if c != '\\' {
            self.pos += 1;
            return Ok(ClassAtom::Char(c));
        }
        let backslash = self.pos;
        self.pos += 1;
        let Some(e) = self.peek() else {
            return Err(format!(
                "bad escape (end of pattern) at position {}",
                backslash
            ));
        };
        match e {
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => {
                self.pos += 1;
                Ok(ClassAtom::Set)
            }
            'a' => {
                self.pos += 1;
                Ok(ClassAtom::Char('\u{07}'))
            }
            'b' => {
                self.pos += 1;
                Ok(ClassAtom::Char('\u{08}'))
            }
            'f' => {
                self.pos += 1;
                Ok(ClassAtom::Char('\u{0c}'))
            }
            'n' => {
                self.pos += 1;
                Ok(ClassAtom::Char('\n'))
            }
            'r' => {
                self.pos += 1;
                Ok(ClassAtom::Char('\r'))
            }
            't' => {
                self.pos += 1;
                Ok(ClassAtom::Char('\t'))
            }
            'v' => {
                self.pos += 1;
                Ok(ClassAtom::Char('\u{0b}'))
            }
            'x' | 'u' | 'U' => {
                let count = match e {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let ch = self.parse_hex_escape(backslash, count)?;
                Ok(ClassAtom::Char(ch))
            }
            'N' => {
                self.parse_named_escape(backslash)?;
                Ok(ClassAtom::Opaque)
            }
            '0'..='7' => {
                let mut i = self.pos;
                let mut count = 0;
                let mut value: u32 = 0;
                while count < 3 && i < self.chars.len() && ('0'..='7').contains(&self.chars[i]) {
                    value = value * 8 + self.chars[i].to_digit(8).unwrap_or(0);
                    i += 1;
                    count += 1;
                }
                if value > 0o377 {
                    let raw = self.slice(self.pos, i);
                    return Err(format!(
                        "octal escape value \\{} outside of range 0-0o377 at position {}",
                        raw, backslash
                    ));
                }
                self.pos = i;
                Ok(ClassAtom::Char(char::from_u32(value).unwrap_or('\u{FFFD}')))
            }
            c if c.is_ascii_alphabetic() => {
                Err(format!("bad escape \\{} at position {}", c, backslash))
            }
            _ => {
                self.pos += 1;
                Ok(ClassAtom::Char(e))
            }
        }
    }
}

fn is_group_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_alphanumeric() || c == '_')
}

/// Validate a JSON Schema `pattern` the way `re.compile` would.
///
/// Returns the Python `re.error` string (e.g. `missing ), unterminated
/// subpattern at position 9`) when invalid.
pub fn validate_pattern(pattern: &str) -> Result<(), String> {
    validate_inner(pattern).map_err(|msg| decorate_error(pattern, msg))
}

/// CPython appends ` (line L, column C)` when the pattern contains a newline.
fn decorate_error(pattern: &str, msg: String) -> String {
    if !pattern.contains('\n') {
        return msg;
    }
    let Some(idx) = msg.rfind(" at position ") else {
        return msg;
    };
    let digits = &msg[idx + " at position ".len()..];
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return msg;
    }
    let Ok(pos) = digits.parse::<usize>() else {
        return msg;
    };
    let chars: Vec<char> = pattern.chars().collect();
    let upto = pos.min(chars.len());
    let mut line = 1usize;
    let mut last_nl: Option<usize> = None;
    for (i, c) in chars.iter().take(upto).enumerate() {
        if *c == '\n' {
            line += 1;
            last_nl = Some(i);
        }
    }
    let col = match last_nl {
        Some(nl) => pos - nl,
        None => pos + 1,
    };
    format!("{} (line {}, column {})", msg, line, col)
}

fn validate_inner(pattern: &str) -> Result<(), String> {
    let mut parser = Parser {
        chars: pattern.chars().collect(),
        pos: 0,
        num_groups: 0,
        stack: Vec::new(),
        group_widths: vec![Width::ZERO],
        names: Vec::new(),
        pending_conditional_refs: Vec::new(),
        seen_content: false,
    };
    let _ = parser.parse_alternation()?;
    if parser.pos < parser.chars.len() && parser.chars[parser.pos] == ')' {
        return Err(format!("unbalanced parenthesis at position {}", parser.pos));
    }
    if let Some(open) = parser.stack.last() {
        return Err(format!(
            "missing ), unterminated subpattern at position {}",
            open.paren_pos
        ));
    }
    for (number, pos) in &parser.pending_conditional_refs {
        if *number == 0 || *number > parser.num_groups {
            return Err(format!(
                "invalid group reference {} at position {}",
                number, pos
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(pattern: &str) -> String {
        validate_pattern(pattern).unwrap_err()
    }

    #[test]
    fn accepts_common_valid_patterns() {
        for p in [
            r"^\d{4}-\d{2}-\d{2}$",
            r"^[A-Za-z0-9_-]{1,64}$",
            r"SELECT .*",
            r"[a-z-]",
            r"[]a]",
            r"[^]a]",
            r"(?i)a",
            r"(?i)(?m)a",
            r"(?i:a)",
            r"(?=a)b",
            r"(?<=a)",
            r"(?<=(a))",
            r"(?<=a{2})",
            r"(?<!\x41)",
            r"(?P<x>a)(?P=x)",
            r"(a)\1",
            r"(a)(\1)",
            r"a++",
            r"a??",
            r"a*?",
            r"a{1,2}+",
            r"a{2}?",
            r"a{1,}",
            r"a{,2}",
            r"a{}",
            r"a{,}",
            r"\123",
            r"\0",
            r"\08",
            r"(a)(?(1)b)",
            r"(?(1)a|b)(x)",
            r"(?P<g>a)(?(g)b|c)",
            r"\N{LATIN SMALL LETTER A}",
            r"[\N{LATIN SMALL LETTER A}-a]",
            r"(?#abc)",
            r"[\b]",
            r"[--0]",
            r"(?x)a b",
            r"",
        ]
        .into_iter()
        {
            assert!(validate_pattern(p).is_ok(), "expected valid: {}", p);
        }
    }

    #[test]
    fn reports_python_errors_for_unbalanced_groups() {
        assert_eq!(err("("), "missing ), unterminated subpattern at position 0");
        assert_eq!(
            err("SELECT .*("),
            "missing ), unterminated subpattern at position 9"
        );
        assert_eq!(
            err("(abc"),
            "missing ), unterminated subpattern at position 0"
        );
        assert_eq!(err("abc)"), "unbalanced parenthesis at position 3");
        assert_eq!(err(")"), "unbalanced parenthesis at position 0");
        assert_eq!(
            err("((a)"),
            "missing ), unterminated subpattern at position 0"
        );
        assert_eq!(
            err("(a(b)"),
            "missing ), unterminated subpattern at position 0"
        );
        assert_eq!(
            err("a(b(c"),
            "missing ), unterminated subpattern at position 3"
        );
        assert_eq!(
            err("(?="),
            "missing ), unterminated subpattern at position 0"
        );
    }

    #[test]
    fn reports_python_errors_for_classes_and_escapes() {
        assert_eq!(err("["), "unterminated character set at position 0");
        assert_eq!(err("[abc"), "unterminated character set at position 0");
        assert_eq!(err("[a-b"), "unterminated character set at position 0");
        assert_eq!(err("[]"), "unterminated character set at position 0");
        assert_eq!(err("[^]"), "unterminated character set at position 0");
        assert_eq!(err("[z-a]"), "bad character range z-a at position 1");
        assert_eq!(err(r"[\d-a]"), r"bad character range \d-a at position 1");
        assert_eq!(err(r"[a-\d]"), r"bad character range a-\d at position 1");
        assert_eq!(err(r"[\w-a]"), r"bad character range \w-a at position 1");
        assert_eq!(err(r"[a-\n]"), r"bad character range a-\n at position 1");
        assert_eq!(err(r"[\d-\w]"), r"bad character range \d-\w at position 1");
        assert_eq!(err(r"\q"), r"bad escape \q at position 0");
        assert_eq!(err(r"\p{L}"), r"bad escape \p at position 0");
        assert_eq!(err(r"\k<a>"), r"bad escape \k at position 0");
        assert_eq!(err(r"[\A]"), r"bad escape \A at position 1");
        assert_eq!(err(r"\xZZ"), r"incomplete escape \x at position 0");
        assert_eq!(err(r"\x4"), r"incomplete escape \x4 at position 0");
        assert_eq!(err(r"\u123"), r"incomplete escape \u123 at position 0");
        assert_eq!(
            err(r"\U1234567"),
            r"incomplete escape \U1234567 at position 0"
        );
        assert!(err(r"\").starts_with("bad escape (end of pattern) at position 0"));
        assert_eq!(err(r"\N"), "missing { at position 2");
    }

    #[test]
    fn reports_python_errors_for_quantifiers() {
        assert_eq!(err("*abc"), "nothing to repeat at position 0");
        assert_eq!(err("+abc"), "nothing to repeat at position 0");
        assert_eq!(err("?abc"), "nothing to repeat at position 0");
        assert_eq!(err("^*"), "nothing to repeat at position 1");
        assert_eq!(err("a|*"), "nothing to repeat at position 2");
        assert_eq!(err("(*)"), "nothing to repeat at position 1");
        assert_eq!(err("{2}"), "nothing to repeat at position 0");
        assert_eq!(err("{1,2}"), "nothing to repeat at position 0");
        assert_eq!(err(r"\b*"), "nothing to repeat at position 2");
        assert_eq!(err(r"\Z*"), "nothing to repeat at position 2");
        assert_eq!(err("(?:*)"), "nothing to repeat at position 3");
        assert_eq!(err("a**"), "multiple repeat at position 2");
        assert_eq!(err("a{2}{3}"), "multiple repeat at position 4");
        assert_eq!(err("a+*"), "multiple repeat at position 2");
        assert_eq!(err("a**?"), "multiple repeat at position 2");
        assert_eq!(
            err("a{3,2}"),
            "min repeat greater than max repeat at position 2"
        );
        assert_eq!(
            err("a{2,1}"),
            "min repeat greater than max repeat at position 2"
        );
        assert_eq!(
            err("{3,2}"),
            "min repeat greater than max repeat at position 1"
        );
        assert_eq!(
            err("ab{3,2}"),
            "min repeat greater than max repeat at position 3"
        );
        assert_eq!(err(r"\d**"), "multiple repeat at position 3");
    }

    #[test]
    fn reports_python_errors_for_groups_and_flags() {
        assert_eq!(err("(?<name>a)"), "unknown extension ?<n at position 1");
        assert_eq!(err("(?Z)"), "unknown extension ?Z at position 1");
        assert_eq!(err("(?P<a"), "missing >, unterminated name at position 4");
        assert_eq!(
            err("(?P<a>"),
            "missing ), unterminated subpattern at position 0"
        );
        assert_eq!(err("(?P<>a)"), "missing group name at position 4");
        assert_eq!(
            err("(?P<1>a)"),
            "bad character in group name '1' at position 4"
        );
        assert_eq!(
            err("(?P<a b>x)"),
            "bad character in group name 'a b' at position 4"
        );
        assert_eq!(
            err("(?P<a>a)(?P<a>b)"),
            "redefinition of group name 'a' as group 2; was group 1 at position 12"
        );
        assert_eq!(err("(?P=x)"), "unknown group name 'x' at position 4");
        assert_eq!(
            err("(?P<name>a)(?P=nam)"),
            "unknown group name 'nam' at position 15"
        );
        assert_eq!(
            err("(?P=1)"),
            "bad character in group name '1' at position 4"
        );
        assert_eq!(err("(?P=)"), "missing group name at position 4");
        assert_eq!(err("(?P"), "unexpected end of pattern at position 3");
        assert_eq!(err("(?<"), "unexpected end of pattern at position 3");
        assert_eq!(
            err("a(?i)b"),
            "global flags not at the start of the expression at position 1"
        );
        assert_eq!(err("(?-i)"), "missing : at position 4");
        assert_eq!(err("(?i-:a)"), "missing flag at position 4");
        assert_eq!(
            err("(?-a:x)"),
            "bad inline flags: cannot turn off flags 'a', 'u' and 'L' at position 4"
        );
        assert_eq!(
            err("(?L)a"),
            "bad inline flags: cannot use 'L' flag with a str pattern at position 3"
        );
        assert_eq!(
            err("(?iL:a)"),
            "bad inline flags: cannot use 'L' flag with a str pattern at position 4"
        );
        assert_eq!(
            err("(?#abc"),
            "missing ), unterminated comment at position 0"
        );
        assert_eq!(err(r"\1(a)"), "invalid group reference 1 at position 1");
        assert_eq!(err(r"(a)\2"), "invalid group reference 2 at position 4");
        assert_eq!(err(r"(a)\10"), "invalid group reference 10 at position 4");
        assert_eq!(err(r"\8"), "invalid group reference 8 at position 1");
        assert_eq!(err(r"(a\1)"), "cannot refer to an open group at position 2");
        assert_eq!(err("(?(1)a|b)"), "invalid group reference 1 at position 3");
        assert_eq!(err("(?(x)a|b)"), "unknown group name 'x' at position 3");
        assert_eq!(
            err("(?(g)a)(?P<g>b)"),
            "unknown group name 'g' at position 3"
        );
        assert_eq!(
            err("(?P<a>x(?P=a)"),
            "cannot refer to an open group at position 11"
        );
        assert_eq!(
            err("(?P<a>x)(?P=a"),
            "missing ), unterminated name at position 12"
        );
        assert_eq!(err("(?a|b)*"), "missing -, : or ) at position 3");
        assert_eq!(err("(?ab)"), "unknown flag at position 3");
        assert_eq!(
            err(r"(?<\[=a{2})b"),
            r"unknown extension ?<\[ at position 1"
        );
        assert_eq!(err(r"(?P\d=a)"), r"unknown extension ?P\d at position 1");
        assert_eq!(
            err(r"\777"),
            r"octal escape value \777 outside of range 0-0o377 at position 0"
        );
        assert_eq!(
            err(r"[\400]"),
            r"octal escape value \400 outside of range 0-0o377 at position 1"
        );
        assert_eq!(err("(?i-)"), "missing flag at position 4");
    }

    #[test]
    fn newline_in_pattern_appends_line_and_column() {
        assert_eq!(
            err("a\nb("),
            "missing ), unterminated subpattern at position 3 (line 2, column 2)"
        );
        assert_eq!(
            err("a\n(?i)b"),
            "global flags not at the start of the expression at position 2 (line 2, column 1)"
        );
        assert!(validate_pattern("(?i)a\nb").is_ok());
        // lookbehind width errors carry no position, so no line suffix either
        assert_eq!(
            err("a\n(?<=b+)"),
            "look-behind requires fixed-width pattern"
        );
    }

    #[test]
    fn lookbehind_requires_fixed_width() {
        assert_eq!(err("(?<=a+)b"), "look-behind requires fixed-width pattern");
        assert_eq!(err("(?<!a*)b"), "look-behind requires fixed-width pattern");
        assert_eq!(
            err("(?<=a|bc)d"),
            "look-behind requires fixed-width pattern"
        );
        assert_eq!(
            err("(?<=a{1,2})"),
            "look-behind requires fixed-width pattern"
        );
        assert_eq!(
            err("(?<=a{2,3})"),
            "look-behind requires fixed-width pattern"
        );
        assert!(validate_pattern("(?<=a{2})b").is_ok());
        assert!(validate_pattern("(?<=\x41)b").is_ok());
        assert!(validate_pattern("(?<=(a))b").is_ok());
    }
}
