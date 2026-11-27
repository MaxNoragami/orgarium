//! Commands as text edits: a heading's state, priority and tags, its
//! planning line, a date anywhere, a checkbox, emphasis, list indent.
//! Each changes the least text it can, so the rest stays as written.
use crate::edit::{Group, Selection, TextEditor};
use crate::{DecoKind, Widget};
use org_model::{
    Block, BlockKind, Document, Moment, Planning, PlanningItem, PlanningKind, Timestamp, When,
};
use std::ops::Range;

impl TextEditor {
    /// The heading block over block `i`: itself, or the nearest above.
    pub fn heading_of(&self, i: usize) -> Option<usize> {
        (0..=i).rev().find(|&j| {
            matches!(
                self.note.doc().blocks.get(j).map(|b| &b.kind),
                Some(BlockKind::Heading(_))
            )
        })
    }

    fn widgets(&self, i: usize) -> Vec<(Range<usize>, Widget)> {
        self.note
            .decorations(i)
            .into_iter()
            .filter_map(|d| match d.kind {
                DecoKind::Widget(w) => Some((d.range, w)),
                _ => None,
            })
            .collect()
    }

    /// Where a heading's title starts: after its stars, state and priority.
    fn title_start(&self, h: usize) -> usize {
        let (_, lines) = self.note.block(h).expect("heading");
        let line = &self.text()[lines.clone()];
        let stars = line.bytes().take_while(|b| *b == b'*').count();
        let mut at = lines.start + stars + usize::from(line[stars..].starts_with(' '));
        for (r, w) in self.widgets(h) {
            if matches!(w, Widget::Todo(_) | Widget::Priority(_)) && r.start == at {
                at = r.end + usize::from(self.text()[r.end..].starts_with(' '));
            }
        }
        at
    }

    /// Give heading `h` the state `keyword`, or none. Becoming done adds
    /// `CLOSED:` with `now`; leaving done removes it, as Org does.
    pub fn set_todo(&mut self, h: usize, keyword: Option<&str>, now: Moment) {
        let Some(BlockKind::Heading(head)) = self.note.doc().blocks.get(h).map(|b| b.kind.clone())
        else {
            return;
        };
        let words = org_syntax::TodoKeywords::of(self.note.doc());
        let was_done = head.keyword.as_deref().is_some_and(|k| words.is_done(k));
        let now_done = keyword.is_some_and(|k| words.is_done(k));
        let current = self
            .widgets(h)
            .into_iter()
            .find(|(_, w)| matches!(w, Widget::Todo(_)));
        let caret = self.sel;
        match (current, keyword) {
            (Some((r, _)), Some(k)) => self.edit(r, k),
            (Some((r, _)), None) => {
                let end = r.end + usize::from(self.text()[r.end..].starts_with(' '));
                self.edit(r.start..end, "");
            }
            (None, Some(k)) => {
                let (_, lines) = self.note.block(h).expect("heading");
                let line = &self.text()[lines.clone()];
                let stars = line.bytes().take_while(|b| *b == b'*').count();
                let at = lines.start + stars + usize::from(line[stars..].starts_with(' '));
                self.edit(at..at, &format!("{k} "));
            }
            (None, None) => {}
        }
        if now_done && !was_done {
            let stamp = Timestamp {
                active: false,
                when: When::At(now),
                repeater: None,
                warning: None,
            };
            self.set_planning(h, PlanningKind::Closed, Some(stamp));
        } else if was_done && !now_done {
            self.set_planning(h, PlanningKind::Closed, None);
        }
        self.sel = caret;
        self.keep_caret();
    }

    /// Give heading `h` the priority `p`, or none.
    pub fn set_priority(&mut self, h: usize, p: Option<char>) {
        let current = self
            .widgets(h)
            .into_iter()
            .find(|(_, w)| matches!(w, Widget::Priority(_)));
        match (current, p) {
            (Some((r, _)), Some(p)) => self.edit(r, &format!("[#{p}]")),
            (Some((r, _)), None) => {
                let end = r.end + usize::from(self.text()[r.end..].starts_with(' '));
                self.edit(r.start..end, "");
            }
            (None, Some(p)) => {
                let at = self.title_start(h);
                self.edit(at..at, &format!("[#{p}] "));
            }
            (None, None) => {}
        }
        self.keep_caret();
    }

    /// Give heading `h` exactly these tags.
    pub fn set_tags(&mut self, h: usize, tags: &[String]) {
        let current: Vec<Range<usize>> = self
            .widgets(h)
            .into_iter()
            .filter(|(_, w)| matches!(w, Widget::Tag(_)))
            .map(|(r, _)| r)
            .collect();
        let text = if tags.is_empty() {
            String::new()
        } else {
            format!(":{}:", tags.join(":"))
        };
        match (current.first(), current.last()) {
            (Some(a), Some(b)) => {
                let mut start = a.start;
                if text.is_empty() {
                    // The gap before them goes too.
                    while start > 0 && self.text()[..start].ends_with([' ', '\t']) {
                        start -= 1;
                    }
                }
                self.edit(start..b.end, &text);
            }
            _ if !text.is_empty() => {
                let (_, lines) = self.note.block(h).expect("heading");
                let line = &self.text()[lines.clone()];
                let end = lines.start + line.trim_end().len();
                self.edit(end..end, &format!(" {text}"));
            }
            _ => {}
        }
        self.keep_caret();
    }

