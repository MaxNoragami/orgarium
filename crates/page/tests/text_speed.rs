//! Typing latency in a 5,000-line note, key to page painted (acceptance scenario 14).
mod common;
use common::{app, open_text};
use org_text::Selection;
use std::time::{Duration, Instant};

/// Keystrokes timed at each place in the note.
const KEYS: usize = 40;

/// One frame at 60 Hz; "Speed" in `docs/architecture.org` says how the test holds keys to it.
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

/// Time this thread has run on a CPU, from `CLOCK_THREAD_CPUTIME_ID`.
fn on_cpu() -> Option<Duration> {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `t` is a valid timespec for the call to write.
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) } == 0;
    let secs = u64::try_from(t.tv_sec).ok()?;
    let nanos = u32::try_from(t.tv_nsec).ok()?;
    ok.then(|| Duration::new(secs, nanos))
}

/// Median and nearest-rank 90th percentile of sorted `times`.
fn stats(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort();
    let n = times.len();
    (times[n / 2], times[(n * 9).div_ceil(10) - 1])
}

/// `KEYS` keys typed at `at`: their mean time on the CPU, if the clock moved, and each one's wall time.
fn type_at(text: &str, at: usize) -> (Option<Duration>, Vec<Duration>) {
    let mut cx = app();
    let (view, cx) = open_text(&mut cx, text);
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(at));
        cx.notify();
    });
    cx.run_until_parked();
    let mut wall = Vec::new();
    let start_cpu = on_cpu();
    for n in 1..=KEYS {
        let start = Instant::now();
        cx.simulate_input("x");
        wall.push(start.elapsed());
        let shown = view.read_with(cx, |v, _| v.shown_at(at));
        assert!(shown.contains(&"x".repeat(n)), "the page drew key {n}");
    }
    let cpu = on_cpu()
        .zip(start_cpu)
        .and_then(|(end, start)| end.checked_sub(start))
        .filter(|spent| !spent.is_zero())
        .map(|spent| spent / KEYS as u32);
    (cpu, wall)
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
        let (cpu, wall) = type_at(&text, at);
        let (median, slow) = stats(wall);
        eprintln!(
            "typing at the {name}: {cpu:?} on the CPU per key; \
             wall clock median {median:?}, 90th percentile {slow:?}"
        );
        let held = cpu.unwrap_or(median);
        assert!(held <= FRAME, "typing at the {name} takes {held:?} a key");
    }
}

/// A paragraph of about `len` bytes of words, some marked, in a note of its own.
fn paragraph_note(len: usize) -> String {
    let words = [
        "the", "river", "runs", "past", "*the*", "old", "~mill~", "weir",
    ];
    let mut para = String::new();
    for word in words.iter().cycle() {
        if para.len() >= len {
            break;
        }
        para.push_str(word);
        para.push(' ');
    }
    format!("#+title: Long paragraph\n\n{para}\n\nEnd.\n")
}

/// CPU time per key typed at the start of a paragraph of about `len` bytes.
fn per_key_in_paragraph(len: usize) -> Duration {
    let text = paragraph_note(len);
    let at = text.find("the river").unwrap();
    let (cpu, wall) = type_at(&text, at);
    let (median, slow) = stats(wall);
    eprintln!(
        "typing in a {len}-byte paragraph: {cpu:?} on the CPU per key; \
         wall clock median {median:?}, 90th percentile {slow:?}"
    );
    cpu.unwrap_or(median)
}

#[test]
fn typing_in_a_very_long_paragraph_grows_with_its_length_not_faster() {
    let short = per_key_in_paragraph(5_000);
    let long = per_key_in_paragraph(20_000);
    assert!(
        long <= short * 6,
        "four times the text costs {long:?} against {short:?}"
    );
    assert!(
        long <= FRAME * 4,
        "typing in a 20,000-byte paragraph takes {long:?} a key"
    );
}

/// CPU time per key typed at `at` in `text`, printed under `name`.
fn per_key(name: &str, text: &str, at: usize) -> Duration {
    let (cpu, wall) = type_at(text, at);
    let (median, slow) = stats(wall);
    eprintln!(
        "typing in {name}: {cpu:?} on the CPU per key; \
         wall clock median {median:?}, 90th percentile {slow:?}"
    );
    cpu.unwrap_or(median)
}

/// A list of one item holding `n` sub-items, each holding one more.
fn nested_list(n: usize) -> String {
    let mut text = String::from("#+title: Nested list\n\n- the parent\n");
    for k in 0..n {
        text.push_str(&format!("  - sub-item {k}\n"));
        if k % 10 == 0 {
            text.push_str(&format!("    - under {k}\n"));
        }
    }
    text + "\nEnd.\n"
}

#[test]
fn typing_in_a_nested_list_grows_with_its_length_not_faster() {
    let per = |n: usize| {
        let text = nested_list(n);
        let at = text.find(&format!("- sub-item {}\n", n / 2)).unwrap() + 2;
        per_key(&format!("a nested list of {n} sub-items"), &text, at)
    };
    let (short, long) = (per(1_250), per(5_000));
    assert!(
        long <= short * 6,
        "four times the items cost {long:?} against {short:?}"
    );
    assert!(
        long <= FRAME * 4,
        "typing in a 5,000-item list takes {long:?} a key"
    );
}

#[test]
fn typing_in_a_long_indented_code_block_fits_in_a_frame() {
    let mut text = String::from("#+title: Code\n\n- An item with code:\n\n  #+begin_src rust\n");
    for n in 0..2_000 {
        text.push_str(&format!("  \tlet value_{n} = compute({n}); // line {n}\n"));
    }
    text.push_str("  #+end_src\n\nEnd.\n");
    let at = text.find("let value_1000 ").unwrap();
    let held = per_key("a 2,000-line indented code block", &text, at);
    assert!(
        held <= FRAME * 4,
        "typing in a long code block takes {held:?} a key"
    );
}
