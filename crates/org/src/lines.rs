//! Line predicates shared by the block parser.

/// Line without its newline.
pub fn content(line: &str) -> &str {
    line.strip_suffix('\n').unwrap_or(line)
}

pub fn blank(line: &str) -> bool {
    line.trim().is_empty()
}

pub fn split_indent(line: &str) -> (&str, &str) {
    let line = content(line);
    let n = line.len() - line.trim_start_matches([' ', '\t']).len();
    (&line[..n], &line[n..])
}

/// Indent width in columns, tabs at 8.
pub fn columns(indent: &str) -> usize {
    indent
        .chars()
        .fold(0, |w, c| if c == '\t' { (w / 8 + 1) * 8 } else { w + 1 })
}

/// Width in columns as Emacs shows it, as `string-width` counts: tabs at 8, wide characters such as `進` two.
pub fn width(text: &str) -> usize {
    use unicode_width::UnicodeWidthChar;
    text.chars().fold(0, |w, c| match c {
        '\t' => (w / 8 + 1) * 8,
        c => w + c.width().unwrap_or(0),
    })
}

pub fn heading(line: &str) -> Option<usize> {
    let stars = line.bytes().take_while(|b| *b == b'*').count();
    (stars > 0 && line.as_bytes().get(stars) == Some(&b' ')).then_some(stars)
}

pub fn rule(rest: &str) -> bool {
    let dashes = rest.bytes().take_while(|b| *b == b'-').count();
    dashes >= 5 && rest[dashes..].trim().is_empty()
}

pub fn fixed_width(rest: &str) -> bool {
    rest == ":" || rest.starts_with(": ")
}

pub fn comment(rest: &str) -> bool {
    rest == "#" || rest.starts_with("# ")
}

/// A drawer's `:NAME:`, as `org-drawer-regexp` reads it: word characters of Org's syntax table, which take in `$`, `%`, and `'`, and `-` and `_`.
pub fn drawer_name(rest: &str) -> Option<&str> {
    let inner = rest.trim_end().strip_prefix(':')?.strip_suffix(':')?;
    let ok = !inner.is_empty()
        && inner
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '$' | '%' | '\''));
    (ok && !inner.eq_ignore_ascii_case("end")).then_some(inner)
}

/// A line that opens a fence, which the parser closes at the first closer it finds before the next heading.
#[derive(Debug, PartialEq)]
pub enum Opener<'a> {
    /// `#+begin_NAME`, its name in lower case.
    Block(String),
    /// `#+begin:`, a dynamic block.
    Dynamic,
    /// `\begin{NAME}`.
    Latex(&'a str),
    /// `:NAME:`.
    Drawer(&'a str),
}

/// A LaTeX environment's name, as `org-element--latex-begin-environment` reads it: ASCII letters, digits and `*`.
fn latex_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'*')
}

/// The environment `\begin{NAME}` at the start of `rest` opens, in any case, as `org-element--latex-begin-environment` reads it.
fn latex_begin(rest: &str) -> Option<&str> {
    let after = rest
        .get(..7)
        .filter(|head| head.eq_ignore_ascii_case("\\begin{"))
        .map(|_| &rest[7..])?;
    let (name, _) = after.split_once('}')?;
    latex_name(name).then_some(name)
}

/// Whether `line` ends a LaTeX environment named `name`, as `org-element--latex-end-environment` reads it: `\end{NAME}` in any case, anywhere on the line, then only spaces and tabs, before a CRLF line end as before an LF one.
pub fn latex_end(line: &str, name: &str) -> bool {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let line = line.trim_end_matches([' ', '\t']).as_bytes();
    let tag = format!("\\end{{{name}}}");
    line.len() >= tag.len() && line[line.len() - tag.len()..].eq_ignore_ascii_case(tag.as_bytes())
}

/// The fence `rest`, a line without its indentation, opens, if any.
pub fn opener(rest: &str) -> Option<Opener<'_>> {
    if let Some(name) = drawer_name(rest) {
        return Some(Opener::Drawer(name));
    }
    if let Some(name) = latex_begin(rest) {
        return Some(Opener::Latex(name));
    }
    let head = rest.get(..8)?;
    if head.eq_ignore_ascii_case("#+begin:") {
        return Some(Opener::Dynamic);
    }
    if !head.eq_ignore_ascii_case("#+begin_") {
        return None;
    }
    let name = rest[8..].split_whitespace().next()?;
    Some(Opener::Block(name.to_ascii_lowercase()))
}

pub fn drawer_end(line: &str) -> bool {
    content(line).trim().eq_ignore_ascii_case(":end:")
}

/// The keywords Org lets carry a second value in brackets, `org-element-dual-keywords`: `#+caption[short]: long`.
const DUAL: [&str; 2] = ["caption", "results"];

