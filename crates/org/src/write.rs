//! Org output: blocks as they were read, and a planning line written from its items.
use org_model::*;

pub fn document(doc: &Document) -> String {
    let mut out = doc.leading.clone();
    for block in &doc.blocks {
        out.push_str(&block.source);
        out.push_str(&block.trailing);
    }
    if !doc.final_newline && out.ends_with('\n') {
        out.pop();
    }
    out
}

/// A planning line, without its newline: unchanged items as written, the others from their dates.
pub fn planning(p: &Planning) -> String {
    let mut out = p.indent.clone();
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
    out
}
