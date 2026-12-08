//! A page in a test window, with the platform's real text shaping.
#![allow(dead_code)]
pub mod pick;
pub mod speed;
use gpui::{
    Bounds, Entity, Focusable, Pixels, TestAppContext, TestDispatcher, VisualTestContext, px, size,
};

pub fn app() -> TestAppContext {
    // On Windows the headless platform shapes no text (GPUI's no-op text system), so take the real one's.
    let text = gpui_platform::current_platform(cfg!(not(windows))).text_system();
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

/// A new page on `org` in the window of `view`, focused and laid out: one window for many cases.
pub fn reload(view: &Entity<note_page::TextPage>, cx: &mut VisualTestContext, org: &str) {
    view.update(cx, |v, cx| {
        *v = note_page::TextPage::new(org.to_owned(), cx);
        cx.notify();
    });
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    cx.run_until_parked();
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

/// The marks painted in the last frame, in painting order: the item's name and the mark. A mark painted twice is there twice.
pub fn drawn_marks(cx: &mut VisualTestContext) -> Vec<(gpui::SharedString, ui_kit::probe::Mark)> {
    cx.run_until_parked();
    cx.update(|_, cx| {
        cx.try_global::<ui_kit::Controls>()
            .map(|c| c.marks.clone())
            .unwrap_or_default()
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

/// The bars of the calendar's band painted in the last frame.
pub fn drawn_band(cx: &mut VisualTestContext) -> Vec<ui_kit::probe::Bar> {
    cx.run_until_parked();
    cx.update(|_, cx| {
        cx.try_global::<ui_kit::Controls>()
            .map(|c| c.band.clone())
            .unwrap_or_default()
    })
}

/// Relative luminance, as WCAG defines it.
pub fn luminance(c: gpui::Hsla) -> f32 {
    let c = gpui::Rgba::from(c);
    let lin = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// The least a keyboard fill stands off what it sits on: the step from the
/// paper to the calendar's band, the faintest fill that already says something.
pub fn keyboard_step() -> f32 {
    let p = note_page::style::palette();
    contrast(ui_kit::calendar::shades(&p).band, p.paper)
}

/// What breaks the rules for marks in the last frame: text under 4.5:1 on
/// its fill, a ring under 3:1, a keyboard fill under the band's step, a
/// chosen fill that is not darker than its ground or has a border, or an
/// item with two marks of any kind, rings included.
pub fn mark_problems(cx: &mut VisualTestContext) -> Vec<String> {
    use ui_kit::probe::Why;
    let marks = drawn_marks(cx);
    let least = keyboard_step();
    let mut out = Vec::new();
    for (name, m) in &marks {
        let all = marks.iter().filter(|(n, _)| n == name).count();
        if all > 1 {
            out.push(format!("{name}: {all} marks at once"));
        }
        // A disabled item is exempt from contrast, as WCAG exempts inactive controls.
        if m.disabled {
            continue;
        }
        let fill = ui_kit::solid(m.color, m.ground);
        if let Some(text) = m.text {
            let c = contrast(text, fill);
            if c < 4.5 {
                out.push(format!("{name}: text on its {:?} fill at {c:.2}", m.why));
            }
            let hovered = m.hover.map(|h| contrast(text, ui_kit::solid(h, m.ground)));
            if let Some(c) = hovered.filter(|c| *c < 4.5) {
                out.push(format!(
                    "{name}: text on its fill under the pointer at {c:.2}"
                ));
            }
        }
        let c = contrast(m.color, m.ground);
        match (m.why, m.ring) {
            (_, true) if c < 3. => out.push(format!("{name}: ring at {c:.2}")),
            (Why::Keyboard, false) if c < least => {
                out.push(format!("{name}: keyboard fill at {c:.2}"))
            }
            (Why::Chosen | Why::ChosenCursor, _)
                if luminance(fill) >= luminance(m.ground) || m.border =>
            {
                out.push(format!("{name}: chosen fill not darker, or with a border"))
            }
            _ => {}
        }
    }
    out.dedup();
    out
}

/// The marks on `name` in the last frame, after checking every mark drawn.
pub fn marks_on(cx: &mut VisualTestContext, name: &str) -> Vec<ui_kit::probe::Mark> {
    let problems = mark_problems(cx);
    assert!(problems.is_empty(), "{problems:#?}");
    drawn_marks(cx)
        .into_iter()
        .filter(|(n, _)| n == name)
        .map(|(_, m)| m)
        .collect()
}

/// The targets the page asks to open.
pub fn events(
    view: &Entity<note_page::TextPage>,
    cx: &mut VisualTestContext,
) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = opened.clone();
    cx.update(|_, cx| {
        cx.subscribe(view, move |_, e: &note_page::PageEvent, _| {
            if let note_page::PageEvent::Open(t) = e {
                sink.borrow_mut().push(t.clone());
            }
        })
        .detach()
    });
    opened
}
