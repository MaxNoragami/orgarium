//! Decorations: what the page draws over the note's text. Every one says
//! which range of text it covers and how the caret treats it; the page
//! has no other rules for any kind of block.
use crate::Note;
use org_model::{AtomKind, BlockKind, MarkKind, PlanningKind, Timestamp};
use org_syntax::spans::{Span, SpanKind};
use std::collections::BTreeSet;
use std::ops::Range;

/// Inclusive source ranges whose underlying Org is shown.
pub type Reveal = BTreeSet<(usize, usize)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Deco {
    pub range: Range<usize>,
    pub kind: DecoKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecoKind {
    /// The text drawn in a face.
    Style(Face),
    /// Hidden while the caret is outside `element`; shown as text (or as
    /// `label`, until the caret comes) otherwise.
    Conceal {
        element: Range<usize>,
        label: Option<String>,
    },
    /// Drawn as one thing; the caret steps over it, a click opens it.
    /// With `reveal`, it shows as its text while the caret is in that
    /// range (a heading's prefix, its tags), where the caret can edit it.
    Widget {
        widget: Widget,
        reveal: Option<Range<usize>>,
    },
}

impl DecoKind {
    pub(crate) fn reveal_range(&self) -> Option<(usize, usize)> {
        let range = match self {
            Self::Conceal { element, .. } => element,
            Self::Widget {
                reveal: Some(range),
                ..
            } => range,
            _ => return None,
        };
        Some((range.start, range.end))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Mark(MarkKind),
    Heading(usize),
    Code,
    Muted,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    Todo(String),
    Priority(char),
    Tag(String),
    Date(Timestamp),
    Planning(PlanningKind, Timestamp),
    Checkbox(char),
    /// A link without a description, a footnote reference, an entity,
    /// math, a statistics cookie: drawn from their text.
    Object(AtomKind),
}

impl Note {
    pub fn reveal_at(&self, at: usize) -> Reveal {
        self.reveal_in(at..at)
    }

    /// Reveal every element touching the selection, including its endpoints.
    pub fn reveal_in(&self, range: Range<usize>) -> Reveal {
        let first = self.block_at(range.start).unwrap_or(0);
        self.block_at(range.end)
            .into_iter()
            .flat_map(|last| first..=last)
            .flat_map(|i| self.decorations(i))
            .filter_map(|d| d.kind.reveal_range())
            .filter(|&(start, end)| start <= range.end && range.start <= end)
            .collect()
    }

    /// Decorations of block `i`, in text order.
    pub fn decorations(&self, i: usize) -> Vec<Deco> {
        let Some((block, lines)) = self.block(i) else {
            return Vec::new();
        };
        let text = &self.text()[lines.clone()];
        let at = lines.start;
        let mut out = Vec::new();
        match &block.kind {
            BlockKind::Heading(h) => heading(text, at, h, &mut out),
            BlockKind::Paragraph(_) | BlockKind::Footnote(_) => inline(text, at, &mut out),
            BlockKind::ListItem(item) => {
                let marker = item.indent.len()..item.indent.len() + item.marker.len();
                let bullet = item.marker.trim_end();
                match item.checkbox() {
                    Some(c) => {
                        let open = bullet.find('[').unwrap_or(0);
                        let bullet_end = marker.start + open;
                        out.push(conceal(
                            at + marker.start..at + bullet_end,
                            at..at + lines.len(),
                            None,
                        ));
                        out.push(Deco {
                            range: at + bullet_end..at + marker.end,
                            kind: DecoKind::Widget {
                                widget: Widget::Checkbox(c),
                                reveal: None,
                            },
                        });
                    }
                    None => out.push(conceal(
                        at + marker.start..at + marker.end,
                        at + marker.start..at + marker.end,
                        None,
                    )),
                }
                inline_from(text, at, marker.end, &mut out);
            }
            BlockKind::Title(t) => {
                let key = t.indent.len() + 2 + t.key.len() + 1 + t.gap.len();
                out.push(conceal(at..at + key, at..at + text.len(), None));
                out.push(style(at..at + key, Face::Muted));
                inline_from(text, at, key, &mut out);
            }
            BlockKind::Keyword(k) => {
                let key = k.indent.len() + 2 + k.key.len() + 1 + k.gap.len();
                out.push(conceal(at..at + key, at..at + key, None));
                out.push(style(at..at + key, Face::Muted));
            }
            BlockKind::Planning(p) => planning(text, at, &p.items, &mut out),
            BlockKind::Begin(_) | BlockKind::End(_) => {
                out.push(conceal(at..at + text.len(), at..at + text.len(), None));
            }
            BlockKind::Verbatim(v) => {
                let open = text.find('\n').unwrap_or(text.len());
                let lang = v.language().map_or_else(|| v.kind(), str::to_owned);
                out.push(conceal(at..at + open, at..at + open, Some(lang)));
                let close = text.rfind('\n').unwrap_or(text.len());
                if close > open {
                    out.push(conceal(
                        at + close + 1..at + text.len(),
                        at + close + 1..at + text.len(),
                        None,
                    ));
                    out.push(style(at + open + 1..at + close, Face::Code));
                }
            }
            BlockKind::Table(_) | BlockKind::Literal(_) | BlockKind::Drawer(_) => {
                out.push(style(at..at + text.len(), Face::Code));
            }
        }
        out
    }
}

fn conceal(range: Range<usize>, element: Range<usize>, label: Option<String>) -> Deco {
    Deco {
        range,
        kind: DecoKind::Conceal { element, label },
    }
}

fn style(range: Range<usize>, face: Face) -> Deco {
    Deco {
        range,
        kind: DecoKind::Style(face),
    }
}

fn widget(range: Range<usize>, w: Widget) -> Deco {
    Deco {
        range,
        kind: DecoKind::Widget {
            widget: w,
            reveal: None,
        },
    }
}

fn revealed(range: Range<usize>, w: Widget, reveal: Range<usize>) -> Deco {
    Deco {
        range,
        kind: DecoKind::Widget {
            widget: w,
            reveal: Some(reveal),
        },
    }
}

/// `** TODO [#A] Title :a:b:`: stars hidden until the caret is in them,
/// state, priority and tags as chips, the title as text.
fn heading(text: &str, at: usize, h: &org_model::Heading, out: &mut Vec<Deco>) {
    let line_end = text.find('\n').unwrap_or(text.len());
    let line = &text[..line_end];
    let stars = h.level;
    let mut i = stars + usize::from(line[stars..].starts_with(' '));
    let stars_end = i;
    let mut chips = Vec::new();
    let mut gaps = Vec::new();
    if let Some(k) = &h.keyword
        && line[i..].starts_with(k.as_str())
    {
        let end = i + k.len();
        chips.push((i..end, Widget::Todo(k.clone())));
        i = end + usize::from(line[end..].starts_with(' '));
        gaps.push(end..i);
    }
    if let Some(p) = h.priority
        && line[i..].starts_with("[#")
    {
        let end = i + 4;
        chips.push((i..end, Widget::Priority(p)));
        i = end + usize::from(line[end..].starts_with(' '));
        gaps.push(end..i);
    }
    let prefix = at..at + i;
    out.push(conceal(at..at + stars_end, prefix.clone(), None));
    for (r, w) in chips {
        out.push(revealed(at + r.start..at + r.end, w, prefix.clone()));
    }
    for g in gaps.into_iter().filter(|g| !g.is_empty()) {
        out.push(conceal(at + g.start..at + g.end, prefix.clone(), None));
    }
    let mut title_end = line.len() - h.tail.len();
    if !h.tags.is_empty() {
        let tags = format!(":{}:", h.tags.join(":"));
        if let Some(start) = line[..title_end].rfind(&tags) {
            let mut t = start + 1;
            let last = h.tags.len() - 1;
            let all = at + start..at + start + tags.len();
            for (n, tag) in h.tags.iter().enumerate() {
                let end = t + tag.len() + usize::from(n == last);
                out.push(revealed(
                    at + t - 1..at + end,
                    Widget::Tag(tag.clone()),
                    all.clone(),
                ));
                t += tag.len() + 1;
            }
            title_end = start.saturating_sub(h.tags_gap.len()).max(i);
        }
    }
    out.push(style(at + i..at + title_end, Face::Heading(h.level)));
    let title = &line[i..title_end];
    for sp in org_syntax::spans::spans(title) {
        span(sp, at + i, out);
    }
}

/// `SCHEDULED: <…> DEADLINE: <…>`: each item a pill.
fn planning(text: &str, at: usize, items: &[org_model::PlanningItem], out: &mut Vec<Deco>) {
    let mut from = 0;
    for item in items {
        let word = match item.kind {
            PlanningKind::Scheduled => "SCHEDULED:",
            PlanningKind::Deadline => "DEADLINE:",
            PlanningKind::Closed => "CLOSED:",
        };
        let Some(start) = text[from..].find(word).map(|s| s + from) else {
            continue;
        };
        let stamp = org_syntax::spans::spans(&text[start..])
            .into_iter()
            .find(|s| matches!(s.kind, SpanKind::Atom(AtomKind::Timestamp(_))));
        let end = stamp.map_or(start + word.len(), |s| start + s.range.end);
        out.push(widget(
            at + start..at + end,
            Widget::Planning(item.kind, item.stamp.clone()),
        ));
        from = end;
    }
}

fn inline(text: &str, at: usize, out: &mut Vec<Deco>) {
    inline_from(text, at, 0, out);
}

fn inline_from(text: &str, at: usize, from: usize, out: &mut Vec<Deco>) {
    for sp in org_syntax::spans::spans(&text[from..]) {
        span(sp, at + from, out);
    }
}

/// An inline object: dates and the like as widgets; emphasis and links
/// as styled text whose delimiters (or target) hide away from the caret.
fn span(sp: Span, at: usize, out: &mut Vec<Deco>) {
    let range = at + sp.range.start..at + sp.range.end;
    match sp.kind {
        SpanKind::Atom(AtomKind::Timestamp(t)) => out.push(widget(range, Widget::Date(t))),
        SpanKind::Atom(kind) => out.push(widget(range, Widget::Object(kind))),
        SpanKind::Mark {
            kind,
            inner,
            children,
        } => {
            let inner = at + inner.start..at + inner.end;
            out.push(conceal(range.start..inner.start, range.clone(), None));
            out.push(style(inner.clone(), Face::Mark(kind)));
            for c in children {
                span(c, at, out);
            }
            out.push(conceal(inner.end..range.end, range, None));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(note: &Note, i: usize) -> Vec<(String, &'static str)> {
        note.decorations(i)
            .into_iter()
            .map(|d| {
                let t = note.text()[d.range.clone()].to_owned();
                let k = match d.kind {
                    DecoKind::Style(_) => "style",
                    DecoKind::Conceal { .. } => "conceal",
                    DecoKind::Widget { .. } => "widget",
                };
                (t, k)
            })
            .collect()
    }

    #[test]
    fn a_heading_its_planning_and_a_setting() {
        let note =
            Note::new("#+author: me\n** TODO [#A] Plan *it* :a:b:\nDEADLINE: <2026-11-28 Sat>\n");
        assert_eq!(
            shown(&note, 0),
            [
                ("#+author: ".into(), "conceal"),
                ("#+author: ".into(), "style")
            ]
        );
        let h = shown(&note, 1);
        assert_eq!(h[0], ("** ".into(), "conceal"));
        assert_eq!(h[1], ("TODO".into(), "widget"));
        assert_eq!(h[2], ("[#A]".into(), "widget"));
        assert!(h.contains(&(":a".into(), "widget")), "{h:?}");
        assert!(h.contains(&(":b:".into(), "widget")), "{h:?}");
        assert!(h.contains(&("Plan *it*".into(), "style")), "{h:?}");
        assert!(h.contains(&("*".into(), "conceal")), "{h:?}");
        assert_eq!(
            shown(&note, 2),
            [("DEADLINE: <2026-11-28 Sat>".into(), "widget")]
        );
    }

    #[test]
    fn code_shows_its_language_and_hides_its_fences() {
        let note = Note::new("#+begin_src python\nx = 1\n#+end_src\n");
        let d = shown(&note, 0);
        assert_eq!(d[0], ("#+begin_src python".into(), "conceal"));
        assert_eq!(d[1], ("#+end_src".into(), "conceal"));
        assert_eq!(d[2], ("x = 1".into(), "style"));
    }
}