/// `(key, gap, value)` of a `#+KEY: value` line. A dual keyword's key takes its bracketed value, which may hold spaces, up to the last `]:`, as `org-element--affiliated-re` reads it.
pub fn keyword(rest: &str) -> Option<(&str, &str, &str)> {
    let body = rest.strip_prefix("#+")?;
    let dual = (DUAL.iter())
        .find(|d| {
            body.get(..d.len())
                .is_some_and(|k| k.eq_ignore_ascii_case(d))
        })
        .filter(|d| body[d.len()..].starts_with('['))
        .and_then(|_| body.rfind("]:"))
        .map(|close| close + 1);
    let colon = match dual {
        Some(at) => at,
        None => body.find(':')?,
    };
    let key = &body[..colon];
    if key.is_empty() || (dual.is_none() && key.contains(char::is_whitespace)) {
        return None;
    }
    let after = &body[colon + 1..];
    let value = after.trim_start_matches([' ', '\t']);
    Some((key, &after[..after.len() - value.len()], value))
}

/// A list item's marker at the start of a line's text.
pub struct Marker {
    /// Its length: bullet, counter, checkbox and spacing.
    pub len: usize,
    /// Where its checkbox's `[` is, if it has one.
    pub checkbox: Option<usize>,
}

/// The list item marker at the start of `rest`, after `indent`, as Org reads it.
pub fn list_marker(indent: &str, rest: &str) -> Option<Marker> {
    let b = rest.as_bytes();
    let bullet = match b.first()? {
        b'-' | b'+' => 1,
        b'*' if !indent.is_empty() => 1,
        b'0'..=b'9' => {
            let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
            match b.get(digits) {
                Some(b'.' | b')') => digits + 1,
                _ => return None,
            }
        }
        _ => return None,
    };
    let mut n = bullet;
    let space = |n: usize| b.get(n).is_none_or(|c| *c == b' ' || *c == b'\t');
    if !space(n) {
        return None;
    }
    let skip = |mut n: usize| {
        while matches!(b.get(n), Some(b' ' | b'\t')) {
            n += 1;
        }
        n
    };
    n = skip(n);
    let mut checkbox = None;
    if rest[n..].starts_with("[@")
        && let Some(close) = rest[n..].find(']')
        && space(n + close + 1)
    {
        n = skip(n + close + 1);
    }
    if b.len() >= n + 3
        && b[n] == b'['
        && b[n + 2] == b']'
        && matches!(b[n + 1], b' ' | b'X' | b'x' | b'-')
        && space(n + 3)
    {
        checkbox = Some(n);
        n = skip(n + 3);
    }
    Some(Marker { len: n, checkbox })
}

/// The label of the footnote definition `line` starts, `[fn:LABEL]`, as `org-footnote-definition-re` reads it: letters, digits, `-` and `_`. An inline footnote at a line's start, `[fn::text]` or `[fn:a:text]`, starts none.
pub fn footnote_label(line: &str) -> Option<&str> {
    let label = line.strip_prefix("[fn:")?;
    let label = &label[..label.find(']')?];
    let valid = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    (!label.is_empty() && label.chars().all(valid)).then_some(label)
}

/// Does this line start an element other than a paragraph?
pub fn starts_element(line: &str) -> bool {
    if blank(line) || heading(line).is_some() || line.starts_with("%%(") {
        return true;
    }
    if footnote_label(line).is_some() {
        return true;
    }
    let (indent, rest) = split_indent(line);
    let lower = rest.get(..8).unwrap_or(rest).to_ascii_lowercase();
    rest.starts_with('|')
        || rule(rest)
        || fixed_width(rest)
        || comment(rest)
        || latex_begin(rest).is_some()
        || rest.starts_with("CLOCK:")
        || drawer_name(rest).is_some()
        || lower.starts_with("#+begin")
        || lower.starts_with("#+end")
        || keyword(rest).is_some()
        || list_marker(indent, rest).is_some()
        || star_bullet(rest)
}

/// A star and a tab or the line's end: no heading and, at the margin, no item, but it ends a paragraph, as `org-element-paragraph-separate` reads it.
fn star_bullet(rest: &str) -> bool {
    let rest = rest.strip_suffix('\r').unwrap_or(rest);
    rest == "*" || rest.starts_with("*\t")
}

#[cfg(test)]
mod tests {
    #[test]
    fn drawer_names_take_the_word_characters_of_orgs_syntax_table() {
        for name in [":LOGBOOK:", ":$:", ":a%b:", ":it's:", ":x-y_z:"] {
            assert!(super::drawer_name(name).is_some(), "{name}");
        }
        for name in [":a b:", ":a+b:", ":end:", "::", ":a.b:"] {
            assert!(super::drawer_name(name).is_none(), "{name}");
        }
    }
}
