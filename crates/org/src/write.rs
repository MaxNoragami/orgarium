//! Org output. Blocks with remembered source are written verbatim; edited
//! blocks are written from their structure in Org's canonical layout.
use org_model::*;

pub use crate::write_rich::rich;

pub fn document(doc: &Document) -> String {
    let mut out = doc.leading.clone();
    for block in &doc.blocks {
        match &block.source {
            Some(source) => out.push_str(source),
            None => self::block(&block.kind, &mut out),
        }
        out.push_str(&block.trailing);
    }
    if !doc.final_newline && out.ends_with('\n') {
        out.pop();
    }
    out
}

fn push_indented(out: &mut String, text: &str, hang: &str) {
    let mut lines = text.split('\n');
    if let Some(first) = lines.next() {
        out.push_str(first);
    }
    for line in lines {
        out.push('\n');
        out.push_str(hang);
        out.push_str(line);
    }
}

fn block(kind: &BlockKind, out: &mut String) {
    match kind {
        BlockKind::Heading(h) => heading(h, out),
        BlockKind::Planning(p) => {
            out.push_str(&p.indent);
            for (n, item) in p.items.iter().enumerate() {
                if n > 0 {
                    out.push(' ');
                }
                out.push_str(match item.kind {
                    PlanningKind::Scheduled => "SCHEDULED: ",
                    PlanningKind::Deadline => "DEADLINE: ",
                    PlanningKind::Closed => "CLOSED: ",
                });
                match &item.source {
                    Some(s) => out.push_str(s),
                    None => out.push_str(&crate::time::write(&item.stamp)),
                }
            }
            out.push_str(&p.tail);
        }
        BlockKind::Drawer(d) => {
            out.push_str(&format!("{}:{}:\n", d.indent, d.name));
            match &d.body {
                DrawerBody::Properties(props) => {
                    for p in props {
                        let line = format!("{}:{}:{}{}\n", d.indent, p.key, p.gap, p.value);
                        out.push_str(&line);
                    }
                }
                DrawerBody::Lines(lines) => out.push_str(lines),
            }
            out.push_str(&d.close);
        }
        BlockKind::Title(t) => {
            out.push_str(&format!("{}#+{}:{}", t.indent, t.key, t.gap));
            out.push_str(&rich(&t.text));
        }
        BlockKind::Keyword(k) => {
            out.push_str(&format!(
                "{}#+{}:{}{}",
                k.indent, k.key, k.gap, k.value.text
            ));
        }
        BlockKind::Paragraph(p) => {
            out.push_str(&p.indent);
            push_indented(out, &rich(&p.text), &p.indent);
        }
        BlockKind::Footnote(f) => {
            out.push_str(&format!("[fn:{}]{}", f.label, f.gap));
            push_indented(out, &rich(&f.text), &f.hang);
        }
        BlockKind::ListItem(item) => {
            out.push_str(&item.indent);
            out.push_str(&item.marker);
            push_indented(out, &rich(&item.text), &item.hang);
        }
        BlockKind::Table(t) => {
            crate::table::write(t, out);
            return;
        }
        BlockKind::Begin(f) | BlockKind::End(f) => out.push_str(&f.line),
        BlockKind::Verbatim(v) => {
            out.push_str(&v.open);
            out.push('\n');
            if !v.body.text.is_empty() {
                out.push_str(&v.body.text);
                out.push('\n');
            }
            out.push_str(&v.close);
        }
        BlockKind::Literal(l) => {
            out.push_str(&l.text);
            return;
        }
    }
    out.push('\n');
}

fn heading(h: &Heading, out: &mut String) {
    let start = out.len();
    out.push_str(&"*".repeat(h.level));
    if let Some(k) = &h.keyword {
        out.push(' ');
        out.push_str(k);
    }
    if let Some(p) = h.priority {
        out.push_str(&format!(" [#{p}]"));
    }
    let title = rich(&h.title);
    if !title.is_empty() {
        out.push(' ');
        out.push_str(&title);
    }
    if !h.tags.is_empty() {
        if title.is_empty() || h.tags_gap.is_empty() {
            out.push(' ');
        }
        out.push_str(&h.tags_gap);
        out.push_str(&format!(":{}:", h.tags.join(":")));
    }
    // Only the stars, or a keyword alone: Org needs the space after it.
    let bare = h.priority.is_none() && title.is_empty() && h.tags.is_empty();
    if out.len() == start + h.level || (bare && h.keyword.is_some()) {
        out.push(' ');
    }
    out.push_str(&h.tail);
}
