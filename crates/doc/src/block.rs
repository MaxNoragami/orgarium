use crate::{Rich, Timestamp};

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Heading(Heading),
    Planning(Planning),
    Drawer(Drawer),
    Keyword(Keyword),
    Title(Title),
    Paragraph(Paragraph),
    ListItem(ListItem),
    Footnote(Footnote),
    Table(Table),
    Begin(Fence),
    End(Fence),
    Verbatim(Verbatim),
    Literal(Literal),
}

/// As Org holds it: 0 to 64, or a letter's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Priority(pub u8);

impl Priority {
    /// As `org-priority-value-regexp`, ignoring case.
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

    pub fn is_number(self) -> bool {
        self.0 <= 64
    }

    /// Org's commands set only a number or a capital letter.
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
    pub tags_gap: String,
    pub trailing_space: String,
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
    pub range: std::ops::Range<usize>,
    pub date: std::ops::Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Planning {
    pub indent: String,
    pub items: Vec<PlanningItem>,
    pub trailing_space: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub key: String,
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
    pub name: String,
    pub body: DrawerBody,
    pub close: String,
}

impl Drawer {
    /// Where Org reads properties: after a heading or planning line, or at the file top.
    pub fn is_properties(&self) -> bool {
        matches!(self.body, DrawerBody::Properties(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keyword {
    pub indent: String,
    pub key: String,
    pub gap: String,
    pub value: Rich,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    pub indent: String,
    pub key: String,
    pub gap: String,
    pub text: Rich,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Paragraph {
    pub indent: String,
    pub text: Rich,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    pub indent: String,
    pub marker: String,
    pub checkbox: Option<usize>,
    pub text: Rich,
    pub continuation_indent: String,
}

impl ListItem {
    pub fn bullet(&self) -> &str {
        self.marker.split_whitespace().next().unwrap_or("")
    }

    pub fn ordered(&self) -> bool {
        self.bullet().ends_with(['.', ')'])
    }

    pub fn checkbox(&self) -> Option<char> {
        self.checkbox
            .map(|at| self.marker.as_bytes()[at + 1] as char)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Footnote {
    pub label: String,
    pub gap: String,
    pub text: Rich,
    pub continuation_indent: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Rule,
    Cells(Vec<Cell>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub source: String,
    pub text: Rich,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub indent: String,
    pub rows: Vec<Row>,
    pub rule_columns: usize,
    pub formulas: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fence {
    pub line: String,
}

impl Fence {
    pub fn new(line: impl Into<String>) -> Self {
        Self { line: line.into() }
    }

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
    pub body: Rich,
    pub close: String,
}

impl Verbatim {
    pub fn kind(&self) -> String {
        block_name(&self.open)
    }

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
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Literal {
    pub kind: LiteralKind,
    pub text: String,
}
