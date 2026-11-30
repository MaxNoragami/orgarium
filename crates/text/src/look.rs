//! How the page sets each block: a block decoration over the whole block, read from its kind and from whether it is in the settings block, so the page never reads a block's kind.
use crate::{Deco, DecoKind, Note};
use org_model::BlockKind;

/// How the page sets a whole block: its face, its spacing, and what it draws behind or beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Paragraph,
    /// A list item.
    Item,
    /// A heading of its level: its state, priority, and tags as chips beside its title, and its tags in the tag column.
    Heading(usize),
    /// The title in the settings block: the large page title.
    Title,
    /// A setting in the settings block: a row with its key in the key column.
    Setting,
    /// A planning line under a heading: its dates as pills.
    Planning,
    /// A footnote definition.
    Footnote,
    /// A property drawer: a pill set as the planning line's pills are, and its Org text in the code face while it is open.
    Properties,
    /// A source, example, export, comment, or verse block: on a card in the code face.
    Code,
    /// The opening line of a quote, center, or special block: a quote bar starts below it.
    QuoteOpen,
    /// The closing line of a quote, center, or special block: the quote bar ends above it.
    QuoteClose,
    /// Org text in the code face: tables, drawers, comments and other literal lines, and keyword lines outside the settings block.
    Literal,
}

impl Note {
    /// The decorations over the whole of block `i`, which do not change with the caret: where it sits among the lists and how it is set. They open [`Self::decorations`].
    pub fn block_decorations(&self, i: usize) -> Vec<Deco> {
        let Some((_, lines)) = self.block(i) else {
            return Vec::new();
        };
        vec![
            Deco {
                range: lines.clone(),
                kind: DecoKind::Indent(self.indent(i)),
            },
            Deco {
                range: lines,
                kind: DecoKind::Look(self.look(i)),
            },
        ]
    }

    /// How block `i` is set.
    pub(crate) fn look(&self, i: usize) -> Look {
        let Some((block, _)) = self.block(i) else {
            return Look::Paragraph;
        };
        match &block.kind {
            BlockKind::Heading(h) => Look::Heading(h.level),
            BlockKind::Title(_) if self.is_page_title(i) => Look::Title,
            BlockKind::Title(_) if self.in_settings(i) => Look::Setting,
            BlockKind::Keyword(_) if self.in_settings(i) => Look::Setting,
            BlockKind::Planning(_) => Look::Planning,
            BlockKind::Paragraph(_) => Look::Paragraph,
            BlockKind::ListItem(_) => Look::Item,
            BlockKind::Footnote(_) => Look::Footnote,
            BlockKind::Verbatim(_) => Look::Code,
            BlockKind::Drawer(d) if d.is_properties() => Look::Properties,
            BlockKind::Begin(_) => Look::QuoteOpen,
            BlockKind::End(_) => Look::QuoteClose,
            BlockKind::Title(_)
            | BlockKind::Keyword(_)
            | BlockKind::Table(_)
            | BlockKind::Literal(_)
            | BlockKind::Drawer(_) => Look::Literal,
        }
    }
}
