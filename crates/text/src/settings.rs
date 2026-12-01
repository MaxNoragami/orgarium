//! The settings block: the `#+key:` lines at the top of a note, drawn as a page title and rows of settings, that open as Org text together. `docs/rendering.org` says which lines belong to it.
use crate::deco::{conceal, hang, revealed, style};
use crate::{Deco, DecoKind, Face, Note, Widget};
use org_model::{Block, BlockKind, DrawerBody, LiteralKind};
use org_syntax::spans::{Span, SpanKind};
use std::ops::Range;

/// Keys Org reads as affiliated keywords, which belong to the element below them: `org-element-affiliated-keywords`, and any `ATTR_` key.
const AFFILIATED: [&str; 13] = [
    "caption", "data", "header", "headers", "label", "name", "plot", "resname", "result",
    "results", "source", "srcname", "tblname",
];

/// The affiliated keywords that may carry a second value in brackets, `org-element-dual-keywords`; any other key with a bracket is a plain keyword's.
const DUAL: [&str; 2] = ["caption", "results"];

/// Keys whose values Org reads as Org text, `org-element-document-properties`: their links, emphasis, and dates are drawn.
const PARSED: [&str; 3] = ["title", "author", "date"];

thread_local! {
    static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many blocks this thread has looked at to find a settings block so far (for tests and tools).
pub fn settings_visits() -> usize {
    VISITS.with(std::cell::Cell::get)
}

fn visit() {
    VISITS.with(|v| v.set(v.get() + 1));
}

/// What a block is to the settings block, as `org-element` reads the top of a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Comment,
    /// The file's property drawer.
    Properties,
    /// A keyword line Org reads as a keyword.
    Keyword,
    /// A `#+title:` line.
    Title,
    /// An affiliated keyword, such as `#+name:`, which belongs to the element below it, and whether it can stand alone as a keyword: not a dual keyword whose bracketed value holds a space, as `#+caption[a b]:`, which Org reads as a paragraph when nothing takes it.
    Affiliated(bool),
    /// A clock line or a heading: affiliated keywords right above it are keywords of their own.
    Orphans,
    /// Anything else, `#+call:` and an unclosed `#+begin:` included.
    Other,
}

/// The role of block `b`, and whether blank lines follow it.
pub(crate) fn role(b: &Block) -> (Role, bool) {
    visit();
    let role = match &b.kind {
        BlockKind::Literal(l) if l.kind == LiteralKind::Comment => Role::Comment,
        BlockKind::Literal(l) if l.kind == LiteralKind::Clock => Role::Orphans,
        BlockKind::Drawer(d) if matches!(d.body, DrawerBody::Properties(_)) => Role::Properties,
        BlockKind::Heading(_) => Role::Orphans,
        BlockKind::Title(_) => Role::Title,
        BlockKind::Keyword(k) => keyword_role(&k.key),
        _ => Role::Other,
    };
    (role, !b.trailing.is_empty())
}

/// A keyword line's role by its key. Org reads `#+call:` as a Babel call, and `#+begin:` and `#+begin_NAME:` as the start of a block, which the parser leaves a keyword when no closer follows and Org reads as a paragraph.
fn keyword_role(key: &str) -> Role {
    let lower = key.to_ascii_lowercase();
    let name = match lower.split_once('[') {
        Some((dual, _)) if DUAL.contains(&dual) => dual,
        Some(_) => return Role::Keyword,
        None => lower.as_str(),
    };
    if AFFILIATED.contains(&name) || name.starts_with("attr_") {
        Role::Affiliated(!key.contains(char::is_whitespace))
    } else if name == "call" || name == "begin" || name.starts_with("begin_") {
        Role::Other
    } else {
        Role::Keyword
    }
}

/// The settings block and how far finding it read.
pub(crate) struct Found {
    pub run: Range<usize>,
    /// The last block it looked at, or the number of blocks when it read to the end.
    pub reach: usize,
    /// Its first `#+title:` line, the page title.
    pub title: Option<usize>,
}

