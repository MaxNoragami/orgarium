//! Try the page on the text core: `cargo run -p note-page --example
//! text_page -- NOTE.org`. Ctrl+S saves.
use gpui::{
    App, AppContext, Bounds, Focusable, KeyBinding, WindowBounds, WindowHandle, WindowOptions,
    actions, px, size,
};
use note_page::text::TextPage;

actions!(example, [Save]);

fn main() {
    let path = std::env::args().nth(1).expect("usage: text_page NOTE.org");
    gpui_platform::application().run(move |cx: &mut App| {
        open(path, cx);
    });
}

/// Open the note at `path` in a window where Ctrl+S saves it.
pub fn open(path: String, cx: &mut App) -> WindowHandle<TextPage> {
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    note_page::init(cx);
    cx.bind_keys([KeyBinding::new("ctrl-s", Save, None)]);
    let bounds = Bounds::centered(None, size(px(980.), px(840.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let page = cx.new(|cx| TextPage::new(text, cx));
        window.focus(&page.read(cx).focus_handle(cx), cx);
        let saved = page.clone();
        cx.on_action(move |_: &Save, cx| {
            let _ = std::fs::write(&path, saved.read(cx).text());
        });
        page
    })
    .expect("window")
}
