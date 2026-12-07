//! The app's own dialog for `window.prompt`: answers by click and by keys, with the main answer last.
mod support;
use futures::channel::oneshot;
use gpui::{
    ParentElement, PromptLevel, Render, Styled, TestAppContext, VisualTestContext, Window, div, px,
    size,
};
use support::{bounds, click, palette, press};

struct Page;

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        div().size_full().child("A page under the dialog")
    }
}

/// A new window asking `answers` in the kit's dialog.
fn ask(cx: &mut TestAppContext, answers: &[&str]) -> (oneshot::Receiver<usize>, VisualTestContext) {
    cx.update(|cx| {
        ui_kit::bind_keys(cx);
        ui_kit::prompt::install(|_| palette(), cx);
    });
    let (_, vcx) = cx.add_window_view(|_, _| Page);
    vcx.simulate_resize(size(px(600.), px(400.)));
    let answers = answers.to_vec();
    let rx = vcx.update(|window, cx| {
        let detail = "Its folder and notes stay where they are.";
        window.prompt(
            PromptLevel::Warning,
            "Remove docs?",
            Some(detail),
            &answers,
            cx,
        )
    });
    vcx.run_until_parked();
    (rx, vcx.clone())
}

#[gpui::test]
fn a_click_gives_its_answer_and_the_main_answer_is_last(cx: &mut TestAppContext) {
    let (mut rx, mut cx) = ask(cx, &["Remove", "Cancel"]);
    let main = bounds(&mut cx, "prompt-0").unwrap();
    let other = bounds(&mut cx, "prompt-1").unwrap();
    assert!(
        main.left() > other.right(),
        "the main answer sits at the right end"
    );
    click(&mut cx, "prompt-1");
    assert_eq!(rx.try_recv().ok().flatten(), Some(1));
}

#[gpui::test]
fn keys_answer_the_dialog(cx: &mut TestAppContext) {
    let two = &["Remove", "Cancel"][..];
    let cases: [(&[&str], &str, Option<usize>); 6] = [
        (two, "enter", Some(0)),
        (&["Keep mine", "Discard mine", "Cancel"], "escape", Some(2)),
        // With no cancel answer, Escape leaves the question open.
        (&["Try again", "Discard mine"], "escape", None),
        // Tab reaches Cancel first, then the main answer, and wraps; focus stays in the dialog.
        (two, "tab enter", Some(1)),
        (two, "tab tab tab enter", Some(1)),
        (two, "shift-tab enter", Some(0)),
    ];
    for (answers, keys, expected) in cases {
        let (mut rx, mut vcx) = ask(cx, answers);
        for key in keys.split(' ') {
            press(&mut vcx, key);
        }
        assert_eq!(
            rx.try_recv().ok().flatten(),
            expected,
            "{keys} on {answers:?}"
        );
    }
}