/// The blocks of the settings block, in one pass: after any comments and the file's property drawer, the keyword elements up to the first other element. A run of affiliated keywords belongs to the element right below it, and ends the settings block there. When a blank line, a comment, a clock line, a heading, or the end of the note follows the run, Org reads each of its lines as a keyword, and when a keyword follows, they are that keyword's; either way they stay.
pub(crate) fn run(blocks: &[Block]) -> Found {
    let n = blocks.len();
    let mut i = 0;
    while i < n && matches!(role(&blocks[i]).0, Role::Comment | Role::Properties) {
        i += 1;
    }
    let start = i;
    let mut title = None;
    while i < n {
        let (now, mut blank) = role(&blocks[i]);
        match now {
            Role::Title => {
                title = title.or(Some(i));
                i += 1;
            }
            Role::Keyword => i += 1,
            Role::Affiliated(_) => {
                let mut next = i + 1;
                while !blank && next < n {
                    let (r, b) = role(&blocks[next]);
                    if !matches!(r, Role::Affiliated(_)) {
                        break;
                    }
                    (next, blank) = (next + 1, b);
                }
                let after = (next < n).then(|| role(&blocks[next]).0);
                let taken = matches!(after, Some(Role::Keyword | Role::Title)) && !blank;
                let alone = blank || matches!(after, None | Some(Role::Comment | Role::Orphans));
                let end = match (taken, alone) {
                    (true, _) => next,
                    (false, true) => (i..next)
                        .find(|&k| role(&blocks[k]).0 == Role::Affiliated(false))
                        .unwrap_or(next),
                    (false, false) => i,
                };
                if end < next {
                    return Found {
                        run: start..end,
                        reach: next,
                        title,
                    };
                }
                i = next;
            }
            _ => {
                return Found {
                    run: start..i,
                    reach: i,
                    title,
                };
            }
        }
    }
    Found {
        run: start..n,
        reach: n,
        title,
    }
}

impl Note {
    /// Whether block `i` is in the settings block.
    pub(crate) fn in_settings(&self, i: usize) -> bool {
        self.settings.contains(&i)
    }

    /// Whether block `i` is the page title: the settings block's first `#+title:` line. A later one is a setting row.
    pub(crate) fn is_page_title(&self, i: usize) -> bool {
        self.settings_title == Some(i)
    }

    /// The text the settings block covers, from its first line to the end of its last.
    pub fn settings_text(&self) -> Option<Range<usize>> {
        let s = &self.settings;
        let first = self.block(s.start).filter(|_| !s.is_empty())?.1;
        let last = self.block(s.end - 1)?.1;
        Some(first.start..last.end)
    }

    /// The decorations of block `i` of the settings block, `text` at `at`: each opens as Org text while the caret is anywhere in the block.
    pub(crate) fn setting(&self, i: usize, text: &str, at: usize, out: &mut Vec<Deco>) {
        let Some(all) = self.settings_text() else {
            return;
        };
        let from = out.len();
        let Some((block, _)) = self.block(i) else {
            return;
        };
        match &block.kind {
            BlockKind::Title(t) if self.is_page_title(i) => {
                let key = at..at + t.indent.len() + 2 + t.key.len() + 1 + t.gap.len();
                out.push(conceal(key.clone(), all.clone(), None));
                out.push(style(key.clone(), Face::Muted));
                value(key.end..at + text.len(), self.text(), true, out);
            }
            BlockKind::Title(t) => {
                let key = at..at + t.indent.len() + 2 + t.key.len() + 1 + t.gap.len();
                out.push(revealed(
                    key.clone(),
                    Widget::Key(t.key.clone()),
                    all.clone(),
                ));
                out.push(hang(key.clone()));
                out.push(style(key.clone(), Face::Muted));
                value(key.end..at + text.len(), self.text(), true, out);
            }
            BlockKind::Keyword(k) => {
                let key = at..at + k.indent.len() + 2 + k.key.len() + 1 + k.gap.len();
                out.push(revealed(
                    key.clone(),
                    Widget::Key(k.key.clone()),
                    all.clone(),
                ));
                out.push(hang(key.clone()));
                out.push(style(key.clone(), Face::Muted));
                let parsed = PARSED.contains(&k.key.to_ascii_lowercase().as_str());
                let range = key.end..at + text.len();
                match k.key.eq_ignore_ascii_case("filetags") {
                    true => tags(range, self.text(), out),
                    false => value(range, self.text(), parsed, out),
                }
            }
            _ => {}
        }
        for d in &mut out[from..] {
            match &mut d.kind {
                DecoKind::Conceal { element, .. } => *element = all.clone(),
                DecoKind::Widget { reveal, .. } => *reveal = Some(all.clone()),
                _ => {}
            }
        }
    }

