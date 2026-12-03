//! Orgarium: open an Org note and edit it.
#[cfg(test)]
mod cli_tests;
mod licenses;
mod shell;

use gpui::{
    App, AppContext, Bounds, Global, KeyBinding, Task, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};
use runtime::{CanonicalPath, InstanceGuard, InstanceRole, SessionEntry, SingleInstance};
use shell::{GoBack, GoForward, Quit, SaveNow, Shell};
use std::path::PathBuf;

const USAGE: &str = "usage: orgarium [NOTE.org] | orgarium --licenses";

struct PrimaryLock(#[allow(dead_code)] InstanceGuard);
impl Global for PrimaryLock {}

/// Print a message on stderr. Unlike `eprintln!`, it cannot panic once the terminal that started the app is gone.
pub(crate) fn report(msg: impl std::fmt::Display) {
    report_to(std::io::stderr(), msg);
}

fn report_to(mut out: impl std::io::Write, msg: impl std::fmt::Display) {
    let _ = writeln!(out, "orgarium: {msg}");
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("orgarium: {msg}");
    std::process::exit(2);
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Open(PathBuf),
    Resume,
    Licenses,
}

fn command(args: &[std::ffi::OsString]) -> Option<Command> {
    match args {
        [] => Some(Command::Resume),
        [flag] if flag == "--licenses" => Some(Command::Licenses),
        [note] => Some(Command::Open(PathBuf::from(note))),
        _ => None,
    }
}

fn initial_entries(cmd: Command) -> (Vec<SessionEntry>, bool) {
    match cmd {
        Command::Licenses => {
            print!("{}", licenses::text());
            std::process::exit(0);
        }
        Command::Open(path) => {
            let canon = CanonicalPath::resolve(&path).unwrap_or_else(|e| {
                eprintln!("orgarium: {}: {e}", path.display());
                std::process::exit(1)
            });
            (
                vec![SessionEntry {
                    path: canon,
                    caret: 0,
                }],
                false,
            )
        }
        Command::Resume => {
            let entries = runtime::default_session_path()
                .and_then(|f| runtime::load_session(&f).ok())
                .unwrap_or_default();
            if entries.is_empty() {
                fail(USAGE);
            }
            (entries, true)
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (entries, is_resume) = initial_entries(command(&args).unwrap_or_else(|| fail(USAGE)));
    let paths: Vec<_> = entries.iter().map(|e| e.path.clone()).collect();
    let primary = if std::env::var_os("ORGARIUM_STANDALONE").is_some() {
        None
    } else {
        match SingleInstance::acquire(&paths) {
            InstanceRole::HandedOff => return,
            InstanceRole::Primary { guard, incoming } => Some((guard, incoming)),
            InstanceRole::Standalone => None,
        }
    };
    let (url_tx, url_rx) = async_channel::unbounded::<PathBuf>();
    let status = std::rc::Rc::new(std::cell::Cell::new(0));
    let app = gpui_platform::application();
    app.on_open_urls(move |urls| {
        for path in urls.iter().filter_map(|u| parse_open_url(u)) {
            let _ = url_tx.try_send(path);
        }
    });
    let watched = status.clone();
    app.run(move |cx: &mut App| {
        init(cx);
        shell::watch_exit_status(watched, cx);
        match runtime::QuitSignals::listen() {
            Ok(mut signals) => cx
                .spawn(async move |cx| {
                    while let Some(signal) = signals.recv().await {
                        cx.update(|cx| shell::quit_on_signal(signal, cx));
                    }
                })
                .detach(),
            Err(e) => report(format_args!("not listening for Ctrl-C: {e}")),
        }
        if let Some((guard, incoming)) = primary {
            cx.set_global(PrimaryLock(guard));
            cx.spawn(async move |cx| {
                while let Ok(next) = incoming.recv().await {
                    cx.update(|cx| open_or_focus(next, cx));
                }
            })
            .detach();
        }
        cx.spawn(async move |cx| {
            while let Ok(path) = url_rx.recv().await {
                let task =
                    cx.update(|cx| runtime::spawn_io(cx, move || CanonicalPath::resolve(&path)));
                if let Ok(canon) = task.await {
                    cx.update(|cx| open_or_focus(canon, cx));
                }
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            let mut opened = false;
            for entry in entries {
                let caret = (entry.caret > 0).then_some(entry.caret);
                opened |= cx
                    .update(|cx| open_or_focus_at(entry.path, caret, is_resume, cx))
                    .await;
            }
            cx.update(|cx| {
                if !opened {
                    cx.quit();
                } else {
                    shell::persist_session(cx);
                    cx.activate(true);
                }
            });
        })
        .detach();
    });
    match status.get() {
        0 => {}
        status => std::process::exit(status),
    }
}

/// Focus an existing window already showing `path`, or read the note and notebook root off-thread and open a window.
pub(crate) fn open_or_focus(path: CanonicalPath, cx: &mut App) {
    open_or_focus_at(path, None, false, cx).detach();
}

/// Unified off-thread opener for launch, resume, IPC, and macOS open-URL events (reads each note once).
pub(crate) fn open_or_focus_at(
    path: CanonicalPath,
    caret: Option<usize>,
    require_existing: bool,
    cx: &mut App,
) -> Task<bool> {
    if shell::focus_existing(&path, cx) {
        return Task::ready(true);
    }
    let load = shell::load_note(path.clone(), require_existing, cx);
    cx.spawn(async move |cx| match load.await {
        Ok(loaded) => cx.update(|cx| {
            if shell::focus_existing(&loaded.path, cx) {
                return true;
            }
            match open_window_with(loaded, caret, cx) {
                Ok(()) => {
                    shell::persist_session(cx);
                    cx.activate(true);
                    true
                }
                Err(e) => {
                    report(e);
                    false
                }
            }
        }),
        Err(e) => {
            if !require_existing || e.kind() != std::io::ErrorKind::NotFound {
                report(format_args!("{path}: {e}"));
            }
            false
        }
    })
}

fn open_window_with(
    loaded: shell::LoadedNote,
    caret: Option<usize>,
    cx: &mut App,
) -> Result<(), String> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(980.), px(840.)),
            cx,
        ))),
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
    cx.open_window(options, |window, cx| {
        let shell =
            cx.new(|cx| Shell::new(loaded.path, loaded.root, loaded.base, caret, window, cx));
        let weak = shell.downgrade();
        window.on_window_should_close(cx, move |w, cx| {
            weak.update(cx, |s, cx| s.request_close(w, cx))
                .unwrap_or(true)
        });
        shell
    })
    .map(|_| ())
    .map_err(|e| format!("could not open a window: {e}"))
}

fn init(cx: &mut App) {
    shell::init_store(cx);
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

/// Convert a `file://` URL or raw filesystem path delivered by macOS `on_open_urls` into a `PathBuf`.
pub(crate) fn parse_open_url(raw: &str) -> Option<PathBuf> {
    if let Some(rest) = raw.strip_prefix("file://") {
        let rest = rest.split(['?', '#']).next().unwrap_or(rest);
        let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
        #[cfg(windows)]
        let path_part = path_part
            .strip_prefix('/')
            .filter(|s| s.as_bytes().get(1) == Some(&b':'))
            .unwrap_or(path_part);
        return runtime::decode_path(path_part);
    }
    (!raw.is_empty() && !raw.contains("://")).then(|| PathBuf::from(raw))
}
