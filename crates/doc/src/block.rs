use crate::{Document, Rich, Timestamp};

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Heading(Heading),
    Planning(Planning),
    Drawer(Drawer),
    Keyword(Keyword),
    Paragraph(Paragraph),
    ListItem(ListItem),
    /// `[fn:label] text` footnote definition.
    Footnote(Footnote),
    Table(Table),
    /// Quote, center and special blocks: Org content between begin/end lines.
    Container(Container),
    /// Source, example, export, comment and verse blocks: literal body.
    Verbatim(Verbatim),
    /// Lines kept as written: LaTeX environments, fixed-width, comments,
    /// rules, clock and diary lines, dynamic blocks.
    Literal(Literal),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: usize,
    pub keyword: Option<String>,
    pub priority: Option<char>,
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
    pub source: Option<String>,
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
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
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

    pub fn checkbox(&self) -> Option<char> {
        let rest = self.marker[self.bullet().len()..].trim_start();
        let rest = match rest.strip_prefix("[@") {
            Some(r) => r.split_once(']').map_or("", |(_, r)| r.trim_start()),
            None => rest,
        };
        let b = rest.as_bytes();
        (b.len() >= 3 && b[0] == b'[' && b[2] == b']' && matches!(b[1], b' ' | b'X' | b'x' | b'-'))
            .then(|| b[1] as char)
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
    Cells(Vec<Rich>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub indent: String,
    pub rows: Vec<Row>,
    /// `#+TBLFM:` lines as written, without newlines.
    pub formulas: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Container {
    /// Opening line without newline, e.g. `#+begin_quote`.
    pub open: String,
    pub body: Document,
    pub close: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verbatim {
    pub open: String,
    /// Body lines as written, each ending in `\n`.
    pub body: String,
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

impl Container {
    pub fn kind(&self) -> String {
        block_name(&self.open)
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
    /// Anything Folio has no structure for; edited as source.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Literal {
    pub kind: LiteralKind,
    /// Lines as written, each ending in `\n`.
    pub text: String,
}
