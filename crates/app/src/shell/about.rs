//! The About card, opened by the mark in the spine: the banner, the version, the license, and the licenses and
//! notices of everything bundled, one at a time.
use super::frame::Frame;
use crate::banner::Banner;
use crate::licenses::LICENSES;
use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, IntoElement, ParentElement, Render,
    Styled, Subscription, Window, div, px,
};
use note_page::style;
use ui_kit::{Button, Dropdown, Item, Probed};

/// Element ids, for tests.
pub(super) const ABOUT: &str = "about";
pub(super) const TOGGLE: &str = "about-licenses";
pub(super) const CLOSE: &str = "about-close";
pub(super) const PICK: &str = "about-license";
pub(super) const TEXT: &str = "about-license-text";

pub struct Closed;

pub struct About {
    banner: Banner,
    /// The license shown, by index into `LICENSES`, or `None` for the summary.
    pub(super) license: Option<usize>,
    toggle: FocusHandle,
    close: FocusHandle,
}

impl EventEmitter<Closed> for About {}

/// The version line, as the card shows it.
pub(super) fn version_line() -> String {
    format!("Version {}", env!("CARGO_PKG_VERSION"))
}

impl About {
    fn new(cx: &mut Context<Self>) -> Self {
        About {
            banner: Banner::orgarium(),
            license: None,
            toggle: cx.focus_handle(),
            close: cx.focus_handle(),
        }
    }

    fn show_licenses(&mut self, on: bool, cx: &mut Context<Self>) {
        self.license = on.then_some(0);
        cx.notify();
    }

    fn summary(&self) -> impl IntoElement + use<> {
        let line = |text: String, size: f32, color| {
            div()
                .text_size(px(size))
                .text_color(color)
                .text_center()
                .child(text)
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .pt(px(8.))
            .child(self.banner.draw(300.))
            .child(line(version_line(), 13., style::muted()))
            .child(div().pt(px(8.)).child(line(
                "Org notes on a clean page, saved as plain Org text.".into(),
                13.,
                style::ink(),
            )))
            .child(line(
                "Free software under the GNU General Public License, version 3 or later.".into(),
                12.,
                style::muted(),
            ))
    }

    fn licenses(&self, shown: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut pick = Dropdown::new(PICK, "License", style::palette()).current(shown);
        for (n, (name, _)) in LICENSES.iter().enumerate() {
            pick = pick.item(Item {
                id: format!("{PICK}-{n}").into(),
                label: (*name).into(),
                about: None,
                tint: None,
            });
        }
        let pick = pick.on_pick(cx.listener(|a, n: &usize, _, cx| {
            a.license = Some(*n);
            cx.notify();
        }));
        let text = ui_kit::scrolling(TEXT)
            .h(px(320.))
            .p(px(8.))
            .rounded(px(6.))
            .bg(style::code_bg())
            .font_family(style::MONO)
            .text_size(px(11.))
            .text_color(style::ink())
            .child(LICENSES[shown].1)
            .probe(TEXT);
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().child(pick))
            .child(text)
    }
}

impl Render for About {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = style::palette();
        let showing = self.license.is_some();
        let toggle = Button::new(TOGGLE, if showing { "Back" } else { "Licenses" }, p)
            .track_focus(&self.toggle)
            .on_click(cx.listener(move |a, _, _, cx| a.show_licenses(!showing, cx)));
        let close = Button::new(CLOSE, "Close", p)
            .primary()
            .track_focus(&self.close)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed)));
        let body = match self.license {
            None => self.summary().into_any_element(),
            Some(n) => self.licenses(n, cx).into_any_element(),
        };
        let weak = cx.weak_entity();
        ui_kit::modal(ABOUT, "About Orgarium", p)
            .width(px(if showing { 560. } else { 440. }))
            .stops(vec![self.toggle.clone(), self.close.clone()])
            .on_close(move |_, cx| _ = weak.update(cx, |_, cx| cx.emit(Closed)))
            .child(body)
            .child(
                div()
                    .pt(px(12.))
                    .flex()
                    .justify_between()
                    .child(toggle)
                    .child(close),
            )
    }
}

impl Frame {
    /// Show the About card over the window, with the keys on its Close button.
    pub(super) fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let about = cx.new(About::new);
        let events = cx.subscribe_in(&about, window, |f, _, _: &Closed, window, cx| {
            f.about = None;
            f.focus_page(window, cx);
        });
        window.focus(&about.read(cx).close.clone(), cx);
        self.about = Some((about, events));
        cx.notify();
    }

    /// The About card, if open, to lie over the window's columns.
    pub(super) fn about_card(&self) -> Option<Entity<About>> {
        self.about.as_ref().map(|(a, _)| a.clone())
    }
}

/// The About card's state while open: its view and the subscription to its closing.
pub(super) type Open = (Entity<About>, Subscription);
