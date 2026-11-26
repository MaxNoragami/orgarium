//! Folio: open an Org note and edit it.
mod shell;

use gpui::{
    App, AppContext, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowDecorations,
    WindowOptions, px, size,
};
use shell::{GoBack, Quit, SaveNow, Shell};
use std::path::PathBuf;

fn main() {
    let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: folio NOTE.org");
        std::process::exit(2);
    };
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
        let opened = cx.open_window(options, move |window, cx| {
            let shell = cx.new(|cx| {
                Shell::open(path.clone(), window, cx).unwrap_or_else(|e| {
                    eprintln!("folio: {}: {e}", path.display());
                    std::process::exit(1)
                })
            });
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
