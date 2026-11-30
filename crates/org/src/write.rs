//! Org output: blocks as they were read.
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
