//! Source at the caret: a heading's prefix (`** TODO [#A] `) and tags
//! open as the literal Org line while the caret is in them, and are read
//! back as Org when the caret leaves the line.
use crate::{Editor, Pos, Selection, rich};
use folio_doc::{Block, BlockKind, Document, Paragraph, Rich};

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
        let mut prefix = "*".repeat(h.level);
        prefix.push(' ');
        if let Some(k) = &h.keyword {
            prefix.push_str(k);
            prefix.push(' ');
        }
        if let Some(p) = h.priority {
            prefix.push_str(&format!("[#{p}] "));
        }
        let mut line = Rich::plain(prefix.clone());
        rich::append(&mut line, h.title.clone());
        if !h.tags.is_empty() {
            let gap = if h.tags_gap.is_empty() {
                " "
            } else {
                h.tags_gap.as_str()
            };
            rich::append(
                &mut line,
                Rich::plain(format!("{gap}:{}:", h.tags.join(":"))),
            );
        }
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

    /// Alt+Q or a click on a tag: the heading over block `i` opens as its
    /// Org line with the caret after its tags, to type more (`new:`) or
    /// change them. With no tags yet, the caret goes to the end of the
    /// title, where ` :tag:` can be typed.
    pub fn edit_tags(&mut self, i: usize) {
        let Some(h) = self.heading_of(i) else {
            return;
        };
        let end = self.len(h);
        self.sel = Selection::caret(Pos::new(h, end));
        if self.heading(h).is_some_and(|x| !x.tags.is_empty()) && self.open_source(h) {
            let end = self.len(h);
            self.sel = Selection::caret(Pos::new(h, end));
        }
    }

    /// Read block `i` back as Org: a source line becomes whatever Org
    /// reads it as (a heading of another level, a paragraph, …).
    pub(crate) fn reread(&mut self, i: usize) {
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
        let line = folio_org::write(&Document {
            blocks,
            final_newline: true,
            ..Document::default()
        });
        let mut parsed = folio_org::parse(&line);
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
    pub(crate) fn left_source(&mut self, to: Pos) {
        if let Some(open) = self.raw
            && open != to.block
        {
            self.reread(open);
        }
        let from = self.sel.head.block;
        if from != to.block && (self.is_keyword_line(from) || self.is_planning_line(from)) {
            self.reread(from);
        }
        if from != to.block {
            self.settle_tags(from);
        }
    }

    /// Tags typed at the end of a heading's title, `Title :a:b:`, become
    /// its tags once the caret leaves the line or Enter is pressed. Until
    /// then they are text, so more can be typed.
    pub(crate) fn settle_tags(&mut self, i: usize) {
        let Some(BlockKind::Heading(h)) = self.doc.blocks.get(i).map(|b| &b.kind) else {
            return;
        };
        if !h.tags.is_empty() {
            return;
        }
        let Some((title, tags)) = split_tags(&h.title.text) else {
            return;
        };
        let keep = title.trim_end().len();
        let gap = title[keep..].to_owned();
        let tags: Vec<String> = tags
            .split(':')
            .filter(|t| !t.is_empty())
            .map(String::from)
            .collect();
        let len = self.len(i);
        crate::rich::delete(self.rich_mut(i), keep..len);
        if let BlockKind::Heading(h) = &mut self.doc.blocks[i].kind {
            h.tags = tags;
            h.tags_gap = gap;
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
        matches!(&self.doc.blocks.get(i).map(|b| &b.kind),
            Some(BlockKind::Paragraph(p)) if p.text.text.starts_with("#+") && p.text.text.contains(':'))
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
