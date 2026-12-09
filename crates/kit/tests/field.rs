mod support;
use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use support::palette;
use ui_kit::{Hint, InputEvent, InputState, Prompt, PromptEvent, field};

struct Harness {
    input: Entity<InputState>,
    changes: usize,
}

impl Render for Harness {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(field(&self.input, &palette(), window, cx))
    }
}

#[gpui::test]
fn typing_in_the_field_changes_its_value_and_says_so(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_base::init(cx);
        ui_kit::bind_keys(cx);
    });
    let (h, cx) = cx.add_window_view(|window, cx| {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter"));
        cx.subscribe(&input, |h: &mut Harness, _, e: &InputEvent, _| {
            if matches!(e, InputEvent::Change) {
                h.changes += 1;
            }
        })
        .detach();
        input.update(cx, |i, cx| i.focus(window, cx));
        Harness { input, changes: 0 }
    });
    cx.simulate_resize(size(px(300.), px(100.)));
    cx.simulate_input("oat");
    cx.run_until_parked();
    let (value, changes) = h.read_with(cx, |h, cx| (h.input.read(cx).value(), h.changes));
    assert_eq!(value.as_ref(), "oat");
    assert_eq!(changes, 3);
}

struct Asked {
    prompt: Entity<Prompt>,
    answers: Vec<PromptEvent>,
}

impl Render for Asked {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(ui_kit::field::prompt(&self.prompt, &palette(), cx))
    }
}

fn ask<'a>(
    cx: &'a mut TestAppContext,
    text: &'static str,
) -> (Entity<Asked>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_base::init(cx);
        ui_kit::bind_keys(cx);
    });
    let (h, cx) = cx.add_window_view(|window, cx| {
        let hint = Hint::new("Note title", "create", "discard");
        let prompt = cx.new(|cx| Prompt::new(text, hint, window, cx));
        cx.subscribe(&prompt, |h: &mut Asked, _, e: &PromptEvent, _| {
            h.answers.push(e.clone())
        })
        .detach();
        Asked {
            prompt,
            answers: Vec::new(),
        }
    });
    cx.simulate_resize(size(px(400.), px(100.)));
    cx.run_until_parked();
    (h, cx)
}

fn answers(h: &Entity<Asked>, cx: &mut VisualTestContext) -> Vec<PromptEvent> {
    cx.run_until_parked();
    h.read_with(cx, |h, _| h.answers.clone())
}

#[gpui::test]
fn enter_gives_the_text_typed_over_the_start_trimmed_and_a_prompt_answers_once(
    cx: &mut TestAppContext,
) {
    let (h, cx) = ask(cx, "Old");
    cx.simulate_input("  Plan ");
    cx.simulate_keystrokes("enter");
    let commit = vec![PromptEvent::Commit("Plan".into())];
    assert_eq!(
        answers(&h, cx),
        commit,
        "the start replaced, the text trimmed"
    );
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| window.blur(cx));
    assert_eq!(answers(&h, cx), commit, "it answers once");
}

#[gpui::test]
fn escape_cancels_a_prompt_and_leaving_it_after_gives_nothing(cx: &mut TestAppContext) {
    let (h, cx) = ask(cx, "");
    cx.simulate_input("Plan");
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.blur(cx));
    assert_eq!(answers(&h, cx), [PromptEvent::Cancel]);
}
