//! Where we read Org differently from Emacs on purpose: each exception rewrites only the odd construct, before both sides read the text.
//!
//! `docs/org-rules.org` gives the reading behind each one, and `docs/roadmap.org` lists the known gaps.
use org_model::{Block, BlockKind, LiteralKind};

/// An exception: its name, and how it rewrites one block's source given the block before it.
type Rewrite = fn(&Block, Option<&Block>, &str) -> Option<String>;

/// Every exception, in the order they apply.
pub const EXCEPTIONS: &[(&str, Rewrite)] = &[
    ("a link description that starts with ]", link_bracket),
    ("priority cookies we do not read", unread_priority),
    ("empty tags such as :a::b:", empty_tag),
    (
        "planning words with no date, or in lower case",
        planning_as_text,
    ),
    (
        "a dynamic block with no name, or text after its #+end:",
        odd_dynamic_block,
    ),
    ("a drawer named END", end_drawer),
    ("a keyword whose name is a colon", colon_keyword),
    (
        "an unclosed #+begin: or #+begin_ line with a colon",
        unclosed_begin_keyword,
    ),
    (
        "a paragraph line that looks like an unclosed element",
        paragraph_split,
    ),
];

/// `doc` with every exception applied, for both readers, until none changes it.
pub fn normalize(doc: &str) -> String {
    let mut doc = doc.replace('\r', "");
    for _ in 0..8 {
        let next = round(&doc);
        if next == doc {
            break;
        }
        doc = next;
    }
    doc
}

/// `doc` with every exception applied once.
fn round(doc: &str) -> String {
    let doc = clock_lines(&loose_timestamps(&uppercase_fn(&script_commands(doc))));
    let read = org_syntax::parse(&doc);
    let mut out = read.leading.clone();
    for (n, b) in read.blocks.iter().enumerate() {
        let before = n.checked_sub(1).map(|k| &read.blocks[k]);
        let mut source = b.source.clone();
        for (_, rewrite) in EXCEPTIONS {
            if let Some(s) = rewrite(b, before, &source) {
                source = s;
            }
        }
        out.push_str(&source);
        out.push_str(&b.trailing);
    }
    if !read.final_newline && out.ends_with('\n') {
        out.pop();
    }
    out
}

/// The heading line `source`, and the parts we read in it.
fn heading_line(b: &Block, source: &str) -> Option<(String, org_syntax::HeadingParts)> {
    let BlockKind::Heading(h) = &b.kind else {
        return None;
    };
    let line = source.trim_end_matches('\n').to_owned();
    let parts = org_syntax::heading_parts(&line, h.level, |w| h.keyword.as_deref() == Some(w));
    Some((line, parts))
}

/// Org 9.8 finds `[#A]` anywhere in a title and drops the text before it.
fn unread_priority(b: &Block, _: Option<&Block>, source: &str) -> Option<String> {
    let (line, parts) = heading_line(b, source)?;
    let ours = parts.priority.map(|p| p.start);
    let mut out = String::new();
    let mut last = 0;
    for (at, _) in line.match_indices("[#").filter(|(at, _)| Some(*at) != ours) {
        out.push_str(&line[last..at]);
        out.push_str("[ #");
        last = at + 2;
    }
    (last > 0).then(|| format!("{out}{}\n", &line[last..]))
}

/// We read `:a::b:` as text, Org as the tags `a` and `b`.
fn empty_tag(b: &Block, _: Option<&Block>, source: &str) -> Option<String> {
    let (line, parts) = heading_line(b, source)?;
    let token_start = line.trim_end().rfind([' ', '\t'])? + 1;
    let token = &line.trim_end()[token_start..];
    let odd =
        parts.tags.is_none() && token.len() > 2 && token.starts_with(':') && token.ends_with(':');
    let fixed = format!("{}{}\n", &line[..token_start], token.replace("::", ":"));
    (odd && token.contains("::")).then_some(fixed)
}

/// We read a planning line only with a date and the words in capitals; Org also without a date and in any case.
fn planning_as_text(b: &Block, before: Option<&Block>, source: &str) -> Option<String> {
    let after_heading = before.is_some_and(|p| matches!(p.kind, BlockKind::Heading(_)));
    let word = source.trim_start().to_ascii_uppercase();
    let planning = ["SCHEDULED:", "DEADLINE:", "CLOSED:"]
        .iter()
        .any(|w| word.starts_with(w));
    (after_heading && planning && !matches!(b.kind, BlockKind::Planning(_)))
        .then(|| format!("x{source}"))
}

