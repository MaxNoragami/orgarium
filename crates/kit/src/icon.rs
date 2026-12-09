use gpui::{Hsla, Styled, Svg, px, svg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    CircleArrowOutUpLeft,
    Copy,
    CornerDownLeft,
    Ellipsis,
    ExternalLink,
    FileText,
    Folder,
    FolderOpen,
    FolderPlus,
    House,
    Inbox,
    List,
    ListTree,
    Maximize,
    Minimize,
    Minus,
    PanelLeft,
    Pencil,
    Plus,
    Repeat,
    Square,
    Unlink,
    X,
}

impl Icon {
    pub const ALL: [Icon; 28] = [
        Icon::Check,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ChevronUp,
        Icon::CircleArrowOutUpLeft,
        Icon::Copy,
        Icon::CornerDownLeft,
        Icon::Ellipsis,
        Icon::ExternalLink,
        Icon::FileText,
        Icon::Folder,
        Icon::FolderOpen,
        Icon::FolderPlus,
        Icon::House,
        Icon::Inbox,
        Icon::List,
        Icon::ListTree,
        Icon::Maximize,
        Icon::Minimize,
        Icon::Minus,
        Icon::PanelLeft,
        Icon::Pencil,
        Icon::Plus,
        Icon::Repeat,
        Icon::Square,
        Icon::Unlink,
        Icon::X,
    ];

    pub fn bytes(self) -> &'static [u8] {
        match self {
            Icon::Check => include_bytes!("../icons/check.svg"),
            Icon::ChevronDown => include_bytes!("../icons/chevron-down.svg"),
            Icon::ChevronLeft => include_bytes!("../icons/chevron-left.svg"),
            Icon::ChevronRight => include_bytes!("../icons/chevron-right.svg"),
            Icon::ChevronUp => include_bytes!("../icons/chevron-up.svg"),
            Icon::CircleArrowOutUpLeft => include_bytes!("../icons/circle-arrow-out-up-left.svg"),
            Icon::Copy => include_bytes!("../icons/copy.svg"),
            Icon::CornerDownLeft => include_bytes!("../icons/corner-down-left.svg"),
            Icon::Ellipsis => include_bytes!("../icons/ellipsis.svg"),
            Icon::ExternalLink => include_bytes!("../icons/external-link.svg"),
            Icon::FileText => include_bytes!("../icons/file-text.svg"),
            Icon::Folder => include_bytes!("../icons/folder.svg"),
            Icon::FolderOpen => include_bytes!("../icons/folder-open.svg"),
            Icon::FolderPlus => include_bytes!("../icons/folder-plus.svg"),
            Icon::House => include_bytes!("../icons/house.svg"),
            Icon::Inbox => include_bytes!("../icons/inbox.svg"),
            Icon::List => include_bytes!("../icons/list.svg"),
            Icon::ListTree => include_bytes!("../icons/list-tree.svg"),
            Icon::Maximize => include_bytes!("../icons/maximize-2.svg"),
            Icon::Minimize => include_bytes!("../icons/minimize-2.svg"),
            Icon::Minus => include_bytes!("../icons/minus.svg"),
            Icon::PanelLeft => include_bytes!("../icons/panel-left.svg"),
            Icon::Pencil => include_bytes!("../icons/pencil.svg"),
            Icon::Plus => include_bytes!("../icons/plus.svg"),
            Icon::Repeat => include_bytes!("../icons/repeat.svg"),
            Icon::Square => include_bytes!("../icons/square.svg"),
            Icon::Unlink => include_bytes!("../icons/unlink.svg"),
            Icon::X => include_bytes!("../icons/x.svg"),
        }
    }

    /// An SVG takes no color from its parent.
    pub fn draw(self, size: f32, color: Hsla) -> Svg {
        svg()
            .data(self.bytes())
            .size(px(size))
            .flex_none()
            .text_color(color)
    }
}

pub fn is_glyph(text: &str) -> bool {
    first_and_last_words(text).any(|word| !word.chars().any(char::is_alphanumeric))
}

pub fn has_edge_symbol(text: &str) -> bool {
    first_and_last_words(text)
        .any(|word| word.chars().any(symbol) && !word.chars().any(char::is_alphanumeric))
}

fn first_and_last_words(text: &str) -> impl Iterator<Item = &str> {
    let mut words = text.split_whitespace();
    let first = words.next();
    first.into_iter().chain(words.next_back())
}

fn symbol(c: char) -> bool {
    matches!(c as u32, 0x2190..=0x2BFF | 0x2039 | 0x203A | 0xD7)
}
