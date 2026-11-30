//! A page laid out again after each edit draws what a page opened fresh on the same text draws: random keys, typing, undo and redo, each made on the editor alone too, whose text and selection the fresh page opens with.
mod common;
use common::{app, open};
use gpui::{Bounds, Entity, Focusable, Modifiers, Pixels, VisualTestContext, point, px};
use note_page::TextPage;
use org_text::{Dir, Selection, TextEditor, Unit};
use testkit::{Rng, random};

/// What a page draws: rows, their texts, blocks, quote cards, pastels, the selection and where the caret's offset is.
#[derive(Debug)]
struct Drawn {
    rows: Vec<(Pixels, Pixels)>,
    lefts: Vec<Pixels>,
    texts: Vec<String>,
    blocks: Vec<(Pixels, Pixels)>,
    quotes: Vec<[Pixels; 3]>,
    pills: Vec<Near>,
    /// Chips in the page: states, tags in their column, settings' keys.
    chips: Vec<Bounds<Pixels>>,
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
        quotes: v.quote_cards(),
        pills: in_page(v, v.pills_drawn()),
        chips: v.chip_boxes(),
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
            && (a.pills == b.pills && a.chips == b.chips)
            && (a.selection == b.selection && a.caret == b.caret)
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
        .or_else(|| {
            let n = a
                .lefts
                .iter()
                .zip(&b.lefts)
                .take_while(|(x, y)| x == y)
                .count();
            first("row's left", &a.lefts, &b.lefts)
                .map(|d| format!("{d} in row {:?}", a.texts.get(n)))
        })
        .or_else(|| first("row text", &a.texts, &b.texts))
        .or_else(|| first("block", &a.blocks, &b.blocks))
        .or_else(|| first("quote", &a.quotes, &b.quotes))
        .or_else(|| first("pill", &a.pills, &b.pills))
        .or_else(|| first("chip", &a.chips, &b.chips))
        .or_else(|| first("selection", &a.selection, &b.selection))
        .unwrap_or_else(|| format!("caret {:?} against fresh {:?}", a.caret, b.caret))
}

/// A new page on `text` in the window of `view`, with the selection `sel` as it is.
fn reopen(view: &Entity<TextPage>, cx: &mut VisualTestContext, text: &str, sel: Selection) {
    view.update(cx, |v, cx| {
        *v = TextPage::new(text, cx);
        v.editor.sel = sel;
        cx.notify();
    });
    cx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
}

/// Text that moves blocks into and out of lists, opens and closes quotes, adds blank lines, and adds settings, tags, and drawer fences.
const INSERTIONS: [&str; 17] = [
    "#+author: x\n",
    "#+title: ",
    " :t:u:",
    ":PROPERTIES:\n",
    ":END:\n",
    "\n",
    "\n\n",
    "  ",
    "- ",
    "#+begin_quote\n",
    "#+end_quote\n",
    "#+begin_center\n",
    "#+end_center\n",
    "x",
    " ",
    "y z",
    "  - item\n",
];

/// Settings blocks to start a note with: a title, keys, a date, file tags, and the file's property drawer.
const SETTINGS: [&str; 3] = [
    "#+title: Trip\n#+author: me\n#+date: <2026-11-28 Sat>\n#+filetags: :a:bb:\n\n",
    ":PROPERTIES:\n:ID: 1\n:END:\n#+title: A title long enough to wrap onto a second row of the column when it opens\n",
    "#+author: me\n\n#+filetags: :one:two:three:four:five:six:seven:eight:nine:ten:eleven:twelve:\n",
];

