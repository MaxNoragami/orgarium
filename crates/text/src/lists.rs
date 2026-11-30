//! Lists as `org-list-struct` reads them in a section: where each list starts and ends, and each item's parent. Read once a command, over the section's lines.
use crate::Note;
use org_model::BlockKind;
use std::ops::Range;

/// A line of the section as a list reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// The first line of list item `block`, indented `ind` columns.
    Item { block: usize, ind: usize },
    /// Any other line that is not blank, indented `ind` columns.
    Text { ind: usize },
    /// Two blank lines, which end every list.
    End,
}

/// One list: its items in order, each with its indentation and the index of its parent among them, and the children of each.
#[derive(Clone, Debug, Default)]
pub(crate) struct List {
    pub items: Vec<(usize, usize, Option<usize>)>,
    /// The children of each item, by index, and then the top items.
    kids: Vec<Vec<usize>>,
}

impl List {
    /// The item blocks of `parent`, by index, or the top items with none.
    pub fn children(&self, parent: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        let n = parent.unwrap_or(self.items.len());
        self.kids
            .get(n)
            .into_iter()
            .flatten()
            .map(|&k| self.items[k].0)
    }

    fn push(&mut self, block: usize, ind: usize, parent: Option<usize>) {
        self.items.push((block, ind, parent));
        self.kids.push(Vec::new());
    }

    /// The children of each item, once every item is in.
    fn link(&mut self) {
        let mut tops = Vec::new();
        for (k, (_, _, p)) in self.items.iter().enumerate() {
            match p {
                Some(p) => self.kids[*p].push(k),
                None => tops.push(k),
            }
        }
        self.kids.push(tops);
    }
}

/// The lists of a section, each found once.
pub(crate) struct Lists {
    pub lists: Vec<List>,
    /// For each item block, its list and its index there.
    of: Vec<(usize, usize, usize)>,
}

impl Lists {
    /// The list of item `block`, its number, and the item's index in it.
    pub fn of(&self, block: usize) -> Option<(&List, usize, usize)> {
        let n = self.of.binary_search_by_key(&block, |(b, _, _)| *b).ok()?;
        let (_, l, k) = self.of[n];
        Some((self.lists.get(l)?, l, k))
    }
}

impl Note {
    /// The lists among `blocks`, a section's blocks below its heading.
    pub(crate) fn lists(&self, blocks: Range<usize>) -> Lists {
        let mut all = Lists {
            lists: Vec::new(),
            of: Vec::new(),
        };
        self.read_lists(blocks, &mut all);
        all.of.sort_unstable();
        all
    }

    /// The lists among `blocks` into `all`: those outside any quote, then those each quote holds, as Org reads a quote's lists on their own.
    fn read_lists(&self, blocks: Range<usize>, all: &mut Lists) {
        let rows = self.rows(blocks.clone());
        let Lists { lists, of } = all;
        let first = of.len();
        let mut r = 0;
        while r < rows.len() {
            if let Row::Item { block, .. } = rows[r]
                && of[first..].last().is_none_or(|(b, _, _)| *b < block)
            {
                let (list, last) = list_at(&rows, r);
                for (k, (b, _, _)) in list.items.iter().enumerate() {
                    if of[first..].last().is_none_or(|(o, _, _)| o < b) {
                        of.push((*b, lists.len(), k));
                    }
                }
                lists.push(list);
                r = last.max(r);
            }
            r += 1;
        }
        for inner in self.quotes(blocks) {
            self.read_lists(inner, all);
        }
    }

    /// The blocks each outermost quote, center, or special block among `blocks` holds.
    fn quotes(&self, blocks: Range<usize>) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let (mut depth, mut start) = (0usize, 0);
        for j in blocks {
            match self.doc().blocks[j].kind {
                BlockKind::Begin(_) => {
                    if depth == 0 {
                        start = j + 1;
                    }
                    depth += 1;
                }
                BlockKind::End(_) if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        out.push(start..j);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The section's lines as a list reads them. A block or a drawer counts by its first line only, and what a quote holds is skipped.
    fn rows(&self, blocks: Range<usize>) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut depth = 0usize;
        let mut last_end = None;
        for j in blocks {
            let Some((block, lines)) = self.block(j) else {
                break;
            };
            if let Some(end) = last_end {
                let gap = &self.text()[end..lines.start];
                if gap.matches('\n').count() >= 3 {
                    rows.push(Row::End);
                }
            }
            last_end = Some(lines.end);
            let text = &self.text()[lines.clone()];
            let ind = |line: &str| {
                org_syntax::columns(
                    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()],
                )
            };
            match &block.kind {
                BlockKind::Begin(_) => {
                    if depth == 0 {
                        rows.push(Row::Text { ind: ind(text) });
                    }
                    depth += 1;
                }
                BlockKind::End(_) => depth = depth.saturating_sub(1),
                _ if depth > 0 => {}
                BlockKind::ListItem(_) => {
                    let mut lines = text.split('\n');
                    let first = lines.next().unwrap_or_default();
                    rows.push(Row::Item {
                        block: j,
                        ind: ind(first),
                    });
                    rows.extend(
                        lines
                            .filter(|l| !l.trim().is_empty())
                            .map(|l| Row::Text { ind: ind(l) }),
                    );
                }
                BlockKind::Paragraph(_) => {
                    rows.extend(
                        text.split('\n')
                            .filter(|l| !l.trim().is_empty())
                            .map(|l| Row::Text { ind: ind(l) }),
                    );
                }
                _ => rows.push(Row::Text { ind: ind(text) }),
            }
        }
        rows
    }
}

/// The list holding the item at row `at`, read up and down from it as `org-list-struct` reads it, and the row of its last item.
fn list_at(rows: &[Row], at: usize) -> (List, usize) {
    let Row::Item { ind, .. } = rows[at] else {
        return (List::default(), at);
    };
    let (mut top, mut top_ind, mut text_min) = (at, ind, usize::MAX);
    for r in (0..at).rev() {
        match rows[r] {
            Row::End | Row::Text { ind: 0 } => break,
            Row::Item { ind, .. } => {
                if ind < text_min {
                    (top, top_ind) = (r, ind);
                }
            }
            Row::Text { ind } => text_min = text_min.min(ind),
        }
    }
    let mut last = at;
    for (r, row) in rows.iter().enumerate().skip(at + 1) {
        match *row {
            Row::End => break,
            Row::Text { ind } if ind <= top_ind => break,
            Row::Item { .. } => last = r,
            Row::Text { .. } => {}
        }
    }
    let mut list = List::default();
    let mut open: Vec<usize> = Vec::new();
    for row in &rows[top..=last] {
        let Row::Item { block, ind } = *row else {
            continue;
        };
        while open.last().is_some_and(|&p| list.items[p].1 >= ind) {
            open.pop();
        }
        list.push(block, ind, open.last().copied());
        open.push(list.items.len() - 1);
    }
    list.link();
    (list, last)
}
