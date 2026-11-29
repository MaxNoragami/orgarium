//! A page in a test window, with the platform's real text shaping.
#![allow(dead_code)]
pub mod pick;
use gpui::{Entity, Focusable, TestAppContext, TestDispatcher, VisualTestContext, px, size};
use note_page::PageView;

pub fn app() -> TestAppContext {
    let text = gpui_platform::current_platform(true).text_system();
    TestAppContext::build_with_text_system(TestDispatcher::new(7), None, text)
}

pub fn open<'a>(
    cx: &'a mut TestAppContext,
    org: &str,
) -> (Entity<PageView>, &'a mut VisualTestContext) {
    cx.update(note_page::init);
    let doc = org_syntax::parse(org);
    let (view, vcx) = cx.add_window_view(|_, cx| PageView::new(doc, cx));
    vcx.simulate_resize(size(px(900.), px(800.)));
    vcx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    vcx.run_until_parked();
    (view, vcx)
}

pub fn open_text<'a>(
    cx: &'a mut TestAppContext,
    org: &str,
) -> (Entity<note_page::text::TextPage>, &'a mut VisualTestContext) {
    cx.update(note_page::init);
    let org = org.to_owned();
    let (view, vcx) = cx.add_window_view(move |_, cx| note_page::text::TextPage::new(org, cx));
    vcx.simulate_resize(size(px(900.), px(800.)));
    vcx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    vcx.run_until_parked();
    (view, vcx)
}
