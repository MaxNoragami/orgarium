//! Orgarium: open an Org note and edit it.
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
    let cmd = command(&args).unwrap_or_else(|| fail(USAGE));
    let (entries, is_resume) = initial_entries(cmd);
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
    let app = gpui_platform::application();
    app.on_open_urls(move |urls| {
        for url in urls {
            if let Some(path) = parse_open_url(&url) {
                let _ = url_tx.try_send(path);
            }
        }
    });
    app.run(move |cx: &mut App| {
        init(cx);
        if let Ok(signals) = runtime::SignalListener::register() {
            cx.spawn(async move |cx| {
                while signals.rx.recv().await.is_ok() {
                    cx.update(shell::request_quit);
                }
            })
            .detach();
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
                let resolve =
                    cx.update(|cx| runtime::spawn_io(cx, move || CanonicalPath::resolve(&path)));
                if let Ok(canon) = resolve.await {
                    cx.update(|cx| open_or_focus(canon, cx));
                }
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            let mut opened_any = false;
            for entry in entries {
                let caret = (entry.caret > 0).then_some(entry.caret);
                let task = cx.update(|cx| open_or_focus_at(entry.path, caret, is_resume, cx));
                if task.await {
                    opened_any = true;
                }
            }
            cx.update(|cx| {
                if !opened_any {
                    cx.quit();
                } else {
                    shell::persist_session(cx);
                    cx.activate(true);
                }
            });
        })
        .detach();
    });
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
    let p = path.clone();
    let load = runtime::spawn_io(cx, move || {
        let found = if require_existing {
            runtime::read_existing(&p).map(Some)?
        } else {
            runtime::read_note(&p)?
        };
        let root = notebook::root_for(p.as_path());
        Ok::<_, std::io::Error>((found, root))
    });
    cx.spawn(async move |cx| match load.await {
        Ok((found, root)) => cx.update(|cx| {
            if shell::focus_existing(&path, cx) {
                return true;
            }
            let (text, base_hash) =
                found.map_or_else(|| (String::new(), None), |(t, h)| (t, Some(h)));
            match open_window_with(path, root, text, base_hash, caret, cx) {
                Ok(()) => {
                    shell::persist_session(cx);
                    cx.activate(true);
                    true
                }
                Err(e) => {
                    eprintln!("orgarium: {e}");
                    false
                }
            }
        }),
        Err(e) => {
            if !require_existing || e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("orgarium: {path}: {e}");
            }
            false
        }
    })
}

fn open_window_with(
    path: CanonicalPath,
    notebook_root: PathBuf,
    text: String,
    base_hash: Option<runtime::ContentHash>,
    caret: Option<usize>,
    cx: &mut App,
) -> Result<(), String> {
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
        let shell =
            cx.new(|cx| Shell::new(path, notebook_root, text, base_hash, caret, window, cx));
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
fn parse_open_url(raw: &str) -> Option<PathBuf> {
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
    if raw.contains("://") || raw.is_empty() {
        return None;
    }
    Some(PathBuf::from(raw))
}

#[cfg(test)]
mod url_tests {
    use super::parse_open_url;
    use std::path::PathBuf;

    #[test]
    fn parses_file_urls_and_raw_paths_and_ignores_other_schemes() {
        assert_eq!(
            parse_open_url("file:///Users/a/my%20note.org"),
            Some(PathBuf::from("/Users/a/my note.org"))
        );
        assert_eq!(
            parse_open_url("file://localhost/tmp/a.org?x=1#top"),
            Some(PathBuf::from("/tmp/a.org"))
        );
        assert_eq!(
            parse_open_url("/tmp/direct.org"),
            Some(PathBuf::from("/tmp/direct.org"))
        );
        assert_eq!(parse_open_url("https://example.com/a.org"), None);
        assert_eq!(parse_open_url(""), None);
    }
}