    /// Set, add or remove one item of heading `h`'s planning line. The
    /// line is under the headline, as in Org; it is made or dropped as
    /// needed.
    pub fn set_planning(&mut self, h: usize, kind: PlanningKind, stamp: Option<Timestamp>) {
        let next = h + 1;
        let existing = match self.note.doc().blocks.get(next).map(|b| &b.kind) {
            Some(BlockKind::Planning(p)) => Some(p.clone()),
            _ => None,
        };
        let mut planning = existing.clone().unwrap_or(Planning {
            indent: String::new(),
            items: Vec::new(),
            tail: String::new(),
        });
        match (planning.items.iter().position(|it| it.kind == kind), stamp) {
            (Some(n), Some(s)) => {
                planning.items[n].stamp = s;
                planning.items[n].source = None;
            }
            (Some(n), None) => {
                planning.items.remove(n);
            }
            (None, Some(s)) => {
                // Org's order: CLOSED, DEADLINE, SCHEDULED as it writes them.
                let item = PlanningItem {
                    kind,
                    stamp: s,
                    source: None,
                };
                let at = if kind == PlanningKind::Closed {
                    0
                } else {
                    planning.items.len()
                };
                planning.items.insert(at, item);
            }
            (None, None) => return,
        }
        let line = if planning.items.is_empty() {
            None
        } else {
            Some(write_one(BlockKind::Planning(planning)))
        };
        match (existing, line) {
            (Some(_), Some(line)) => {
                let (_, r) = self.note.block(next).expect("planning");
                self.edit(r, &line);
            }
            (Some(_), None) => {
                let (_, r) = self.note.block(next).expect("planning");
                self.edit(r.start - 1..r.end, "");
            }
            (None, Some(line)) => {
                let (_, r) = self.note.block(h).expect("heading");
                self.edit(r.end..r.end, &format!("\n{line}"));
            }
            (None, None) => {}
        }
    }

    /// Replace the date at `range` (a date widget), or remove it.
    pub fn set_date(&mut self, range: Range<usize>, stamp: Option<&Timestamp>) {
        let text = stamp.map(org_syntax::write_timestamp).unwrap_or_default();
        self.edit(range, &text);
    }

    /// Tick or untick the checkbox of list item `i`.
    pub fn toggle_checkbox(&mut self, i: usize) {
        let Some((r, Widget::Checkbox(c))) = self
            .widgets(i)
            .into_iter()
            .find(|(_, w)| matches!(w, Widget::Checkbox(_)))
        else {
            return;
        };
        let mark = if c == ' ' { "X" } else { " " };
        let at = r.start + self.text()[r.clone()].find('[').unwrap_or(0) + 1;
        self.edit(at..at + 1, mark);
        self.keep_caret();
    }

    /// Emphasis on the selection: delimiters around it, or taken away if
    /// it is already exactly that. With no selection, a pair to type in.
    pub fn toggle_mark(&mut self, delimiter: char) {
        let r = self.sel.range();
        let text = self.text();
        let d = delimiter.len_utf8();
        let wrapped = r.start >= d
            && text[..r.start].ends_with(delimiter)
            && text[r.end..].starts_with(delimiter);
        if wrapped && !r.is_empty() {
            let inner = text[r.clone()].to_owned();
            self.edit(r.start - d..r.end + d, &inner);
            self.sel = Selection {
                anchor: r.start - d,
                head: r.end - d,
            };
            return;
        }
        let inner = text[r.clone()].to_owned();
        let s = format!("{delimiter}{inner}{delimiter}");
        self.edit(r.clone(), &s);
        self.sel = Selection {
            anchor: r.start + d,
            head: r.start + d + inner.len(),
        };
    }