    /// The text of a setting's value or the title, where `inline` ones read as Org text: links, emphasis, and dates.
    pub(crate) fn setting_source(&self, i: usize) -> Option<Range<usize>> {
        let (block, lines) = self.block(i).filter(|_| self.in_settings(i))?;
        let start = lines.start;
        let from = match &block.kind {
            BlockKind::Title(t) => t.indent.len() + 2 + t.key.len() + 1 + t.gap.len(),
            BlockKind::Keyword(k) if PARSED.contains(&k.key.to_ascii_lowercase().as_str()) => {
                k.indent.len() + 2 + k.key.len() + 1 + k.gap.len()
            }
            _ => return None,
        };
        Some(start + from..lines.end)
    }
}

/// A value at `range` of `text`: read as Org text when `parsed`, and otherwise a date pill when it is one date alone.
fn value(range: Range<usize>, text: &str, parsed: bool, out: &mut Vec<Deco>) {
    let spans = org_syntax::spans::spans(&text[range.clone()]);
    if parsed {
        for sp in spans {
            crate::objects::span(sp, range.start, &text[range.clone()], out);
        }
        return;
    }
    let trimmed = text[range.clone()].trim_end().len();
    if let [
        Span {
            kind: SpanKind::Atom(org_model::AtomKind::Timestamp(t)),
            range: r,
        },
    ] = spans.as_slice()
        && *r == (0..trimmed)
    {
        let date = range.start..range.start + trimmed;
        out.push(crate::deco::widget(date, Widget::Date(t.clone())));
    }
}

/// The characters `split-string` splits at by default: ASCII spaces, tabs, and line and page breaks, not a non-breaking space.
const ORG_SPACE: [char; 6] = [' ', '\t', '\n', '\r', '\x0b', '\x0c'];

/// `#+filetags:` as Org reads it: words split at spaces, each split at colons, every piece a tag. Org also reads the empty pieces of `::` as empty tags, which draw nothing. Each tag is a chip over its text and the colons before it; the last in a word takes the colons after it too. The spaces between words are hidden.
fn tags(range: Range<usize>, text: &str, out: &mut Vec<Deco>) {
    let value = &text[range.clone()];
    let mut at = 0;
    for word in value.split_inclusive(ORG_SPACE) {
        let body = word.trim_end_matches(ORG_SPACE);
        let start = range.start + at;
        let pieces = tag_pieces(body);
        if pieces.is_empty() && !body.is_empty() {
            out.push(conceal(start..start + body.len(), 0..0, None));
        }
        let mut from = 0;
        for (n, &(a, b)) in pieces.iter().enumerate() {
            let end = if n + 1 == pieces.len() { body.len() } else { b };
            let w = Widget::Tag(body[a..b].to_owned());
            out.push(revealed(start + from..start + end, w, 0..0));
            from = end;
        }
        if word.len() > body.len() {
            let gap = start + body.len()..start + word.len();
            out.push(conceal(gap, 0..0, None));
        }
        at += word.len();
    }
}

