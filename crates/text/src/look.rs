use crate::{Deco, DecoKind, Note};
use org_model::BlockKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Paragraph,
    Item,
    Heading(usize),
    Title,
    Setting,
    Planning,
    Footnote,
    Properties,
    Code,
    QuoteOpen,
    QuoteClose,
    Literal,
}

impl Note {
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
