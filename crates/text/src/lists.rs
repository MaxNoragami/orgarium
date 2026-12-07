//! Lists as `org-list-struct` reads them in a section: where each list starts and ends, and each item's parent. Read once a command, over the section's lines.
use crate::Note;
use org_model::BlockKind;
use std::ops::Range;

/// A line of the section as a list reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// The first line of list item `block`, indented `ind` columns.
    Item { block: usize, ind: usize },
    /// Any other line of `block` that is not blank, indented `ind` columns.
    Text { block: usize, ind: usize },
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

    /// Every descendant item block under item `parent`, excluding `parent` itself.
    pub fn descendants(&self, parent: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![parent];
        while let Some(p) = stack.pop() {
            if let Some(kids) = self.kids.get(p) {
                for &k in kids {
                    out.push(self.items[k].0);
                    stack.push(k);
                }
            }
        }
        out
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

/// Direct lists of one container (excluding nested quotes) and the innermost list item holding each direct block.
pub(crate) struct DirectLists {
    pub lists: Vec<List>,
    /// For each block `j` in the container (`j - start`), its holding `(list_idx, item_idx)`.
    pub holder: Vec<Option<(usize, usize)>>,
}

impl Note {
    /// Direct lists among `blocks` (without recursing into quotes) and the innermost `(list_idx, item_idx)` holding each block.
    pub(crate) fn direct_lists(&self, blocks: Range<usize>) -> DirectLists {
        let mut lists = Vec::new();
        let mut holder = vec![None; blocks.len()];
        let rows = self.rows(blocks.clone());
        let (mut r, mut done) = (0, None);
        while r < rows.len() {
            if !matches!(rows[r], Row::Item { .. }) {
                r += 1;
                continue;
            }
            let (list, last) = list_at(&rows, r);
            let first = list.items.first().map(|i| i.0);
            let starts =
                |q: &usize| matches!(rows[*q], Row::Item { block, .. } if Some(block) == first);
            let top = (0..=r).rev().find(starts).unwrap_or(r);
            let list_idx = lists.len();
            let (held_items, end) = held(&rows, top, &list);
            for (b, _, owner) in held_items {
                if done.is_none_or(|d| b > d) {
                    holder[b - blocks.start] = owner.map(|k| (list_idx, k));
                    done = Some(b);
                }
            }
            lists.push(list);
            r = end.max(last + 1).max(r + 1);
        }
        DirectLists { lists, holder }
    }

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

    /// How many list items hold each of `blocks`, with lists read as [`Self::lists`] reads them: a quote's lists on their own, under the items that hold the quote.
    pub(crate) fn holders(&self, blocks: Range<usize>) -> Vec<usize> {
        let mut out = vec![0; blocks.len()];
        self.hold(blocks.clone(), 0, blocks.start, &mut out);
        out
    }

    /// The holders of `blocks` into `out`, which starts at block `base`, each under `outer` items more.
    fn hold(&self, blocks: Range<usize>, outer: usize, base: usize, out: &mut [usize]) {
        out[blocks.start - base..blocks.end - base].fill(outer);
        let rows = self.rows(blocks.clone());
        let (mut r, mut done) = (0, None);
        while r < rows.len() {
            if !matches!(rows[r], Row::Item { .. }) {
                r += 1;
                continue;
            }
            let (list, _) = list_at(&rows, r);
            let first = list.items.first().map(|i| i.0);
            let starts =
                |q: &usize| matches!(rows[*q], Row::Item { block, .. } if Some(block) == first);
            let top = (0..=r).rev().find(starts).unwrap_or(r);
            let (held, end) = held(&rows, top, &list);
            for (b, n, _) in held {
                if done.is_none_or(|d| b > d) {
                    out[b - base] = outer + n;
                    done = Some(b);
                }
            }
            r = end.max(r + 1);
        }
        for inner in self.quotes(blocks.clone()) {
            let around = out[inner.start - 1 - base];
            if inner.end < blocks.end {
                out[inner.end - base] = around;
            }
            self.hold(inner, around, base, out);
        }
    }

    /// The blocks each outermost quote, center, or special block among `blocks` holds.
    pub(crate) fn quotes(&self, blocks: Range<usize>) -> Vec<Range<usize>> {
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
            if last_end.is_some_and(|end| ends_lists(&self.text()[end..lines.start])) {
                rows.push(Row::End);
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
                        rows.push(Row::Text {
                            block: j,
                            ind: ind(text),
                        });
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
                    rows.extend(lines.filter(|l| !l.trim().is_empty()).map(|l| Row::Text {
                        block: j,
                        ind: ind(l),
                    }));
                }
                BlockKind::Paragraph(_) => {
                    rows.extend(text.split('\n').filter(|l| !l.trim().is_empty()).map(|l| {
                        Row::Text {
                            block: j,
                            ind: ind(l),
                        }
                    }));
                }
                _ => rows.push(Row::Text {
                    block: j,
                    ind: ind(text),
                }),
            }
        }
        rows
    }
}

