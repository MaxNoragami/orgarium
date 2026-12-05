//! Orgarium: open an Org note and edit it.
// The Windows GUI build opens no console. The console build, on the PATH, starts it.
#![cfg_attr(
    all(windows, feature = "windows-gui", not(test)),
    windows_subsystem = "windows"
)]
mod cli;
#[cfg(test)]
mod cli_tests;
mod launch;
mod licenses;
mod shell;

use gpui::{
    App, AppContext, Bounds, Global, KeyBinding, QuitMode, Task, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};
use runtime::{CanonicalPath, InstanceGuard, InstanceRole, RecentNotes, Request, SingleInstance};
use shell::{GoBack, GoForward, Quit, SaveNow, Shell};
use std::path::PathBuf;

struct PrimaryLock(InstanceGuard);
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

/// The notes to open at launch, and whether it is the latest recent note, opened for want of any named.
fn initial_notes(
    notes: Vec<PathBuf>,
    daemon: bool,
    recent: &RecentNotes,
) -> (Vec<CanonicalPath>, bool) {
    if notes.is_empty() && daemon {
        return (Vec::new(), false);
    }
    if notes.is_empty() {
        let latest = latest_note(recent).unwrap_or_else(|| fail(cli::USAGE));
        return (vec![latest], true);
    }
    let notes = notes
        .iter()
        .map(|path| {
            CanonicalPath::resolve(path).unwrap_or_else(|e| {
                eprintln!("orgarium: {}: {e}", path.display());
                std::process::exit(1)
            })
        })
        .collect();
    (notes, false)
}

/// The newest recent note that is still there.
pub(crate) fn latest_note(recent: &RecentNotes) -> Option<CanonicalPath> {
    recent
        .0
        .iter()
        .filter(|n| n.path.is_file())
        .find_map(|n| CanonicalPath::resolve(&n.path).ok())
}

fn main() {
    let launch = match cli::parse(std::env::args_os().skip(1)) {
        Ok(cli::Command::Open(launch)) => launch,
        Ok(cli::Command::Licenses) => return print!("{}", licenses::text()),
        Ok(cli::Command::Help) => return print!("{}", cli::HELP),
        Ok(cli::Command::Version) => {
            return println!("orgarium {}", env!("CARGO_PKG_VERSION"));
        }
        Ok(cli::Command::Quit) if SingleInstance::ask_to_quit() => return,
        Ok(cli::Command::Quit) => {
            report("not running");
            std::process::exit(1)
        }
        Err(e) => fail(format_args!("{e}\n{}", cli::USAGE)),
    };
    let recent = shell::read_recent();
    let (paths, from_recent) = initial_notes(launch.notes, launch.daemon, &recent.0);
    let daemon = launch.daemon;
    let standalone = std::env::var_os("ORGARIUM_STANDALONE").is_some();
    // The GUI build has no terminal to give back, so it always runs in the foreground.
    let foreground = launch.foreground || cfg!(all(windows, feature = "windows-gui"));
    if !foreground && !standalone {
        let notes = if from_recent { &[][..] } else { &paths[..] };
        let flags: &[&str] = if daemon { &["-d"] } else { &[] };
        std::process::exit(launch::in_background(flags, notes, &paths));
    }
    let primary = if standalone {
        None
    } else {
        match SingleInstance::acquire(&paths) {
            InstanceRole::HandedOff => return report("already running, opened the notes there"),
            InstanceRole::Primary { guard, incoming } => Some((guard, incoming)),
            InstanceRole::Standalone => None,
        }
    };
    let listed = shell::read_listed();
    let (url_tx, url_rx) = async_channel::unbounded::<PathBuf>();
    let status = std::rc::Rc::new(std::cell::Cell::new(0));
    let app = gpui_platform::application();
    app.on_open_urls(move |urls| {
        for path in urls.iter().filter_map(|u| parse_open_url(u)) {
            let _ = url_tx.try_send(path);
        }
    });
    let (watched, failed) = (status.clone(), status.clone());
    app.run(move |cx: &mut App| {
        init(cx);
        shell::set_listed(listed, cx);
        shell::set_recent(recent, cx);
        shell::watch_exit_status(watched, cx);
        if daemon {
            cx.set_quit_mode(QuitMode::Explicit);
        }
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
                while let Ok(request) = incoming.recv().await {
                    cx.update(|cx| match request {
                        Request::Open(path) => open_or_focus(path, cx),
                        Request::Quit => shell::request_quit(cx),
                    });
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
            for path in paths {
                opened |= cx
                    .update(|cx| open_or_focus_at(path, None, from_recent, cx))
                    .await;
            }
            cx.update(|cx| {
                if !opened && !daemon {
                    failed.set(1);
                    return cx.quit();
                }
                if opened {
                    cx.activate(true);
                }
                if let Some(lock) = cx.try_global::<PrimaryLock>() {
                    lock.0.mark_ready();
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

/// Open a note off-thread for launch, IPC, and open-URL events, at `caret` or else where it was left.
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
            let caret = caret.or_else(|| shell::caret_of(&loaded.path, cx));
            match open_window_with(loaded, caret, cx) {
                Ok(()) => {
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
            cx.new(|cx| Shell::new(loaded.path, loaded.scope, loaded.base, caret, window, cx));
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
