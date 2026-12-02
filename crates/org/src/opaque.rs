//! Objects Org reads as one piece with no objects inside: export snippets, macros, inline Babel calls and inline source blocks. The parser keeps them as text, but nothing inside them is read as an object.
use crate::closers::{Source, work};
use crate::inline::{Found, prev_char};
use crate::link::joins_latin_word;
use crate::spans::Opaque;

/// `@@backend:value@@`: its value runs to the next `@@`, across lines, as `org-element-export-snippet-parser` reads it.
pub(crate) fn export_snippet(src: &mut Source, i: usize) -> Option<Found> {
    let rest = &src.s[i..];
    let after = rest.strip_prefix("@@")?;
    let backend = after
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-')
        .count();
    work::add(backend + 1);
    if backend == 0 || after.as_bytes().get(backend) != Some(&b':') {
        return None;
    }
    let value = 2 + backend + 1;
    let end = src.find(i + value, "@@")? - i;
    Some(Found::Opaque(Opaque::ExportSnippet, end + 2))
}

/// `{{{name}}}` or `{{{name(args)}}}`, as `org-element-macro-parser` reads it: the name is an ASCII letter, then letters, digits, `-` and `_`, and the arguments run to the first `)}}}`, across lines.
pub(crate) fn macro_call(src: &mut Source, i: usize) -> Option<Found> {
    let rest = &src.s[i..];
    let after = rest.strip_prefix("{{{")?;
    if !after.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let name = after
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        .count();
    work::add(name + 1);
    let tail = &after[name..];
    let open = i + 3 + name;
    let len = match tail.starts_with('(') {
        true => src.find(open + 1, ")}}}")? + 4 - open,
        false if tail.starts_with("}}}") => 3,
        false => return None,
    };
    Some(Found::Opaque(Opaque::Macro, 3 + name + len))
}

/// `call_name[header](args)[header]` at `s[i..]`, as `org-element-inline-babel-call-parser` reads it, or `src_lang[header]{body}`, as `org-element-inline-src-block-parser` does: at a word start, with brackets that pair up, across lines.
pub(crate) fn babel(src: &mut Source, i: usize) -> Option<Found> {
    let s = src.s;
    let rest = &s[i..];
    let (after, body) = if let Some(a) = rest.strip_prefix("call_") {
        (a, b'(')
    } else {
        (rest.strip_prefix("src_")?, b'{')
    };
    if prev_char(s, i).is_some_and(joins_latin_word) {
        return None;
    }
    let banned: &'static [u8] = if body == b'(' { b" \t\n[(" } else { b" \t\n[{" };
    let from = i + rest.len() - after.len();
    let name = src.find_any(from, banned).unwrap_or(s.len()) - from;
    if name == 0 {
        return None;
    }
    let mut at = i + rest.len() - after.len() + name;
    let mut past = |at: usize, open| src.pair(at, open).map(|close| close + 1);
    at = past(at, b'[').unwrap_or(at);
    at = past(at, body)?;
    if body == b'(' {
        at = past(at, b'[').unwrap_or(at);
    }
    let kind = match body {
        b'(' => Opaque::BabelCall,
        _ => Opaque::InlineSource,
    };
    Some(Found::Opaque(kind, at - i))
}
