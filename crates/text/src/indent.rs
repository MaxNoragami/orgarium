//! Where each block sits among the lists above it: how many list items hold its text, and how far its first line is indented. Kept with the note, read forward with a stack, and read again after an edit only between the list breaks around it.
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

    /// Whether block `j` ends every list above it: no item, not indented.
    pub(crate) fn breaks_lists(&self, j: usize) -> bool {
        self.own_indent(j) == (0, false)
    }

    /// Read the indents of the blocks in `changed` again, and of those after them up to the next list break; the stack starts empty at the last list break before them.
    pub(crate) fn read_indents(&mut self, changed: Range<usize>) {
        let n = self.doc().blocks.len();
        self.indents.resize(n, Indent::default());
        let from = (0..changed.start.min(n))
            .rev()
            .find(|&j| self.breaks_lists(j))
            .unwrap_or(0);
        let mut open: Vec<usize> = Vec::new();
        for j in from..n {
            let (columns, item) = self.own_indent(j);
            if j >= changed.end && !item && columns == 0 {
                break;
            }
            while open.last().is_some_and(|&c| c >= columns) {
                open.pop();
            }
            if !item && columns == 0 {
                open.clear();
            }
            self.indents[j] = Indent {
                items: open.len() + usize::from(item),
                columns,
            };
            if item {
                open.push(columns);
            }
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
