//! Checks of our own parser: it reads anything and writes back the same bytes.

/// Reading never panics, inline objects are found in every block's source, and writing gives back the bytes.
pub fn check_document(s: &str) -> Result<(), String> {
    let doc = org_syntax::parse(s);
    for b in &doc.blocks {
        org_syntax::spans::spans(&b.source);
    }
    let written = org_syntax::write(&doc);
    if written != s {
        return Err(format!("round trip wrote {written:?}"));
    }
    Ok(())
}

/// Spans of `s` lie inside it, in order, on character boundaries, and every timestamp found does too.
pub fn inline_holds(s: &str) -> Result<(), String> {
    org_syntax::parse_inline(s);
    let mut end = 0;
    for span in org_syntax::spans::spans(s) {
        let r = &span.range;
        if r.start < end || r.end > s.len() || r.start >= r.end || s.get(r.clone()).is_none() {
            return Err(format!("span {r:?} after {end}"));
        }
        end = r.end;
    }
    for (at, _) in s.char_indices() {
        if let Some((_, len)) = org_syntax::parse_timestamp(&s[at..])
            && s.get(at..at + len).is_none()
        {
            return Err(format!("timestamp at {at} of length {len}"));
        }
    }
    Ok(())
}
