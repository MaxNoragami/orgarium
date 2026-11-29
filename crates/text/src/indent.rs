//! Where a block sits among the lists above it: how many list items hold its text, and how far its first line is indented.
use crate::Note;
use org_model::BlockKind;

/// How many list items hold a block's text, the block itself if it is one, and the columns its first line is indented.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Indent {
    pub items: usize,
    pub columns: usize,
}

/// Columns `indent` takes, with tabs to every eighth column.
pub fn columns(indent: &str) -> usize {
    indent
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .fold(0, |w, c| if c == '\t' { (w / 8 + 1) * 8 } else { w + 1 })
}

impl Note {
    /// Where block `i` sits: each list item above it indented less than the block holds it, up to a block that is no item and not indented.
    pub fn indent(&self, i: usize) -> Indent {
        let Some((columns, item)) = self.own_indent(i) else {
            return Indent::default();
        };
        let mut items = usize::from(item);
        let mut need = columns;
        let mut j = i;
        while need > 0 && j > 0 {
            j -= 1;
            match self.own_indent(j) {
                Some((c, true)) if c < need => {
                    items += 1;
                    need = c;
                }
                Some((0, false)) | None => break,
                _ => {}
            }
        }
        Indent { items, columns }
    }

    /// Block `j`'s first-line indent in columns, and whether it is a list item.
    fn own_indent(&self, j: usize) -> Option<(usize, bool)> {
        let (block, lines) = self.block(j)?;
        let item = matches!(block.kind, BlockKind::ListItem(_));
        Some((columns(&self.text()[lines]), item))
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
}
