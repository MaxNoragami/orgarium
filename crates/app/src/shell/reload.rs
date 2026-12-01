//! Caret remapping across external disk reloads.

/// Map `old_caret` in `old_text` onto the nearest valid char boundary in `new_text`.
pub(super) fn remap_caret(old_text: &str, old_caret: usize, new_text: &str) -> usize {
    let clamped = old_text.floor_char_boundary(old_caret.min(old_text.len()));
    let prefix = &old_text[..clamped];
    let line_idx = prefix.bytes().filter(|&b| b == b'\n').count();
    let col_bytes = prefix
        .rsplit_once('\n')
        .map_or(prefix.len(), |(_, tail)| tail.len());
    let mut offset = 0;
    for (i, line) in new_text.split('\n').enumerate() {
        if i == line_idx {
            let col = line.floor_char_boundary(col_bytes.min(line.len()));
            return offset + col;
        }
        offset += line.len() + 1;
    }
    new_text.len()
}