/// A note of pieces that put the page to work: a settings block, lists with blank lines in them, nested quotes, long code blocks with rows of their own height, runs of short paragraphs that take a long code block thousands of pixels down, headings with tags and property drawers, wrapping paragraphs, and excerpts of real Org.
fn document(rng: &mut Rng, seeds: &[String]) -> String {
    let mut out = String::new();
    if rng.one_in(2) {
        out.push_str(SETTINGS[rng.below(SETTINGS.len())]);
    }
    for n in 0..2 + rng.below(5) {
        let piece = match if n == 0 && rng.one_in(3) { 6 } else { rng.below(7) } {
            6 => format!(
                "{}#+begin_src text\n{}#+end_src\n",
                "x\n\n".repeat(20 + rng.below(40)),
                "x\n".repeat(150 + rng.below(150))
            ),
            0 => "- a\n\n  t1\n\n\n  t2\n- b\n  - c\n\n  more under b\n".to_owned(),
            1 => "#+begin_quote\nq1\n#+begin_center\nc\n#+end_center\nq2\n#+end_quote\n".to_owned(),
            2 => format!(
                "#+begin_src text\n{}#+end_src\n",
                "  a line of code\n".repeat(10 + rng.below(250))
            ),
            3 => "* A heading :tag:\n:PROPERTIES:\n:ID: 2\n:END:\nA paragraph that runs on long enough to wrap onto a second row of the column when it is laid out.\n** A heading whose title runs on long enough to push its tags below it :x:yy:\n".to_owned(),
            4 => random::document(rng, 6),
            _ => seeds[rng.below(seeds.len())].clone(),
        };
        out.push_str(&piece);
        out.push_str(["", "\n", "\n\n"][rng.below(3)]);
    }
    out
}

/// `s` typed on `model` a character at a time, as input reaches the page.
fn typed(model: &mut TextEditor, s: &str) {
    for c in s.chars() {
        model.type_text(c.encode_utf8(&mut [0; 4]));
    }
}

/// Backspace or Delete on the page and on `model`, half the time at the start of a line, where it takes indentation, markers, and blank lines.
fn delete(
    rng: &mut Rng,
    (view, cx): (&Entity<TextPage>, &mut VisualTestContext),
    model: &mut TextEditor,
) -> String {
    let text = model.text().to_owned();
    let back = rng.one_in(2);
    if rng.one_in(2) {
        let starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(n, _)| n + 1))
            .collect();
        let at = (starts[rng.below(starts.len())] + usize::from(back)).min(text.len());
        view.update(cx, |v, cx| v.set_caret(at, cx));
        model.set_selection(Selection::caret(at));
    }
    let (key, dir) = if back {
        ("backspace", Dir::Back)
    } else {
        ("delete", Dir::Forward)
    };
    cx.simulate_keystrokes(key);
    model.delete(dir, Unit::Grapheme);
    format!("{key} at {}", model.sel.head)
}

/// One random action on the page, as a person makes it, and the same on `model`, the editor alone.
fn act(
    rng: &mut Rng,
    (view, cx): (&Entity<TextPage>, &mut VisualTestContext),
    model: &mut TextEditor,
    (seeds, oracle): (&[String], Oracle),
) -> String {
    let text = model.text().to_owned();
    let caret = |at: usize, cx: &mut VisualTestContext, model: &mut TextEditor| {
        view.update(cx, |v, cx| v.set_caret(at, cx));
        model.set_selection(Selection::caret(at));
    };
    match rng.below(14) {
        0..=2 => {
            let s = ["x", " ", "*", "y z"][rng.below(4)];
            cx.simulate_input(s);
            typed(model, s);
            format!("type {s:?}")
        }
        3 => {
            let s = match rng.below(3) {
                0 => random::insertion(rng, seeds),
                _ => INSERTIONS[rng.below(INSERTIONS.len())].to_owned(),
            };
            let (at, s) = match rng.below(4) {
                0 => (0, "\n".repeat(1 + rng.below(3))),
                _ => (random::boundary(rng, &text), s),
            };
            caret(at, cx, model);
            cx.simulate_input(&s);
            typed(model, &s);
            format!("input {s:?} at {}", model.sel.head)
        }
        4 | 5 => delete(rng, (view, cx), model),
        6 => {
            let undo = rng.one_in(2);
            cx.simulate_keystrokes(if undo { "ctrl-z" } else { "ctrl-shift-z" });
            if undo {
                model.undo();
            } else {
                model.redo();
            }
            format!("undo {undo}")
        }
        7 => {
            let back = rng.one_in(2);
            cx.simulate_keystrokes(if back { "left" } else { "right" });
            model.move_caret(
                if back { Dir::Back } else { Dir::Forward },
                Unit::Grapheme,
                false,
            );
            format!("left {back}")
        }
        8 => {
            let r = random::range(rng, &text);
            let sel = Selection {
                anchor: r.start,
                head: r.end,
            };
            view.update(cx, |v, cx| v.select(sel, cx));
            model.set_selection(sel);
            format!("select {r:?}")
        }
        10 => vertical(rng, (view, cx), model, oracle),
        11 => click(rng, (view, cx), model, oracle.0),
        12 => scroll(rng, cx),
        13 => keywords_above(rng, (view, cx), model),
        _ => {
            let at = random::boundary(rng, &text);
            caret(at, cx, model);
            format!("caret {at}")
        }
    }
}

