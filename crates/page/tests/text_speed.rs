//! Typing latency on a long note: each keystroke, from the key to the
//! page laid out again, fits in its budget (acceptance scenario 14).
mod common;
use common::{app, open_text};
use org_text::Selection;
use std::time::{Duration, Instant};

/// Keystrokes timed at each place in the note.
const KEYS: usize = 30;

/// One frame at 60 Hz. `docs/architecture.org` ("Speed") says why the
/// test holds the slowest tenth of keystrokes to it.
const FRAME: Duration = Duration::from_millis(16);

/// One section of the synthetic note: 25 lines of the usual mix.
fn section(n: usize) -> String {
    let state = ["TODO ", "DONE ", ""][n % 3];
    format!(
        "* {state}Section {n} about the *harbour* :work:\n\
         SCHEDULED: <2026-11-{day:02} Sat>\n\
         Paragraph {n} talks about [[https://example.com/{n}][a link]], ~code~ and\n\
         /emphasis/ over a second line, with a date <2026-12-{day:02} Tue> in it.\n\
         \n\
         - first item with =verbatim= text\n\
         - [ ] a box to tick\n\
         - [X] a ticked box\n  that goes on\n\
         \n\
         ** Notes on {n}\n\
         #+begin_src rust\n\
         fn main() {{\n    println!(\"{n}\");\n}}\n\
         #+end_src\n\
         \n\
         | Name | Value |\n\
         |------+-------|\n\
         | a    | {n}   |\n\
         \n\
         #+begin_quote\n\
         A quote that runs on for a while.\n\
         #+end_quote\n\
         \n",
        day = n % 28 + 1,
    )
}

/// A 5,000-line note of headings, paragraphs, lists, code, tables, dates and links.
pub fn long_note() -> String {
    let mut note = String::from("#+title: Long note\n\n");
    let mut n = 0;
    while note.lines().count() < 5_000 {
        note.push_str(&section(n));
        n += 1;
    }
    note
}

/// The median keystroke and the one slower than nine in ten, over `KEYS` keys typed at `at`.
fn type_at(text: &str, at: usize) -> (Duration, Duration) {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, text);
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(at));
        cx.notify();
    });
    cx.run_until_parked();
    let mut times = Vec::new();
    for n in 1..=KEYS {
        let start = Instant::now();
        cx.simulate_input("x");
        times.push(start.elapsed());
        let shown = view.read_with(cx, |v, _| v.shown_at(at));
        assert!(shown.starts_with(&"x".repeat(n)), "the page drew key {n}");
    }
    times.sort();
    (times[KEYS / 2], times[KEYS * 9 / 10])
}

#[test]
fn typing_in_a_long_note_fits_in_a_frame() {
    let text = long_note();
    assert!(text.lines().count() >= 5_000);
    let middle = text[text.len() / 2..].find("\nParagraph").unwrap() + text.len() / 2 + 1;
    let places = [
        ("start", text.find("Paragraph").unwrap()),
        ("middle", middle),
        ("end", text.len()),
    ];
    for (name, at) in places {
        let (median, slow) = type_at(&text, at);
        eprintln!("typing at the {name}: median {median:?}, 90th percentile {slow:?}");
        assert!(slow <= FRAME, "typing at the {name} takes {slow:?}");
    }
}
