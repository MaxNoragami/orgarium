//! Live Org: text typed in Org syntax becomes what Org reads on reload.
//!
//! After a delimiter or punctuation key, the block is written and parsed
//! again. If that yields new structure (bold, a timestamp, a link, math, an
//! entity, a URL), the editor adopts it as its own undo step, so Ctrl+Z
//! restores the literal characters.
use crate::{Editor, Group, Pos, Selection, rich};
use folio_doc::Rich;

fn same(a: &Rich, b: &Rich) -> bool {
    let kinds = |r: &Rich| r.atoms.iter().map(|x| x.kind.clone()).collect::<Vec<_>>();
    let mut b = b.clone();
    rich::normalize(&mut b);
    a.text == b.text && a.marks == b.marks && kinds(a) == kinds(&b)
}

impl Editor {
    /// Re-read block `i` as Org around the caret; see the module docs.
    pub(crate) fn live_markup(&mut self, i: usize) {
        let caret = self.sel.head;
        if caret.block != i || !self.editable(i) {
            return;
        }
        let current = self.rich(i);
        let mut parsed = folio_org::parse_inline(&folio_org::write_inline(current));
        if same(current, &parsed) {
            return;
        }
        // Text after the caret is untouched by what was just typed; use it
        // to place the caret in the re-read text.
        let tail = &current.text[caret.offset..];
        if !parsed.text.ends_with(tail) {
            return;
        }
        let offset = parsed.text.len() - tail.len();
        rich::normalize(&mut parsed);
        if parsed.text == current.text {
            // Only mark edges moved (e.g. off a trailing space): part of the
            // typing, not a separate undo step.
            *self.rich_mut(i) = parsed;
            return;
        }
        self.begin(Group::Other);
        *self.rich_mut(i) = parsed;
        self.sel = Selection::caret(Pos::new(i, offset));
        self.end(Group::Other);
    }
}

/// Does typing `s` possibly complete an Org object?
pub(crate) fn triggers(s: &str) -> bool {
    let mut chars = s.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_alphanumeric())
}
