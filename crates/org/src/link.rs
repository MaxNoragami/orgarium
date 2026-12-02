//! Links: bracket links and plain URLs, as `org-element-link-parser` reads them.
use crate::closers::{Source, work};
use crate::inline::{Found, ZWSP, prev_char};
use org_model::{AtomKind, MarkKind};

/// A bracket link, `[[path]]` or `[[path][label]]`, where links may be.
pub(crate) fn link(src: &mut Source, i: usize, links: bool) -> Option<Found> {
    if !links {
        return None;
    }
    first_link(src, i)
}

/// The bracket link at `i` whose path ends at `close`, if what follows makes one.
fn bracket(src: &mut Source, i: usize, close: usize) -> Option<Found> {
    let rest = &src.s[i..];
    let target = &one_line(&unescape(&rest[2..close]));
    let after = &rest[close..];
    if after.starts_with("]]") {
        return Some(Found::Atom(AtomKind::Link(target.to_owned()), close + 2));
    }
    after.strip_prefix("][")?;
    let end = src.find(i + close + 2, "]]")? - (i + close + 2);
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
        b'[' | b']' => {
            work::add(1);
            Vec::new()
        }
        b'\\' => {
            let run = b[i..].iter().take_while(|&&c| c == b'\\').count();
            work::add(run);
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
        _ => {
            work::add(1);
            vec![i + s[i..].chars().next().map_or(1, char::len_utf8)]
        }
    }
}

/// The first bracket link in `rest` that `org-link-bracket-re` finds, trying paths as it does: depth first, each element in its order, a longer path before a shorter one. Whether a path can be finished from a place does not depend on how it got there, so a place that failed is not tried again.
fn first_link(src: &mut Source, at: usize) -> Option<Found> {
    let whole = src.s;
    let s = &whole[at + 2..];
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
        if i > 0
            && s.as_bytes().get(i) == Some(&b']')
            && let Some(found) = bracket(src, at, i + 2)
        {
            return Some(found);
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
pub(crate) fn url(src: &mut Source, i: usize) -> Option<Found> {
    let s = src.s;
    if prev_char(s, i).is_some_and(joins_latin_word) {
        return None;
    }
    let rest = &s[i..];
    let kind = LINK_TYPES.into_iter().find(|t| {
        let b = rest.as_bytes();
        b.len() > t.len() && b[..t.len()].eq_ignore_ascii_case(t.as_bytes()) && b[t.len()] == b':'
    })?;
    work::add(kind.len() + 1);
    let len = plain_path_end(src, i + kind.len() + 1)? - i;
    Some(Found::Span {
        kind: MarkKind::Url,
        inner: 0..len,
        len,
    })
}

/// No `\\<` word start after `c`: a Latin word character or combining mark (`word-combining-categories`), or a C1 control.
pub(crate) fn joins_latin_word(c: char) -> bool {
    (word(c) && (latin(c) || combining(c))) || ('\u{80}'..='\u{9f}').contains(&c)
}

/// The blocks Emacs's `char-script-table` gives the script `latin`.
fn latin(c: char) -> bool {
    matches!(c as u32,
        0x0..=0x7F | 0xA0..=0x24F | 0x2B0..=0x2E9 | 0x2EC..=0x36F | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1EFF | 0x2C60..=0x2C7F | 0xA700..=0xA7FF | 0xAB30..=0xAB64
        | 0xAB66..=0xAB6F | 0xFB00..=0xFB06 | 0xFE20..=0xFE2F | 0x10780..=0x107BF
        | 0x1DF00..=0x1DFFF)
}

/// A character in Emacs's category `^`: a nonspacing mark, or a combining mark for symbols.
fn combining(c: char) -> bool {
    use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};
    c.general_category() == GeneralCategory::NonspacingMark
        || ('\u{20D0}'..='\u{20FF}').contains(&c)
}

/// Word characters of Org's syntax table, among Latin characters and combining marks.
fn word(c: char) -> bool {
    match c {
        '\0'..='\x7f' => c.is_ascii_alphanumeric() || matches!(c, '$' | '%' | '\''),
        '\u{80}'..='\u{ff}' => {
            (c.is_alphabetic() && !matches!(c, 'ª' | 'º'))
                || matches!(c, '¥' | '²' | '³' | '·' | '¹')
        }
        _ => !matches!(
            c,
            'ˇ' | 'ˉ' | 'ː' | '˘' | '˙' | '˚' | '˛' | '˝' | '\u{F18}' | '\u{F39}' | '\u{FC6}'
        ),
    }
}

/// A character of a link path that is no space or bracket.
fn plain_path_char(c: char) -> bool {
    !" \t\n[]()<>".contains(c)
}

const PATH_STOP: &[u8] = b" \t\n[]()<>";

/// As `org-link-plain-re`: after the last piece but the first that may end a path. Runs are read once for all paths.
fn plain_path_end(src: &mut Source, p: usize) -> Option<usize> {
    let s = src.s;
    let run = src.find_any(p, PATH_STOP).unwrap_or(s.len());
    if run == p {
        let first = path_unit(&s[run..])?;
        return tail(src, run + first);
    }
    let after = tail(src, run);
    let in_run = match src.run_ok {
        Some((end, ok)) if end == run => ok,
        _ => {
            let k = s[..run].rfind(|c: char| !plain_path_char(c) || ends_path_char(c));
            work::add(run - k.unwrap_or(0));
            let ok = k.filter(|&k| plain_path_char(s[k..].chars().next().unwrap_or(' ')));
            src.run_ok = Some((run, ok));
            ok
        }
    };
    let first = s[p..].chars().next().map_or(1, char::len_utf8);
    let in_run = in_run
        .filter(|&k| k >= p + first)
        .map(|k| k + s[k..].chars().next().map_or(1, char::len_utf8));
    after.or(in_run)
}

fn tail(src: &mut Source, at: usize) -> Option<usize> {
    let s = src.s;
    let mut chain = Vec::new();
    let mut k = at;
    let mut known = None;
    loop {
        if let Some(&best) = src.tails.get(&k) {
            known = best;
            break;
        }
        let Some(len) = path_unit(&s[k..]) else {
            break;
        };
        work::add(len);
        chain.push((k, k + len, ends_path(&s[k..k + len])));
        k += len;
    }
    let mut best = known;
    for (start, end, ok) in chain.into_iter().rev() {
        if best.is_none() && ok {
            best = Some(end);
        }
        src.tails.insert(start, best);
    }
    best
}

fn ends_path_char(c: char) -> bool {
    let mut b = [0; 4];
    ends_path(c.encode_utf8(&mut b))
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
            let Some(Found::Span { kind, len, .. }) =
                super::link(&mut crate::closers::Text::new(&link).source(), 0, true)
            else {
                panic!("{link} is a link")
            };
            assert_eq!(kind, MarkKind::Link(path.to_owned()));
            assert_eq!(len, link.len() - " after".len());
        }
    }
}
