//! Orgarium: open an Org note and edit it.
mod licenses;
mod shell;

use gpui::{
    App, AppContext, Bounds, Global, KeyBinding, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, px, size,
};
use runtime::{CanonicalPath, InstanceGuard, InstanceRole, IoPool, SingleInstance};
use shell::{GoBack, GoForward, Quit, SaveNow, Shell};
use std::path::PathBuf;

const USAGE: &str = "usage: orgarium NOTE.org | orgarium --licenses";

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
    let canon = CanonicalPath::resolve(&path).unwrap_or_else(|e| {
        eprintln!("orgarium: {}: {e}", path.display());
        std::process::exit(1)
    });
    let primary = if std::env::var_os("ORGARIUM_STANDALONE").is_some() {
        None
    } else {
        match SingleInstance::acquire(&canon) {
            InstanceRole::HandedOff => return,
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
        if let Err(e) = open_window(canon.into_path_buf(), cx) {
            eprintln!("orgarium: {e}");
            cx.quit();
        }
        cx.activate(true);
    });
}

/// Focus an existing window already showing `path`, or open a new window in this process.
pub(crate) fn open_or_focus(path: CanonicalPath, cx: &mut App) {
    for handle in cx.windows() {
        if let Some(win) = handle.downcast::<Shell>()
            && win.read_with(cx, |s, _| s.path == path).unwrap_or(false)
        {
            let _ = win.update(cx, |_, window, cx| {
                window.activate_window();
                cx.activate(true);
            });
            return;
        }
    }
    if let Err(e) = open_window(path.into_path_buf(), cx) {
        eprintln!("orgarium: {e}");
    }
    cx.activate(true);
}

fn open_window(path: PathBuf, cx: &mut App) -> Result<(), String> {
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
    let mut open_err: Option<String> = None;
    let opened = cx.open_window(options, |window, cx| {
        let shell = cx.new(|cx| {
            Shell::open(path.clone(), window, cx).unwrap_or_else(|e| {
                open_err = Some(format!("{}: {e}", path.display()));
                Shell::open_empty(path.clone(), window, cx)
            })
        });
        let weak = shell.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |s, cx| s.request_close(window, cx))
                .unwrap_or(true)
        });
        shell
    });
    if let Some(e) = open_err {
        if let Ok(win) = opened {
            let _ = win.update(cx, |_, window, _| window.remove_window());
        }
        return Err(e);
    }
    opened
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
