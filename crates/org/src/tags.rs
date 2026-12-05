//! Tags as Org reads `#+filetags:`: the value split at spaces, each word split at colons, empty pieces dropped.

/// The characters `split-string` splits at by default: ASCII spaces, tabs, and line and page breaks, not a non-breaking space.
pub const ORG_SPACE: [char; 6] = [' ', '\t', '\n', '\r', '\x0b', '\x0c'];

/// Where each non-empty piece between colons is in `word`.
pub fn tag_pieces(word: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    for piece in word.split(':') {
        if !piece.is_empty() {
            out.push((at, at + piece.len()));
        }
        at += piece.len() + 1;
    }
    out
}

/// The tags in a `#+filetags:` value, in order.
pub fn file_tags(value: &str) -> Vec<&str> {
    value
        .split(ORG_SPACE)
        .flat_map(|word| tag_pieces(word).into_iter().map(move |(a, b)| &word[a..b]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_tags_split_at_spaces_and_colons_and_drop_empty_pieces() {
        assert_eq!(file_tags(":a:b: c  ::d"), ["a", "b", "c", "d"]);
        assert_eq!(
            file_tags("x\ty\u{a0}z"),
            ["x", "y\u{a0}z"],
            "a non-breaking space is no space"
        );
        assert!(file_tags(" :: ").is_empty());
    }
}
