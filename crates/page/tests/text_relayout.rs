//! A page laid out again after each edit draws what a page opened fresh on the same text draws: random keys, typing, undo and redo, against a fresh page each step.
mod common;
use common::{app, open};
use gpui::{Bounds, Entity, Focusable, Pixels, VisualTestContext, point, px};
use note_page::TextPage;
use org_text::Selection;
use testkit::{Rng, random};

/// What a page draws: rows, their texts, blocks, quote bars, pastels, the selection and where the caret's offset is.
#[derive(Debug)]
struct Drawn {
    rows: Vec<(Pixels, Pixels)>,
    lefts: Vec<Pixels>,
    texts: Vec<String>,
    blocks: Vec<(Pixels, Pixels)>,
    quotes: Vec<[Pixels; 3]>,
    pills: Vec<Near>,
    selection: Vec<[Pixels; 4]>,
    /// Where the caret's offset is drawn, at the start of a row where a wrap gives it two.
    caret: Vec<Near>,
}

fn drawn(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Drawn {
    cx.run_until_parked();
    view.read_with(cx, |v, _| Drawn {
        rows: v.rows(),
        lefts: v.row_lefts(),
        texts: v.row_texts(),
        blocks: v.block_boxes(),
        quotes: v.quote_bars(),
        pills: in_page(v, v.pills_drawn()),
        selection: v.selection_boxes(),
        caret: in_page(
            v,
            v.point_of(v.editor.sel.head)
                .map(|p| Bounds::new(p, Default::default()))
                .into_iter()
                .collect(),
        ),
    })
}

/// A box drawn in the window, moved into the page: equal to another within a hundredth of a pixel, the rounding that moving it through the scroll brings.
#[derive(Debug)]
struct Near([f32; 4]);

impl PartialEq for Near {
    fn eq(&self, other: &Self) -> bool {
        self.0
            .iter()
            .zip(other.0)
            .all(|(a, b)| (a - b).abs() < 0.01)
    }
}

/// `drawn` moved from the window into the page, wherever the page is scrolled.
fn in_page(v: &TextPage, drawn: Vec<Bounds<Pixels>>) -> Vec<Near> {
    let (top, h) = v.rows()[0];
    let origin = v.row_point(0, px(0.)).expect("a row") - point(px(0.), top + h / 2.);
    let at = f32::from;
    (drawn.into_iter())
        .map(|b| {
            let o = b.origin - origin;
            Near([at(o.x), at(o.y), at(b.size.width), at(b.size.height)])
        })
        .collect()
}

impl PartialEq for Drawn {
    fn eq(&self, b: &Self) -> bool {
        let a = self;
        (a.rows == b.rows && a.lefts == b.lefts && a.texts == b.texts)
            && (a.blocks == b.blocks && a.quotes == b.quotes)
            && (a.pills == b.pills && a.selection == b.selection && a.caret == b.caret)
    }
}

/// The first thing two pages draw differently.
fn difference(a: &Drawn, b: &Drawn) -> String {
    fn first<T: PartialEq + std::fmt::Debug>(what: &str, a: &[T], b: &[T]) -> Option<String> {
        let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        (a.len() != b.len() || n < a.len()).then(|| {
            format!(
                "{what} {n} of {}/{}: {:?} against fresh {:?}",
                a.len(),
                b.len(),
                a.get(n),
                b.get(n)
            )
        })
    }
    first("row", &a.rows, &b.rows)
        .or_else(|| first("row's left", &a.lefts, &b.lefts))
        .or_else(|| first("row text", &a.texts, &b.texts))
        .or_else(|| first("block", &a.blocks, &b.blocks))
        .or_else(|| first("quote", &a.quotes, &b.quotes))
        .or_else(|| first("pill", &a.pills, &b.pills))
        .or_else(|| first("selection", &a.selection, &b.selection))
        .unwrap_or_else(|| format!("caret {:?} against fresh {:?}", a.caret, b.caret))
}

/// A new page on `text` in the window of `view`, with `sel`.
fn reopen(view: &Entity<TextPage>, cx: &mut VisualTestContext, text: &str, sel: Selection) {
    view.update(cx, |v, cx| {
        *v = TextPage::new(text, cx);
        v.editor.set_selection(sel);
        cx.notify();
    });
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
}

/// One random action on the page, as a person makes it.
fn act(
    rng: &mut Rng,
    view: &Entity<TextPage>,
    cx: &mut VisualTestContext,
    seeds: &[String],
) -> String {
    let text = view.read_with(cx, |v, _| v.text().to_owned());
    match rng.below(10) {
        0..=2 => {
            let s = ["x", " ", "*", "y z"][rng.below(4)];
            cx.simulate_input(s);
            format!("type {s:?}")
        }
        3 => {
            let s = random::insertion(rng, seeds);
            cx.simulate_input(&s);
            format!("input {s:?}")
        }
        4 => {
            let keys = ["backspace", "delete", "enter", "tab", "shift-tab"][rng.below(5)];
            cx.simulate_keystrokes(keys);
            keys.into()
        }
        5 => {
            let keys = ["ctrl-z", "ctrl-shift-z"][rng.below(2)];
            cx.simulate_keystrokes(keys);
            keys.into()
        }
        6 => {
            let keys = ["up", "down", "left", "right", "end", "home"][rng.below(6)];
            cx.simulate_keystrokes(keys);
            keys.into()
        }
        7 => {
            let r = random::range(rng, &text);
            view.update(cx, |v, cx| {
                v.editor.set_selection(Selection {
                    anchor: r.start,
                    head: r.end,
                });
                cx.notify();
            });
            format!("select {r:?}")
        }
        _ => {
            let at = random::boundary(rng, &text);
            view.update(cx, |v, cx| v.set_caret(at, cx));
            format!("caret {at}")
        }
    }
}

#[test]
fn a_page_laid_out_again_draws_what_a_fresh_page_draws() {
    let seeds = testkit::seeds();
    let mut rng = Rng::new(5);
    let (mut a, mut b) = (app(), app());
    let (view, cx) = open(&mut a, "");
    let (fresh, fresh_cx) = open(&mut b, "");
    for case in 0..testkit::cases(24) {
        let parts = 2 + rng.below(6);
        let start: String = (0..parts)
            .map(|_| match rng.below(3) {
                0 => random::document(&mut rng, 6),
                _ => seeds[rng.below(seeds.len())].clone(),
            })
            .collect();
        reopen(&view, cx, &start, Selection::default());
        let mut log = Vec::new();
        for step in 0..16 {
            log.push(act(&mut rng, &view, cx, &seeds));
            let page = drawn(&view, cx);
            let (text, sel) = view.read_with(cx, |v, _| (v.text().to_owned(), v.editor.sel));
            reopen(&fresh, fresh_cx, &text, sel);
            let want = drawn(&fresh, fresh_cx);
            assert!(
                page == want,
                "case {case} step {step}: {log:?}\n  text: {text:?}\n  {}",
                difference(&page, &want)
            );
        }
    }
}

/// `text` typed into at `at`, against a fresh page on the text it leaves, after each of `keys`.
fn typed_as_fresh(text: &str, at: usize, keys: &[&str]) {
    let (mut a, mut b) = (app(), app());
    let (view, cx) = open(&mut a, text);
    let (fresh, fresh_cx) = open(&mut b, "");
    view.update(cx, |v, cx| v.set_caret(at, cx));
    for (n, key) in keys.iter().enumerate() {
        cx.simulate_input(key);
        let page = drawn(&view, cx);
        let (text, sel) = view.read_with(cx, |v, _| (v.text().to_owned(), v.editor.sel));
        reopen(&fresh, fresh_cx, &text, sel);
        let want = drawn(&fresh, fresh_cx);
        assert!(
            page == want,
            "key {n}: {text:?}\n  {}",
            difference(&page, &want)
        );
    }
}

#[test]
fn text_that_a_blank_line_takes_out_of_a_list_moves_left() {
    typed_as_fresh("- a\n\n  t1\n\n  t2\n- b\n", 4, &["\n"]);
}

#[test]
fn typing_in_a_quote_inside_a_quote_keeps_both_bars() {
    let text = "#+begin_quote\n#+begin_center\nbody\n#+end_center\n#+end_quote\n\nafter\n";
    typed_as_fresh(text, text.find("body").unwrap() + 2, &["x", "\n", "y"]);
}

#[test]
fn a_line_added_above_a_long_code_block_moves_it_where_a_fresh_page_puts_it() {
    let text = format!(
        "{}#+begin_src text\n{}#+end_src\n\nafter\n",
        "x\n\n".repeat(47),
        "x\n".repeat(250)
    );
    typed_as_fresh(&text, 0, &["\n", "\n"]);
}
