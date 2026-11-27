//! Heading metadata: TODO state, priority, tags, planning.
use crate::{Editor, Group};
use chrono::NaiveDateTime;
use org_model::{
    Block, BlockKind, Heading, Moment, Planning, PlanningItem, PlanningKind, Timestamp, When,
};
use org_syntax::TodoKeywords;

/// Order Org writes planning keywords in.
fn rank(kind: PlanningKind) -> u8 {
    match kind {
        PlanningKind::Closed => 0,
        PlanningKind::Deadline => 1,
        PlanningKind::Scheduled => 2,
    }
}

impl Editor {
    /// The heading block `i` belongs to: itself, or the nearest above.
    pub fn heading_of(&self, i: usize) -> Option<usize> {
        (0..=i.min(self.doc.blocks.len().saturating_sub(1)))
            .rev()
            .find(|&j| matches!(self.doc.blocks[j].kind, BlockKind::Heading(_)))
    }

    fn heading_mut(&mut self, h: usize) -> &mut Heading {
        let block = &mut self.doc.blocks[h];
        block.source = None;
        match &mut block.kind {
            BlockKind::Heading(heading) => heading,
            _ => unreachable!("caller checked block {h} is a heading"),
        }
    }

    pub fn heading(&self, h: usize) -> Option<&Heading> {
        match &self.doc.blocks.get(h)?.kind {
            BlockKind::Heading(heading) => Some(heading),
            _ => None,
        }
    }

    /// Move the heading's TODO state along the file's sequence. Becoming
    /// done records `CLOSED:` with `now`; leaving done removes it.
    pub fn cycle_todo(&mut self, i: usize, forward: bool, now: NaiveDateTime) {
        let Some(h) = self.heading_of(i) else {
            return;
        };
        let keywords = TodoKeywords::of(&self.doc);
        let current = self.heading(h).and_then(|x| x.keyword.clone());
        let next = keywords.next(current.as_deref(), forward);
        self.set_todo(i, next, now);
    }

    /// Give the heading over block `i` the state `keyword`, or none.
    /// Becoming done records CLOSED; leaving done removes it.
    pub fn set_todo(&mut self, i: usize, keyword: Option<String>, now: NaiveDateTime) {
        let Some(h) = self.heading_of(i) else {
            return;
        };
        let keywords = TodoKeywords::of(&self.doc);
        let current = self.heading(h).and_then(|x| x.keyword.clone());
        if current == keyword {
            return;
        }
        let was_done = current.as_deref().is_some_and(|k| keywords.is_done(k));
        let now_done = keyword.as_deref().is_some_and(|k| keywords.is_done(k));
        self.begin(Group::Other);
        self.heading_mut(h).keyword = keyword;
        if now_done && !was_done {
            let stamp = Timestamp {
                active: false,
                when: When::At(Moment {
                    date: now.date(),
                    time: Some(now.time()),
                    until: None,
                }),
                repeater: None,
                warning: None,
            };
            self.set_planning_raw(h, PlanningKind::Closed, Some(stamp));
        } else if was_done && !now_done {
            self.set_planning_raw(h, PlanningKind::Closed, None);
        }
        self.end(Group::Other);
    }

    /// The priorities this file uses, highest first: A to C unless
    /// `#+PRIORITIES` says otherwise.
    pub fn priorities(&self) -> Vec<char> {
        ('A'..=self.lowest_priority()).collect()
    }

    /// Give the heading over block `i` the priority `p`, or none.
    pub fn set_priority(&mut self, i: usize, p: Option<char>) {
        let Some(h) = self.heading_of(i) else {
            return;
        };
        if self.heading(h).and_then(|x| x.priority) == p {
            return;
        }
        self.begin(Group::Other);
        self.heading_mut(h).priority = p;
        self.end(Group::Other);
    }

    /// Lowest priority: `#+PRIORITIES: A C B` if present, else C.
    pub fn lowest_priority(&self) -> char {
        self.doc
            .blocks
            .iter()
            .find_map(|b| match &b.kind {
                BlockKind::Keyword(k) if k.key.eq_ignore_ascii_case("priorities") => {
                    k.value.text.split_whitespace().nth(1)?.chars().next()
                }
                _ => None,
            })
            .unwrap_or('C')
    }

    /// None → A → … → lowest → none (or backwards).
    pub fn cycle_priority(&mut self, i: usize, forward: bool) {
        let Some(h) = self.heading_of(i) else {
            return;
        };
        let lowest = self.lowest_priority();
        let current = self.heading(h).and_then(|x| x.priority);
        let next = match (current, forward) {
            (None, true) => Some('A'),
            (None, false) => Some(lowest),
            (Some(c), true) if c >= lowest => None,
            (Some(c), false) if c <= 'A' => None,
            (Some(c), true) => char::from_u32(c as u32 + 1),
            (Some(c), false) => char::from_u32(c as u32 - 1),
        };
        self.begin(Group::Other);
        self.heading_mut(h).priority = next;
        self.end(Group::Other);
    }

