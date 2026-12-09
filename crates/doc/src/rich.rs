use crate::Timestamp;
use std::ops::Range;

pub const ATOM: char = '\u{FFFC}';

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rich {
    pub text: String,
    pub marks: Vec<Mark>,
    pub atoms: Vec<Atom>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub range: Range<usize>,
    pub kind: MarkKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Verbatim,
    Link(String),
    Url,
    Footnote(String),
}

impl MarkKind {
    pub fn delimiter(&self) -> Option<char> {
        Some(match self {
            Self::Bold => '*',
            Self::Italic => '/',
            Self::Underline => '_',
            Self::Strike => '+',
            Self::Code => '~',
            Self::Verbatim => '=',
            Self::Link(_) | Self::Url | Self::Footnote(_) => return None,
        })
    }

    pub fn literal(&self) -> bool {
        matches!(self, Self::Code | Self::Verbatim | Self::Url)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub kind: AtomKind,
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathDelim {
    Dollar,
    DoubleDollar,
    Paren,
    Bracket,
    Command,
}

impl MathDelim {
    pub fn display(self) -> bool {
        matches!(self, Self::DoubleDollar | Self::Bracket)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum AtomKind {
    Timestamp(Timestamp),
    Link(String),
    Math { tex: String, delim: MathDelim },
    Entity(String),
    FootnoteRef(String),
    Cookie(String),
}

impl Rich {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}
