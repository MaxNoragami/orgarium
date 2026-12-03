//! What a block shows: its text with concealed parts hidden (or labelled) and widgets as their labels, and the mapping between text offsets and shown offsets. Independent of any UI toolkit.
use crate::{DecoKind, Face, Note, Reveal, Widget};
use org_model::AtomKind;
use std::ops::Range;

/// A run of what is shown, and the text it stands for.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// Text shown as written.
    Text {
        source: Range<usize>,
        shown: Range<usize>,
    },
    /// Text hidden, perhaps behind a label.
    Hidden {
        source: Range<usize>,
        shown: Range<usize>,
    },
    /// A widget shown as its label.
    Widget {
        source: Range<usize>,
        shown: Range<usize>,
        widget: Widget,
    },
}

impl Piece {
    pub fn source(&self) -> Range<usize> {
        match self {
            Piece::Text { source, .. }
            | Piece::Hidden { source, .. }
            | Piece::Widget { source, .. } => source.clone(),
        }
    }
    /// Where a widget's label is written in its source, when it shows a part of it as written: a link without a label shows its target, maybe without `id:` or `file:`.
    fn label_source(&self) -> Option<Range<usize>> {
        let Piece::Widget {
            source,
            shown,
            widget: Widget::Object(AtomKind::Link(target)),
        } = self
        else {
            return None;
        };
        let end = source.end.checked_sub(2)?;
        let start = end.checked_sub(shown.len())?;
        let written = end.checked_sub(target.len()) == Some(source.start + 2);
        (written && start >= source.start + 2).then_some(start..end)
    }

