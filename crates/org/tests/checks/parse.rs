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
