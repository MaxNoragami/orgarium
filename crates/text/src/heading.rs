//! A heading's state, priority and tags as text edits at the parts the parser finds; Org's writes where it has them.
use crate::edit::TextEditor;
use org_model::{BlockKind, Moment, PlanningKind, Timestamp, When};
use org_syntax::{HeadingParts, TodoKeywords};
use std::ops::Range;

/// A heading's line: where it starts, where its text ends before any `\r`, and its parts.
struct Line {
    at: usize,
    end: usize,
    parts: HeadingParts,
}

impl Line {
    fn range(&self, r: Range<usize>) -> Range<usize> {
        self.at + r.start..self.at + r.end
    }

    /// Where the part after the state starts: the priority, or the title.
    fn after_keyword(&self) -> usize {
        self.parts
            .priority
            .as_ref()
            .map_or(self.parts.title.start, |p| p.start)
    }
}

impl TextEditor {
    fn heading_line(&self, h: usize) -> Option<Line> {
        let (block, lines) = self.note.block(h)?;
        let BlockKind::Heading(head) = &block.kind else {
            return None;
        };
        let line = &self.text()[lines.clone()];
        let line = line.split('\n').next().unwrap_or(line);
        Some(Line {
            at: lines.start,
            end: lines.start + line.strip_suffix('\r').unwrap_or(line).len(),
            parts: crate::deco::parts(line, head),
        })
    }

    /// Give heading `h` the state `keyword`, or none; becoming done adds `CLOSED:` with `now`, leaving done removes it.
    pub fn set_todo(&mut self, h: usize, keyword: Option<&str>, now: Moment) {
        let Some(l) = self.heading_line(h) else {
            return;
        };
        let words = TodoKeywords::of(self.note.doc());
        let current = l.parts.keyword.clone().map(|r| &self.text()[l.range(r)]);
        let was_done = current.is_some_and(|k| words.is_done(k));
        let now_done = keyword.is_some_and(|k| words.is_done(k));
        let caret = self.sel;
        match (l.parts.keyword.clone(), keyword) {
            (Some(r), Some(k)) => self.edit(l.range(r), k),
            (Some(r), None) => self.edit(l.at + r.start..l.at + l.after_keyword(), ""),
            (None, Some(k)) => {
                let at = l.at + l.after_keyword();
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

    /// Give heading `h` the priority `p`, or none; a priority Org cannot read changes nothing.
    pub fn set_priority(&mut self, h: usize, p: Option<char>) {
        let Some(l) = self.heading_line(h) else {
            return;
        };
        if p.is_some_and(|p| !org_syntax::priority_value(p)) {
            return;
        }
        let title = l.parts.title.clone();
        match (l.parts.priority.clone(), p) {
            (Some(r), Some(p)) => self.edit(l.range(r), &format!("[#{p}]")),
            (Some(r), None) => self.edit(l.at + r.start..l.at + title.start, ""),
            (None, Some(p)) => {
                let follows = !title.is_empty() || l.parts.tags.is_some();
                let at = l.at + title.start;
                self.edit(at..at, &format!("[#{p}]{}", if follows { " " } else { "" }));
            }
            (None, None) => {}
        }
        self.keep_caret();
    }

    /// Give heading `h` exactly these tags, after its title, with no space after them.
    pub fn set_tags(&mut self, h: usize, tags: &[String]) {
        let Some(l) = self.heading_line(h) else {
            return;
        };
        let text = match tags.is_empty() {
            true => String::new(),
            false => format!(":{}:", tags.join(":")),
        };
        match (l.parts.tags.clone(), text.is_empty()) {
            (Some(t), false) => self.edit(l.range(t), &text),
            (Some(t), true) => self.edit(l.at + l.parts.title.end..l.at + t.end, ""),
            (None, false) => {
                let start = (l.at + l.parts.tail).min(l.end);
                let spaced = self.text()[..start].ends_with([' ', '\t']);
                self.edit(
                    start..l.end,
                    &format!("{}{text}", if spaced { "" } else { " " }),
                );
            }
            (None, true) => {}
        }
        self.keep_caret();
    }
}