/// We read a line starting `CLOCK:` as a clock; Org reads one in any case that has a clock time or a duration.
fn clock_lines(doc: &str) -> String {
    let mut out = String::with_capacity(doc.len());
    for line in doc.split_inclusive('\n') {
        let start = line.trim_start();
        let word = start
            .get(..6)
            .is_some_and(|w| w.eq_ignore_ascii_case("CLOCK:"));
        let both = start.starts_with("CLOCK:") && org_clock(&start[6..]);
        if word && !both {
            out.push('x');
        }
        out.push_str(line);
    }
    out
}

/// Whether `rest`, after `CLOCK:`, is a clock time with an optional end and duration, or a duration, as `org-element-clock-line-re` reads it.
fn org_clock(rest: &str) -> bool {
    let rest = rest.trim_end_matches(['\n', ' ', '\t']);
    let spaced = rest.starts_with([' ', '\t']);
    let rest = rest.trim_start_matches([' ', '\t']);
    let duration = |s: &str| {
        let s = s.trim_start_matches([' ', '\t']);
        s.strip_prefix("=>").is_some_and(|d| {
            let d = d.trim_start_matches([' ', '\t']);
            d.split_once(':').is_some_and(|(h, m)| {
                !h.is_empty()
                    && h.bytes().all(|c| c.is_ascii_digit())
                    && m.len() == 2
                    && m.bytes().all(|c| c.is_ascii_digit())
            })
        })
    };
    if !spaced {
        return false;
    }
    if duration(rest) && rest.starts_with("=>") {
        return true;
    }
    match org_syntax::parse_timestamp(rest) {
        Some((t, len)) if !t.active => {
            let after = &rest[len..];
            after.is_empty() || matches!(t.when, org_model::When::Range(..)) && duration(after)
        }
        _ => false,
    }
}

/// We read `#+begin:` to a line starting `#+end:` as a dynamic block; Org needs a name and a bare `#+end:`.
fn odd_dynamic_block(b: &Block, _: Option<&Block>, source: &str) -> Option<String> {
    let BlockKind::Literal(l) = &b.kind else {
        return None;
    };
    let lines: Vec<&str> = source.trim_end_matches('\n').split('\n').collect();
    let first = lines[0].trim_start();
    let nameless = first.get(8..).is_none_or(|n| n.trim().is_empty());
    let last = lines[lines.len() - 1].trim();
    let bare_end = last.len() == 6 || last.len() == 5;
    (l.kind == LiteralKind::Dynamic && (nameless || !bare_end)).then(|| format!("x{source}"))
}

/// Org reads `:END:` followed by `:END:` as a drawer named END; we read text.
fn end_drawer(b: &Block, _: Option<&Block>, source: &str) -> Option<String> {
    let first = source.trim_start();
    let end = first
        .get(..5)
        .is_some_and(|w| w.eq_ignore_ascii_case(":END:"));
    (end && !matches!(b.kind, BlockKind::Drawer(_))).then(|| format!("x{source}"))
}

/// Org reads `#+::x` as a keyword named `:`, and `#+:[fn:e]` as one named `:[fn`, also where it ends a paragraph; we read text.
fn colon_keyword(b: &Block, _: Option<&Block>, source: &str) -> Option<String> {
    let text = matches!(
        b.kind,
        BlockKind::Paragraph(_) | BlockKind::ListItem(_) | BlockKind::Footnote(_)
    );
    let odd = |line: &str| {
        let name = line.trim_start().strip_prefix("#+:").unwrap_or_default();
        name.split(char::is_whitespace)
            .next()
            .is_some_and(|n| n.contains(':'))
    };
    if !text || !source.split('\n').any(odd) {
        return None;
    }
    let lines: Vec<String> = source
        .split('\n')
        .map(|line| match odd(line) {
            true => format!("x{line}"),
            false => line.to_owned(),
        })
        .collect();
    Some(lines.join("\n"))
}

/// We read `#+begin: x` with no `#+end:` as a keyword; Org reads an unclosed block opener as a paragraph.
fn unclosed_begin_keyword(b: &Block, _: Option<&Block>, source: &str) -> Option<String> {
    let BlockKind::Keyword(k) = &b.kind else {
        return None;
    };
    k.key
        .to_ascii_lowercase()
        .starts_with("begin")
        .then(|| format!("x{source}"))
}