/// Where each non-empty piece between colons is in `word`.
fn tag_pieces(word: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    for piece in word.split(':') {
        if !piece.is_empty() {
            out.push((at, at + piece.len()));
        }
        at += piece.len() + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(text: &str) -> Vec<String> {
        let note = Note::new(text);
        let r = note.settings.clone();
        assert!(r.end <= note.doc().blocks.len());
        r.map(|i| note.text()[note.block(i).unwrap().1].to_owned())
            .collect()
    }

    #[test]
    fn the_settings_are_the_keyword_lines_at_the_top() {
        let t = "#+title: T\n\n#+author: me\n#+filetags: :a:\nText\n#+date: no\n";
        assert_eq!(
            settings(t),
            ["#+title: T", "#+author: me", "#+filetags: :a:"]
        );
        let roam = ":PROPERTIES:\n:ID: 1\n:END:\n# note\n#+title: T\n* H\n";
        assert_eq!(settings(roam), ["#+title: T"]);
        assert!(settings("Text\n#+title: T\n").is_empty());
        assert_eq!(settings("#+title: T\n# c\n#+author: a\n"), ["#+title: T"]);
    }

    #[test]
    fn affiliated_keywords_are_read_as_org_element_reads_them() {
        assert_eq!(settings("#+title: T\n#+name: t\n| a |\n"), ["#+title: T"]);
        let caption = "#+title: T\n#+name: t\n#+caption: c\n| a |\n";
        assert_eq!(
            settings(caption),
            ["#+title: T"],
            "both belong to the table"
        );
        let orphan = "#+title: T\n#+name: t\n\n| a |\n";
        assert_eq!(
            settings(orphan),
            ["#+title: T", "#+name: t"],
            "a keyword of its own"
        );
        let comment = "#+title: T\n#+name: t\n# c\n";
        assert_eq!(
            settings(comment),
            ["#+title: T", "#+name: t"],
            "none before a comment"
        );
        let on_keyword = "#+name: x\n#+author: y\n";
        assert_eq!(
            settings(on_keyword),
            ["#+name: x", "#+author: y"],
            "the AUTHOR keyword with NAME as its affiliated keyword"
        );
        let call = "#+title: T\n#+call: f()\n#+author: a\n";
        assert_eq!(settings(call), ["#+title: T"], "a Babel call");
        let begin = "#+title: T\n#+begin: x\n#+author: a\n";
        assert_eq!(settings(begin), ["#+title: T"], "an unclosed dynamic block");
    }

    #[test]
    fn filetags_are_chips_as_org_splits_them() {
        let note = Note::new("#+filetags: :a:b: c\n");
        let chips: Vec<_> = note
            .decorations(0)
            .into_iter()
            .filter_map(|d| match d.kind {
                DecoKind::Widget {
                    widget: Widget::Tag(t),
                    ..
                } => Some((t, note.text()[d.range].to_owned())),
                _ => None,
            })
            .collect();
        let want = [("a", ":a"), ("b", ":b:"), ("c", "c")];
        let want: Vec<_> = want.map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        assert_eq!(chips, want);
    }

    fn tag_names(text: &str) -> Vec<String> {
        let note = Note::new(text);
        (note.decorations(0).into_iter())
            .filter_map(|d| match d.kind {
                DecoKind::Widget {
                    widget: Widget::Tag(t),
                    ..
                } => Some(t),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn filetags_split_only_where_org_splits_them() {
        let nbsp = "#+filetags: :two\u{a0}words:\n";
        assert_eq!(
            tag_names(nbsp),
            ["two\u{a0}words"],
            "a non-breaking space is no break"
        );
        assert_eq!(
            tag_names("#+filetags: ::foo::\n"),
            ["foo"],
            "empty tags are not drawn"
        );
        assert_eq!(tag_names("#+filetags: a\u{2003}b\n"), ["a\u{2003}b"]);
    }

    #[test]
    fn a_second_title_line_is_a_setting_row() {
        let note = Note::new("#+title: A\n#+title: B\n");
        assert_eq!(note.look(0), crate::Look::Title);
        assert_eq!(note.look(1), crate::Look::Setting);
        let key = note.decorations(1).into_iter().find_map(|d| match d.kind {
            DecoKind::Widget {
                widget: Widget::Key(k),
                ..
            } => Some(k),
            _ => None,
        });
        assert_eq!(key.as_deref(), Some("title"));
    }

    #[test]
    fn the_caret_anywhere_in_the_settings_opens_all_of_them() {
        let text = "#+title: T\n#+author: me\n\nBody\n";
        let note = Note::new(text);
        let all = (0, text.find("me").unwrap() + 2);
        for at in [0, 3, text.find("me").unwrap()] {
            assert!(note.reveal_at(at).contains(&all), "at {at}");
        }
        assert!(!note.reveal_at(text.find("Body").unwrap()).contains(&all));
    }
}
