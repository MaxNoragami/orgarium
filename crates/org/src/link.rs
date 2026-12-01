//! Links: bracket links and plain URLs, as `org-element-link-parser` reads them.
use crate::inline::{Found, ZWSP, prev_char};
use org_model::{AtomKind, MarkKind};

/// A bracket link, `[[path]]` or `[[path][label]]`, where links may be.
pub(crate) fn link(rest: &str, links: bool) -> Option<Found> {
    if !links {
        return None;
    }
    first_link(rest)
}

/// The bracket link in `rest` whose path ends at `close`, if what follows makes one.
fn bracket(rest: &str, close: usize) -> Option<Found> {
    let target = &one_line(&unescape(&rest[2..close]));
    let after = &rest[close..];
    if after.starts_with("]]") {
        return Some(Found::Atom(AtomKind::Link(target.to_owned()), close + 2));
    }
    let desc = after.strip_prefix("][")?;
    let end = desc.find("]]")?;
    if end == 0 {
        return None;
    }
    let start = close + 2;
    Some(Found::Span {
        kind: MarkKind::Link(target.to_owned()),
        inner: start..start + end,
        len: start + end + 2,
    })
}

/// The steps one element of a bracket link's path, at `i` of `s`, can take, in the order `org-link-bracket-re` tries them: any character but a bracket or a backslash; an odd run of backslashes and a bracket; or backslashes, as many as can go first, and one character that is not a bracket, which may be a backslash.
fn steps(s: &str, i: usize) -> Vec<usize> {
    let b = s.as_bytes();
    match b[i] {
        b'[' | b']' => Vec::new(),
        b'\\' => {
            let run = b[i..].iter().take_while(|&&c| c == b'\\').count();
            let mut out = Vec::new();
            if run % 2 == 1 && matches!(b.get(i + run), Some(b'[' | b']')) {
                out.push(i + run + 1);
            }
            for m in (1..=run).rev() {
                if let Some(c) = s[i + m..]
                    .chars()
                    .next()
                    .filter(|c| !matches!(c, '[' | ']'))
                {
                    out.push(i + m + c.len_utf8());
                }
            }
            out
        }
        _ => vec![i + s[i..].chars().next().map_or(1, char::len_utf8)],
    }
}

/// The first bracket link in `rest` that `org-link-bracket-re` finds, trying paths as it does: depth first, each element in its order, a longer path before a shorter one. Whether a path can be finished from a place does not depend on how it got there, so a place that failed is not tried again.
fn first_link(rest: &str) -> Option<Found> {
    let s = &rest[2..];
    let mut failed = vec![false; s.len() + 1];
    let mut todo = vec![(0usize, 0usize)];
    while let Some((i, next)) = todo.pop() {
        let options = if i < s.len() { steps(s, i) } else { Vec::new() };
        if let Some(&j) = options.get(next) {
            todo.push((i, next + 1));
            if !failed[j] {
                todo.push((j, 0));
            }
            continue;
        }
        if i > 0 && s.as_bytes().get(i) == Some(&b']') {
            if let Some(found) = bracket(rest, i + 2) {
                return Some(found);
            }
        }
        failed[i] = true;
    }
    None
}

/// A link path with its escapes undone, as `org-link-unescape` does: each run of backslashes before a bracket or at the end halved.
pub fn unescape(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut chars = path.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let run = path[i..].chars().take_while(|&c| c == '\\').count();
        for _ in 1..run {
            chars.next();
        }
        let before_bracket = matches!(path[i + run..].chars().next(), None | Some('[' | ']'));
        let keep = if before_bracket { run / 2 } else { run };
        out.extend(std::iter::repeat_n('\\', keep));
    }
    out
}

/// A link path escaped as `org-link-escape` writes it: each run of backslashes before a bracket or at the end doubled, and each bracket escaped.
pub fn escape(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 4);
    let mut run = 0;
    for c in path.chars() {
        match c {
            '\\' => run += 1,
            '[' | ']' => {
                out.extend(std::iter::repeat_n('\\', run * 2 + 1));
                run = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', run));
                run = 0;
            }
        }
        if c != '\\' {
            out.push(c);
        }
    }
    out.extend(std::iter::repeat_n('\\', run * 2));
    out
}

/// A link path over several lines as Org reads it: each line break, with the spaces and tabs around it, one space.
fn one_line(path: &str) -> String {
    if !path.contains('\n') {
        return path.to_owned();
    }
    let lines: Vec<&str> = path.split('\n').collect();
    let last = lines.len() - 1;
    let trimmed = lines
        .iter()
        .enumerate()
        .map(|(n, line)| match (n == 0, n == last) {
            (true, _) => line.trim_end_matches([' ', '\t']),
            (_, true) => line.trim_start_matches([' ', '\t']),
            _ => line.trim_matches([' ', '\t']),
        });
    trimmed.collect::<Vec<_>>().join(" ")
}