/// What the lists read from a block: its kind as they tell kinds apart, the indentation of each line they count, and whether the blank lines after it end every list. Where the blocks an edit read again have the shapes of those they replace, every block sits among the lists as it did.
pub(crate) fn shape(b: &org_model::Block) -> (u8, Vec<usize>, bool) {
    let ind = |line: &str| {
        org_syntax::columns(&line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
    };
    let lines = b.source.strip_suffix('\n').unwrap_or(&b.source);
    let (kind, every) = match b.kind {
        BlockKind::Begin(_) => (1, false),
        BlockKind::End(_) => (2, false),
        BlockKind::ListItem(_) => (3, true),
        BlockKind::Paragraph(_) => (4, true),
        _ => (0, false),
    };
    let first = lines.split('\n').next().unwrap_or_default();
    let inds = match every {
        true => (lines.split('\n'))
            .enumerate()
            .filter(|(n, l)| *n == 0 || !l.trim().is_empty())
            .map(|(_, l)| ind(l))
            .collect(),
        false => vec![ind(first)],
    };
    (kind, inds, ends_lists(&format!("\n{}", b.trailing)))
}

/// Whether the blank lines between two blocks end every list: two or more.
pub(crate) fn ends_lists(gap: &str) -> bool {
    gap.matches('\n').count() >= 3
}

/// For the rows from `top`, the first item of `list`, how many of its items hold each block and its innermost holding item, until the list ends; and the row where it ends. An item counts itself and its parents. Other text counts the items it is indented under, each item ending at the first line no deeper than it.
fn held(rows: &[Row], top: usize, list: &List) -> (Vec<(usize, usize, Option<usize>)>, usize) {
    let top_ind = list.items.first().map_or(0, |i| i.1);
    let chain = |k: usize| {
        let mut out = vec![k];
        while let Some(p) = out.last().and_then(|&c| list.items[c].2) {
            out.push(p);
        }
        out
    };
    let (mut out, mut open, mut next) = (Vec::new(), Vec::new(), 0);
    let mut r = top;
    while r < rows.len() {
        match rows[r] {
            Row::End => break,
            Row::Text { ind, .. } if ind <= top_ind => break,
            Row::Item { block, .. } => {
                if list.items.get(next).map(|i| i.0) != Some(block) {
                    break;
                }
                open = chain(next);
                open.reverse();
                out.push((block, open.len(), Some(next)));
                next += 1;
            }
            Row::Text { block, ind } => {
                while open.last().is_some_and(|&p| list.items[p].1 >= ind) {
                    open.pop();
                }
                if out.last().is_none_or(|(b, _, _)| *b != block) {
                    out.push((block, open.len(), open.last().copied()));
                }
            }
        }
        r += 1;
    }
    (out, r)
}

/// The list holding the item at row `at`, read up and down from it as `org-list-struct` reads it, and the row of its last item.
fn list_at(rows: &[Row], at: usize) -> (List, usize) {
    let Row::Item { ind, .. } = rows[at] else {
        return (List::default(), at);
    };
    let (mut top, mut top_ind, mut text_min) = (at, ind, usize::MAX);
    for r in (0..at).rev() {
        match rows[r] {
            Row::End | Row::Text { ind: 0, .. } => break,
            Row::Item { ind, .. } => {
                if ind < text_min {
                    (top, top_ind) = (r, ind);
                }
            }
            Row::Text { ind, .. } => text_min = text_min.min(ind),
        }
    }
    let mut last = at;
    for (r, row) in rows.iter().enumerate().skip(at + 1) {
        match *row {
            Row::End => break,
            Row::Text { ind, .. } if ind <= top_ind => break,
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
