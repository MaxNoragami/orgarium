//! The note page: one continuous editing surface for a document.
pub mod check;
pub mod chips;
mod dates;
pub mod display;
mod element;
mod input;
mod inspect;
pub mod layout;
mod links;
mod markers;
mod menu;
mod motion;
mod picker;
mod picker_ends;
mod picker_events;
mod picker_limits;
mod picker_view;
pub mod play;
mod prefix;
mod shape;
mod stamp;
pub mod style;
#[deny(clippy::too_many_lines)]
pub mod text;
mod view;

pub use links::NoteRef;
pub use view::PageView;

pub enum PageEvent {
    /// The note changed; carries the source revision.
    Changed(u64),
    /// Follow a link target.
    Open(String),
}

use gpui::{App, KeyBinding, actions};

actions!(
    note_page,
    [
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        Home,
        End,
        SelectHome,
        SelectEnd,
        DocStart,
        DocEnd,
        SelectDocStart,
        SelectDocEnd,
        PageUp,
        PageDown,
        Backspace,
        Delete,
        DeleteWordBack,
        DeleteWordForward,
        Enter,
        LineBreak,
        Indent,
        Outdent,
        SelectAll,
        Undo,
        Redo,
        Bold,
        Italic,
        Underline,
        Code,
        Strike,
        Paragraph,
        Heading1,
        Heading2,
        Heading3,
        Copy,
        Cut,
        Paste,
        Cancel,
        EditLink,
        RemoveLink,
        OpenLink,
        CycleTodo,
        CycleTodoBack,
        CyclePriority,
        EditTags,
        Schedule,
        Deadline,
        InsertDate,
        ToggleCheckbox,
    ]
);

pub const CONTEXT: &str = "Page";

/// Everything the page needs once per app: GPUI Kit, fonts, key bindings.
pub fn init(cx: &mut App) {
    gpui_base::init(cx);
    load_fonts(cx);
    bind_keys(cx);
}

/// Every face the page names, as shipped in `fonts/`.
pub const FONTS: [&[u8]; 12] = [
    include_bytes!("../fonts/ETbb-Regular.otf"),
    include_bytes!("../fonts/ETbb-Italic.otf"),
    include_bytes!("../fonts/ETbb-Bold.otf"),
    include_bytes!("../fonts/ETbb-BoldItalic.otf"),
    include_bytes!("../fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Italic.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Bold.ttf"),
    include_bytes!("../fonts/IBMPlexMono-BoldItalic.ttf"),
    include_bytes!("../fonts/NotoSans-Regular.ttf"),
    include_bytes!("../fonts/NotoSans-Medium.ttf"),
    include_bytes!("../fonts/NotoSans-SemiBold.ttf"),
    include_bytes!("../fonts/NotoSans-Bold.ttf"),
];

/// Register the bundled faces. Each weight ships as a static face because variable fonts render every weight as regular here.
pub fn load_fonts(cx: &mut App) {
    let fonts = FONTS.into_iter().map(std::borrow::Cow::Borrowed).collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("page: bundled fonts failed to load: {e}");
    }
}

/// Key bindings for the page; `ctrl` on Linux, `cmd` on macOS.
pub fn bind_keys(cx: &mut App) {
    let m = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let word = if cfg!(target_os = "macos") {
        "alt"
    } else {
        "ctrl"
    };
    ui_kit::bind_keys(cx);
    let ctx = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new(&format!("{word}-left"), WordLeft, ctx),
        KeyBinding::new(&format!("{word}-right"), WordRight, ctx),
        KeyBinding::new(&format!("{word}-shift-left"), SelectWordLeft, ctx),
        KeyBinding::new(&format!("{word}-shift-right"), SelectWordRight, ctx),
        KeyBinding::new("home", Home, ctx),
        KeyBinding::new("end", End, ctx),
        KeyBinding::new("shift-home", SelectHome, ctx),
        KeyBinding::new("shift-end", SelectEnd, ctx),
        KeyBinding::new(&format!("{m}-home"), DocStart, ctx),
        KeyBinding::new(&format!("{m}-end"), DocEnd, ctx),
        KeyBinding::new(&format!("{m}-shift-home"), SelectDocStart, ctx),
        KeyBinding::new(&format!("{m}-shift-end"), SelectDocEnd, ctx),
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("shift-backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new(&format!("{word}-backspace"), DeleteWordBack, ctx),
        KeyBinding::new(&format!("{word}-delete"), DeleteWordForward, ctx),
        KeyBinding::new("enter", Enter, ctx),
        KeyBinding::new("shift-enter", LineBreak, ctx),
        KeyBinding::new("tab", Indent, ctx),
        KeyBinding::new("shift-tab", Outdent, ctx),
        KeyBinding::new(&format!("{m}-a"), SelectAll, ctx),
        KeyBinding::new(&format!("{m}-z"), Undo, ctx),
        KeyBinding::new(&format!("{m}-shift-z"), Redo, ctx),
        KeyBinding::new(&format!("{m}-y"), Redo, ctx),
        KeyBinding::new(&format!("{m}-b"), Bold, ctx),
        KeyBinding::new(&format!("{m}-i"), Italic, ctx),
        KeyBinding::new(&format!("{m}-u"), Underline, ctx),
        KeyBinding::new(&format!("{m}-e"), Code, ctx),
        KeyBinding::new(&format!("{m}-shift-x"), Strike, ctx),
        KeyBinding::new(&format!("{m}-0"), Paragraph, ctx),
        KeyBinding::new(&format!("{m}-1"), Heading1, ctx),
        KeyBinding::new(&format!("{m}-2"), Heading2, ctx),
        KeyBinding::new(&format!("{m}-3"), Heading3, ctx),
        KeyBinding::new(&format!("{m}-c"), Copy, ctx),
        KeyBinding::new(&format!("{m}-x"), Cut, ctx),
        KeyBinding::new(&format!("{m}-v"), Paste, ctx),
        KeyBinding::new("escape", Cancel, ctx),
        KeyBinding::new("escape", Cancel, Some("LinkEdit")),
        KeyBinding::new(&format!("{m}-k"), EditLink, ctx),
        KeyBinding::new(&format!("{m}-shift-k"), RemoveLink, ctx),
        KeyBinding::new(&format!("{m}-enter"), OpenLink, ctx),
        KeyBinding::new("escape", Cancel, Some("DatePicker")),
        KeyBinding::new("alt-t", CycleTodo, ctx),
        KeyBinding::new("alt-shift-t", CycleTodoBack, ctx),
        KeyBinding::new("alt-p", CyclePriority, ctx),
        KeyBinding::new("alt-q", EditTags, ctx),
        KeyBinding::new("alt-s", Schedule, ctx),
        KeyBinding::new("alt-d", Deadline, ctx),
        KeyBinding::new("alt-.", InsertDate, ctx),
        KeyBinding::new("alt-x", ToggleCheckbox, ctx),
    ]);
}