    pub fn set_tags(&mut self, i: usize, tags: Vec<String>) {
        let Some(h) = self.heading_of(i) else {
            return;
        };
        let tags: Vec<String> = tags
            .into_iter()
            .map(|t| t.trim().trim_matches(':').to_owned())
            .filter(|t| {
                !t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || "_@#%".contains(c))
            })
            .collect();
        self.begin(Group::Other);
        let heading = self.heading_mut(h);
        if heading.tags.is_empty() && !tags.is_empty() && heading.tags_gap.is_empty() {
            heading.tags_gap = " ".into();
        }
        heading.tags = tags;
        self.end(Group::Other);
    }

    /// Set or clear a SCHEDULED, DEADLINE or CLOSED stamp of a heading.
    pub fn set_planning(&mut self, i: usize, kind: PlanningKind, stamp: Option<Timestamp>) {
        let Some(h) = self.heading_of(i) else {
            return;
        };
        self.begin(Group::Other);
        self.set_planning_raw(h, kind, stamp);
        self.end(Group::Other);
    }

    pub fn planning(&self, h: usize) -> Option<&Planning> {
        match &self.doc.blocks.get(h + 1)?.kind {
            BlockKind::Planning(p) => Some(p),
            _ => None,
        }
    }

    fn set_planning_raw(&mut self, h: usize, kind: PlanningKind, stamp: Option<Timestamp>) {
        let has_line = self.planning(h).is_some();
        if !has_line {
            let Some(stamp) = stamp else {
                return;
            };
            let mut line = Block::new(BlockKind::Planning(Planning {
                indent: String::new(),
                items: vec![PlanningItem {
                    kind,
                    stamp,
                    source: None,
                }],
                tail: String::new(),
            }));
            line.trailing = std::mem::take(&mut self.doc.blocks[h].trailing);
            self.doc.blocks.insert(h + 1, line);
            self.shift_selection_from(h + 1, 1);
            return;
        }
        let block = &mut self.doc.blocks[h + 1];
        block.source = None;
        let BlockKind::Planning(p) = &mut block.kind else {
            return;
        };
        match (p.items.iter().position(|it| it.kind == kind), stamp) {
            (Some(at), Some(stamp)) => {
                p.items[at] = PlanningItem {
                    kind,
                    stamp,
                    source: None,
                }
            }
            (Some(at), None) => {
                p.items.remove(at);
            }
            (None, Some(stamp)) => {
                let at = p
                    .items
                    .iter()
                    .position(|it| rank(it.kind) > rank(kind))
                    .unwrap_or(p.items.len());
                p.items.insert(
                    at,
                    PlanningItem {
                        kind,
                        stamp,
                        source: None,
                    },
                );
            }
            (None, None) => {}
        }
        if p.items.is_empty() {
            let line = self.doc.blocks.remove(h + 1);
            self.doc.blocks[h].trailing = line.trailing;
            self.shift_selection_from(h + 1, -1);
        }
    }

    /// Keep the selection on the same text after inserting or removing
    /// `delta` blocks at index `at`.
    fn shift_selection_from(&mut self, at: usize, delta: isize) {
        for p in [&mut self.sel.anchor, &mut self.sel.head] {
            if p.block >= at {
                p.block = (p.block as isize + delta).max(0) as usize;
            }
        }
    }
}

impl Editor {
    /// Index of the atom at model offset `at` of block `i`.
    fn atom_index(&self, i: usize, at: usize) -> Option<usize> {
        let r = crate::text(self.doc.blocks.get(i)?)?;
        r.atom_offsets().position(|o| o == at)
    }

    /// Replace the timestamp atom at `at` in block `i`.
    pub fn set_timestamp(&mut self, i: usize, at: usize, stamp: Timestamp) {
        let Some(n) = self.atom_index(i, at) else {
            return;
        };
        self.begin(Group::Other);
        self.rich_mut(i).atoms[n] = org_model::Atom {
            kind: org_model::AtomKind::Timestamp(stamp),
            source: None,
        };
        self.end(Group::Other);
    }

    /// Remove the atom at `at` in block `i`.
    pub fn remove_atom(&mut self, i: usize, at: usize) {
        if self.atom_index(i, at).is_none() {
            return;
        }
        self.begin(Group::Other);
        crate::rich::delete(self.rich_mut(i), at..at + org_model::ATOM.len_utf8());
        self.sel = crate::Selection::caret(crate::Pos::new(i, at));
        self.end(Group::Other);
    }

    /// Insert a timestamp at the caret; returns where it went.
    pub fn insert_timestamp(&mut self, stamp: Timestamp) -> crate::Pos {
        self.begin(Group::Other);
        self.delete_selection();
        let p = self.sel.head;
        let atom = org_model::Atom {
            kind: org_model::AtomKind::Timestamp(stamp),
            source: None,
        };
        crate::rich::insert_atom(self.rich_mut(p.block), p.offset, atom);
        self.sel = crate::Selection::caret(crate::Pos::new(
            p.block,
            p.offset + org_model::ATOM.len_utf8(),
        ));
        self.end(Group::Other);
        p
    }
}
