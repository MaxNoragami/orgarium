//! Where each block sits among the lists above it: how many list items hold its text, as the lists of `lists.rs` say, and how far its first line is indented. Kept with the note, and read again after an edit only between the places around it where every list ends.
use crate::Note;
use org_model::BlockKind;
use std::ops::Range;

/// How many list items hold a block's text, the block itself if it is one, and the columns its first line is indented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Indent {
    pub items: usize,
    pub columns: usize,
}

impl Note {
    /// Where block `i` sits among the lists above it.
    pub(crate) fn indent(&self, i: usize) -> Indent {
        self.indents.get(i).copied().unwrap_or_default()
    }

    /// Block `j`'s first-line indent in columns, and whether it is a list item.
    fn own_indent(&self, j: usize) -> (usize, bool) {
        let (block, lines) = self.block(j).expect("a block");
        let line = &self.text()[lines];
        let ws = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
        let item = matches!(block.kind, BlockKind::ListItem(_));
        (org_syntax::columns(ws), item)
    }

    /// Whether every list ends at block `j`, with `depth` quotes open above it: a block outside any quote that is no item and not indented, or that two blank lines part from the block above, unless `gap_known` says those lines may have changed.
    fn ends_every_list(&self, j: usize, depth: usize, gap_known: bool) -> bool {
        if depth > 0 {
            return false;
        }
        let (block, _) = self.block(j).expect("a block");
        let flat = self.own_indent(j) == (0, false) && !matches!(block.kind, BlockKind::End(_));
        let gap = || {
            let (lines, above) = (&self.lines[j], &self.lines[j - 1]);
            crate::lists::ends_lists(&self.text()[above.end..lines.start])
        };
        flat || (j > 0 && gap_known && gap())
    }

    /// The blocks to read again after `changed` was read: from the last block at or above it where every list ends to the first such block below it.
    fn list_span(&self, changed: Range<usize>) -> Range<usize> {
        let n = self.doc().blocks.len();
        let (start, end) = (changed.start.min(n), changed.end.min(n));
        let blocks = &self.doc().blocks;
        let heading = (0..start)
            .rev()
            .find(|&k| matches!(blocks[k].kind, BlockKind::Heading(_)));
        let first = heading.unwrap_or(0);
        let (mut from, mut depth) = (first, 0usize);
        for (j, block) in blocks.iter().enumerate().skip(first) {
            if j <= start && self.ends_every_list(j, depth, true) {
                from = j;
            }
            if j >= end && self.ends_every_list(j, depth, j > end) {
                return from..j + 1;
            }
            match block.kind {
                BlockKind::Begin(_) => depth += 1,
                BlockKind::End(_) => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        from..n
    }

    /// Read the indents of the blocks in `changed` again, with those around them up to where every list ends: how many items hold each, from [`Self::holders`], and its own indent. A block outside `changed` whose indent changes is no longer the same block, as [`Self::same_ids`] counts it, and gets a new id.
    pub(crate) fn read_indents(&mut self, changed: Range<usize>) {
        self.indents
            .resize(self.doc().blocks.len(), Indent::default());
        let span = self.list_span(changed.clone());
        let held = self.holders(span.clone());
        for (j, items) in span.zip(held) {
            let columns = self.own_indent(j).0;
            let indent = Indent { items, columns };
            if self.indents[j] != indent && !changed.contains(&j) {
                self.ids[j] = crate::next_id();
            }
            self.indents[j] = indent;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indents(text: &str) -> Vec<(usize, usize)> {
        let note = Note::new(text);
        (0..note.doc().blocks.len())
            .map(|i| note.indent(i))
            .map(|n| (n.items, n.columns))
            .collect()
    }

    #[test]
    fn items_count_the_items_that_hold_them_however_they_are_indented() {
        assert_eq!(
            indents("- a\n  - b\n\t- c\n\n    text under b\n- d\n\nPara\n"),
            [(1, 0), (2, 2), (3, 8), (2, 4), (1, 0), (0, 0)]
        );
        assert_eq!(indents("* H\n  - item\n"), [(0, 0), (1, 2)]);
        assert_eq!(indents("   indented, no list\n"), [(0, 3)]);
    }

    /// Lists end as `org-list-struct` ends them: at two blank lines, and at text no deeper than the list's first item.
    #[test]
    fn items_hold_text_only_until_their_list_ends() {
        assert_eq!(indents("- a\n\n\n  text\n"), [(1, 0), (0, 2)]);
        assert_eq!(indents("- a\n\n  text\n"), [(1, 0), (1, 2)]);
        assert_eq!(
            indents("  - a\n  text\n    - b\n"),
            [(1, 2), (0, 2), (1, 4)]
        );
        assert_eq!(
            indents("- a\n  - b\n\n   t\n\n  u\n"),
            [(1, 0), (2, 2), (2, 3), (1, 2)]
        );
        assert_eq!(
            indents("- a\n  - b\n\n t\n\n   u\n"),
            [(1, 0), (2, 2), (1, 1), (1, 3)]
        );
        assert_eq!(
            indents("- a\n  #+begin_quote\n  - q\n  t\n  #+end_quote\n  more\n"),
            [(1, 0), (1, 2), (2, 2), (1, 2), (1, 2), (1, 2)]
        );
    }

    /// Blank lines added above an item's text end its list there, and the text after it too leaves the list.
    #[test]
    fn a_second_blank_line_ends_the_list_for_everything_below() {
        let mut note = Note::new("- a\n\n  t1\n\n  t2\n- b\n");
        note.replace(4..4, "\n");
        let mine: Vec<_> = (0..note.doc().blocks.len())
            .map(|i| note.indent(i))
            .collect();
        let fresh = Note::new(note.text());
        let theirs: Vec<_> = (0..fresh.doc().blocks.len())
            .map(|i| fresh.indent(i))
            .collect();
        assert_eq!(mine, theirs);
        assert_eq!(
            theirs.iter().map(|i| i.items).collect::<Vec<_>>(),
            [1, 0, 0, 1]
        );
    }

    #[test]
    fn an_edit_reads_indents_as_a_fresh_note_does() {
        let mut note = Note::new("- a\n  - b\n  - c\n\nPara\n- d\n  - e\n");
        let fresh = |n: &Note| indents(n.text());
        let mine = |n: &Note| -> Vec<(usize, usize)> {
            (0..n.doc().blocks.len())
                .map(|i| (n.indent(i).items, n.indent(i).columns))
                .collect()
        };
        for (at, with) in [(0, "x"), (0, "  "), (4, "- z\n"), (13, ""), (20, "  ")] {
            let at = at.min(note.text().len());
            note.replace(at..at, with);
            assert_eq!(mine(&note), fresh(&note), "after {with:?} at {at}");
        }
    }
}
