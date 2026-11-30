//! A page in a test window, with the platform's real text shaping.
#![allow(dead_code)]
pub mod pick;
pub mod speed;
use gpui::{
    Bounds, Entity, Focusable, Pixels, TestAppContext, TestDispatcher, VisualTestContext, px, size,
};

pub fn app() -> TestAppContext {
    let text = gpui_platform::current_platform(true).text_system();
    TestAppContext::build_with_text_system(TestDispatcher::new(7), None, text)
}

pub fn open<'a>(
    cx: &'a mut TestAppContext,
    org: &str,
) -> (Entity<note_page::TextPage>, &'a mut VisualTestContext) {
    open_with(cx, org, cfg!(target_os = "macos"))
}

/// A page with the key bindings of macOS, or of Linux.
pub fn open_with<'a>(
    cx: &'a mut TestAppContext,
    org: &str,
    mac: bool,
) -> (Entity<note_page::TextPage>, &'a mut VisualTestContext) {
    cx.update(|cx| note_page::init_for(cx, mac));
    let org = org.to_owned();
    let (view, vcx) = cx.add_window_view(move |_, cx| note_page::TextPage::new(org, cx));
    vcx.simulate_resize(size(px(900.), px(800.)));
    vcx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    vcx.run_until_parked();
    (view, vcx)
}

/// What breaks the controls rule in the last frame: a control outside the window, under 24 px, covering another beside it, or showing a character as an icon.
pub fn control_problems(cx: &mut VisualTestContext) -> Vec<String> {
    cx.run_until_parked();
    let window = cx.update(|window, _| window.viewport_size());
    let drawn = cx.update(|_, cx| {
        let c = cx.try_global::<ui_kit::Controls>();
        let all = c.map(|c| c.drawn.clone()).unwrap_or_default();
        let over = c.map(|c| c.over.clone()).unwrap_or_default();
        let texts = c.map(|c| c.texts.clone()).unwrap_or_default();
        (all, over, texts)
    });
    let (all, over, texts) = drawn;
    let near = px(0.5);
    let inside = |x: &Bounds<Pixels>, y: &Bounds<Pixels>| {
        x.left() >= y.left() - near
            && x.top() >= y.top() - near
            && x.right() <= y.right() + near
            && x.bottom() <= y.bottom() + near
    };
    let screen = Bounds::new(gpui::point(px(0.), px(0.)), window);
    let mut out: Vec<String> = texts
        .iter()
        .filter(|(_, text)| ui_kit::icon::is_glyph(text))
        .map(|(name, text)| format!("control {name} shows {text:?} as an icon"))
        .collect();
    for (name, r) in &all {
        if !inside(r, &screen) {
            out.push(format!("control {name} outside the window: {r:?}"));
        }
        if r.size.width < px(23.5) || r.size.height < px(23.5) {
            out.push(format!("control {name} too small to hit: {:?}", r.size));
        }
    }
    let all: Vec<_> = all.iter().collect();
    for (n, (a, ra)) in all.iter().enumerate() {
        for (b, rb) in &all[n + 1..] {
            let overlap = ra.intersect(rb);
            let real = overlap.size.width > px(1.) && overlap.size.height > px(1.);
            let apart = over.contains(*a) != over.contains(*b);
            if real && !apart && !inside(ra, rb) && !inside(rb, ra) {
                out.push(format!("controls {a} and {b} cover each other"));
            }
        }
    }
    out
}

/// WCAG contrast of `fg`, laid over `bg` by its alpha, against `bg` (taken as opaque).
pub fn contrast(fg: gpui::Hsla, bg: gpui::Hsla) -> f32 {
    let (f, b) = (gpui::Rgba::from(fg), gpui::Rgba::from(bg));
    let lin = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = |r: f32, g: f32, b: f32| 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
    let mix = |x: f32, y: f32| x * f.a + y * (1. - f.a);
    let a = lum(mix(f.r, b.r), mix(f.g, b.g), mix(f.b, b.b));
    let c = lum(b.r, b.g, b.b);
    (a.max(c) + 0.05) / (a.min(c) + 0.05)
}

/// Colors drawn by control: a ring's or a mark's, and what it sits on.
pub type Drawn = std::collections::BTreeMap<gpui::SharedString, (gpui::Hsla, gpui::Hsla)>;

/// The rings and the picked marks drawn in the last frame, by control.
pub fn drawn_marks(cx: &mut VisualTestContext) -> (Drawn, Drawn) {
    cx.run_until_parked();
    cx.update(|_, cx| {
        let c = cx.try_global::<ui_kit::Controls>();
        let rings = c.map(|c| c.rings.clone()).unwrap_or_default();
        let marks = c.map(|c| c.marks.clone()).unwrap_or_default();
        (rings, marks)
    })
}

/// Put the caret at `at` and lay the page out.
pub fn put_caret(view: &Entity<note_page::TextPage>, cx: &mut VisualTestContext, at: usize) {
    view.update(cx, |v, cx| v.set_caret(at, cx));
    cx.run_until_parked();
}

/// Each block's height, top to bottom.
pub fn block_heights(
    view: &Entity<note_page::TextPage>,
    cx: &mut VisualTestContext,
) -> Vec<Pixels> {
    view.read_with(cx, |v, _| v.block_boxes().iter().map(|b| b.1).collect())
}

/// The line of `org` that holds the caret.
pub fn caret_line(
    view: &Entity<note_page::TextPage>,
    cx: &mut VisualTestContext,
    org: &str,
) -> usize {
    let head = view.read_with(cx, |v, _| v.editor.sel.head);
    org[..head].matches('\n').count()
}
