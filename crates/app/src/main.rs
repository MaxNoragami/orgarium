//! Folio: open an Org note and edit it.
mod playback;
mod shell;

use playback::Playback;

use gpui::{
    App, AppContext, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, px, size,
};
use shell::{GoBack, Quit, SaveNow, Shell};
use std::path::PathBuf;

const USAGE: &str = "usage: folio NOTE.org
       folio --play SCRIPT.play NOTE.org [--speed MS]
       folio --write SOURCE.org NOTE.org [--speed MS]

--play performs a playbook in the window; --write types SOURCE from
scratch and revises it. Both write into NOTE, which must be new or empty.";

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("folio: {msg}");
    std::process::exit(2);
}

/// Parse the command line into the note to open and an optional playback.
fn args() -> (PathBuf, Option<Playback>) {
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

fn main() {
    let (path, playback) = args();
    if let Err(e) = std::fs::metadata(&path).and_then(|_| std::fs::read_to_string(&path))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("folio: {}: {e}", path.display());
        std::process::exit(1);
    }
    gpui_platform::application().run(move |cx: &mut App| {
        folio_page::init(cx);
        let m = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        cx.bind_keys([
            KeyBinding::new(&format!("{m}-q"), Quit, None),
            KeyBinding::new(&format!("{m}-s"), SaveNow, None),
            KeyBinding::new(
                if cfg!(target_os = "macos") {
                    "cmd-["
                } else {
                    "alt-left"
                },
                GoBack,
                None,
            ),
        ]);
        let bounds = Bounds::centered(None, size(px(980.), px(840.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Folio".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            window_min_size: Some(size(px(360.), px(240.))),
            app_id: Some("folio".into()),
            ..Default::default()
        };
        let mut playback = playback;
        let opened = cx.open_window(options, move |window, cx| {
            let playback = playback.take();
            let shell = cx.new(|cx| {
                Shell::open(path.clone(), window, cx).unwrap_or_else(|e| {
                    eprintln!("folio: {}: {e}", path.display());
                    std::process::exit(1)
                })
            });
            if let Some(playback) = playback {
                shell.update(cx, |s, cx| s.play(playback, window, cx));
            }
            let weak = shell.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |s, cx| s.save(cx)).ok();
                true
            });
            shell
        });
        if let Err(e) = opened {
            eprintln!("folio: could not open a window: {e}");
            cx.quit();
        }
        cx.activate(true);
    });
}
