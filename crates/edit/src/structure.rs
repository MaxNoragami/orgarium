//! Block structure: Enter, Backspace at a block start, joins, list
//! indentation and numbering, and blank-line separation Org needs.
use crate::{Editor, Group, Pos, Selection, empty_paragraph, rich, text_mut};
use org_model::{Block, BlockKind, ListItem, Paragraph};

/// What Enter or Backspace is acting on.
enum Shape {
    /// List item acted on as a whole; `true` when at the top level.
    ItemAt(bool),
    Item(ListItem),
    BeforeHeading,
    Heading,
    Paragraph(String),
}

fn columns(indent: &str) -> usize {
    indent
        .chars()
        .fold(0, |w, c| if c == '\t' { (w / 8 + 1) * 8 } else { w + 1 })
}

/// The marker for the item after one with `marker`: same bullet or the
/// next number, an unchecked box if it had one, no counter cookie.
fn next_marker(item: &ListItem) -> String {
    let bullet = item.bullet();
    let gap: String = item.marker[bullet.len()..]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let gap = if gap.is_empty() { " ".into() } else { gap };
    let next = match bullet.strip_suffix(['.', ')']) {
        Some(n) => {
            let n: usize = n.parse().unwrap_or(0);
            format!("{}{}", n + 1, &bullet[bullet.len() - 1..])
        }
        None => bullet.to_owned(),
    };
    let checkbox = if item.checkbox().is_some() {
        "[ ] "
    } else {
        ""
    };
    format!("{next}{gap}{checkbox}")
}

impl Editor {
    /// Enter: split the block at the caret.
    pub fn enter(&mut self) {
        if self.sel.is_empty() && self.raw_newline() {
            return;
        }
        // Enter on a code block's open opening line: done with it, on to
        // the code.
        let here = self.sel.head.block;
        if self.raw == Some(here)
            && self.in_code(here)
            && self.sel.is_empty()
            && self.sel.head.offset <= self.code_source_len(here)
        {
            if self.reread_code(here) == 0 && self.in_code(here) {
                self.sel = Selection::caret(Pos::new(here, 0));
            }
            return;
        }
        if self.in_code(self.sel.head.block) && self.sel.anchor.block == self.sel.head.block {
            return self.code_newline();
        }
        if self.sel.is_empty() && self.open_code(self.sel.head.block) {
            return;
        }
        self.begin(Group::Other);
        self.delete_selection();
        if let Some(open) = self.raw {
            self.reread(open);
        }
        let here = self.sel.head.block;
        self.settle_tags(here);
        let here = self.settle_run(here).unwrap_or(here);
        // Enter in a setting's value: a line to write on below it.
        if matches!(self.doc.blocks[here].kind, BlockKind::Keyword(_)) {
            let trailing = std::mem::take(&mut self.doc.blocks[here].trailing);
            let mut next = empty_paragraph("");
            next.trailing = trailing;
            self.doc.blocks.insert(here + 1, next);
            self.sel = Selection::caret(Pos::new(here + 1, 0));
            self.end(Group::Other);
            return;
        }
        if !self.editable(here) {
            // The lines became a table, drawer or the like: write on below.
            let trailing = std::mem::take(&mut self.doc.blocks[here].trailing);
            let mut next = empty_paragraph("");
            next.trailing = trailing;
            self.doc.blocks.insert(here + 1, next);
            self.sel = Selection::caret(Pos::new(here + 1, 0));
            self.end(Group::Other);
            return;
        }
        if self.is_keyword_line(here) || self.is_planning_line(here) {
            self.reread(here);
            if !self.editable(here) || matches!(self.doc.blocks[here].kind, BlockKind::Keyword(_)) {
                // Now a planning line, which holds no text: write on below.
                let trailing = std::mem::take(&mut self.doc.blocks[here].trailing);
                let mut next = empty_paragraph("");
                next.trailing = trailing;
                self.doc.blocks.insert(here + 1, next);
                self.sel = Selection::caret(Pos::new(here + 1, 0));
                self.end(Group::Other);
                return;
            }
            let end = self.len(here);
            self.sel = Selection::caret(Pos::new(here, end));
        }
        let p = self.sel.head;
        if self.leave_fence(p.block) {
            self.end(Group::Other);
            return;
        }
        let len = self.len(p.block);
        let shape = match &self.doc.blocks[p.block].kind {
            BlockKind::ListItem(item) if len == 0 => Shape::ItemAt(item.indent.is_empty()),
            BlockKind::ListItem(item) => Shape::Item(item.clone()),
            BlockKind::Heading(_) if p.offset == 0 && len > 0 => Shape::BeforeHeading,
            BlockKind::Heading(_) => Shape::Heading,
            BlockKind::Paragraph(para) => Shape::Paragraph(para.indent.clone()),
            _ => Shape::Paragraph(String::new()),
        };
        let caret = match shape {
            Shape::ItemAt(top) => {
                if top {
                    self.convert(p.block, 0);
                } else {
                    self.shift_items(p.block, false);
                }
                p
            }
            Shape::Item(item) => {
                let new = Block::new(BlockKind::ListItem(ListItem {
                    indent: item.indent.clone(),
                    marker: next_marker(&item),
                    text: Default::default(),
                    hang: item.hang.clone(),
                }));
                self.split_into(p, new, String::new())
            }
            Shape::BeforeHeading => {
                self.doc.blocks.insert(p.block, empty_paragraph(""));
                self.doc.blocks[p.block].trailing = "\n".into();
                Pos::new(p.block + 1, 0)
            }
            Shape::Heading => {
                let at = self.after_metadata(p.block);
                let tail = rich::slice(self.rich(p.block), p.offset..len);
                rich::delete(self.rich_mut(p.block), p.offset..len);
                let mut new = empty_paragraph("");
                *text_mut(&mut new).expect("paragraph") = tail;
                new.trailing = std::mem::take(&mut self.doc.blocks[at - 1].trailing);
                self.doc.blocks.insert(at, new);
                self.separate(at);
                Pos::new(at, 0)
            }
            Shape::Paragraph(indent) => self.split_into(p, empty_paragraph(&indent), "\n".into()),
        };
        self.renumber_around(caret.block);
        self.sel = Selection::caret(caret);
        self.end(Group::Other);
    }

