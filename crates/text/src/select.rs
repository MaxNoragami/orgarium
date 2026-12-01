//! Selecting by unit, as repeated clicks do: a word (a closed widget or a date whole, or a run of letters, of spaces or of punctuation), a paragraph (a line in code and tables), a whole block; and extending by the same unit.
use crate::{DecoKind, Selection, TextEditor, Widget};
use org_model::BlockKind;
use std::ops::Range;

/// What a press selects, by how many clicks it took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Granularity {
    #[default]
    Grapheme,
    Word,
    Paragraph,
    Block,
}

impl Granularity {
    pub fn of_clicks(clicks: usize) -> Self {
        match clicks {
            0 | 1 => Self::Grapheme,
            2 => Self::Word,
            3 => Self::Paragraph,
            _ => Self::Block,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Word,
    Space,
    Newline,
    Other,
}

fn class(c: char) -> Class {
    if c == '_' || c.is_alphanumeric() {
        Class::Word
    } else if c == '\n' || c == '\r' {
        Class::Newline
    } else if c.is_whitespace() {
        Class::Space
    } else {
        Class::Other
    }
}

/// From the unit first selected to the unit at the pointer, whichever side of it that is; inside it, the unit itself.
pub fn spanning(origin: Range<usize>, unit: Range<usize>) -> Selection {
    if unit.start < origin.start {
        Selection {
            anchor: origin.end,
            head: unit.start,
        }
    } else if unit.end > origin.end {
        Selection {
            anchor: origin.start,
            head: unit.end,
        }
    } else {
        Selection {
            anchor: origin.start,
            head: origin.end,
        }
    }
}

impl TextEditor {
    /// The word around `hit`, the text under the pointer: a closed widget, or a date open or closed, is a word whole; otherwise the run of characters of the same kind, not reaching into a widget or hidden syntax it did not start in.
    pub fn word_around(&self, hit: Range<usize>) -> Range<usize> {
        let text = self.text();
        let at = hit.start.min(text.len());
        let Some(c) = text[at..].chars().next() else {
            return at..at;
        };
        if hit.end > at + c.len_utf8() {
            return hit;
        }
        let kind = class(c);
        if kind == Class::Newline {
            return at..at;
        }
        if let Some(date) = self.date_around(at) {
            return date;
        }
        let zones = self.zones(at);
        let zone = |o: usize| zones.iter().position(|z| z.start <= o && o < z.end);
        let home = zone(at);
        let joins = |o: usize, c: char| class(c) == kind && zone(o) == home;
        let start = text[..at]
            .char_indices()
            .rev()
            .take_while(|&(i, c)| joins(i, c))
            .last()
            .map_or(at, |(i, _)| i);
        let from = at + c.len_utf8();
        let end = text[from..]
            .char_indices()
            .take_while(|&(i, c)| joins(from + i, c))
            .last()
            .map_or(from, |(i, c)| from + i + c.len_utf8());
        start..end
    }

    /// The date or planning item over `at`, open or not: a date is one word.
    fn date_around(&self, at: usize) -> Option<Range<usize>> {
        let dates = self.dates(at).into_iter().map(|(r, _)| r);
        dates.into_iter().find(|r| r.start <= at && at < r.end)
    }

    /// The date or planning item that the caret at `at` is at: the one it starts, else the one it is inside, else the one it ends; and the widget it is drawn as.
    pub fn date_at(&self, at: usize) -> Option<(Range<usize>, Widget)> {
        let mut dates = self.dates(at);
        if at > 0 {
            dates.extend(self.dates(at - 1));
        }
        let rank = |r: &Range<usize>| match () {
            _ if r.start == at => Some(0),
            _ if r.start < at && at < r.end => Some(1),
            _ if r.end == at => Some(2),
            _ => None,
        };
        (dates.into_iter())
            .filter_map(|(r, w)| Some((rank(&r)?, r, w)))
            .min_by_key(|(k, _, _)| *k)
            .map(|(_, r, w)| (r, w))
    }

    /// The dates and planning items in the block at `at`.
    pub(crate) fn dates(&self, at: usize) -> Vec<(Range<usize>, Widget)> {
        let Some(i) = self.note.block_at(at) else {
            return Vec::new();
        };
        (self.note.decorations(i).into_iter())
            .filter_map(|d| match d.kind {
                DecoKind::Widget {
                    widget: w @ (Widget::Date(_) | Widget::Planning(..)),
                    ..
                } => Some((d.range, w)),
                _ => None,
            })
            .collect()
    }

    /// Widgets and hidden syntax in the block at `at`.
    fn zones(&self, at: usize) -> Vec<Range<usize>> {
        let Some(i) = self.note.block_at(at) else {
            return Vec::new();
        };
        self.note
            .decorations(i)
            .into_iter()
            .filter(|d| matches!(d.kind, DecoKind::Conceal { .. } | DecoKind::Widget { .. }))
            .map(|d| d.range)
            .collect()
    }

    /// The paragraph, or the line in code and tables, or the block at `at`; on a blank line, just `at`.
    pub fn unit_at(&self, at: usize, g: Granularity) -> Range<usize> {
        let Some((block, lines)) = self.note.block_at(at).and_then(|i| self.note.block(i)) else {
            return at..at;
        };
        if at > lines.end {
            return at..at;
        }
        let by_line = matches!(
            block.kind,
            BlockKind::Verbatim(_) | BlockKind::Table(_) | BlockKind::Literal(_)
        );
        match g {
            Granularity::Grapheme => at..at,
            Granularity::Word => self.word_around(at..at),
            Granularity::Paragraph if by_line => {
                let text = &self.text()[lines.clone()];
                let local = at - lines.start;
                let start = text[..local].rfind('\n').map_or(0, |n| n + 1);
                let end = text[local..].find('\n').map_or(text.len(), |n| local + n);
                lines.start + start..lines.start + end
            }
            Granularity::Paragraph | Granularity::Block => lines,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(e: &TextEditor, needle: &str, k: usize) -> String {
        let at = e.text().find(needle).unwrap() + k;
        e.text()[e.word_around(at..at)].to_owned()
    }

    #[test]
    fn words_punctuation_spaces_and_hidden_syntax() {
        let e = TextEditor::new("Read *this*, now:  ok café_bar\n");
        assert_eq!(word(&e, "Read", 2), "Read");
        assert_eq!(word(&e, "this", 0), "this");
        assert_eq!(word(&e, ", now", 0), ",", "the bold's star stays out");
        assert_eq!(word(&e, ":  ", 1), "  ");
        assert_eq!(word(&e, "café", 3), "café_bar");
    }

    #[test]
    fn paragraphs_blocks_and_code_lines() {
        let e = TextEditor::new("One\ntwo\n\n#+begin_src sh\nls\npwd\n#+end_src\n");
        let at = |s: &str| e.text().find(s).unwrap();
        let unit = |s: &str, g| e.text()[e.unit_at(at(s), g)].to_owned();
        assert_eq!(unit("two", Granularity::Paragraph), "One\ntwo");
        assert_eq!(unit("pwd", Granularity::Paragraph), "pwd");
        assert!(unit("pwd", Granularity::Block).starts_with("#+begin_src sh\nls"));
        let blank = at("\n\n") + 1;
        assert_eq!(e.unit_at(blank, Granularity::Block), blank..blank);
    }

    #[test]
    fn spanning_keeps_the_first_unit() {
        assert_eq!(
            spanning(4..8, 10..14),
            Selection {
                anchor: 4,
                head: 14
            }
        );
        assert_eq!(spanning(4..8, 0..3), Selection { anchor: 8, head: 0 });
        assert_eq!(spanning(4..8, 5..5), Selection { anchor: 4, head: 8 });
    }
}