/// Keyword lines put in at the top of the note or between its first lines in one edit, as a paste puts them, while the caret stays where it was, as another edit, such as undo, leaves it: settings and titles that change their role without the caret near them.
fn keywords_above(
    rng: &mut Rng,
    (view, cx): (&Entity<TextPage>, &mut VisualTestContext),
    model: &mut TextEditor,
) -> String {
    const LINES: [&str; 5] = [
        "#+title: B\n",
        "#+author: x\n",
        "#+name: n\n",
        "#+title: C\n#+date: today\n",
        "#+caption[a short one]: c\n",
    ];
    let s = LINES[rng.below(LINES.len())];
    let text = model.text().to_owned();
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(n, _)| n + 1))
        .take(4)
        .filter(|&n| n <= text.len())
        .collect();
    let at = starts[rng.below(starts.len())];
    let keep = model.sel;
    let moved = |o: usize| if o >= at { o + s.len() } else { o };
    let after = Selection {
        anchor: moved(keep.anchor),
        head: moved(keep.head),
    };
    model.set_selection(Selection::caret(at));
    model.type_text(s);
    model.set_selection(after);
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(at));
        v.editor.type_text(s);
        v.select(after, cx);
    });
    format!("{s:?} at {at}, the caret kept at {}", after.head)
}

/// A turn of the wheel over the middle of the window, up or down: it moves no text.
fn scroll(rng: &mut Rng, cx: &mut VisualTestContext) -> String {
    let dy = px(rng.below(1200) as f32 - 600.);
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: point(px(450.), px(400.)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), dy)),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    format!("scroll {dy:?}")
}

/// A fresh page in its own window, and whether the last action was Up or Down, which a fresh page cannot repeat: it keeps no column from the keys before.
type Oracle<'a> = ((&'a Entity<TextPage>, &'a mut VisualTestContext), bool);

