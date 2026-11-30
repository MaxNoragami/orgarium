//! Date pills open the picker, and the picked date goes back into their Org source.
use super::element::pill_rects;
use super::view::TextPage;
use crate::picker::PickTarget;
use gpui::{Context, Pixels, Point, Window, point, px};
use org_model::Timestamp;
use org_text::{Piece, Widget};

impl TextPage {
    pub(crate) fn date_press(
        &mut self,
        p: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = self.to_page(p);
        let hit = self.layout.blocks.iter().enumerate().find_map(|(i, b)| {
            if p.y < b.top || p.y > b.top + b.height {
                return None;
            }
            b.shown.pieces.iter().find_map(|piece| {
                let Piece::Widget {
                    source,
                    shown,
                    widget,
                } = piece
                else {
                    return None;
                };
                let (target, stamp) = match widget {
                    Widget::Date(stamp) => (
                        PickTarget::Source {
                            start: source.start,
                            end: source.end,
                        },
                        stamp,
                    ),
                    Widget::Planning(kind, stamp) => (
                        PickTarget::Planning {
                            heading: self.editor.heading_of(i)?,
                            kind: *kind,
                        },
                        stamp,
                    ),
                    _ => return None,
                };
                let r = pill_rects(b, shown.clone())
                    .into_iter()
                    .find(|r| r.contains(&p))?;
                Some((target, stamp.clone(), point(r.left(), r.bottom() + px(4.))))
            })
        });
        let Some((target, stamp, at)) = hit else {
            return false;
        };
        self.picker_anchor = at;
        self.open_picker(target, stamp, window, cx);
        true
    }
}

impl TextPage {
    /// The date the open picker would write, as Org (for tests and tools).
    pub fn picking(&self) -> Option<String> {
        self.picker
            .as_ref()
            .map(|p| org_syntax::write_timestamp(&p.stamp))
    }

    /// The open picker's warning line, if it shows one (for tests and tools).
    pub fn picker_warning(&self) -> Option<&'static str> {
        self.picker.as_ref()?.warning()
    }
}

impl TextPage {
    /// Where the picker's card goes: under the pill it opened on.
    pub(crate) fn picker_at(&self) -> Option<Point<Pixels>> {
        Some(self.to_window(self.picker_anchor))
    }

    pub(crate) fn dismiss_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.picker = None;
        self.new_date = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(crate) fn apply_date(
        &mut self,
        stamp: Option<Timestamp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.picker.take() else { return };
        let new = self.new_date.take() == Some((p.origin, p.revision));
        if (!new && p.unchanged(&stamp)) || p.revision != self.editor.note.revision() {
            window.focus(&self.focus, cx);
            return cx.notify();
        }
        self.edit(cx, |e| match (p.origin, p.target) {
            (PickTarget::Source { start, end }, _) => e.set_date(start..end, stamp.as_ref()),
            (PickTarget::Planning { heading, kind }, PickTarget::Planning { kind: to, .. }) => {
                if let Some(stamp) = stamp {
                    if kind != to {
                        e.set_planning(heading, kind, None);
                    }
                    e.set_planning(heading, to, Some(stamp));
                } else {
                    e.set_planning(heading, kind, None);
                }
            }
            _ => {}
        });
        window.focus(&self.focus, cx);
    }
}
