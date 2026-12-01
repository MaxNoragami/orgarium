//! Objects Org reads as one piece with no objects inside: export snippets, macros, inline Babel calls and inline source blocks. The parser keeps them as text, but nothing inside them is read as an object.
use crate::inline::{Found, prev_char};
use crate::link::joins_latin_word;

/// `@@backend:value@@`: its value runs to the next `@@`, across lines, as `org-element-export-snippet-parser` reads it.
pub(crate) fn export_snippet(rest: &str) -> Option<Found> {
    let after = rest.strip_prefix("@@")?;
    let backend = after
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    if backend == 0 || after.as_bytes().get(backend) != Some(&b':') {
        return None;
    }
    let value = 2 + backend + 1;
    let end = rest[value..].find("@@")? + value;
    Some(Found::Plain(end + 2))
}

/// `{{{name}}}` or `{{{name(args)}}}`, as `org-element-macro-parser` reads it: the name is an ASCII letter, then letters, digits, `-` and `_`, and the arguments run to the first `)}}}`, across lines.
pub(crate) fn macro_call(rest: &str) -> Option<Found> {
    let after = rest.strip_prefix("{{{")?;
    if !after.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let name = after
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        .count();
    let tail = &after[name..];
    let len = match tail.strip_prefix('(').and_then(|a| a.find(")}}}")) {
        Some(args) => 1 + args + 4,
        None if tail.starts_with("}}}") => 3,
        None => return None,
    };
    Some(Found::Plain(3 + name + len))
}

/// `call_name[header](args)[header]` at `s[i..]`, as `org-element-inline-babel-call-parser` reads it, or `src_lang[header]{body}`, as `org-element-inline-src-block-parser` does: at a word start, with brackets that pair up, across lines.
pub(crate) fn babel(s: &str, i: usize) -> Option<Found> {
    let rest = &s[i..];
    let (after, body) = if let Some(a) = rest.strip_prefix("call_") {
        (a, b'(')
    } else {
        (rest.strip_prefix("src_")?, b'{')
    };
    if prev_char(s, i).is_some_and(joins_latin_word) {
        return None;
    }
    let banned: &[u8] = if body == b'(' { b" \t\n[(" } else { b" \t\n[{" };
    let name = after.bytes().take_while(|b| !banned.contains(b)).count();
    if name == 0 {
        return None;
    }
    let mut at = rest.len() - after.len() + name;
    at += paired(&rest[at..], b'[').unwrap_or(0);
    at += paired(&rest[at..], body)?;
    if body == b'(' {
        at += paired(&rest[at..], b'[').unwrap_or(0);
    }
    Some(Found::Plain(at))
}

/// The length of `open`, the text to its matching close, and the close, at the start of `s`, counting only that kind of bracket, as `org-element--parse-paired-brackets` does.
fn paired(s: &str, open: u8) -> Option<usize> {
    let close = match open {
        b'(' => b')',
        b'[' => b']',
        _ => b'}',
    };
    if s.as_bytes().first() != Some(&open) {
        return None;
    }
    let mut depth = 0usize;
    for (k, &b) in s.as_bytes().iter().enumerate() {
        if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(k + 1);
            }
        }
    }
    None
}