    /// Move the text after `p` into `new`, inserted right after the block.
    fn split_into(&mut self, p: Pos, mut new: Block, gap: String) -> Pos {
        let len = self.len(p.block);
        let tail = rich::slice(self.rich(p.block), p.offset..len);
        rich::delete(self.rich_mut(p.block), p.offset..len);
        *text_mut(&mut new).expect("editable") = tail;
        new.trailing = std::mem::replace(&mut self.doc.blocks[p.block].trailing, gap);
        self.doc.blocks.insert(p.block + 1, new);
        self.separate(p.block + 1);
        Pos::new(p.block + 1, 0)
    }

    /// Index after a heading's planning line and property drawer.
    fn after_metadata(&self, heading: usize) -> usize {
        let mut i = heading + 1;
        while let Some(b) = self.doc.blocks.get(i) {
            let meta = match &b.kind {
                BlockKind::Planning(_) => true,
                BlockKind::Drawer(d) => d.is_properties(),
                _ => false,
            };
            if !meta {
                break;
            }
            i += 1;
        }
        i
    }

    /// Backspace at offset 0: unwrap headings and list items, else join.
    pub(crate) fn can_backspace_at_start(&self, i: usize) -> bool {
        // Code keeps to itself: no joining into or out of it.
        if self.in_code(i) || (i > 0 && self.in_code(i - 1)) {
            return false;
        }
        match &self.doc.blocks[i].kind {
            BlockKind::Heading(_) | BlockKind::ListItem(_) => true,
            _ => self.first_in_fence(i) || self.prev_editable(i).is_some_and(|p| p + 1 == i),
        }
    }

    /// Is block `i` the first block inside a quote or similar fence?
    fn first_in_fence(&self, i: usize) -> bool {
        i > 0 && matches!(self.doc.blocks[i - 1].kind, BlockKind::Begin(_))
    }

    pub(crate) fn backspace_at_start(&mut self, i: usize) -> bool {
        let shape = match &self.doc.blocks[i].kind {
            BlockKind::Heading(_) => Shape::Heading,
            BlockKind::ListItem(item) => Shape::ItemAt(item.indent.is_empty()),
            _ => Shape::Paragraph(String::new()),
        };
        match shape {
            Shape::Heading => self.convert(i, 0),
            Shape::ItemAt(false) => self.shift_items(i, false),
            Shape::ItemAt(true) => {
                self.convert(i, 0);
                self.renumber_around(i + 1);
            }
            _ if self.first_in_fence(i) => {
                self.unwrap(i);
            }
            _ => {
                let Some(prev) = self.prev_editable(i).filter(|&p| p + 1 == i) else {
                    return false;
                };
                let at = self.len(prev);
                self.join(prev);
                self.sel = Selection::caret(Pos::new(prev, at));
            }
        }
        true
    }

    /// Delete at the end of block `i`: pull the next block's text in.
    pub(crate) fn join_next(&mut self, i: usize) -> bool {
        if !self.editable(i + 1) {
            return false;
        }
        self.join(i);
        true
    }

    /// Append block `i + 1`'s text to block `i` and remove it.
    fn join(&mut self, i: usize) {
        let next = self.doc.blocks.remove(i + 1);
        let trailing = next.trailing.clone();
        let text = crate::text(&next).cloned().unwrap_or_default();
        rich::append(self.rich_mut(i), text);
        self.doc.blocks[i].trailing = trailing;
        self.renumber_around(i);
    }

