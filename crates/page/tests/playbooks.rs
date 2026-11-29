//! Playbooks: write and revise notes through the real event path.
mod common;
use common::{app, open, open_text};
use gpui::{Entity, VisualTestContext};
use note_page::{
    PageView,
    play::{Player, Tick},
};

fn play(view: &Entity<PageView>, cx: &mut VisualTestContext, steps: Vec<playbook::Step>) -> Player {
    let mut player = Player::new(steps);
    loop {
        let tick = cx.update(|window, cx| player.tick(view, window, cx));
        cx.run_until_parked();
        if let Tick::Done = tick {
            return player;
        }
    }
}

#[test]
fn headings_playbook() {
    let steps = playbook::parse(include_str!("playbooks/headings.play")).unwrap();
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    let player = play(&view, cx, steps);
    let org = view.read_with(cx, |v, _| v.editor.org());
    assert!(
        player.failures.is_empty(),
        "{}\n\nfinal note:\n{org}",
        player.failures.join("\n---\n")
    );
}

#[test]
fn writing_playbook() {
    let steps = playbook::parse(include_str!("playbooks/writing.play")).unwrap();
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    let player = play(&view, cx, steps);
    let org = view.read_with(cx, |v, _| v.editor.org());
    assert!(
        player.failures.is_empty(),
        "{}\n\nfinal note:\n{org}",
        player.failures.join("\n---\n")
    );
}

fn write_and_revise(src: &str) -> (usize, usize) {
    let original = org_syntax::parse(src);
    let mut steps = playbook::generate::write(&original).steps;
    steps.extend(playbook::generate::revise(&original, 16));
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    let player = play(&view, cx, steps);
    let got = view.read_with(cx, |v, _| v.editor.doc.clone());
    (
        playbook::compare::diff(&original, &got).len(),
        player.failures.len(),
    )
}

#[test]
#[ignore = "legacy page; run explicitly with NOTES_CORPUS"]
fn legacy_page_writes_and_revises_notes() {
    let notes = testkit::notes();
    let mut failed = 0;
    for (i, note) in notes.iter().enumerate() {
        let (blocks, events) = write_and_revise(&note.text);
        if blocks != 0 || events != 0 {
            failed += 1;
            eprintln!(
                "note {}: {blocks} changed blocks, {events} event failures",
                i + 1
            );
        }
    }
    assert_eq!(
        failed,
        0,
        "legacy page: {failed} of {} notes differ",
        notes.len()
    );
}

#[test]
#[ignore = "real notes; make corpus"]
fn corpus_text_source_survives_a_page_edit() {
    for (i, note) in testkit::notes().iter().enumerate() {
        let src = &note.text;
        let mut cx = app();
        let (view, cx) = open_text(&mut cx, src);
        cx.simulate_keystrokes("ctrl-end");
        cx.simulate_input("x");
        assert!(
            view.read_with(cx, |v, _| v.text() == format!("{src}x")),
            "note {} changed outside the edit",
            i + 1
        );
        cx.simulate_keystrokes("ctrl-z");
        assert!(
            view.read_with(cx, |v, _| v.text() == src),
            "note {} did not survive undo",
            i + 1
        );
        if src.is_empty() {
            continue;
        }
        cx.simulate_keystrokes("ctrl-a ctrl-c");
        let copy = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert!(
            copy.as_deref() == Some(src.as_str()),
            "note {} did not survive copy",
            i + 1
        );
    }
}

/// A seeded person writes a note of supported blocks: typos, late fixes,
/// skipped words, undo/redo. The result must equal the note, every seed.
#[test]
fn fuzz_writing_a_note() {
    let src = include_str!("../../testkit/fixed/expedition.org");
    let original = org_syntax::parse(src);
    let seeds: u64 = std::env::var("FUZZ_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4);
    let mut report = String::new();
    for seed in 1..=seeds {
        let script = playbook::generate::write_human(&original, seed, Default::default());
        let mut cx = app();
        let (view, cx) = open(&mut cx, "");
        let player = play(&view, cx, script.steps);
        let got = view.read_with(cx, |v, _| v.editor.doc.clone());
        let diffs = playbook::compare::diff(&original, &got);
        if !diffs.is_empty() || !player.failures.is_empty() {
            report.push_str(&format!(
                "\n== seed {seed}: {} differ, {} player failures\n",
                diffs.len(),
                player.failures.len()
            ));
            for d in diffs.iter().take(6) {
                report.push_str(&format!(
                    "  [{}] expected {:?}\n        got      {:?}\n",
                    d.kind.as_deref().unwrap_or("extra"),
                    d.expected,
                    d.got
                ));
            }
            for f in player.failures.iter().take(4) {
                report.push_str(&format!("  player: {}\n", f.lines().next().unwrap_or("")));
            }
        }
    }
    assert!(
        report.is_empty(),
        "the seeds above fail; each replays alone{report}"
    );
}
