//! Inline Org objects with their places in the source: what the page
//! draws over the text (a date as a pill, emphasis delimiters hidden
//! away from the caret), found by the same scanner the parser uses.
use crate::closers::{MAX_DEPTH, Source, Text};
use crate::inline::{Found, Scope, object_at};
use org_model::{AtomKind, MarkKind};
use std::ops::Range;

/// An inline object at `range` of the text it was found in.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub kind: SpanKind,
}

/// An object Org reads as one piece of text with no objects inside, which the page draws as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opaque {
    ExportSnippet,
    Macro,
    BabelCall,
    InlineSource,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SpanKind {
    /// Read as one piece of text: an export snippet, a macro, an inline Babel call or source block.
    Opaque(Opaque),
    /// Drawn as one thing: a date, a plain link, math, an entity.
    Atom(AtomKind),
    /// Text with a style, between delimiters: `inner` is the text, the
    /// rest of `range` its delimiters (or a link's target).
    Mark {
        kind: MarkKind,
        inner: Range<usize>,
        children: Vec<Span>,
    },
}

/// Inline objects in `s`, outermost first, offsets into `s`.
pub fn spans(s: &str) -> Vec<Span> {
    let mut out = Vec::new();
    scan(&mut Text::new(s).source(), 0, Scope::Text, &mut out);
    out
}

/// Inline objects in a table cell's text `s`, as `spans` finds them, without the inline Babel calls and source blocks Org leaves out of cells.
pub fn cell_spans(s: &str) -> Vec<Span> {
    let mut out = Vec::new();
    scan(&mut Text::new(s).source(), 0, Scope::Cell, &mut out);
    out
}

/// Objects in `part`, which starts at `at` of the text the spans point into, read as Org reads an object's contents: as text of its own, with edges where it starts and ends.
fn scan(part: &mut Source, at: usize, scope: Scope, out: &mut Vec<Span>) {
    let mut i = at;
    let end = at + part.s.len();
    while i < end {
        match object_at(part, i - at, scope) {
            Some(Found::Atom(kind, len)) => {
                out.push(Span {
                    range: i..i + len,
                    kind: SpanKind::Atom(kind),
                });
                i += len;
            }
            Some(Found::Span { kind, inner, len }) => {
                let inner = i + inner.start..i + inner.end;
                let mut children = Vec::new();
                if !kind.literal() && part.depth < MAX_DEPTH {
                    let mut body = part.inside(inner.start - at..inner.end - at);
                    scan(&mut body, inner.start, scope.inside(&kind), &mut children);
                }
                out.push(Span {
                    range: i..i + len,
                    kind: SpanKind::Mark {
                        kind,
                        inner,
                        children,
                    },
                });
                i += len;
            }
            Some(Found::Opaque(kind, len)) => {
                out.push(Span {
                    range: i..i + len,
                    kind: SpanKind::Opaque(kind),
                });
                i += len;
            }
            Some(Found::Plain(len)) => i += len,
            None => i += part.s[i - at..].chars().next().map_or(1, char::len_utf8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_point_into_the_source() {
        let s = "Meet *bold /it/* at <2026-11-28 Sat> and [[https://x.org][site]].";
        let found = spans(s);
        let texts: Vec<&str> = found.iter().map(|sp| &s[sp.range.clone()]).collect();
        assert_eq!(
            texts,
            ["*bold /it/*", "<2026-11-28 Sat>", "[[https://x.org][site]]"]
        );
        let SpanKind::Mark {
            inner, children, ..
        } = &found[0].kind
        else {
            panic!("bold")
        };
        assert_eq!(&s[inner.clone()], "bold /it/");
        assert_eq!(&s[children[0].range.clone()], "/it/");
        let SpanKind::Mark { inner, .. } = &found[2].kind else {
            panic!("link")
        };
        assert_eq!(&s[inner.clone()], "site");
    }
}
