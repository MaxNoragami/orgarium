//! Date pills open the picker, and the picked date goes back into their Org source.
use super::element::pill_rects;
use super::view::TextPage;
use crate::picker::PickTarget;
use chrono::NaiveDate;
use gpui::{Context, Pixels, Point, Window, point, px};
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

/// The first and last day of a band in the calendar.
type Band = (NaiveDate, NaiveDate);

impl TextPage {
    /// The date the open picker would write, as Org (for tests and tools).
    pub fn picking(&self) -> Option<String> {
        self.picker
            .as_ref()
            .map(|p| org_syntax::write_timestamp(&p.state.stamp))
    }

    /// The open picker's warning line, if it shows one (for tests and tools).
    pub fn picker_warning(&self) -> Option<&'static str> {
        self.picker.as_ref()?.state.warning()
    }

    /// The day under the pointer in the open picker's calendar, and the
    /// days it draws as one band (for tests and tools).
    pub fn picker_days(&self) -> Option<(Option<NaiveDate>, Option<Band>)> {
        let s = &self.picker.as_ref()?.state;
        Some((s.calendar.hovered(), s.band()))
    }

    /// Where the picker's card goes: under the pill it opened on.
    pub(crate) fn picker_at(&self) -> Option<Point<Pixels>> {
        Some(self.to_window(self.picker_anchor))
    }
}
