//! Source at the caret: a heading's prefix (`** TODO [#A] `) and tags
//! open as the literal Org line while the caret is in them, and are read
//! back as Org when the caret leaves the line.
use crate::{Editor, Pos, Selection, rich};
use org_model::{Block, BlockKind, Document, Paragraph, Rich};

impl Editor {
    /// The heading line currently shown as Org source, if any.
    pub fn source_line(&self) -> Option<usize> {
        self.raw
    }

    /// Show heading `i` as its Org line, keeping the caret on the same
    /// character. Not an edit: no undo step.
    pub(crate) fn open_source(&mut self, i: usize) -> bool {
        if !matches!(self.doc.blocks[i].kind, BlockKind::Heading(_)) {
            return false;
        }
        if let Some(open) = self.raw.filter(|&r| r != i) {
            self.reread(open);
        }
        let BlockKind::Heading(h) = &self.doc.blocks[i].kind else {
            return false;
        };
        let (prefix, suffix) = heading_ends(h, self.doc.blocks[i].source.as_deref());
        let mut line = Rich::plain(prefix.clone());
        rich::append(&mut line, h.title.clone());
        rich::append(&mut line, Rich::plain(suffix));
        let mut original = self.doc.blocks[i].clone();
        original.trailing.clear();
        self.opened = Some((line.clone(), original));
        let block = &mut self.doc.blocks[i];
        block.kind = BlockKind::Paragraph(Paragraph {
            indent: String::new(),
            text: line,
        });
        block.source = None;
        for p in [&mut self.sel.anchor, &mut self.sel.head] {
            if p.block == i {
                p.offset += prefix.len();
            }
        }
        self.raw = Some(i);
        true
    }

    /// A click on a tag, Alt+Q, or → at the end of a title: the heading's
    /// tags open as the Org text they are, `Title :a:b:`, right where they
    /// were shown; the rest of the heading stays as it is. The caret goes
    /// to the end of tag `n`, or after the last colon to add one. Leaving
    /// the line reads them back.
    pub fn open_tags(&mut self, i: usize, n: Option<usize>) {
        let Some(h) = self.heading_of(i) else {
            return;
        };
        if self.raw.is_some_and(|r| r != h) {
            self.left_source(Pos::new(h, 0));
        }
        let BlockKind::Heading(head) = &mut self.doc.blocks[h].kind else {
            return;
        };
        let tags = std::mem::take(&mut head.tags);
        let gap = if head.tags_gap.is_empty() {
            " ".to_owned()
        } else {
            std::mem::take(&mut head.tags_gap)
        };
        let end = head.title.text.len();
        if tags.is_empty() {
            self.sel = Selection::caret(Pos::new(h, end));
            return;
        }
        let text = format!("{gap}:{}:", tags.join(":"));
        let title = self.rich_mut(h);
        crate::rich::insert(title, end, &text, &[]);
        // The end of tag `n`: past the gap, the colon and the tags before.
        let at = match n {
            Some(n) => {
                let before: usize = tags.iter().take(n + 1).map(|t| t.len() + 1).sum();
                end + gap.len() + before
            }
            None => end + text.len(),
        };
        self.sel = Selection::caret(Pos::new(h, at));
    }

    /// Read block `i` back as Org: a source line becomes whatever Org
    /// reads it as (a heading of another level, a paragraph, …).
    pub(crate) fn reread(&mut self, i: usize) {
        if self.in_code(i) {
            self.reread_code(i);
            return;
        }
        if self.raw == Some(i) && self.raw_block {
            self.reread_raw(i);
            return;
        }
        if self.raw == Some(i) {
            self.raw_block = false;
        }
        let opened = match self.raw == Some(i) {
            true => self.opened.take(),
            false => None,
        };
        if self.raw == Some(i) {
            self.raw = None;
        }
        let Some(block) = self.doc.blocks.get(i) else {
            return;
        };
        let BlockKind::Paragraph(p) = &block.kind else {
            return;
        };
        let before = p.text.text.len();
        if let Some((line, original)) = opened
            && line == p.text
        {
            self.put_back(i, before, original);
            return;
        }
        let mut one = block.clone();
        one.trailing.clear();
        one.forget_source();
        // A planning line reads as one only under its heading.
        let mut blocks = vec![one];
        if self.is_planning_line(i) {
            let mut heading = self.doc.blocks[i - 1].clone();
            heading.trailing.clear();
            blocks.insert(0, heading);
        }
        let context = blocks.len() - 1;
        let line = org_syntax::write(&Document {
            blocks,
            final_newline: true,
            ..Document::default()
        });
        let mut parsed = org_syntax::parse(&line);
        parsed.forget_sources();
        if parsed.blocks.len() != context + 1 {
            return;
        }
        let Some(read) = parsed.blocks.pop() else {
            return;
        };
        if matches!(read.kind, BlockKind::Paragraph(_)) {
            // Still a paragraph; it may now need a blank line to stay one.
            self.separate(i);
            return;
        }
        self.put_back(i, before, read);
    }

    /// Block `i`, open as `before` bytes of Org text, becomes `read`; the caret keeps its word.
    fn put_back(&mut self, i: usize, before: usize, read: Block) {
        let after = crate::text(&read).map_or(0, |t| t.text.len());
        let trailing = std::mem::take(&mut self.doc.blocks[i].trailing);
        self.doc.blocks[i] = Block { trailing, ..read };
        // The prefix and tags left the text: keep the caret on its word.
        let shift = before.saturating_sub(after);
        for p in [&mut self.sel.anchor, &mut self.sel.head] {
            if p.block == i {
                p.offset = p.offset.saturating_sub(shift).min(after);
            }
        }
        self.sel = Selection {
            anchor: self.clamp(self.sel.anchor),
            head: self.clamp(self.sel.head),
        };
        self.separate(i);
    }