/// Link types a plain link can have: those of Org with `emacs -Q`.
const LINK_TYPES: [&str; 24] = [
    "bbdb",
    "bibtex",
    "docview",
    "doi",
    "elisp",
    "eww",
    "file+emacs",
    "file+sys",
    "file",
    "ftp",
    "gnus",
    "help",
    "https",
    "http",
    "id",
    "info",
    "irc",
    "mailto",
    "mhe",
    "news",
    "rmail",
    "shell",
    "shortdoc",
    "w3m",
];

/// A plain link such as `https://x.org` or `file:a.org`, as `org-link-plain-re` reads it.
pub(crate) fn url(s: &str, i: usize) -> Option<Found> {
    if prev_char(s, i).is_some_and(joins_latin_word) {
        return None;
    }
    let rest = &s[i..];
    let kind = LINK_TYPES.into_iter().find(|t| {
        let b = rest.as_bytes();
        b.len() > t.len() && b[..t.len()].eq_ignore_ascii_case(t.as_bytes()) && b[t.len()] == b':'
    })?;
    let path = &rest[kind.len() + 1..];
    let mut end = None;
    let (mut at, mut units) = (0, 0);
    while let Some(len) = path_unit(&path[at..]) {
        let unit = &path[at..at + len];
        at += len;
        units += 1;
        if units > 1 && ends_path(unit) {
            end = Some(at);
        }
    }
    let len = kind.len() + 1 + end?;
    Some(Found::Span {
        kind: MarkKind::Url,
        inner: 0..len,
        len,
    })
}

/// Whether a link type after `c` is inside a word, so not at the `word-start` that `org-link-plain-re` needs.
///
/// Emacs sees a word start between word characters of different scripts, so only a Latin word character joins a type that follows: an ASCII letter or digit, `$`, `%` or `'`, which Org's syntax table makes word characters, a Latin letter, `²`, `³`, `¹` or `µ`, and any combining mark.
pub(crate) fn joins_latin_word(c: char) -> bool {
    let latin = |c: char| match c as u32 {
        0xB2 | 0xB3 | 0xB5 | 0xB9 => true,
        0xC0..=0x24F => c != '×' && c != '÷',
        0x2B0..=0x2FF | 0x1E00..=0x1EFF | 0x2C60..=0x2C7F | 0xA720..=0xA7FF | 0xAB30..=0xAB6F => {
            c.is_alphabetic()
        }
        0xFB00..=0xFB06 => true,
        _ => false,
    };
    let combining = |c: char| {
        matches!(c as u32,
            0x300..=0x36F | 0x483..=0x489 | 0x591..=0x5BD | 0x610..=0x61A | 0x64B..=0x65F
            | 0x670 | 0x6D6..=0x6DC | 0x900..=0x903 | 0x93A..=0x94F | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
    };
    c.is_ascii_alphanumeric() || matches!(c, '$' | '%' | '\'') || latin(c) || combining(c)
}

/// A character of a link path that is no space or bracket.
fn plain_path_char(c: char) -> bool {
    !" \t\n[]()<>".contains(c)
}

/// The length of one piece of a link path at the start of `s`: a character, or a bracketed group.
fn path_unit(s: &str) -> Option<usize> {
    let c = s.chars().next()?;
    if plain_path_char(c) {
        return Some(c.len_utf8());
    }
    if !"<([".contains(c) {
        return None;
    }
    let mut at = 1;
    loop {
        let c = s[at..].chars().next()?;
        if plain_path_char(c) {
            at += c.len_utf8();
        } else if "<([".contains(c) {
            let inner = s[at + 1..].find(|c| !plain_path_char(c))? + at + 1;
            if !"])>".contains(&s[inner..inner + 1]) {
                return None;
            }
            at = inner + 1;
        } else if "])>".contains(c) {
            return Some(at + 1);
        } else {
            return None;
        }
    }
}

/// Whether a link path may end with `unit`: a group, `-`, `/`, or a character that is no ASCII punctuation or space.
fn ends_path(unit: &str) -> bool {
    let c = unit.chars().next().unwrap_or(' ');
    unit.len() > c.len_utf8()
        || c == '-'
        || c == '/'
        || !(c.is_ascii_punctuation() || c.is_whitespace() || c == ZWSP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_escape_and_unescape_as_org_does() {
        for (path, written) in [
            ("a b.org", "a b.org"),
            ("a[1].org", "a\\[1\\].org"),
            ("x\\", "x\\\\"),
            ("x\\]y", "x\\\\\\]y"),
            ("a\\b", "a\\b"),
        ] {
            assert_eq!(escape(path), written, "{path}");
            assert_eq!(unescape(written), path, "{written}");
            let link = format!("[[{written}][d]] after");
            let Some(Found::Span { kind, len, .. }) = super::link(&link, true) else {
                panic!("{link} is a link")
            };
            assert_eq!(kind, MarkKind::Link(path.to_owned()));
            assert_eq!(len, link.len() - " after".len());
        }
    }
}
