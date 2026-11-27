//! Muting the Org prefix of a line shown as its source.
use crate::style;
use gpui::TextRun;

/// Length of `** TODO [#A] ` at the start of a heading's Org line.
pub(crate) fn source_prefix(text: &str) -> usize {
    let stars = text.bytes().take_while(|b| *b == b'*').count();
    let mut end = stars + usize::from(text[stars..].starts_with(' '));
    let rest = &text[end..];
    let word = rest.split(' ').next().unwrap_or("");
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_uppercase()) && rest.len() > word.len() {
        end += word.len() + 1;
    }
    let b = text.as_bytes();
    if b.len() >= end + 5 && &b[end..end + 2] == b"[#" && b[end + 3] == b']' {
        end += 5;
    }
    end.min(text.len())
}

/// Show the first `len` bytes of a run list in the muted color.
pub(crate) fn mute_prefix(runs: &mut Vec<TextRun>, len: usize) {
    let mut out = Vec::with_capacity(runs.len() + 1);
    let mut at = 0;
    for run in runs.drain(..) {
        let whole = run.len;
        if at >= len || run.len == 0 {
            out.push(run);
        } else if at + run.len <= len {
            out.push(TextRun {
                color: style::muted(),
                ..run
            });
        } else {
            let head = len - at;
            out.push(TextRun {
                len: head,
                color: style::muted(),
                ..run.clone()
            });
            out.push(TextRun {
                len: run.len - head,
                ..run
            });
        }
        at += whole;
    }
    *runs = out;
}
