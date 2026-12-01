//! Everything shown can be copied, chips and pills included: a span copied at random, cut, and pasted back gives the same Org text and draws the same rows, chips, and pills as a page opened fresh on that text.
mod common;
use common::{app, open};
use gpui::{Bounds, Entity, Pixels, VisualTestContext};
use note_page::TextPage;
use org_text::Selection;
use testkit::{Rng, random};

const NOTE: &str = "#+title: Spans\n#+filetags: :one:two:\n\n\
* TODO [#B] Pack the [[id:x][bags]] :trip:\nSCHEDULED: <2026-11-28 Sat 09:00>\n:PROPERTIES:\n:ID: s\n:END:\n\
Meet *Ana* at <2026-12-01 Tue 10:00-11:30> or [2026-12-02 Wed], ~code~ and =v=.\n\n\
- [ ] first <2026-12-03 Thu>\n- [X] second\n  1. deeper\n\n\
#+begin_quote\nSaid /so/.\n#+end_quote\n\n** DONE Done :x:y:\nCLOSED: [2026-11-30 Mon 12:00]\n";

/// What the page draws: each row's text and top, the chips, and the pills.
type Drawn = (
    Vec<String>,
    Vec<(Pixels, Pixels)>,
    Vec<Bounds<Pixels>>,
    Vec<Bounds<Pixels>>,
);

fn drawn(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Drawn {
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        (v.row_texts(), v.rows(), v.chip_boxes(), v.pills_drawn())
    })
}

fn select(view: &Entity<TextPage>, cx: &mut VisualTestContext, sel: Selection) {
    view.update(cx, |v, cx| v.select(sel, cx));
    cx.run_until_parked();
}

/// What a page opened fresh on `org`, with the caret at `at`, draws.
fn fresh(org: &str, at: usize) -> Drawn {
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    select(&view, cx, Selection::caret(at));
    drawn(&view, cx)
}

#[test]
fn a_span_cut_and_pasted_back_is_the_same_org_and_draws_the_same() {
    let mut rng = Rng::new(10);
    for case in 0..testkit::cases(24) {
        let span = random::range(&mut rng, NOTE);
        let mut cx = app();
        let (view, cx) = open(&mut cx, NOTE);
        let sel = Selection {
            anchor: span.start,
            head: span.end,
        };
        select(&view, cx, sel);
        // An end inside a closed pill moves to its edge, as a click or a key would put it; the span is what is selected.
        let span = view.read_with(cx, |v, _| v.editor.sel.range());
        if span.is_empty() {
            continue;
        }
        cx.simulate_keystrokes("ctrl-c");
        let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        let what = format!("case {case}, span {span:?}");
        assert_eq!(copied.as_deref(), Some(&NOTE[span.clone()]), "{what}: copy");
        cx.simulate_keystrokes("ctrl-x");
        let cut = view.read_with(cx, |v, _| v.text().to_owned());
        assert_eq!(
            cut,
            format!("{}{}", &NOTE[..span.start], &NOTE[span.end..]),
            "{what}: cut"
        );
        cx.simulate_keystrokes("ctrl-v");
        let back = view.read_with(cx, |v, _| v.text().to_owned());
        assert_eq!(back, NOTE, "{what}: pasted back");
        let head = view.read_with(cx, |v, _| v.editor.sel);
        assert_eq!(
            head,
            Selection::caret(span.end),
            "{what}: the caret after the paste"
        );
        assert_eq!(
            drawn(&view, cx),
            fresh(NOTE, span.end),
            "{what}: drawn as a fresh page"
        );
    }
}

#[test]
fn every_chip_and_pill_copied_alone_pastes_back_as_itself() {
    let widgets = [
        "TODO",
        "[#B]",
        ":trip:",
        "[[id:x][bags]]",
        "SCHEDULED: <2026-11-28 Sat 09:00>",
        "<2026-12-01 Tue 10:00-11:30>",
        "[2026-12-02 Wed]",
        "[ ]",
        "[X]",
        ":one:two:",
        "*Ana*",
        "~code~",
        "=v=",
        ":x:y:",
        "CLOSED: [2026-11-30 Mon 12:00]",
    ];
    for w in widgets {
        let at = NOTE.find(w).unwrap();
        let mut cx = app();
        let (view, cx) = open(&mut cx, NOTE);
        let sel = Selection {
            anchor: at,
            head: at + w.len(),
        };
        select(&view, cx, sel);
        let range = view.read_with(cx, |v, _| v.editor.sel.range());
        assert_eq!(range, at..at + w.len(), "{w} is selected whole");
        cx.simulate_keystrokes("ctrl-c ctrl-x");
        let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert_eq!(copied.as_deref(), Some(w), "{w} copies as its Org");
        cx.simulate_keystrokes("ctrl-v");
        assert_eq!(view.read_with(cx, |v, _| v.text().to_owned()), NOTE, "{w}");
        assert_eq!(
            drawn(&view, cx),
            fresh(NOTE, at + w.len()),
            "{w} draws as before"
        );
    }
}
