//! Inline Org objects: emphasis, links, timestamps, LaTeX fragments,
//! footnote references and statistics cookies. Rules follow
//! `org-element.el` (`org-element--parse-generic-emphasis` and friends).
use org_model::{ATOM, Atom, AtomKind, Mark, MarkKind, MathDelim, Rich};

const ZWSP: char = '\u{200B}';

pub fn parse(s: &str) -> Rich {
    let mut rich = Rich::default();
    into(&mut rich, s, Scope::Text);
    rich
}

fn into(rich: &mut Rich, s: &str, scope: Scope) {
    let mut plain = 0;
    let mut i = 0;
    while i < s.len() {
        match object_at(s, i, scope) {
            Some(Found::Atom(kind, len)) => {
                rich.text.push_str(&s[plain..i]);
                rich.text.push(ATOM);
                rich.atoms.push(Atom {
                    kind,
                    source: Some(s[i..i + len].to_owned()),
                });
                i += len;
                plain = i;
            }
            Some(Found::Span { kind, inner, len }) => {
                // A zero-width space only separates a delimiter from a word;
                // the writer puts it back where Org needs it.
                let emphasis = kind.delimiter().is_some();
                let before = match emphasis {
                    true => unseparated(s, plain, i),
                    false => &s[plain..i],
                };
                rich.text.push_str(before);
                let start = rich.text.len();
                let slot = rich.marks.len();
                rich.marks.push(Mark {
                    range: start..start,
                    kind: kind.clone(),
                });
                let body = &s[i + inner.start..i + inner.end];
                if kind.literal() {
                    rich.text.push_str(body);
                } else {
                    into(rich, body, scope.inside(&kind));
                }
                rich.marks[slot].range.end = rich.text.len();
                i += len;
                if emphasis && let Some(after) = s[i..].strip_prefix(ZWSP) {
                    let next = after.chars().next();
                    if next.is_some_and(needs_separator) {
                        i += ZWSP.len_utf8();
                    }
                }
                plain = i;
            }
            Some(Found::Plain(len)) => i += len,
            None => i += s[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    rich.text.push_str(&s[plain..]);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Text,
    LinkLabel,
    MarkInLink,
}

impl Scope {
    pub(crate) fn inside(self, kind: &MarkKind) -> Self {
        match (self, kind) {
            (_, MarkKind::Link(_)) => Self::LinkLabel,
            (Self::LinkLabel, _) => Self::MarkInLink,
            _ => self,
        }
    }
}

pub(crate) enum Found {
    Plain(usize),
    Atom(AtomKind, usize),
    Span {
        kind: MarkKind,
        /// Content range, relative to the object start.
        inner: std::ops::Range<usize>,
        len: usize,
    },
}

fn prev_char(s: &str, i: usize) -> Option<char> {
    s[..i].chars().next_back()
}

pub(crate) fn object_at(s: &str, i: usize, scope: Scope) -> Option<Found> {
    let rest = &s[i..];
    let c = rest.chars().next()?;
    match c {
        '[' if rest.starts_with("[[") => link(rest, scope == Scope::Text),
        '<' if scope != Scope::LinkLabel && rest.starts_with("<<") && !s[..i].ends_with('<') => {
            target(rest)
        }
        '[' | '<' => {
            if scope != Scope::LinkLabel
                && let Some((t, len)) = crate::time::parse(rest)
            {
                return Some(Found::Atom(AtomKind::Timestamp(t), len));
            }
            match (c, scope) {
                ('[', Scope::LinkLabel) => cookie(rest),
                ('[', _) => footnote(rest).or_else(|| cookie(rest)),
                _ => None,
            }
        }
        '\\' if rest.starts_with("\\\\") => None,
        '\\' => entity(rest)
            .or_else(|| math_bracketed(rest))
            .or_else(|| command(rest)),
        '$' => math_dollar(s, i),
        '*' | '/' | '_' | '+' | '~' | '=' => emphasis(s, i, c),
        c if scope == Scope::Text && c.is_ascii_alphabetic() => url(s, i),
        _ => None,
    }
}

/// A named target contains plain text, as `org-target-regexp` in `ol.el` reads it.
fn target(rest: &str) -> Option<Found> {
    let name = rest.strip_prefix("<<")?;
    let end = name.find(['<', '>', '\n', '\r'])?;
    let title = &name[..end];
    if title.is_empty() || title.starts_with([' ', '\t']) || title.ends_with([' ', '\t']) {
        return None;
    }
    name[end..]
        .starts_with(">>")
        .then_some(Found::Plain(end + 4))
}

fn link(rest: &str, links: bool) -> Option<Found> {
    if !links {
        return None;
    }
    let close = rest[2..].find(']')? + 2;
    let target = &rest[2..close];
    if target.is_empty() || target.contains(['[', '\n']) {
        return None;
    }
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

/// `[fn:label]`, `[fn:label:text]` or `[fn::text]`, as `org-element-footnote-reference-parser` reads them.
fn footnote(rest: &str) -> Option<Found> {
    let after = rest.strip_prefix("[fn:")?;
    let label = after.len()
        - after
            .trim_start_matches(|c: char| c.is_alphanumeric() || "-_".contains(c))
            .len();
    let inline = after[label..].starts_with(':');
    if !inline && (label == 0 || !after[label..].starts_with(']')) {
        return None;
    }
    let mut depth = 0;
    for (k, ch) in rest.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    let inner = rest[1..k].to_owned();
                    return Some(Found::Atom(AtomKind::FootnoteRef(inner), k + 1));
                }
            }
            '\n' => return None,
            _ => {}
        }
    }
    None
}

