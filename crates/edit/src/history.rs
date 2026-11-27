//! Undo history of whole-document snapshots, grouped by typing bursts.
use crate::{Pos, Selection};
use org_model::Document;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Typing(usize),
    Deleting(usize),
    Other,
}

struct Snapshot {
    doc: Document,
    sel: Selection,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Open group and the caret it left behind.
    open: Option<(Group, Pos)>,
}

impl History {
    /// Record `doc` before an edit unless it continues the open group.
    pub fn before(&mut self, group: Group, doc: &Document, sel: Selection) {
        let continues =
            group != Group::Other && sel.is_empty() && self.open == Some((group, sel.head));
        if !continues {
            self.undo.push(Snapshot {
                doc: doc.clone(),
                sel,
            });
            if self.undo.len() > 500 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
    }

    /// Note where an edit left the caret, so the next one can join it.
    pub fn after(&mut self, group: Group, caret: Pos) {
        self.open = (group != Group::Other).then_some((group, caret));
    }

    /// Any caret movement ends the open group.
    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn undo(&mut self, doc: &mut Document, sel: &mut Selection) -> bool {
        swap(&mut self.undo, &mut self.redo, doc, sel, &mut self.open)
    }

    pub fn redo(&mut self, doc: &mut Document, sel: &mut Selection) -> bool {
        swap(&mut self.redo, &mut self.undo, doc, sel, &mut self.open)
    }
}

fn swap(
    from: &mut Vec<Snapshot>,
    to: &mut Vec<Snapshot>,
    doc: &mut Document,
    sel: &mut Selection,
    open: &mut Option<(Group, Pos)>,
) -> bool {
    let Some(s) = from.pop() else {
        return false;
    };
    to.push(Snapshot {
        doc: std::mem::replace(doc, s.doc),
        sel: std::mem::replace(sel, s.sel),
    });
    *open = None;
    true
}
