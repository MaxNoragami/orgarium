//! Links at the caret: find, set, edit, remove, insert.
use crate::{Editor, Group, Pos, Selection, rich};
use org_model::{ATOM, Atom, AtomKind, MarkKind};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// `[[target][text]]`: a mark over the text.
    Described,
    /// `[[target]]`: an atom.
    Bare,
    /// A plain URL in the text.
    Url,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSpan {
    pub block: usize,
    pub range: Range<usize>,
    pub target: String,
    pub kind: LinkKind,
}

impl Editor {
    /// The link touching `p`, innermost first.
    pub fn link_at(&self, p: Pos) -> Option<LinkSpan> {
        if !self.editable(p.block) {
            return None;
        }
        let r = self.rich(p.block);
        let mark = r
            .marks
            .iter()
            .filter(|m| m.range.start <= p.offset && p.offset <= m.range.end)
            .filter_map(|m| match &m.kind {
                MarkKind::Link(t) => Some((m.range.clone(), t.clone(), LinkKind::Described)),
                MarkKind::Url => Some((
                    m.range.clone(),
                    r.text[m.range.clone()].to_owned(),
                    LinkKind::Url,
                )),
                _ => None,
            })
            .min_by_key(|(range, ..)| range.len());
        if let Some((range, target, kind)) = mark {
            return Some(LinkSpan {
                block: p.block,
                range,
                target,
                kind,
            });
        }
        let w = ATOM.len_utf8();
        r.atom_offsets()
            .zip(&r.atoms)
            .find(|(at, _)| *at == p.offset || at + w == p.offset)
            .and_then(|(at, a)| match &a.kind {
                AtomKind::Link(t) => Some(LinkSpan {
                    block: p.block,
                    range: at..at + w,
                    target: t.clone(),
                    kind: LinkKind::Bare,
                }),
                _ => None,
            })
    }

    /// Link the selection to `target`, retarget the link at the caret, or
    /// insert a bare link.
    pub fn set_link(&mut self, target: &str) {
        let target = target.trim();
        if target.is_empty() {
            return;
        }
        self.begin(Group::Other);
        let kind = MarkKind::Link(target.to_owned());
        if !self.sel.is_empty() {
            let (s, e) = (self.sel.start(), self.sel.end());
            for i in s.block..=e.block {
                let Some(range) = self.sel.range_in(i, self.len(i)).filter(|r| !r.is_empty())
                else {
                    continue;
                };
                let r = self.rich_mut(i);
                r.marks.retain(|m| {
                    !matches!(m.kind, MarkKind::Link(_))
                        || m.range.end <= range.start
                        || m.range.start >= range.end
                });
                rich::add_mark(r, range, kind.clone());
            }
        } else if let Some(link) = self.link_at(self.sel.head) {
            let r = self.rich_mut(link.block);
            match link.kind {
                LinkKind::Described => {
                    for m in &mut r.marks {
                        if m.range == link.range && matches!(m.kind, MarkKind::Link(_)) {
                            m.kind = kind.clone();
                        }
                    }
                }
                LinkKind::Bare => {
                    let n = r.text[..link.range.start].matches(ATOM).count();
                    r.atoms[n] = Atom {
                        kind: AtomKind::Link(target.to_owned()),
                        source: None,
                    };
                }
                LinkKind::Url => {
                    rich::delete(r, link.range.clone());
                    rich::insert(r, link.range.start, target, &[MarkKind::Url]);
                }
            }
        } else {
            let p = self.sel.head;
            rich::insert_atom(self.rich_mut(p.block), p.offset, link_atom(target));
            self.sel = Selection::caret(Pos::new(p.block, p.offset + ATOM.len_utf8()));
        }
        self.end(Group::Other);
    }

    /// Unlink the link at the caret, keeping its text. Plain URLs stay
    /// links, as in Org.
    pub fn remove_link(&mut self) -> bool {
        let Some(link) = self.link_at(self.sel.head) else {
            return false;
        };
        if link.kind == LinkKind::Url {
            return false;
        }
        self.begin(Group::Other);
        let r = self.rich_mut(link.block);
        match link.kind {
            LinkKind::Described => r
                .marks
                .retain(|m| !(m.range == link.range && matches!(m.kind, MarkKind::Link(_)))),
            _ => {
                rich::delete(r, link.range.clone());
                rich::insert(r, link.range.start, &link.target, &[]);
            }
        }
        self.end(Group::Other);
        true
    }

    /// Replace `range` in the caret's block with `title` linked to
    /// `target` (used by link completion).
    pub fn insert_link(&mut self, range: Range<usize>, target: &str, title: &str) {
        let block = self.sel.head.block;
        self.begin(Group::Other);
        let r = self.rich_mut(block);
        rich::delete(r, range.clone());
        let end = if title.is_empty() {
            rich::insert_atom(r, range.start, link_atom(target));
            range.start + ATOM.len_utf8()
        } else {
            rich::insert(r, range.start, title, &[MarkKind::Link(target.to_owned())]);
            range.start + title.len()
        };
        self.sel = Selection::caret(Pos::new(block, end));
        self.end(Group::Other);
    }
}

fn link_atom(target: &str) -> Atom {
    Atom {
        kind: AtomKind::Link(target.to_owned()),
        source: None,
    }
}