    /// Tab / Shift+Tab on list items in the selection, with their children.
    pub fn indent(&mut self, outdent: bool) -> bool {
        if self.in_code(self.sel.head.block) && self.sel.is_empty() {
            self.code_indent(outdent);
            return true;
        }
        let (s, e) = (self.sel.start().block, self.sel.end().block);
        let items: Vec<usize> = (s..=e)
            .filter(|&i| matches!(self.doc.blocks[i].kind, BlockKind::ListItem(_)))
            .collect();
        if items.is_empty() {
            return false;
        }
        self.begin(Group::Other);
        for i in items {
            self.shift_items(i, !outdent);
        }
        self.end(Group::Other);
        true
    }

    /// Indent or outdent item `i` and the blocks nested under it.
    pub(crate) fn shift_items(&mut self, i: usize, deeper: bool) {
        let BlockKind::ListItem(item) = &self.doc.blocks[i].kind else {
            return;
        };
        let own = columns(&item.indent);
        if !deeper && own == 0 {
            return;
        }
        let mut end = i + 1;
        while let Some(b) = self.doc.blocks.get(end) {
            let indent = match &b.kind {
                BlockKind::ListItem(x) => &x.indent,
                BlockKind::Paragraph(x) => &x.indent,
                _ => break,
            };
            if columns(indent) <= own {
                break;
            }
            end += 1;
        }
        for b in &mut self.doc.blocks[i..end] {
            b.source = None;
            let (indent, hang) = match &mut b.kind {
                BlockKind::ListItem(x) => (&mut x.indent, Some(&mut x.hang)),
                BlockKind::Paragraph(x) => (&mut x.indent, None),
                _ => continue,
            };
            let shift = |s: &mut String| {
                if deeper {
                    s.insert_str(0, "  ");
                } else {
                    let n = s.len() - s.trim_start_matches(' ').len();
                    s.drain(..n.min(2));
                }
            };
            shift(indent);
            if let Some(h) = hang
                && !h.is_empty()
            {
                shift(h);
            }
        }
        self.renumber_around(i);
    }

    /// Renumber ordered items in the list around block `i`.
    pub(crate) fn renumber_around(&mut self, i: usize) {
        let is_item = |b: &Block| matches!(b.kind, BlockKind::ListItem(_));
        let blocks = &mut self.doc.blocks;
        if i >= blocks.len() {
            return;
        }
        let mut start = i;
        while start > 0 && is_item(&blocks[start - 1]) {
            start -= 1;
        }
        let mut levels: Vec<(usize, usize)> = Vec::new();
        for b in blocks[start..].iter_mut() {
            let BlockKind::ListItem(item) = &mut b.kind else {
                break;
            };
            let col = columns(&item.indent);
            while levels.last().is_some_and(|&(c, _)| c > col) {
                levels.pop();
            }
            let bullet = item.bullet().to_owned();
            let Some(number) = bullet.strip_suffix(['.', ')']) else {
                levels.retain(|&(c, _)| c != col);
                continue;
            };
            let expected = match levels.last_mut() {
                Some((c, n)) if *c == col => {
                    *n += 1;
                    *n
                }
                _ => {
                    // The first item keeps its number, as in Org (M-RET on
                    // `3. a` gives `4.`); the rest follow it.
                    let n = number.parse().unwrap_or(1);
                    levels.push((col, n));
                    n
                }
            };
            if item.marker.contains("[@") {
                levels.last_mut().expect("level").1 = number.parse().unwrap_or(expected);
                continue;
            }
            let wanted = format!("{expected}{}", &bullet[bullet.len() - 1..]);
            if wanted != bullet {
                item.marker = format!("{wanted}{}", &item.marker[bullet.len()..]);
                b.source = None;
            }
        }
    }

    /// Keep consecutive paragraphs apart with a blank line, as Org needs.
    pub(crate) fn separate(&mut self, i: usize) {
        for j in i.saturating_sub(1)..=i {
            let [a, b] = match self.doc.blocks.get_mut(j..j + 2) {
                Some([a, b]) => [a, b],
                _ => continue,
            };
            let paragraph = |k: &BlockKind| matches!(k, BlockKind::Paragraph(_));
            let nested = match (&a.kind, &b.kind) {
                (BlockKind::ListItem(x), BlockKind::Paragraph(Paragraph { indent, .. })) => {
                    columns(indent) > columns(&x.indent)
                }
                _ => false,
            };
            if a.trailing.is_empty() && ((paragraph(&a.kind) && paragraph(&b.kind)) || nested) {
                a.trailing = "\n".into();
            }
        }
    }
}
