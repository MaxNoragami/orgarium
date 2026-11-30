use crate::{Rich, Timestamp};

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Heading(Heading),
    Planning(Planning),
    Drawer(Drawer),
    Keyword(Keyword),
    /// `#+title:`, editable as the note's title.
    Title(Title),
    Paragraph(Paragraph),
    ListItem(ListItem),
    /// `[fn:label] text` footnote definition.
    Footnote(Footnote),
    Table(Table),
    /// Opening line of a quote, center or special block. The blocks up to
    /// the matching `End` are its content, edited like any other blocks.
    Begin(Fence),
    End(Fence),
    /// Source, example, export, comment and verse blocks: literal body.
    Verbatim(Verbatim),
    /// Lines kept as written: LaTeX environments, fixed-width, comments,
    /// rules, clock and diary lines, dynamic blocks.
    Literal(Literal),
}

/// A priority as Org holds it: a number from 0 to 64, or a letter's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Priority(pub u8);

impl Priority {
    /// The priority `[#text]` holds: a letter in either case, or a number from 0 to 64 without a leading zero, as `org-priority-value-regexp` reads it with case folding.
    pub fn parse(text: &str) -> Option<Self> {
        let b = text.as_bytes();
        match b {
            [c] if c.is_ascii_alphabetic() || c.is_ascii_digit() => Some(Self::of_byte(*c)),
            [b'1'..=b'5', b'0'..=b'9'] | [b'6', b'0'..=b'4'] => text.parse().ok().map(Self),
            _ => None,
        }
    }

    fn of_byte(c: u8) -> Self {
        match c {
            b'0'..=b'9' => Self(c - b'0'),
            _ => Self(c),
        }
    }

    /// A number, not a letter.
    pub fn is_number(self) -> bool {
        self.0 <= 64
    }

    /// Whether Org's commands can set it: a number or a capital letter.
    pub fn settable(self) -> bool {
        self.is_number() || self.0.is_ascii_uppercase()
    }
}

impl std::fmt::Display for Priority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.is_number() {
            true => write!(f, "{}", self.0),
            false => write!(f, "{}", self.0 as char),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: usize,
    pub keyword: Option<String>,
    pub priority: Option<Priority>,
    pub title: Rich,
    pub tags: Vec<String>,
    /// Whitespace between the title and the tags.
    pub tags_gap: String,
    /// Whitespace at the end of the line.
    pub tail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanningKind {
    Scheduled,
    Deadline,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanningItem {
    pub kind: PlanningKind,
    pub stamp: Timestamp,
    /// The item in its line, from its keyword to the end of its date.
    pub range: std::ops::Range<usize>,
    /// Its date in its line.
    pub date: std::ops::Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Planning {
    pub indent: String,
    pub items: Vec<PlanningItem>,
    pub tail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub key: String,
    /// Whitespace between `:KEY:` and the value.
    pub gap: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DrawerBody {
    Properties(Vec<Property>),
    Lines(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawer {
    pub indent: String,
    /// Name as written, e.g. `PROPERTIES` or `properties`.
    pub name: String,
    pub body: DrawerBody,
    /// Closing line without newline, e.g. `:END:`.
    pub close: String,
}

impl Drawer {
    /// A property drawer: named PROPERTIES and placed where Org reads
    /// properties (after a heading or planning line, or at the file top).
    pub fn is_properties(&self) -> bool {
        matches!(self.body, DrawerBody::Properties(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keyword {
    pub indent: String,
    pub key: String,
    pub gap: String,
    /// Plain text, edited in place like a property's value.
    pub value: Rich,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    pub indent: String,
    /// The keyword as written, e.g. `title` or `TITLE`.
    pub key: String,
    pub gap: String,
    pub text: Rich,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Paragraph {
    pub indent: String,
    /// Lines joined by `\n`, with the common indent removed.
    pub text: Rich,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    pub indent: String,
    /// Everything between the indent and the text: bullet, counter,
    /// checkbox and their spacing, e.g. `- [ ] ` or `1.  `.
    pub marker: String,
    /// Where the checkbox's `[` is in `marker`, as the parser found it.
    pub checkbox: Option<usize>,
    pub text: Rich,
    /// Indent of continuation lines.
    pub hang: String,
}

impl ListItem {
    pub fn bullet(&self) -> &str {
        self.marker.split_whitespace().next().unwrap_or("")
    }

    pub fn ordered(&self) -> bool {
        self.bullet().ends_with(['.', ')'])
    }

    /// The checkbox's mark: `' '`, `'X'`, `'x'` or `'-'`.
    pub fn checkbox(&self) -> Option<char> {
        self.checkbox
            .map(|at| self.marker.as_bytes()[at + 1] as char)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Footnote {
    pub label: String,
    /// Whitespace between the label and the text.
    pub gap: String,
    pub text: Rich,
    pub hang: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Rule,
    Cells(Vec<Cell>),
}

/// A table cell: its text as written, without the padding around it, and the inline objects read from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub source: String,
    pub text: Rich,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub indent: String,
    pub rows: Vec<Row>,
    /// Column count when the table contains only separator rows.
    pub rule_columns: usize,
    /// `#+TBLFM:` lines as written, without newlines.
    pub formulas: Vec<String>,
}

/// A `#+begin_NAME` or `#+end_NAME` line, without newline.
#[derive(Clone, Debug, PartialEq)]
pub struct Fence {
    pub line: String,
}

impl Fence {
    pub fn new(line: impl Into<String>) -> Self {
        Self { line: line.into() }
    }

    /// Block name in lowercase, e.g. `quote`.
    pub fn kind(&self) -> String {
        let rest = self.line.trim_start();
        let lower = rest.to_ascii_lowercase();
        let name = lower
            .strip_prefix("#+begin_")
            .or_else(|| lower.strip_prefix("#+end_"))
            .unwrap_or("");
        name.split_whitespace().next().unwrap_or("").to_owned()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verbatim {
    pub open: String,
    /// The lines between, joined by `\n`, without a final one: plain
    /// text, edited like any other.
    pub body: Rich,
    pub close: String,
}

impl Verbatim {
    /// Block type in lowercase, e.g. `src`.
    pub fn kind(&self) -> String {
        block_name(&self.open)
    }

    /// Language of a source block.
    pub fn language(&self) -> Option<&str> {
        let rest = self.open.trim_start().get(8..)?;
        rest.split_whitespace().nth(1)
    }
}

fn block_name(open: &str) -> String {
    let rest = open.trim_start().get(8..).unwrap_or("");
    rest.split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiteralKind {
    LatexEnv,
    FixedWidth,
    Comment,
    Rule,
    Clock,
    Diary,
    Dynamic,
    /// Anything without a structure of its own here; edited as source.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Literal {
    pub kind: LiteralKind,
    /// Lines as written, each ending in `\n`.
    pub text: String,
}