    pub fn shown(&self) -> Range<usize> {
        match self {
            Piece::Text { shown, .. }
            | Piece::Hidden { shown, .. }
            | Piece::Widget { shown, .. } => shown.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub text: String,
    pub pieces: Vec<Piece>,
    /// Faces over shown ranges.
    pub faces: Vec<(Range<usize>, Face)>,
    /// Shown ranges that hang left of the text after them.
    pub hangs: Vec<Range<usize>>,
}

impl Shown {
    /// Where text offset `at` shows, in order: hidden text shows where it was cut, the inside of a closed widget at its start, and the inside of a closed link that shows its target at the letter, or at its start or end beside the target.
    pub fn to_shown(&self, at: usize) -> usize {
        let first = self.pieces.partition_point(|p| p.source().end < at);
        let Some(p) = self.pieces.get(first) else {
            return self.text.len();
        };
        let (s, d) = (p.source(), p.shown());
        if at < s.start {
            return d.start;
        }
        if let Some(label) = p.label_source() {
            return d.start + at.clamp(label.start, label.end) - label.start;
        }
        if let Piece::Widget {
            widget: Widget::Object(AtomKind::Link(_)),
            ..
        } = p
            && at > s.end - 2
        {
            return d.end;
        }
        match p {
            Piece::Text { .. } => d.start + (at - s.start),
            Piece::Widget { .. } if at == s.end => d.end,
            _ => d.start,
        }
    }

    /// The text offset at shown offset `at`.
    pub fn to_source(&self, at: usize) -> usize {
        let first = self.pieces.partition_point(|p| p.shown().end < at);
        for p in &self.pieces[first..] {
            let (s, d) = (p.source(), p.shown());
            if at < d.end || (at == d.end && matches!(p, Piece::Text { .. })) {
                if let Some(label) = p.label_source().filter(|_| at > d.start) {
                    return label.start + (at - d.start).min(label.len());
                }
                return match p {
                    Piece::Text { .. } => s.start + (at - d.start).min(s.len()),
                    Piece::Widget { .. } if at > d.start => s.end,
                    _ => s.start,
                };
            }
        }
        self.pieces.last().map_or(0, |p| p.source().end)
    }
}

impl Note {
    /// What block `i` shows with `reveal` opened; `label` names widgets.
    pub fn shown(&self, i: usize, reveal: &Reveal, label: &dyn Fn(&Widget) -> String) -> Shown {
        let Some((_, lines)) = self.block(i) else {
            return Shown::default();
        };
        let text = self.text();
        let decos = self.decorations(i);
        // Ranges replaced: concealed (when the caret is away) and widgets.
        let mut cuts: Vec<(Range<usize>, Option<Widget>, Option<String>)> = decos
            .iter()
            .filter(|d| !d.kind.reveal_range().is_some_and(|r| reveal.contains(&r)))
            .filter_map(|d| match &d.kind {
                DecoKind::Conceal { label, .. } => Some((d.range.clone(), None, label.clone())),
                DecoKind::Widget { widget, .. } => {
                    Some((d.range.clone(), Some(widget.clone()), None))
                }
                _ => None,
            })
            .filter(|(r, _, _)| !r.is_empty())
            .collect();
        cuts.sort_by_key(|(r, _, _)| (r.start, std::cmp::Reverse(r.end)));
        let mut out = Shown::default();
        let mut at = lines.start;
        let plain = |out: &mut Shown, r: Range<usize>| {
            if r.is_empty() {
                return;
            }
            let start = out.text.len();
            out.text.push_str(&text[r.clone()]);
            out.pieces.push(Piece::Text {
                source: r,
                shown: start..out.text.len(),
            });
        };
        for (r, widget, name) in cuts {
            if r.start < at {
                continue;
            }
            plain(&mut out, at..r.start);
            let start = out.text.len();
            match widget {
                Some(w) => {
                    out.text.push_str(&label(&w));
                    out.pieces.push(Piece::Widget {
                        source: r.clone(),
                        shown: start..out.text.len(),
                        widget: w,
                    });
                }
                None => {
                    out.text.push_str(name.as_deref().unwrap_or(""));
                    out.pieces.push(Piece::Hidden {
                        source: r.clone(),
                        shown: start..out.text.len(),
                    });
                }
            }
            at = r.end;
        }
        plain(&mut out, at..lines.end);
        for d in decos {
            let (a, b) = (out.to_shown(d.range.start), out.to_shown(d.range.end));
            match d.kind {
                DecoKind::Style(face) if a < b => out.faces.push((a..b, face)),
                DecoKind::Hang if a < b => out.hangs.push(a..b),
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(w: &Widget) -> String {
        match w {
            Widget::Todo(k, _) => k.clone(),
            Widget::Tag(t) => t.clone(),
            Widget::Date(_) => "Sat 28".into(),
            Widget::Bullet(_) => String::new(),
            _ => "?".into(),
        }
    }

    #[test]
    fn concealed_text_shows_only_near_the_caret() {
        let note = Note::new("Some *bold* text\n");
        let away = note.shown(0, &Reveal::new(), &label);
        assert_eq!(away.text, "Some bold text");
        let near = note.shown(0, &note.reveal_at(6), &label);
        assert_eq!(near.text, "Some *bold* text");
        assert_eq!(
            away.to_shown(6),
            5,
            "inside the delimiter, shown at the cut"
        );
        assert_eq!(away.to_source(5), 5, "the cut's start");
        assert_eq!(away.to_source(9), 10);
        assert_eq!(away.faces.len(), 1);
    }

    #[test]
    fn widgets_show_their_labels_and_map_to_their_ends() {
        let note = Note::new("* TODO Plan :a:\nMeet <2026-11-28 Sat> now\n");
        let h = note.shown(0, &Reveal::new(), &label);
        assert_eq!(h.text, "TODOPlan a", "the space after a chip goes with it");
        let p = note.shown(1, &Reveal::new(), &label);
        assert_eq!(p.text, "Meet Sat 28 now");
        let date = note.text().find('<').unwrap();
        let end = note.text().find('>').unwrap() + 1;
        assert_eq!(p.to_shown(date), 5);
        assert_eq!(p.to_shown(end), 11);
        assert_eq!(p.to_source(11), end);
        assert_eq!(p.to_source(5), date);
    }
}
