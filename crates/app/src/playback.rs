//! `--play` and `--write`: perform a playbook in the open window, visibly.
//! A development tool, built only with the `dev-playback` feature:
//! `cargo run --features dev-playback -- --play SCRIPT NOTE`.
use crate::fail;
use crate::shell::Shell;
use folio_doc::Document;
use folio_page::play::{Player, Tick};
use gpui::{AsyncWindowContext, Context, WeakEntity, Window};
use std::path::PathBuf;
use std::time::Duration;

/// What to play, from the command line.
pub struct Playback {
    pub steps: Vec<folio_play::Step>,
    /// The note being rewritten, to compare with at the end.
    pub original: Option<Document>,
    /// Milliseconds between keystrokes.
    pub speed: u64,
}

const USAGE: &str = "usage: folio NOTE.org
       folio --play SCRIPT.play NOTE.org [--speed MS]
       folio --write SOURCE.org NOTE.org [--speed MS]

--play performs a playbook in the window; --write types SOURCE from
scratch and revises it. Both write into NOTE, which must be new or empty.";

/// Parse the command line into the note to open and an optional playback.
pub fn args() -> (PathBuf, Option<Playback>) {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut speed = 35;
    if let Some(i) = args.iter().position(|a| a == "--speed") {
        speed = args
            .get(i + 1)
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| fail(USAGE));
        args.drain(i..i + 2);
    }
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_else(|e| fail(format!("{p}: {e}")));
    let (note, playback) = match args.as_slice() {
        [note] => (note.clone(), None),
        [flag, script, note] if flag == "--play" => {
            let steps = folio_play::parse(&read(script)).unwrap_or_else(|e| fail(e));
            (
                note.clone(),
                Some(Playback {
                    steps,
                    original: None,
                    speed,
                }),
            )
        }
        [flag, source, note] if flag == "--write" => {
            let original = folio_org::parse(&read(source));
            let mut steps = folio_play::generate::write(&original).steps;
            steps.extend(folio_play::generate::revise(&original, 16));
            (
                note.clone(),
                Some(Playback {
                    steps,
                    original: Some(original),
                    speed,
                }),
            )
        }
        _ => fail(USAGE),
    };
    let path = PathBuf::from(note);
    if playback.is_some() && std::fs::read_to_string(&path).is_ok_and(|s| !s.trim().is_empty()) {
        fail(format!(
            "{}: playback writes into the note; use a new or empty one",
            path.display()
        ));
    }
    (path, playback)
}

impl Shell {
    pub fn play(&mut self, playback: Playback, window: &mut Window, cx: &mut Context<Self>) {
        let Playback {
            steps,
            original,
            speed,
        } = playback;
        let mut player = Player::new(steps);
        player.key_delay = speed;
        cx.spawn_in(
            window,
            async move |shell: WeakEntity<Shell>, cx: &mut AsyncWindowContext| {
                // Let the window appear and lay out first.
                cx.background_executor()
                    .timer(Duration::from_millis(800))
                    .await;
                let mut said = 0;
                loop {
                    // Dispatch at window level with nothing borrowed: input
                    // makes the page notify the shell (autosave, navigation).
                    let Ok(page) = shell.read_with(cx, |s, _| s.page_entity()) else {
                        return;
                    };
                    let Ok(tick) = cx.update(|window, cx| player.tick(&page, window, cx)) else {
                        return;
                    };
                    for line in &player.log[said..] {
                        eprintln!("· {line}");
                    }
                    said = player.log.len();
                    match tick {
                        Tick::Next(ms) => {
                            cx.background_executor()
                                .timer(Duration::from_millis(ms))
                                .await
                        }
                        Tick::Done => break,
                    }
                }
                for f in &player.failures {
                    eprintln!("✗ {f}");
                }
                let Some(original) = original else {
                    eprintln!("done: {} failed checks", player.failures.len());
                    return;
                };
                let got = shell
                    .read_with(cx, |shell, cx| {
                        shell.page_entity().read(cx).editor.doc.clone()
                    })
                    .ok();
                let diffs = got
                    .map(|g| folio_play::compare::diff(&original, &g))
                    .unwrap_or_default();
                for d in &diffs {
                    eprintln!(
                        "✗ [{}] expected {:?}\n           got {:?}",
                        d.kind.as_deref().unwrap_or("extra"),
                        d.expected,
                        d.got
                    );
                }
                eprintln!(
                    "done: {} blocks differ, {} failed checks",
                    diffs.len(),
                    player.failures.len()
                );
            },
        )
        .detach();
    }
}
