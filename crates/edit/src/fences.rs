//! Quote, center and special blocks: content between fence blocks.
use crate::{Editor, Pos, Selection, empty_paragraph};
use org_model::{Block, BlockKind, Fence};

impl Editor {
    /// Index of the fence opening the block that contains block `i`.
    pub fn enclosing(&self, i: usize) -> Option<usize> {
        let mut depth = 0usize;
        for j in (0..i).rev() {
            match self.doc.blocks[j].kind {
                BlockKind::End(_) => depth += 1,
                BlockKind::Begin(_) if depth == 0 => return Some(j),
                BlockKind::Begin(_) => depth -= 1,
                _ => {}
            }
        }
        None
    }

    /// Index of the fence closing the one opened at `begin`.
    pub fn matching_end(&self, begin: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (j, block) in self.doc.blocks.iter().enumerate().skip(begin + 1) {
            match block.kind {
                BlockKind::Begin(_) => depth += 1,
                BlockKind::End(_) if depth == 0 => return Some(j),
                BlockKind::End(_) => depth -= 1,
                _ => {}
            }
        }
        None
    }

    /// Wrap block `i` in a quote.
    pub(crate) fn quote(&mut self, i: usize) {
        let trailing = std::mem::take(&mut self.doc.blocks[i].trailing);
        let mut end = Block::new(BlockKind::End(Fence::new("#+end_quote")));
        end.trailing = trailing;
        self.doc.blocks.insert(i + 1, end);
        self.doc
            .blocks
            .insert(i, Block::new(BlockKind::Begin(Fence::new("#+begin_quote"))));
        self.sel = Selection::caret(Pos::new(i + 1, self.sel.head.offset));
    }

    /// Remove the fences around the block containing `i`, keeping content.
    pub(crate) fn unwrap(&mut self, i: usize) -> bool {
        let Some(begin) = self.enclosing(i) else {
            return false;
        };
        let Some(end) = self.matching_end(begin) else {
            return false;
        };
        let end_trailing = self.doc.blocks.remove(end).trailing;
        if let Some(last) = self.doc.blocks.get_mut(end - 1).filter(|_| end - 1 > begin) {
            last.trailing.push_str(&end_trailing);
        }
        self.doc.blocks.remove(begin);
        let head = self.sel.head;
        self.sel = Selection::caret(Pos::new(
            head.block - usize::from(head.block > begin),
            head.offset,
        ));
        true
    }

    /// Enter on an empty last block of a quote: move it below the quote.
    pub(crate) fn leave_fence(&mut self, i: usize) -> bool {
        let is_end = |b: Option<&Block>| matches!(b.map(|b| &b.kind), Some(BlockKind::End(_)));
        let empty = crate::text(&self.doc.blocks[i]).is_some_and(|t| t.text.is_empty());
        if !empty || !is_end(self.doc.blocks.get(i + 1)) || self.enclosing(i).is_none() {
            return false;
        }
        let removed = self.doc.blocks.remove(i);
        if !matches!(self.doc.blocks[i - 1].kind, BlockKind::Begin(_)) {
            self.doc.blocks[i - 1].trailing = removed.trailing;
        }
        let end = i;
        let mut p = empty_paragraph("");
        p.trailing = std::mem::take(&mut self.doc.blocks[end].trailing);
        self.doc.blocks.insert(end + 1, p);
        self.sel = Selection::caret(Pos::new(end + 1, 0));
        true
    }

    /// Drop fences left without a partner by deletions, and empty pairs.
    pub(crate) fn repair_fences(&mut self) {
        let mut open: Vec<usize> = Vec::new();
        let mut drop = vec![false; self.doc.blocks.len()];
        for (j, b) in self.doc.blocks.iter().enumerate() {
            match b.kind {
                BlockKind::Begin(_) => open.push(j),
                BlockKind::End(_) => match open.pop() {
                    Some(o) if o + 1 == j => (drop[o], drop[j]) = (true, true),
                    Some(_) => {}
                    None => drop[j] = true,
                },
                _ => {}
            }
        }
        for o in open {
            drop[o] = true;
        }
        if !drop.contains(&true) {
            return;
        }
        let head = self.sel.head;
        let removed_before = drop[..head.block.min(drop.len())]
            .iter()
            .filter(|d| **d)
            .count();
        let mut kept: Vec<Block> = Vec::with_capacity(self.doc.blocks.len());
        for (b, gone) in std::mem::take(&mut self.doc.blocks).into_iter().zip(drop) {
            if !gone {
                kept.push(b);
            } else if let Some(prev) = kept.last_mut() {
                // Keep the blank lines that followed the removed fence.
                prev.trailing.push_str(&b.trailing);
            }
        }
        self.doc.blocks = kept;
        let block = head.block - removed_before;
        self.sel = Selection::caret(self.clamp(Pos::new(block, head.offset)));
        self.separate(self.sel.head.block);
    }
}