fn cookie(rest: &str) -> Option<Found> {
    let end = rest.find(']')?;
    let inner = &rest[1..end];
    let ok = match inner.split_once('/') {
        Some((a, b)) => [a, b].iter().all(|p| p.bytes().all(|b| b.is_ascii_digit())),
        None => inner
            .strip_suffix('%')
            .is_some_and(|d| d.bytes().all(|b| b.is_ascii_digit())),
    };
    ok.then(|| Found::Atom(AtomKind::Cookie(inner.to_owned()), end + 1))
}

fn math_bracketed(rest: &str) -> Option<Found> {
    let (delim, close) = if rest.starts_with("\\(") {
        (MathDelim::Paren, "\\)")
    } else if rest.starts_with("\\[") {
        (MathDelim::Bracket, "\\]")
    } else {
        return None;
    };
    let end = rest[2..].find(close)? + 2;
    let tex = rest[2..end].to_owned();
    Some(Found::Atom(AtomKind::Math { tex, delim }, end + 2))
}

/// `\name`, `\name{}` or `\_ ` when `name` is an Org entity.
fn entity(rest: &str) -> Option<Found> {
    let body = &rest[1..];
    if let Some(spaces) = body.strip_prefix('_') {
        let n = spaces.len() - spaces.trim_start_matches(' ').len();
        let name = &body[..1 + n];
        return (n > 0 && crate::entities::utf8(name).is_some())
            .then(|| Found::Atom(AtomKind::Entity(name.to_owned()), 1 + name.len()));
    }
    let special = [
        "there4", "sup1", "sup2", "sup3", "frac12", "frac14", "frac34", "frac13",
    ]
    .into_iter()
    .find(|s| body.starts_with(s));
    let letters = body.len()
        - body
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .len();
    let name = match special {
        Some(s) if !body[s.len()..].starts_with(|c: char| c.is_alphabetic()) => s,
        _ => &body[..letters],
    };
    if name.is_empty() || body[name.len()..].starts_with(|c: char| c.is_alphabetic()) {
        return None;
    }
    crate::entities::utf8(name)?;
    let braces = if body[name.len()..].starts_with("{}") {
        2
    } else {
        0
    };
    Some(Found::Atom(
        AtomKind::Entity(name.to_owned()),
        1 + name.len() + braces,
    ))
}

