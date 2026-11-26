//! Caret units within a block's text: graphemes and words.
use unicode_segmentation::UnicodeSegmentation;

pub fn prev_grapheme(text: &str, at: usize) -> usize {
    text[..at]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(i, _)| i)
}

pub fn next_grapheme(text: &str, at: usize) -> usize {
    text[at..]
        .graphemes(true)
        .next()
        .map_or(at, |g| at + g.len())
}

fn wordish(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
}

/// Start of the word before `at`, skipping whitespace and punctuation.
pub fn prev_word(text: &str, at: usize) -> usize {
    let mut found_word = false;
    let mut pos = at;
    for (i, w) in text[..at].split_word_bound_indices().rev() {
        if wordish(w) {
            if found_word {
                break;
            }
            found_word = true;
            pos = i;
        } else if found_word {
            break;
        } else {
            pos = i;
        }
    }
    pos
}

/// End of the word after `at`, skipping whitespace and punctuation.
pub fn next_word(text: &str, at: usize) -> usize {
    let mut found_word = false;
    let mut pos = at;
    for (i, w) in text[at..].split_word_bound_indices() {
        if wordish(w) {
            if found_word {
                break;
            }
            found_word = true;
            pos = at + i + w.len();
        } else if found_word {
            break;
        } else {
            pos = at + i + w.len();
        }
    }
    pos
}

/// Range of the word (or run of other characters) at `at`.
pub fn word_at(text: &str, at: usize) -> std::ops::Range<usize> {
    for (i, w) in text.split_word_bound_indices() {
        if at < i + w.len() || i + w.len() == text.len() {
            if !wordish(w) && at == i && i > 0 {
                let before = text[..i].split_word_bound_indices().next_back();
                if let Some((j, prev)) = before.filter(|(_, p)| wordish(p)) {
                    return j..j + prev.len();
                }
            }
            return i..i + w.len();
        }
    }
    at..at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        let t = "one, two  three";
        assert_eq!(prev_word(t, t.len()), 10);
        assert_eq!(prev_word(t, 10), 5);
        assert_eq!(next_word(t, 0), 3);
        assert_eq!(next_word(t, 3), 8);
        assert_eq!(word_at(t, 6), 5..8);
        assert_eq!(word_at(t, 8), 5..8);
    }

    #[test]
    fn graphemes() {
        let t = "e\u{301}x";
        assert_eq!(next_grapheme(t, 0), 3);
        assert_eq!(prev_grapheme(t, 3), 0);
    }
}
