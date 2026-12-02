//! Orgarium: open an Org note and edit it.
mod licenses;
mod shell;

use gpui::{
    App, AppContext, Bounds, Global, KeyBinding, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, px, size,
};
use runtime::{CanonicalPath, InstanceGuard, InstanceRole, IoPool, SessionEntry, SingleInstance};
use shell::{GoBack, GoForward, Quit, SaveNow, Shell};
use std::path::PathBuf;

const USAGE: &str = "usage: orgarium [NOTE.org] | orgarium --licenses";

/// Keeps the single-instance kernel lock alive for the lifetime of the primary process.
struct PrimaryLock(#[allow(dead_code)] InstanceGuard);

impl Global for PrimaryLock {}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("orgarium: {msg}");
    std::process::exit(2);
}

/// What the command line asks for.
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

fn initial_entries(cmd: Command) -> Vec<SessionEntry> {
    match cmd {
        Command::Licenses => {
            print!("{}", licenses::text());
            std::process::exit(0);
        }
        Command::Open(path) => {
            if let Err(e) = std::fs::metadata(&path).and_then(|_| std::fs::read_to_string(&path))
                && e.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!("orgarium: {}: {e}", path.display());
                std::process::exit(1);
            }
            let canon = CanonicalPath::resolve(&path).unwrap_or_else(|e| {
                eprintln!("orgarium: {}: {e}", path.display());
                std::process::exit(1)
            });
            vec![SessionEntry {
                path: canon,
                caret: 0,
            }]
        }
        Command::Resume => {
            let entries: Vec<SessionEntry> = runtime::default_session_path()
                .and_then(|f| runtime::load_session(&f).ok())
                .unwrap_or_default()
                .into_iter()
                .filter(|e| e.path.as_path().exists())
                .collect();
            if entries.is_empty() {
                fail(USAGE);
            }
            entries
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let cmd = command(&args).unwrap_or_else(|| fail(USAGE));
    let entries = initial_entries(cmd);
    let primary = if std::env::var_os("ORGARIUM_STANDALONE").is_some() {
        None
    } else {
        match SingleInstance::acquire(&entries[0].path) {
            InstanceRole::HandedOff => {
                for extra in &entries[1..] {
                    let _ = SingleInstance::acquire(&extra.path);
                }
                return;
            }
            InstanceRole::Primary { guard, incoming } => Some((guard, incoming)),
            InstanceRole::Standalone => None,
        }
    };
    gpui_platform::application().run(move |cx: &mut App| {
        init(cx);
        if let Some((guard, incoming)) = primary {
            cx.set_global(PrimaryLock(guard));
            cx.spawn(async move |cx| {
                while let Ok(next) = incoming.recv().await {
                    cx.update(|cx| open_or_focus(next, cx));
                }
            })
            .detach();
        }
        let mut opened_any = false;
        for entry in entries {
            let caret = (entry.caret > 0).then_some(entry.caret);
            match open_window(entry.path.into_path_buf(), caret, cx) {
                Ok(()) => opened_any = true,
                Err(e) => eprintln!("orgarium: {e}"),
            }
        }
        if !opened_any {
            cx.quit();
        } else {
            shell::persist_session(cx);
        }
        cx.activate(true);
    });
}

/// Focus an existing window already showing `path`, or read the note off the UI thread and open a new window.
pub(crate) fn open_or_focus(path: CanonicalPath, cx: &mut App) {
    if shell::focus_existing(&path, cx) {
        return;
    }
    let io = shell::store(cx).read(cx).io();
    let p = path.clone();
    let read = io.spawn(cx, move || runtime::read_note(&p));
    cx.spawn(async move |cx| {
        let res = read.await;
        cx.update(|cx| {
            if shell::focus_existing(&path, cx) {
                return;
            }
            match res {
                Ok(found) => {
                    let (text, base_hash) =
                        found.map_or_else(|| (String::new(), None), |(t, h)| (t, Some(h)));
                    if let Err(e) = open_window_with(path, text, base_hash, None, cx) {
                        eprintln!("orgarium: {e}");
                    } else {
                        shell::persist_session(cx);
                    }
                    cx.activate(true);
                }
                Err(e) => eprintln!("orgarium: {path}: {e}"),
            }
        });
    })
    .detach();
}

pub(crate) fn open_window(path: PathBuf, caret: Option<usize>, cx: &mut App) -> Result<(), String> {
    let path = CanonicalPath::resolve(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (text, base_hash) = runtime::read_note(&path)
        .map_err(|e| format!("{path}: {e}"))?
        .map_or_else(|| (String::new(), None), |(t, h)| (t, Some(h)));
    open_window_with(path, text, base_hash, caret, cx)
}

fn open_window_with(
    path: CanonicalPath,
    text: String,
    base_hash: Option<runtime::ContentHash>,
    caret: Option<usize>,
    cx: &mut App,
) -> Result<(), String> {
    if shell::focus_existing(&path, cx) {
        return Ok(());
    }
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
    cx.open_window(options, |window, cx| {
        let shell = cx.new(|cx| Shell::new(path, text, base_hash, caret, window, cx));
        let weak = shell.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |s, cx| s.request_close(window, cx))
                .unwrap_or(true)
        });
        shell
    })
    .map(|_| ())
    .map_err(|e| format!("could not open a window: {e}"))
}

fn init(cx: &mut App) {
    shell::init_store(cx, IoPool::Blocking);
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
