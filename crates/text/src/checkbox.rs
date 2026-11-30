//! A checkbox toggled as `org-toggle-checkbox` toggles it: the boxes of parent items follow their children, and the statistics cookies of the section count again, in one undo step.
use crate::edit::TextEditor;
use org_model::{AtomKind, BlockKind, ListItem};
use org_syntax::spans::{SpanKind, spans};
use std::ops::Range;

impl TextEditor {
    /// Tick or untick the checkbox of the list item the caret is in; false when it has none.
    pub fn toggle_checkbox_at_caret(&mut self) -> bool {
        let Some(i) = self.note.block_at(self.sel.head) else {
            return false;
        };
        let has_box = self.item(i).is_some_and(|it| it.checkbox.is_some());
        if has_box {
            self.toggle_checkbox(i);
        }
        has_box
    }

    /// Tick or untick the checkbox of list item `i`: a ticked box goes empty, any other is ticked. Then each parent's box shows its children's, and the cookies count again.
    pub fn toggle_checkbox(&mut self, i: usize) {
        let Some(c) = self.item(i).and_then(ListItem::checkbox) else {
            return;
        };
        self.one_step(|e| {
            e.set_box(i, if c == 'X' { ' ' } else { 'X' });
            e.fix_parent_boxes(i);
            e.count_cookies(i);
        });
        self.keep_caret();
    }

    fn item(&self, i: usize) -> Option<&ListItem> {
        match &self.note.doc().blocks.get(i)?.kind {
            BlockKind::ListItem(item) => Some(item),
            _ => None,
        }
    }

    /// Give item `i`'s checkbox the mark `mark`, changing only that character.
    fn set_box(&mut self, i: usize, mark: char) {
        let Some((Some(box_at), Some(c))) = self.item(i).map(|it| (it.checkbox, it.checkbox()))
        else {
            return;
        };
        if c != mark {
            let (_, lines) = self.note.block(i).expect("item");
            let at = lines.start + self.item(i).expect("item").indent.len() + box_at + 1;
            self.edit(at..at + c.len_utf8(), &mark.to_string());
        }
    }

    /// The blocks of the list that holds block `i`: from the block after the last list break before it to the next list break.
    fn list_of(&self, i: usize) -> Range<usize> {
        let n = self.note.doc().blocks.len();
        let start = (0..=i)
            .rev()
            .find(|&j| self.note.breaks_lists(j))
            .map_or(0, |j| j + 1);
        let end = (i + 1..n).find(|&j| self.note.breaks_lists(j)).unwrap_or(n);
        start..end
    }

    /// Each item of `list` with its parent item, if any.
    fn parents(&self, list: Range<usize>) -> Vec<(usize, Option<usize>)> {
        let mut open: Vec<usize> = Vec::new();
        let mut out = Vec::new();
        for j in list.filter(|&j| self.item(j).is_some()) {
            let columns = self.note.indent(j).columns;
            while open
                .last()
                .is_some_and(|&p| self.note.indent(p).columns >= columns)
            {
                open.pop();
            }
            out.push((j, open.last().copied()));
            open.push(j);
        }
        out
    }

    /// The boxes of `p`'s children that have one.
    fn child_boxes(&self, tree: &[(usize, Option<usize>)], p: Option<usize>) -> Vec<char> {
        tree.iter()
            .filter(|(_, parent)| *parent == p)
            .filter_map(|(j, _)| self.item(*j).and_then(ListItem::checkbox))
            .collect()
    }

    /// Every item with a box and boxed children in item `i`'s list gets the box its children give, deepest first, as `org-list-struct-fix-box` does.
    fn fix_parent_boxes(&mut self, i: usize) {
        let tree = self.parents(self.list_of(i));
        let mut parents: Vec<usize> = tree.iter().filter_map(|(_, p)| *p).collect();
        parents.dedup();
        parents.retain(|&p| self.item(p).is_some_and(|it| it.checkbox.is_some()));
        parents.sort_by_key(|&p| std::cmp::Reverse(self.note.indent(p).columns));
        parents.dedup();
        for p in parents {
            let boxes = self.child_boxes(&tree, Some(p));
            let (on, off) = (boxes.contains(&'X'), boxes.contains(&' '));
            let mark = match () {
                _ if (on && off) || boxes.contains(&'-') => '-',
                _ if on => 'X',
                _ if off => ' ',
                _ => continue,
            };
            self.set_box(p, mark);
        }
    }

    /// Checked and all boxes: under item `p`, its children's; with none, those of the top items of every list in `section`.
    fn count(&self, p: Option<usize>, section: &Range<usize>) -> (usize, usize) {
        let lists = match p {
            Some(p) => vec![self.parents(self.list_of(p))],
            None => {
                let mut ranges: Vec<Range<usize>> = Vec::new();
                for j in section.clone().filter(|&j| self.item(j).is_some()) {
                    let l = self.list_of(j);
                    let l = l.start.max(section.start)..l.end.min(section.end);
                    if !ranges.contains(&l) {
                        ranges.push(l);
                    }
                }
                ranges.into_iter().map(|l| self.parents(l)).collect()
            }
        };
        let boxes: Vec<char> = lists.iter().flat_map(|t| self.child_boxes(t, p)).collect();
        (boxes.iter().filter(|c| **c == 'X').count(), boxes.len())
    }

    /// Every statistics cookie in the section around block `i` counts the boxes it stands for again, as `org-update-checkbox-count` does.
    fn count_cookies(&mut self, i: usize) {
        let n = self.note.doc().blocks.len();
        let start = self.heading_of(i).unwrap_or(0);
        let end = (i + 1..n)
            .find(|&j| matches!(self.note.doc().blocks[j].kind, BlockKind::Heading(_)))
            .unwrap_or(n);
        let section = start..end;
        for j in section.clone().rev() {
            for (r, percent) in self.cookies(j).into_iter().rev() {
                let p = self.item(j).map(|_| j);
                let (on, all) = self.count(p, &section);
                let text = match percent {
                    true => format!("[{}%]", 100 * on / all.max(1)),
                    false => format!("[{on}/{all}]"),
                };
                let heading = matches!(self.note.doc().blocks[j].kind, BlockKind::Heading(_));
                match heading {
                    true => self.keeping_tags(j, |e| e.edit(r, &text)),
                    false => self.edit(r, &text),
                }
            }
        }
    }

    /// Where block `j`'s statistics cookies are, and whether each is a percentage: in a heading's title, a paragraph, or a list item's text.
    fn cookies(&self, j: usize) -> Vec<(Range<usize>, bool)> {
        let Some((block, lines)) = self.note.block(j) else {
            return Vec::new();
        };
        let within = match &block.kind {
            BlockKind::Heading(_) => match self.heading_line(j) {
                Some(l) => l.at + l.parts.title.start..l.at + l.parts.title.end,
                None => return Vec::new(),
            },
            BlockKind::ListItem(it) => lines.start + it.indent.len() + it.marker.len()..lines.end,
            BlockKind::Paragraph(_) => lines,
            _ => return Vec::new(),
        };
        let text = &self.text()[within.clone()];
        spans(text)
            .into_iter()
            .filter_map(|s| match s.kind {
                SpanKind::Atom(AtomKind::Cookie(c)) => Some((
                    within.start + s.range.start..within.start + s.range.end,
                    c.ends_with('%'),
                )),
                _ => None,
            })
            .collect()
    }
}
