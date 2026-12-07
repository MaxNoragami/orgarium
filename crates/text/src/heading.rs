//! A heading's state, priority and tags as text edits at the parts the parser finds; Org's writes where it has them.
use crate::edit::TextEditor;
use org_model::{BlockKind, Moment, PlanningKind, Priority, Timestamp, When};
use org_syntax::{HeadingParts, TodoKeywords};
use std::ops::Range;

/// A heading's line: where it starts, where its text ends before any `\r`, and its parts.
pub(crate) struct Line {
    pub(crate) at: usize,
    pub(crate) end: usize,
    pub(crate) parts: HeadingParts,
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
    pub(crate) fn heading_line(&self, h: usize) -> Option<Line> {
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

    /// Give heading `h` the state `keyword`, or none. Becoming done adds `CLOSED:` with `now`. Becoming none, or open from none or done, removes it, as `org-todo` does.
    pub fn set_todo(&mut self, h: usize, keyword: Option<&str>, now: Moment) {
        self.one_step(|e| {
            e.keeping_tags(h, |e| e.write_todo(h, keyword, now));
            e.update_todo_cookies(h);
        });
        self.keep_caret();
    }

    fn write_todo(&mut self, h: usize, keyword: Option<&str>, now: Moment) {
        let Some(l) = self.heading_line(h) else {
            return;
        };
        let words = TodoKeywords::of(self.note.doc());
        let current = l
            .parts
            .keyword
            .clone()
            .map(|r| self.text()[l.range(r)].to_owned());
        let was_done = current.as_deref().is_some_and(|k| words.is_done(k));
        let now_done = keyword.is_some_and(|k| words.is_done(k));
        if now_done
            && !was_done
            && let Some(done) = keyword
            && self.repeat_heading(h, current.as_deref(), done, now)
        {
            return;
        }
        let open = |k: Option<&str>| k.is_some_and(|k| words.open.iter().any(|o| o == k));
        let reopened = keyword.is_none() || (open(keyword) && !open(current.as_deref()));
        self.write_keyword(h, keyword);
        if now_done && !was_done {
            let stamp = Timestamp {
                active: false,
                when: When::At(now),
                repeater: None,
                warning: None,
            };
            self.set_planning(h, PlanningKind::Closed, Some(stamp));
        } else if reopened {
            self.set_planning(h, PlanningKind::Closed, None);
        }
    }

    /// Replace, add, or remove heading `h`'s TODO keyword without touching its planning line.
    pub(crate) fn write_keyword(&mut self, h: usize, keyword: Option<&str>) {
        let Some(l) = self.heading_line(h) else {
            return;
        };
        if l.parts.keyword.clone().map(|r| &self.text()[l.range(r)]) == keyword {
            return;
        }
        match (l.parts.keyword.clone(), keyword) {
            (Some(r), Some(k)) => self.edit(l.range(r), k),
            (Some(r), None) => self.edit(l.at + r.start..l.at + l.after_keyword(), ""),
            (None, Some(k)) => {
                let at = l.at + l.after_keyword();
                self.edit(at..at, &format!("{k} "));
            }
            (None, None) => {}
        }
    }

    /// Give heading `h` the priority `p`, or none.
    pub fn set_priority(&mut self, h: usize, p: Option<Priority>) {
        self.one_step(|e| e.keeping_tags(h, |e| e.write_priority(h, p)));
        self.keep_caret();
    }

    fn write_priority(&mut self, h: usize, p: Option<Priority>) {
        let Some(l) = self.heading_line(h) else {
            return;
        };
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

impl TextEditor {
    /// Run `f` on heading `h`, then take spaces from before its tags or give them back, so the tags end in the column they ended in; one space always stays. A gap with a tab that has to change is written again as spaces.
    pub(crate) fn keeping_tags(&mut self, h: usize, f: impl FnOnce(&mut Self)) {
        let column = self.tags_end(h);
        f(self);
        let (Some(was), Some(now)) = (column, self.tags_end(h)) else {
            return;
        };
        let Some((line, gap)) = self.heading_line(h).and_then(|l| {
            let at = l.at + l.parts.tags?.start;
            let before = &self.text()[l.at..at];
            Some((l.at, l.at + before.trim_end_matches([' ', '\t']).len()..at))
        }) else {
            return;
        };
        let text = self.text();
        if now == was {
            return;
        }
        if text[gap.clone()].contains('\t') {
            let from = org_syntax::width(&text[line..gap.start]);
            let width = now - org_syntax::width(&text[line..gap.end]);
            let spaces = (was.saturating_sub(width)).saturating_sub(from).max(1);
            self.edit(gap, &" ".repeat(spaces));
        } else if now > was {
            let cut = (now - was).min(gap.len().saturating_sub(1));
            self.edit(gap.end - cut..gap.end, "");
        } else if now < was {
            self.edit(gap.end..gap.end, &" ".repeat(was - now));
        }
    }

    /// The column heading `h`'s tags end in.
    fn tags_end(&self, h: usize) -> Option<usize> {
        let l = self.heading_line(h)?;
        let t = l.parts.tags?;
        Some(org_syntax::width(&self.text()[l.at..l.at + t.end]))
    }

    /// The heading the caret is under: its own line, its planning line, or the text below it.
    pub fn heading_at_caret(&self) -> Option<usize> {
        self.heading_of(self.note.block_at_or_before(self.sel.head)?)
    }

    /// Heading `h`'s next or previous state, through none, as Org's `org-todo` with `right` or `left`.
    pub fn cycle_todo(&mut self, h: usize, forward: bool, now: Moment) {
        let Some(l) = self.heading_line(h) else {
            return;
        };
        let current = l
            .parts
            .keyword
            .clone()
            .map(|r| self.text()[l.range(r)].to_owned());
        let next = TodoKeywords::of(self.note.doc()).next(current.as_deref(), forward);
        self.set_todo(h, next.as_deref(), now);
    }

    /// Heading `h`'s priority one higher or lower, as Org's `org-priority-up` and `-down`: none goes to the default, or with `again`, the same key pressed again, to the lowest or highest; past the highest or lowest goes to none. False when Org refuses and nothing changes.
    pub fn shift_priority(&mut self, h: usize, up: bool, again: bool) -> bool {
        let Some(BlockKind::Heading(head)) = self.note.doc().blocks.get(h).map(|b| &b.kind) else {
            return false;
        };
        let range = org_syntax::priorities(self.note.doc());
        let current = head.priority;
        let next = match (current, again, up) {
            (Some(p), _, true) => p.0.checked_sub(1),
            (Some(p), _, false) => p.0.checked_add(1),
            (None, true, true) => Some(range.lowest.0),
            (None, true, false) => Some(range.highest.0),
            (None, false, _) => Some(range.default.0),
        };
        let next = next.map(Priority).filter(|p| range.allow(*p));
        if next.is_none() && current.is_none() {
            return false;
        }
        self.set_priority(h, next);
        true
    }

    /// Where the caret goes to edit heading `h`'s tags: in the last tag, before its closing colon, or at the end of the line when it has none.
    pub fn tags_caret(&self, h: usize) -> Option<usize> {
        let l = self.heading_line(h)?;
        Some(match l.parts.tags {
            Some(t) => l.at + t.end - 1,
            None => l.end,
        })
    }
}
