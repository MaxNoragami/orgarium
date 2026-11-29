use crate::Timestamp;
use std::ops::Range;

/// Placeholder character for an atom inside `Rich::text`.
pub const ATOM: char = '\u{FFFC}';

/// Text with marks over ranges and atoms at placeholder characters.
///
/// The n-th `ATOM` character in `text` is `atoms[n]`. Mark ranges are byte
/// offsets into `text`; marks are ordered outermost first.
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
    /// Bracket link with a description; the mark covers the description.
    Link(String),
    /// Plain URL; the target is the covered text.
    Url,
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
            Self::Link(_) | Self::Url => return None,
        })
    }

    /// Content is literal text with no nested markup.
    pub fn literal(&self) -> bool {
        matches!(self, Self::Code | Self::Verbatim | Self::Url)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub kind: AtomKind,
    /// Exact source. `None` once edited.
    pub source: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathDelim {
    /// `$…$`
    Dollar,
    /// `$$…$$`
    DoubleDollar,
    /// `\(…\)`
    Paren,
    /// `\[…\]`
    Bracket,
    /// A bare command such as `\break` or `\frac{a}{b}`; `tex` is the
    /// whole command.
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
    /// Bracket link without a description.
    Link(String),
    Math {
        tex: String,
        delim: MathDelim,
    },
    /// Named character such as `\alpha`; render with its UTF-8 form.
    Entity(String),
    FootnoteRef(String),
    /// Statistics cookie, e.g. `[1/3]` or `[50%]`.
    Cookie(String),
}

impl Rich {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Write atoms from their structure, except entities, whose spelling (`\alpha{}`) is part of them.
    pub fn forget_sources(&mut self) {
        self.atoms
            .iter_mut()
            .filter(|a| !matches!(a.kind, AtomKind::Entity(_)))
            .for_each(|a| a.source = None);
    }

    /// Byte offsets of atom placeholders, in order.
    pub fn atom_offsets(&self) -> impl Iterator<Item = usize> + '_ {
        self.text.match_indices(ATOM).map(|(i, _)| i)
    }
}
