//! Orgarium: open an Org note and edit it.
mod licenses;
mod shell;

use gpui::{
    App, AppContext, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, px, size,
};
use shell::{GoBack, GoForward, Quit, SaveNow, Shell};
use std::path::PathBuf;

const USAGE: &str = "usage: orgarium NOTE.org | orgarium --licenses";

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("orgarium: {msg}");
    std::process::exit(2);
}

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Open(PathBuf),
    Licenses,
}

fn command(args: &[std::ffi::OsString]) -> Option<Command> {
    match args {
        [flag] if flag == "--licenses" => Some(Command::Licenses),
        [note] => Some(Command::Open(PathBuf::from(note))),
        _ => None,
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let path = match command(&args) {
        Some(Command::Open(path)) => path,
        Some(Command::Licenses) => {
            print!("{}", licenses::text());
            return;
        }
        None => fail(USAGE),
    };
    if let Err(e) = std::fs::metadata(&path).and_then(|_| std::fs::read_to_string(&path))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("orgarium: {}: {e}", path.display());
        std::process::exit(1);
    }
    gpui_platform::application().run(move |cx: &mut App| {
        init(cx);
        let bounds = Bounds::centered(None, size(px(980.), px(840.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Orgarium".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            window_min_size: Some(size(px(360.), px(240.))),
            app_id: Some("orgarium".into()),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            let shell = cx.new(|cx| {
                Shell::open(path.clone(), window, cx).unwrap_or_else(|e| {
                    eprintln!("orgarium: {}: {e}", path.display());
                    std::process::exit(1)
                })
            });
            let weak = shell.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |s, cx| s.save(cx)).unwrap_or(true)
            });
            shell
        });
        if let Err(e) = opened {
            eprintln!("orgarium: could not open a window: {e}");
            cx.quit();
        }
        cx.activate(true);
    });
}

fn init(cx: &mut App) {
    note_page::init(cx);
    let m = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let [back, forward] = shell::header::step_keys(cfg!(target_os = "macos"));
    cx.bind_keys([
        KeyBinding::new(&format!("{m}-q"), Quit, None),
        KeyBinding::new(&format!("{m}-s"), SaveNow, None),
        KeyBinding::new(back, GoBack, None),
        KeyBinding::new(forward, GoForward, None),
    ]);
    shell::header::bind_keys(cx);
}
