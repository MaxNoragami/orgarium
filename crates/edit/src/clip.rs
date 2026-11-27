//! Copy as Org and plain text; paste Org fragments or plain lines.
use crate::{Editor, Group, Pos, Selection, rich, text, text_mut};
use org_model::{ATOM, Block, Document, Rich};

/// Plain text of rich text: atoms become their Org source.
pub fn plain(r: &Rich) -> String {
    let mut atoms = r.atoms.iter();
    r.text
        .chars()
        .map(|c| match c {
            ATOM => atoms
                .next()
                .map(|a| {
                    org_syntax::write_inline(&Rich {
                        text: ATOM.into(),
                        marks: vec![],
                        atoms: vec![a.clone()],
                    })
                })
                .unwrap_or_default(),
            c => c.to_string(),
        })
        .collect()
}

impl Editor {
    /// The selected blocks, cut to the selection.
    fn selected_blocks(&self) -> Vec<Block> {
        let (s, e) = (self.sel.start(), self.sel.end());
        let mut out = Vec::new();
        for i in s.block..=e.block {
            let mut b = self.doc.blocks[i].clone();
            if let Some(range) = self.sel.range_in(i, self.len(i))
                && range != (0..self.len(i))
            {
                let part = rich::slice(text(&b).expect("editable"), range);
                *text_mut(&mut b).expect("editable") = part;
                b.forget_source();
            }
            out.push(b);
        }
        if let Some(last) = out.last_mut() {
            last.trailing.clear();
        }
        out
    }

    /// Selection as an Org fragment.
    pub fn copy_org(&self) -> String {
        if self.sel.is_empty() {
            return String::new();
        }
        let blocks = self.selected_blocks();
        if let [only] = &blocks[..]
            && let Some(r) = text(only)
        {
            return org_syntax::write_inline(r);
        }
        org_syntax::write(&Document {
            leading: String::new(),
            blocks,
            final_newline: true,
        })
    }

    /// Selection as plain text, one line per block.
    pub fn copy_plain(&self) -> String {
        if self.sel.is_empty() {
            return String::new();
        }
        let blocks = self.selected_blocks();
        let lines: Vec<String> = blocks
            .iter()
            .map(|b| match text(b) {
                Some(r) => plain(r),
                None => b.source.clone().unwrap_or_default().trim_end().to_owned(),
            })
            .collect();
        lines.join("\n")
    }

    /// Paste plain text: each line becomes a block, like pressing Enter.
    pub fn paste_plain(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n");
        let mut lines = s.split('\n');
        self.begin(Group::Other);
        self.delete_selection();
        if let Some(first) = lines.next() {
            self.insert_here(first);
            self.live_markup(self.sel.head.block);
        }
        for line in lines {
            self.enter();
            self.insert_here(line);
            self.live_markup(self.sel.head.block);
        }
        self.end(Group::Other);
    }

    fn insert_here(&mut self, s: &str) {
        let p = self.sel.head;
        let marks = self.typing_marks();
        rich::insert(self.rich_mut(p.block), p.offset, s, &marks);
        let len = s
            .chars()
            .filter(|c| *c != ATOM)
            .map(char::len_utf8)
            .sum::<usize>();
        self.sel = Selection::caret(Pos::new(p.block, p.offset + len));
    }

    /// Paste an Org fragment, keeping its formatting and blocks.
    pub fn paste_org(&mut self, s: &str) {
        let s = s.strip_suffix('\n').unwrap_or(s);
        if !s.contains('\n') {
            let r = org_syntax::parse_inline(s);
            self.begin(Group::Other);
            self.delete_selection();
            let p = self.sel.head;
            let len = self.len(p.block);
            let tail = rich::slice(self.rich(p.block), p.offset..len);
            rich::delete(self.rich_mut(p.block), p.offset..len);
            let at = p.offset + r.text.len();
            rich::append(self.rich_mut(p.block), r);
            rich::append(self.rich_mut(p.block), tail);
            self.sel = Selection::caret(Pos::new(p.block, at));
            self.end(Group::Other);
            return;
        }
        let mut frag = org_syntax::parse(&format!("{s}\n"));
        frag.forget_sources();
        let blocks = frag.blocks;
        self.begin(Group::Other);
        self.delete_selection();
        let p = self.sel.head;
        let len = self.len(p.block);
        let tail = rich::slice(self.rich(p.block), p.offset..len);
        rich::delete(self.rich_mut(p.block), p.offset..len);
        let trailing = std::mem::take(&mut self.doc.blocks[p.block].trailing);
        let mut at = p.block + 1;
        let mut blocks = blocks.into_iter().peekable();
        if let Some(first) = blocks.next_if(|b| text(b).is_some()) {
            rich::append(
                self.rich_mut(p.block),
                text(&first).cloned().unwrap_or_default(),
            );
            self.doc.blocks[p.block].trailing = first.trailing;
        }
        for b in blocks {
            self.doc.blocks.insert(at, b);
            at += 1;
        }
        let last = at - 1;
        let caret = if last > p.block && text(&self.doc.blocks[last]).is_some() {
            let end = self.len(last);
            rich::append(self.rich_mut(last), tail);
            Pos::new(last, end)
        } else {
            let mut b = crate::empty_paragraph("");
            *text_mut(&mut b).expect("paragraph") = tail;
            self.doc.blocks.insert(at, b);
            Pos::new(at, 0)
        };
        self.doc.blocks[caret.block].trailing = trailing;
        for i in p.block..=caret.block {
            self.separate(i);
        }
        self.renumber_around(caret.block);
        self.sel = Selection::caret(caret);
        self.end(Group::Other);
    }
}
