//! `--play` and `--write`: perform a playbook in the open window, visibly.
use crate::shell::Shell;
use folio_doc::Document;
use folio_page::play::{Player, Tick};
use gpui::{AsyncWindowContext, Context, WeakEntity, Window};
use std::time::Duration;

/// What to play, from the command line.
pub struct Playback {
    pub steps: Vec<folio_play::Step>,
    /// The note being rewritten, to compare with at the end.
    pub original: Option<Document>,
    /// Milliseconds between keystrokes.
    pub speed: u64,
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
