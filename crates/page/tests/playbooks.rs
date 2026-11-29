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

/// Notes from the corpus to write from scratch and revise. Read at test
/// time from `NOTES_CORPUS` folders (default `~/notes:~/uni`), never stored.
/// Slow, so run on demand (`make corpus`), one test per note, in parallel;
/// each fails until its note comes back exactly.
fn corpus_note(rel: &str) -> Option<String> {
    let roots = std::env::var("NOTES_CORPUS").unwrap_or_else(|_| {
        let home = std::env::var("HOME").unwrap_or_default();
        format!("{home}/notes:{home}/uni")
    });
    roots
        .split(':')
        .find_map(|r| std::fs::read_to_string(std::path::Path::new(r).join(rel)).ok())
}

fn write_and_revise(rel: &str) {
    let Some(src) = corpus_note(rel) else {
        eprintln!("{rel}: not found, skipped");
        return;
    };
    let original = org_syntax::parse(&src);
    let mut steps = playbook::generate::write(&original).steps;
    steps.extend(playbook::generate::revise(&original, 16));
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    let player = play(&view, cx, steps);
    let got = view.read_with(cx, |v, _| v.editor.doc.clone());
    let diffs = playbook::compare::diff(&original, &got);
    let mut report = format!(
        "== {rel}: {} blocks, {} differ, {} player failures\n",
        original.blocks.len(),
        diffs.len(),
        player.failures.len()
    );
    for d in diffs.iter().take(10) {
        report.push_str(&format!(
            "  [{}] expected {:?}\n        got      {:?}\n",
            d.kind.as_deref().unwrap_or("-"),
            d.expected,
            d.got
        ));
    }
    for f in player.failures.iter().take(5) {
        report.push_str(&format!("  player: {}\n", f.lines().next().unwrap_or("")));
    }
    eprintln!("{report}");
    assert!(diffs.is_empty() && player.failures.is_empty(), "{report}");
}

macro_rules! corpus {
    ($($name:ident: $rel:literal,)*) => {
        const CORPUS: &[&str] = &[$($rel),*];
        $(
            #[test]
            #[ignore = "slow; make corpus"]
            fn $name() {
                write_and_revise($rel);
            }
        )*
    };
}

corpus! {
    corpus_kant_synthesis: "zettel/philosophy/kant_synthesis.org",
    corpus_worldview: "zettel/philosophy/worldview.org",
    corpus_oop: "zettel/oop/oop.org",
    corpus_uni_sem3: "archive/uni_sem3.org",
    corpus_database_design: "zettel/db/20250123114824-database_design.org",
    corpus_lab1: "aa_labs/lab1/lab1.org",
}

#[test]
#[ignore = "real notes; make corpus"]
fn corpus_text_source_survives_a_page_edit() {
    for rel in CORPUS {
        let Some(src) = corpus_note(rel) else {
            eprintln!("{rel}: not found, skipped");
            continue;
        };
        let mut cx = app();
        let (view, cx) = open_text(&mut cx, &src);
        cx.simulate_keystrokes("ctrl-end");
        cx.simulate_input("x");
        assert_eq!(
            view.read_with(cx, |v, _| v.text().to_owned()),
            format!("{src}x"),
            "{rel}"
        );
        cx.simulate_keystrokes("ctrl-z ctrl-a ctrl-c");
        let copy = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert_eq!(copy.as_deref(), Some(src.as_str()), "{rel}");
    }
}

/// A seeded person writes a note of supported blocks: typos, late fixes,
/// skipped words, undo/redo. The result must equal the note, every seed.
#[test]
fn fuzz_writing_a_note() {
    let src = include_str!("playbooks/notes/expedition.org");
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
