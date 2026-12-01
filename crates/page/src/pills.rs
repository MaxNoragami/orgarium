//! A click on a date pill puts the caret at the date, which opens its text, and opens the picker; the picked date goes back into its Org source.
use super::element::pill_rects;
use super::view::TextPage;
use crate::picker::PickTarget;
use chrono::NaiveDate;
use gpui::{Context, Pixels, Point, Window, point, px};
use org_model::{Moment, Timestamp, When};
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
                let Piece::Widget { shown, widget, .. } = piece else {
                    return None;
                };
                let source = b.source_of(piece);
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
                let under = point(r.left(), r.bottom() + px(4.));
                Some((target, stamp.clone(), under, source.start))
            })
        });
        let Some((target, stamp, at, start)) = hit else {
            return false;
        };
        self.editor.set_selection(org_text::Selection::caret(start));
        self.changed(false, cx);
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

    /// Open the picker on a new date at byte `at`, written there on Done
    /// (for tests and tools; the date keys do the same). An offset inside
    /// a character or past the text opens nothing.
    pub fn insert_date_at(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.text().is_char_boundary(at) {
            return;
        }
        if let Some((p, h)) = self.layout.caret_at(crate::rows::Spot::at(at)) {
            self.picker_anchor = point(p.x, p.y + h + px(4.));
        }
        let base = Timestamp {
            active: true,
            when: When::At(Moment {
                date: crate::picker::today(),
                time: None,
                until: None,
            }),
            repeater: None,
            warning: None,
        };
        let target = PickTarget::Source { start: at, end: at };
        self.open_picker(target, base, window, cx);
    }

    /// Where the picker's card goes: under the pill it opened on.
    pub(crate) fn picker_at(&self) -> Option<Point<Pixels>> {
        Some(self.to_window(self.picker_anchor))
    }
}
