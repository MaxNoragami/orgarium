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

/// Keys whose values Org reads as Org text, `org-element-document-properties`: their links, emphasis, and dates are drawn.
const PARSED: [&str; 3] = ["title", "author", "date"];

/// The blocks of the settings block: after any comments and the file's property drawer, the keyword lines up to the first other block. Blank lines between them belong to it.
pub(crate) fn run(blocks: &[Block]) -> Range<usize> {
    let before = |b: &Block| match &b.kind {
        BlockKind::Literal(l) => l.kind == LiteralKind::Comment,
        BlockKind::Drawer(d) => matches!(d.body, DrawerBody::Properties(_)),
        _ => false,
    };
    let start = blocks.iter().take_while(|b| before(b)).count();
    let len = (start..blocks.len())
        .take_while(|&i| is_setting(blocks, i))
        .count();
    start..start + len
}

/// The key of a keyword or title line, as written.
fn key(b: &Block) -> Option<&str> {
    match &b.kind {
        BlockKind::Keyword(k) => Some(&k.key),
        BlockKind::Title(t) => Some(&t.key),
        _ => None,
    }
}

fn affiliated(key: &str) -> bool {
    let name = key.split('[').next().unwrap_or(key).to_ascii_lowercase();
    AFFILIATED.contains(&name.as_str()) || name.starts_with("attr_")
}

/// Whether block `i` is a keyword as Org reads it: a keyword line, unless it is an affiliated keyword that a run of them ties to the element right below, as Org ties `#+name:` to a table.
fn is_setting(blocks: &[Block], i: usize) -> bool {
    let Some(k) = key(&blocks[i]) else {
        return false;
    };
    if !affiliated(k) {
        return true;
    }
    let mut j = i;
    loop {
        if !blocks[j].trailing.is_empty() || j + 1 == blocks.len() {
            return true;
        }
        j += 1;
        match key(&blocks[j]) {
            Some(k) if affiliated(k) => continue,
            Some(_) => return true,
            None => return matches!(blocks[j].kind, BlockKind::Heading(_)),
        }
    }
}

impl Note {
    /// Whether block `i` is in the settings block.
    pub(crate) fn in_settings(&self, i: usize) -> bool {
        self.settings.contains(&i)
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
            BlockKind::Title(t) => {
                let key = at..at + t.indent.len() + 2 + t.key.len() + 1 + t.gap.len();
                out.push(conceal(key.clone(), all.clone(), None));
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
            crate::deco::span(sp, range.start, out);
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

/// `#+filetags:` as Org reads it: words split at spaces, each split at colons, every piece a tag. Each tag is a chip over its text and the colons before it; the last in a word takes the colons after it too. The spaces between words are hidden.
fn tags(range: Range<usize>, text: &str, out: &mut Vec<Deco>) {
    let value = &text[range.clone()];
    let mut at = 0;
    for word in value.split_inclusive(char::is_whitespace) {
        let body = word.trim_end();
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
    fn an_affiliated_keyword_belongs_to_the_element_below_it() {
        assert_eq!(settings("#+title: T\n#+name: t\n| a |\n"), ["#+title: T"]);
        let caption = "#+title: T\n#+name: t\n#+caption: c\n| a |\n";
        assert_eq!(settings(caption), ["#+title: T"]);
        let orphan = "#+title: T\n#+name: t\n\n| a |\n";
        assert_eq!(settings(orphan), ["#+title: T", "#+name: t"]);
        let on_keyword = "#+title: T\n#+name: x\n#+author: y\n";
        assert_eq!(
            settings(on_keyword),
            ["#+title: T", "#+name: x", "#+author: y"]
        );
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
