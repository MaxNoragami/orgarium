//! Live Org: text typed in Org syntax becomes what Org reads on reload.
//!
//! After a delimiter or punctuation key, the block is written and parsed
//! again. If that yields new structure (bold, a timestamp, a link, math, an
//! entity, a URL), the editor adopts it as its own undo step, so Ctrl+Z
//! restores the literal characters.
use crate::{Editor, Group, Pos, Selection, rich};
use org_model::{MarkKind, Rich};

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
        // Stars at the start of a paragraph are a heading being typed.
        let typing_heading = matches!(self.doc.blocks[i].kind, org_model::BlockKind::Paragraph(_))
            && current.text[..caret.offset].bytes().all(|b| b == b'*');
        if typing_heading {
            return;
        }
        let mut parsed = org_syntax::parse_inline(&org_syntax::write_inline(current));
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
            // Same text: adopt only marks that are new, like a URL. Edges
            // of existing marks (bold over a just-typed space) stay; the
            // writer moves those on save, and moving them now would end
            // the bold under the caret.
            // URLs come from the text itself, so Org's reading replaces
            // them outright; a URL typed past its first dot grows.
            let urls = |r: &Rich| {
                r.marks
                    .iter()
                    .filter(|m| m.kind == MarkKind::Url)
                    .cloned()
                    .collect::<Vec<_>>()
            };
            let new: Vec<_> = parsed
                .marks
                .iter()
                .filter(|m| m.kind != MarkKind::Url)
                .filter(|m| {
                    !current.marks.iter().any(|c| {
                        c.kind == m.kind
                            && c.range.start < m.range.end
                            && m.range.start < c.range.end
                    })
                })
                .cloned()
                .collect();
            if !new.is_empty() || urls(current) != urls(&parsed) {
                let found = urls(&parsed);
                self.begin(Group::Other);
                let r = self.rich_mut(i);
                r.marks.retain(|m| m.kind != MarkKind::Url);
                r.marks.extend(found);
                r.marks.extend(new);
                rich::normalize(r);
                self.end(Group::Other);
            }
            return;
        }
        self.begin(Group::Other);
        *self.rich_mut(i) = parsed;
        self.sel = Selection::caret(Pos::new(i, offset));
        // Typing the closing delimiter closed the mark: continue outside.
        let r = self.rich(i);
        let closed: Vec<_> = r
            .marks
            .iter()
            .filter(|m| m.range.end == offset && m.kind.delimiter().is_some())
            .map(|m| m.kind.clone())
            .collect();
        if !closed.is_empty() {
            let mut typing = rich::marks_at(r, offset);
            typing.retain(|k| !closed.contains(k));
            self.stored = Some(typing);
        }
        self.end(Group::Other);
    }
}

/// Does typing `s` possibly complete an Org object?
pub(crate) fn triggers(s: &str) -> bool {
    let mut chars = s.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_alphanumeric())
}
