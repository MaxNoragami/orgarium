//! Try the page on the text core: `cargo run -p note-page --example
//! text_page -- NOTE.org [--select FROM..TO] [--height PX]`. Ctrl+S saves.
use gpui::{
    App, AppContext, Bounds, Focusable, KeyBinding, WindowBounds, WindowHandle, WindowOptions,
    actions, px, size,
};
use note_page::text::TextPage;
use org_text::Selection;

actions!(example, [Save]);

/// The note to open, the selection to start with, and the window height.
#[derive(Default)]
pub struct Args {
    pub path: String,
    pub select: Option<Selection>,
    pub height: Option<f32>,
}

/// Read `NOTE [--select FROM..TO] [--height PX]`; byte offsets in the note.
pub fn args(mut it: impl Iterator<Item = String>) -> Option<Args> {
    let mut out = Args {
        path: it.next()?,
        ..Args::default()
    };
    while let Some(flag) = it.next() {
        let value = it.next()?;
        match flag.as_str() {
            "--select" => {
                let (a, b) = value.split_once("..")?;
                out.select = Some(Selection {
                    anchor: a.parse().ok()?,
                    head: b.parse().ok()?,
                });
            }
            "--height" => out.height = Some(value.parse().ok()?),
            _ => return None,
        }
    }
    Some(out)
}

fn main() {
    let usage = "usage: text_page NOTE.org [--select FROM..TO] [--height PX]";
    let args = args(std::env::args().skip(1)).expect(usage);
    gpui_platform::application().run(move |cx: &mut App| {
        open_with(args, cx);
    });
}

/// Open the note at `path` in a window where Ctrl+S saves it.
pub fn open(path: String, cx: &mut App) -> WindowHandle<TextPage> {
    open_with(
        Args {
            path,
            ..Args::default()
        },
        cx,
    )
}

fn open_with(args: Args, cx: &mut App) -> WindowHandle<TextPage> {
    let Args {
        path,
        select,
        height,
    } = args;
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    note_page::init(cx);
    cx.bind_keys([KeyBinding::new("ctrl-s", Save, None)]);
    let bounds = Bounds::centered(None, size(px(980.), px(height.unwrap_or(840.))), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let page = cx.new(|cx| {
            let mut page = TextPage::new(text, cx);
            if let Some(s) = select {
                page.editor.set_selection(s);
            }
            page
        });
        window.focus(&page.read(cx).focus_handle(cx), cx);
        let saved = page.clone();
        cx.on_action(move |_: &Save, cx| {
            let _ = std::fs::write(&path, saved.read(cx).text());
        });
        page
    })
    .expect("window")
}