    /// Tab and Shift+Tab on list items: two spaces more or less.
    pub fn indent_items(&mut self, outdent: bool) -> bool {
        let first = self.note.block_at(self.sel.range().start);
        let last = self.note.block_at(self.sel.range().end);
        let (Some(a), Some(b)) = (first, last) else {
            return false;
        };
        let items: Vec<usize> = (a..=b)
            .filter(|&i| matches!(self.note.doc().blocks[i].kind, BlockKind::ListItem(_)))
            .collect();
        if items.is_empty() {
            return false;
        }
        let caret = self.sel;
        let mut shift = 0isize;
        for i in items.into_iter().rev() {
            let (_, lines) = self.note.block(i).expect("item");
            let line_starts: Vec<usize> = std::iter::once(lines.start)
                .chain(
                    self.text()[lines.clone()]
                        .match_indices('\n')
                        .map(|(n, _)| lines.start + n + 1),
                )
                .collect();
            for s in line_starts.into_iter().rev() {
                if outdent {
                    let n = self.text()[s..]
                        .chars()
                        .take(2)
                        .take_while(|c| *c == ' ')
                        .count();
                    self.edit(s..s + n, "");
                    shift -= n as isize;
                } else {
                    self.edit(s..s, "  ");
                    shift += 2;
                }
            }
        }
        let move_by = |o: usize| o.saturating_add_signed(shift.signum() * shift.abs().min(2));
        self.sel = Selection {
            anchor: move_by(caret.anchor),
            head: move_by(caret.head),
        };
        true
    }

    /// One text edit as its own undo step, the caret left where it was
    /// (callers place it).
    pub(crate) fn edit(&mut self, range: Range<usize>, with: &str) {
        let sel = self.sel;
        self.replace_text(range.clone(), with, Group::Other);
        // Keep the caret on the same text when the edit was before it.
        let delta = with.len() as isize - range.len() as isize;
        let follow = |o: usize| {
            if o >= range.end {
                o.saturating_add_signed(delta)
            } else {
                o.min(range.start.max(o))
            }
        };
        self.sel = Selection {
            anchor: follow(sel.anchor),
            head: follow(sel.head),
        };
    }

    /// The caret back off any widget it now sits inside.
    fn keep_caret(&mut self) {
        let s = self.sel;
        self.set_selection(s);
    }
}

fn write_one(kind: BlockKind) -> String {
    org_syntax::write(&Document {
        blocks: vec![Block::new(kind)],
        ..Document::default()
    })
    .trim_end_matches('\n')
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn now() -> Moment {
        Moment {
            date: NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(),
            time: chrono::NaiveTime::from_hms_opt(10, 5, 0),
            until: None,
        }
    }

    #[test]
    fn state_priority_and_tags_change_only_their_text() {
        let mut e = TextEditor::new("* Plan   :x:\nBody\n");
        e.set_todo(0, Some("TODO"), now());
        assert_eq!(e.text(), "* TODO Plan   :x:\nBody\n");
        e.set_priority(0, Some('A'));
        assert_eq!(e.text(), "* TODO [#A] Plan   :x:\nBody\n");
        e.set_tags(0, &["x".into(), "y".into()]);
        assert_eq!(e.text(), "* TODO [#A] Plan   :x:y:\nBody\n");
        e.set_todo(0, Some("DONE"), now());
        assert_eq!(
            e.text(),
            "* DONE [#A] Plan   :x:y:\nCLOSED: [2026-11-27 Fri 10:05]\nBody\n"
        );
        e.set_todo(0, None, now());
        assert_eq!(e.text(), "* [#A] Plan   :x:y:\nBody\n");
        e.set_priority(0, None);
        e.set_tags(0, &[]);
        assert_eq!(e.text(), "* Plan\nBody\n");
    }

    #[test]
    fn planning_lines_are_made_changed_and_dropped() {
        let mut e = TextEditor::new("* Lab\nText\n");
        let d = org_syntax::parse_timestamp("<2026-11-28 Sat>").unwrap().0;
        e.set_planning(0, PlanningKind::Deadline, Some(d.clone()));
        assert_eq!(e.text(), "* Lab\nDEADLINE: <2026-11-28 Sat>\nText\n");
        e.set_planning(0, PlanningKind::Scheduled, Some(d));
        assert_eq!(
            e.text(),
            "* Lab\nDEADLINE: <2026-11-28 Sat> SCHEDULED: <2026-11-28 Sat>\nText\n"
        );
        e.set_planning(0, PlanningKind::Deadline, None);
        e.set_planning(0, PlanningKind::Scheduled, None);
        assert_eq!(e.text(), "* Lab\nText\n");
    }

    #[test]
    fn emphasis_checkboxes_and_indent() {
        let mut e = TextEditor::new("Make it bold\n- [ ] a\n- b\n");
        e.set_selection(Selection {
            anchor: 8,
            head: 12,
        });
        e.toggle_mark('*');
        assert_eq!(e.text(), "Make it *bold*\n- [ ] a\n- b\n");
        e.toggle_mark('*');
        assert_eq!(e.text(), "Make it bold\n- [ ] a\n- b\n");
        e.toggle_checkbox(1);
        assert_eq!(e.text(), "Make it bold\n- [X] a\n- b\n");
        let b = e.text().find("- b").unwrap() + 2;
        e.set_selection(Selection::caret(b));
        assert!(e.indent_items(false));
        assert_eq!(e.text(), "Make it bold\n- [X] a\n  - b\n");
        assert!(e.indent_items(true));
        assert_eq!(e.text(), "Make it bold\n- [X] a\n- b\n");
    }
}