    /// The caret moved to `to`: read back a source line it left, and an
    /// Org keyword line (`#+title: …`) typed into a paragraph.
    pub(crate) fn left_source(&mut self, to: Pos) -> Pos {
        let mut to = to;
        let from = self.sel.head.block;
        if let Some(open) = self.raw
            && open != to.block
        {
            if self.in_code(open) {
                // A code block may come apart into several blocks.
                let grew = self.reread_code(open);
                if to.block > open {
                    to.block += grew;
                }
            } else if self.raw_block {
                // So may a block opened as text, or go entirely.
                let grew = self.reread_raw(open);
                if to.block > open {
                    to.block = to.block.saturating_add_signed(grew);
                }
            } else {
                self.reread(open);
            }
        }
        if from != to.block && (self.is_keyword_line(from) || self.is_planning_line(from)) {
            self.reread(from);
        }
        if from != to.block {
            self.settle_tags(from);
            if let Some(j) = self.settle_run(from)
                && to.block > from
            {
                // The caret was headed below the lines that joined.
                to.block -= from - j;
            }
        }
        self.clamp(to)
    }

    /// Tags typed at the end of a heading's title, `Title :a:b:`, become
    /// its tags once the caret leaves the line or Enter is pressed. Until
    /// then they are text, so more can be typed.
    pub(crate) fn settle_tags(&mut self, i: usize) {
        let Some(BlockKind::Heading(h)) = self.doc.blocks.get(i).map(|b| &b.kind) else {
            return;
        };
        let Some((title, tags)) = split_tags(&h.title.text) else {
            return;
        };
        // Typed after tags the heading already has: they join them.
        let had = h.tags.clone();
        let keep = title.trim_end().len();
        let gap = title[keep..].to_owned();
        let mut all = had;
        for t in tags.split(':').filter(|t| !t.is_empty()) {
            if !all.iter().any(|x| x == t) {
                all.push(t.to_owned());
            }
        }
        let tags = all;
        let len = self.len(i);
        crate::rich::delete(self.rich_mut(i), keep..len);
        if let BlockKind::Heading(h) = &mut self.doc.blocks[i].kind {
            if h.tags.is_empty() {
                h.tags_gap = gap;
            }
            h.tags = tags;
        }
        for p in [&mut self.sel.anchor, &mut self.sel.head] {
            if p.block == i {
                p.offset = p.offset.min(keep);
            }
        }
    }

    /// A paragraph under a heading that reads as its planning line:
    /// `DEADLINE: <…>`, `SCHEDULED: <…>`, `CLOSED: […]`.
    pub(crate) fn is_planning_line(&self, i: usize) -> bool {
        let Some(BlockKind::Paragraph(p)) = self.doc.blocks.get(i).map(|b| &b.kind) else {
            return false;
        };
        i > 0
            && matches!(self.doc.blocks[i - 1].kind, BlockKind::Heading(_))
            && self.doc.blocks[i - 1].trailing.is_empty()
            && ["DEADLINE:", "SCHEDULED:", "CLOSED:"]
                .iter()
                .any(|k| p.text.text.trim_start().starts_with(k))
    }

    /// A paragraph that reads as an Org `#+KEY:` line.
    pub(crate) fn is_keyword_line(&self, i: usize) -> bool {
        let Some(BlockKind::Paragraph(p)) = self.doc.blocks.get(i).map(|b| &b.kind) else {
            return false;
        };
        let t = &p.text.text;
        let lower = t.to_ascii_lowercase();
        // Block lines open or close elements; they are not settings.
        t.starts_with("#+")
            && t.contains(':')
            && !lower.starts_with("#+begin")
            && !lower.starts_with("#+end")
    }
}

/// A title ending in Org tags, `Title :a:b:`: the title with its gap, and
/// the tags between the outer colons.
fn split_tags(text: &str) -> Option<(&str, &str)> {
    let body = text.strip_suffix(':')?;
    let start = body.rfind(char::is_whitespace)? + 1;
    let tags = body[start..].strip_prefix(':')?;
    let ok = |c: char| c.is_alphanumeric() || "_@#%:".contains(c);
    (!tags.is_empty() && tags.chars().all(ok) && !tags.contains("::"))
        .then_some((&text[..start], tags))
}

/// The Org text before and after heading `h`'s title: as written in `source`, or else in Org's layout.
fn heading_ends(h: &org_model::Heading, source: Option<&str>) -> (String, String) {
    if let Some(line) = source.map(|s| s.trim_end_matches('\n')) {
        let parts = org_syntax::heading_parts(line, h.level, |w| h.keyword.as_deref() == Some(w));
        return (
            line[..parts.title.start].to_owned(),
            line[parts.title.end..].to_owned(),
        );
    }
    let mut prefix = format!("{} ", "*".repeat(h.level));
    if let Some(k) = &h.keyword {
        prefix.push_str(&format!("{k} "));
    }
    if let Some(p) = h.priority {
        prefix.push_str(&format!("[#{p}] "));
    }
    let suffix = match h.tags.is_empty() {
        true => String::new(),
        false => {
            let gap = if h.tags_gap.is_empty() {
                " "
            } else {
                h.tags_gap.as_str()
            };
            format!("{gap}:{}:", h.tags.join(":"))
        }
    };
    (prefix, suffix)
}