/// We end a paragraph at a line that starts like a block, a LaTeX environment, a drawer or a footnote; Org only when that element is complete.
fn paragraph_split(b: &Block, before: Option<&Block>, source: &str) -> Option<String> {
    let follows = before.is_some_and(|p| {
        matches!(
            p.kind,
            BlockKind::Paragraph(_) | BlockKind::Keyword(_) | BlockKind::Footnote(_)
        ) && p.trailing.is_empty()
    });
    let paragraph = matches!(b.kind, BlockKind::Paragraph(_) | BlockKind::Keyword(_));
    (follows && paragraph).then(|| format!("\n{source}"))
}

/// Org reads `[[a][]]]` as a link described by `]`; we read text, as the description ends at the first `]]`.
fn link_bracket(_: &Block, _: Option<&Block>, source: &str) -> Option<String> {
    source
        .contains("][]")
        .then(|| source.replace("][]", "] []"))
}

/// Org reads `d_x\a{}` as a subscript `_x\a` that runs over letters, digits, `.`, `,` and backslashes, holding a fragment, with `{}` after it; `d_http:/x` or `-_http:/x` as a subscript `_http` and text, with no link; and `d_{{{m}}}`, `d_src_x{}` or `d_call_f()` as subscripts with no macro, source or call. We read no subscripts, so `\a{}` is one fragment, `http:/x` a link, and the rest a macro, source or call. A space after the `_` or `^` makes the run plain text for both.
fn script_commands(doc: &str) -> String {
    let mut out = String::with_capacity(doc.len());
    let mut last = None;
    for (at, c) in doc.char_indices() {
        out.push(c);
        let after = &doc[at + c.len_utf8()..];
        let mark = matches!(c, '_' | '^');
        let run = after
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | ',' | '\\')))
            .map_or(after, |end| &after[..end]);
        let fragment = last.is_some_and(|p: char| p.is_alphanumeric()) && run.contains('\\');
        let link = last.is_some_and(|p: char| !p.is_whitespace())
            && !run.is_empty()
            && after[run.len()..].starts_with(':');
        let opaque = last.is_some_and(|p: char| !p.is_whitespace())
            && ["{{{", "src_", "call_"]
                .iter()
                .any(|o| after.starts_with(o));
        if mark && (fragment || link || opaque) {
            out.push(' ');
        }
        last = Some(c);
    }
    out
}

/// Org reads `[FN:1]` as a footnote too; we read only `[fn:`, so both read it in lower case.
fn uppercase_fn(doc: &str) -> String {
    let mut out = String::with_capacity(doc.len());
    let mut rest = doc;
    while let Some(at) = rest.find('[') {
        out.push_str(&rest[..=at]);
        rest = &rest[at + 1..];
        if rest.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("fn:")) && !rest.starts_with("fn:")
        {
            out.push_str("fn:");
            rest = &rest[3..];
        }
    }
    out + rest
}

/// Org reads any `<2026-02-30 x]` as a date; we read only real dates, and keep the rest as text.
fn loose_timestamps(doc: &str) -> String {
    let mut out = String::with_capacity(doc.len());
    let mut rest = doc;
    while let Some(at) = rest.find(['<', '[']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let loose = loose_date(tail) && org_syntax::parse_timestamp(tail).is_none();
        out.push(if loose {
            '('
        } else {
            tail.as_bytes()[0] as char
        });
        rest = &tail[1..];
    }
    out + rest
}

/// Whether `s` starts as `org-ts-regexp-both` reads a timestamp: a bracket, `YYYY-MM-DD`, anything on the line, and a closing bracket.
fn loose_date(s: &str) -> bool {
    let b = s.as_bytes();
    let digits =
        |r: std::ops::Range<usize>| b.get(r).is_some_and(|d| d.iter().all(u8::is_ascii_digit));
    let shape = digits(1..5)
        && b.get(5) == Some(&b'-')
        && digits(6..8)
        && b.get(8) == Some(&b'-')
        && digits(9..11);
    let line = s.split('\n').next().unwrap_or_default();
    shape && matches!(b.get(11), Some(b' ' | b']' | b'>')) && line[11..].contains([']', '>'])
}