/// `\command*[opt]{arg}` LaTeX fragment.
fn command(rest: &str) -> Option<Found> {
    let b = rest.as_bytes();
    let mut n = 1 + b[1..]
        .iter()
        .take_while(|c| c.is_ascii_alphabetic())
        .count();
    if n == 1 {
        return None;
    }
    if b.get(n) == Some(&b'*') {
        n += 1;
    }
    loop {
        let (close, banned): (u8, &[u8]) = match b.get(n) {
            Some(b'[') => (b']', b"[]\n{}"),
            Some(b'{') => (b'}', b"{}\n"),
            _ => break,
        };
        let len = b[n + 1..]
            .iter()
            .take_while(|c| !banned.contains(c))
            .count();
        if b.get(n + 1 + len) != Some(&close) {
            break;
        }
        n += len + 2;
    }
    let tex = rest[..n].to_owned();
    Some(Found::Atom(
        AtomKind::Math {
            tex,
            delim: MathDelim::Command,
        },
        n,
    ))
}

/// `$$…$$` and `$…$` per `org-element-latex-fragment-parser`.
fn math_dollar(s: &str, i: usize) -> Option<Found> {
    let rest = &s[i..];
    if let Some(body) = rest.strip_prefix("$$") {
        let end = body.find("$$")?;
        let tex = body[..end].to_owned();
        let kind = AtomKind::Math {
            tex,
            delim: MathDelim::DoubleDollar,
        };
        return Some(Found::Atom(kind, end + 4));
    }
    if prev_char(s, i) == Some('$') {
        return None;
    }
    let body = &rest[1..];
    let first = body.chars().next()?;
    // Org's punctuation, parentheses and quotes, as `org-element-latex-fragment-parser` reads them.
    let after_ok = |k: usize| {
        body[k + 1..]
            .chars()
            .next()
            .is_none_or(|c| c.is_whitespace() || "!#,.:;?@^`\"'()<>[]{}\u{200b}".contains(c))
    };
    if first.is_whitespace() || ".,;".contains(first) {
        return None;
    }
    let k = body.find('$')?;
    let before = body[..k].chars().next_back()?;
    if before.is_whitespace() || ".,".contains(before) || !after_ok(k) {
        return None;
    }
    let kind = AtomKind::Math {
        tex: body[..k].to_owned(),
        delim: MathDelim::Dollar,
    };
    Some(Found::Atom(kind, k + 2))
}

pub(crate) const PRE: &str = "-('\"{";
pub(crate) const POST: &str = "-.,;:!?'\")}\\[";

/// `s[plain..i]` without the zero-width space the writer puts before an opening delimiter.
fn unseparated(s: &str, plain: usize, i: usize) -> &str {
    let before = &s[plain..i];
    match before.strip_suffix(ZWSP) {
        Some(b) if prev_char(s, i - ZWSP.len_utf8()).is_some_and(needs_separator_after) => b,
        _ => before,
    }
}

/// Does `c` after a closing delimiter need a zero-width space to let Org see the close?
pub(crate) fn needs_separator(c: char) -> bool {
    c == ZWSP || (!is_ws(c) && !POST.contains(c))
}

/// Does an opening delimiter after `c` need a zero-width space to let Org see it?
pub(crate) fn needs_separator_after(c: char) -> bool {
    c == ZWSP || (!is_ws(c) && !PRE.contains(c))
}

/// Whitespace for emphasis borders; Org treats a zero-width space as one.
pub(crate) fn is_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{200B}'
}

fn emphasis(s: &str, i: usize, mark: char) -> Option<Found> {
    if prev_char(s, i).is_some_and(|p| !is_ws(p) && !PRE.contains(p)) {
        return None;
    }
    let body_start = i + 1;
    let first = s[body_start..].chars().next()?;
    if is_ws(first) {
        return None;
    }
    let mut from = body_start;
    while let Some(k) = s[from..].find(mark).map(|k| k + from) {
        let before = s[..k].chars().next_back()?;
        let after = s[k + 1..].chars().next();
        if k > body_start && !is_ws(before) && after.is_none_or(|a| is_ws(a) || POST.contains(a)) {
            let kind = match mark {
                '*' => MarkKind::Bold,
                '/' => MarkKind::Italic,
                '_' => MarkKind::Underline,
                '+' => MarkKind::Strike,
                '~' => MarkKind::Code,
                _ => MarkKind::Verbatim,
            };
            return Some(Found::Span {
                kind,
                inner: 1..k - i,
                len: k + 1 - i,
            });
        }
        from = k + 1;
    }
    None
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
fn url(s: &str, i: usize) -> Option<Found> {
    if prev_char(s, i).is_some_and(|p| p.is_alphanumeric()) {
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