/// The window point of the top left of the page's text column.
fn origin(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> gpui::Point<Pixels> {
    view.read_with(cx, |v, _| {
        let (top, h) = v.rows()[0];
        v.row_point(0, px(0.)).expect("a row") - point(px(0.), top + h / 2.)
    })
}

/// Where the same press or keys take the caret on a fresh page on the editor alone's text and selection: the destination the page must reach, found apart from its layout. `act` presses at `at`, a point in the page.
fn destination(
    (fresh, cx): (&Entity<TextPage>, &mut VisualTestContext),
    (model, scroll): (&TextEditor, Pixels),
    act: impl FnOnce(&mut VisualTestContext, gpui::Point<Pixels>),
) -> Selection {
    reopen(fresh, cx, model.text(), model.sel);
    cx.run_until_parked();
    fresh.update(cx, |v, cx| v.scroll_to(scroll, cx));
    cx.run_until_parked();
    let at = origin(fresh, cx);
    act(cx, at);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    fresh.read_with(cx, |v, _| v.editor.sel)
}

/// Up or Down: the caret goes where it goes on a fresh page, unless the last action was Up or Down too, whose column only the page keeps.
fn vertical(
    rng: &mut Rng,
    (view, cx): (&Entity<TextPage>, &mut VisualTestContext),
    model: &mut TextEditor,
    (fresh, after_vertical): Oracle,
) -> String {
    let key = ["up", "down"][rng.below(2)];
    let scroll = view.read_with(cx, |v, _| v.scrolled());
    let want = (!after_vertical)
        .then(|| destination(fresh, (model, scroll), |cx, _| cx.simulate_keystrokes(key)));
    cx.simulate_keystrokes(key);
    let got = follow(view, cx, model);
    if let Some(want) = want {
        assert_eq!(got, want, "{key} from {:?}", model.sel);
    }
    model.set_selection(got);
    format!("{key} to {}", got.head)
}

/// What the page holds after a key or a click that only moves: the same text as the editor alone, and the selection.
fn follow(view: &Entity<TextPage>, cx: &mut VisualTestContext, model: &TextEditor) -> Selection {
    cx.run_until_parked();
    let (text, sel) = view.read_with(cx, |v, _| (v.text().to_owned(), v.editor.sel));
    assert_eq!(text, model.text(), "a key or a click that only moves wrote");
    sel
}

/// A click on a random row in view, on its text, chips, keys, or pills, then Escape to close a menu or picker it opened. Nothing is written, and the caret lands where the same click lands on a fresh page. The page is then left with the caret's reveal, not the one the click kept, so a fresh page can draw it.
fn click(
    rng: &mut Rng,
    (view, cx): (&Entity<TextPage>, &mut VisualTestContext),
    model: &mut TextEditor,
    fresh: (&Entity<TextPage>, &mut VisualTestContext),
) -> String {
    let x = px(rng.below(700) as f32);
    let shown: Vec<_> = view.read_with(cx, |v, _| {
        let rows = (0..v.rows().len()).filter_map(|n| Some((n, v.row_point(n, x)?)));
        rows.filter(|(_, p)| p.y > px(0.) && p.y < px(800.))
            .collect()
    });
    if shown.is_empty() {
        return "no row in view".into();
    }
    let (n, p) = shown[rng.below(shown.len())];
    let in_page = p - origin(view, cx);
    let scroll = view.read_with(cx, |v, _| v.scrolled());
    let want = destination(fresh, (model, scroll), |cx, at| {
        cx.simulate_click(at + in_page, Modifiers::none())
    });
    cx.simulate_click(p, Modifiers::none());
    cx.simulate_keystrokes("escape");
    let got = follow(view, cx, model);
    assert_eq!(got, want, "click on row {n} at {x:?} from {:?}", model.sel);
    view.update(cx, |v, cx| v.select(got, cx));
    model.set_selection(got);
    format!("click row {n} at {x:?}")
}

/// What is wrong with the page's layout whatever a fresh page draws: a setting's value outside the value column, or heading tags that do not end at the column's edge.
fn misplaced(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> Option<String> {
    let (values, tags, width) = view.read_with(cx, |v, _| {
        (v.setting_value_xs(), v.heading_tag_ends(), v.column_width())
    });
    let column = px(note_page::style::SETTING_KEYS);
    if let Some(x) = values.iter().find(|x| **x != column) {
        return Some(format!("a setting's value at {x:?}, not {column:?}"));
    }
    (tags.iter().find(|x| **x != width))
        .map(|x| format!("heading tags end at {x:?}, not {width:?}"))
}

#[test]
fn a_page_laid_out_again_draws_what_a_fresh_page_draws() {
    let seeds = testkit::seeds();
    let mut rng = Rng::new(5);
    let (mut a, mut b) = (app(), app());
    let (view, cx) = open(&mut a, "");
    let (fresh, fresh_cx) = open(&mut b, "");
    for case in 0..testkit::cases(48) {
        let start = document(&mut rng, &seeds);
        reopen(&view, cx, &start, Selection::default());
        let mut model = TextEditor::new(start.clone());
        let mut log = Vec::new();
        for step in 0..16 {
            let after_vertical = log
                .last()
                .is_some_and(|l: &String| l.starts_with("up") || l.starts_with("down"));
            let oracle = ((&fresh, &mut *fresh_cx), after_vertical);
            log.push(act(&mut rng, (&view, cx), &mut model, (&seeds, oracle)));
            let page = drawn(&view, cx);
            let (text, sel) = view.read_with(cx, |v, _| (v.text().to_owned(), v.editor.sel));
            let why = if let Some(why) = misplaced(&view, cx) {
                Some(why)
            } else if (text.as_str(), sel) != (model.text(), model.sel) {
                Some(format!(
                    "the page holds {sel:?}, the editor alone {:?}",
                    model.sel
                ))
            } else {
                reopen(&fresh, fresh_cx, model.text(), model.sel);
                let want = drawn(&fresh, fresh_cx);
                (page != want).then(|| difference(&page, &want))
            };
            if let Some(why) = why {
                panic!(
                    "case {case} step {step}: {log:?}\n  start: {start:?}\n  text: {text:?}\n  {why}"
                );
            }
        }
    }
}

/// `text` typed into at `at`, or Backspace pressed, against a fresh page on the text and selection the editor alone leaves, after each of `keys`.
fn typed_as_fresh(text: &str, at: usize, keys: &[&str]) {
    let (mut a, mut b) = (app(), app());
    let (view, cx) = open(&mut a, text);
    let (fresh, fresh_cx) = open(&mut b, "");
    let mut model = TextEditor::new(text);
    view.update(cx, |v, cx| v.set_caret(at, cx));
    model.set_selection(Selection::caret(at));
    for (n, key) in keys.iter().enumerate() {
        if *key == "backspace" {
            cx.simulate_keystrokes(key);
            model.delete(Dir::Back, Unit::Grapheme);
        } else {
            cx.simulate_input(key);
            typed(&mut model, key);
        }
        let page = drawn(&view, cx);
        let held = view.read_with(cx, |v, _| (v.text().to_owned(), v.editor.sel));
        assert_eq!(
            (held.0.as_str(), held.1),
            (model.text(), model.sel),
            "key {n}"
        );
        reopen(&fresh, fresh_cx, model.text(), model.sel);
        let want = drawn(&fresh, fresh_cx);
        assert!(
            page == want,
            "key {n}: {:?}\n  {}",
            model.text(),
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

#[test]
fn keywords_that_an_edit_takes_into_the_settings_are_drawn_as_settings() {
    let text = "#+title: T\nx\n#+author: me\n#+a: 1\n#+b: 2\n#+c: 3\n#+d: 4\n\nBody\n";
    let at = text.find("x").unwrap() + 1;
    typed_as_fresh(text, at, &["backspace", "backspace", "\n", "y"]);
    let text = "#+title: T\n#+author: me\n#+a: 1\n#+b: 2\n#+c: 3\n#+d: 4\n\nBody\n";
    typed_as_fresh(text, text.find("#+a").unwrap(), &["x", "\n", "y"]);
    let text = format!("x\n{text}");
    typed_as_fresh(&text, 1, &["backspace", "x", "backspace"]);
}

#[test]
fn the_title_after_a_deleted_one_becomes_the_page_title() {
    let text = "#+title: A\n#+title: B\n#+author: me\n\nBody\n";
    typed_as_fresh(text, "#+title: A\n".len(), &["backspace", "backspace", "x"]);
    let text = "x\n#+title: A\n#+title: B\n\nBody\n";
    typed_as_fresh(text, 1, &["backspace", "x"]);
}

#[test]
fn a_title_put_in_above_the_page_title_with_the_caret_below_is_drawn_as_fresh() {
    let text = "#+title: A\n#+author: me\n\nBody\n";
    let (mut a, mut b) = (app(), app());
    let (view, cx) = open(&mut a, text);
    let (fresh, fresh_cx) = open(&mut b, "");
    let body = text.find("Body").unwrap() + 2;
    view.update(cx, |v, cx| v.set_caret(body, cx));
    cx.run_until_parked();
    let put = "#+title: B\n";
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(0));
        v.editor.type_text(put);
        v.select(Selection::caret(body + put.len()), cx);
    });
    let page = drawn(&view, cx);
    let (text, sel) = view.read_with(cx, |v, _| (v.text().to_owned(), v.editor.sel));
    reopen(&fresh, fresh_cx, &text, sel);
    let want = drawn(&fresh, fresh_cx);
    assert!(page == want, "{}", difference(&page, &want));
}
