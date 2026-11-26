//! A seeded person: types a note with typos, fixes some at once and some
//! later, skips words and blocks and goes back for them, and varies how
//! they move, select, delete and format. The finished note must equal the
//! original, whatever the seed.
use crate::{Step, Target};

/// splitmix64: small, fast, and the same everywhere for a given seed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// True with probability `p`.
    pub fn chance(&mut self, p: f64) -> bool {
        (self.draw() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }

    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.draw() % n as u64) as usize
        }
    }
}

/// How error-prone the person is.
#[derive(Clone, Copy, Debug)]
pub struct Habits {
    /// Per letter: hit a wrong key, double, swap or drop one.
    pub typo: f64,
    /// Of typos: noticed only later, during the review.
    pub late_fix: f64,
    /// Per word: left out, added during the review.
    pub skip_word: f64,
    /// Per edit in the review: undo it and redo it.
    pub undo_redo: f64,
}

impl Default for Habits {
    fn default() -> Self {
        Self {
            typo: 0.03,
            late_fix: 0.3,
            skip_word: 0.02,
            undo_redo: 0.1,
        }
    }
}

/// A neighbour on a QWERTY keyboard, keeping case.
fn neighbour(c: char, rng: &mut Rng) -> char {
    const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
    let lower = c.to_ascii_lowercase();
    for row in ROWS {
        if let Some(i) = row.find(lower) {
            let b = row.as_bytes();
            let j = if i == 0 {
                1
            } else if i + 1 == b.len() || rng.chance(0.5) {
                i - 1
            } else {
                i + 1
            };
            let n = b[j] as char;
            return if c.is_ascii_uppercase() {
                n.to_ascii_uppercase()
            } else {
                n
            };
        }
    }
    c
}

/// A late fix: the wrong text as typed and what it should be. `anchor` is
/// unique text right after it, so the fix can find its place.
pub struct Pending {
    pub wrong: String,
    pub right: String,
    pub anchor: String,
}

/// Type `word` like a person: maybe with a typo fixed at once, or left for
/// later (recorded in `pending`).
fn type_word(word: &str, rng: &mut Rng, h: &Habits, steps: &mut Vec<Step>) -> Option<String> {
    let letters: Vec<char> = word.chars().collect();
    let plain = letters.len() >= 3 && letters.iter().all(|c| c.is_ascii_alphabetic());
    if !plain || !rng.chance(h.typo * letters.len() as f64) {
        steps.push(Step::Type(word.into()));
        return None;
    }
    let at = 1 + rng.below(letters.len() - 1);
    let mut wrong = letters.clone();
    match rng.below(4) {
        0 => wrong[at] = neighbour(letters[at], rng),
        1 => wrong.insert(at, letters[at]),
        2 if at + 1 < letters.len() => wrong.swap(at, at + 1),
        _ => {
            wrong.remove(at);
        }
    }
    let wrong: String = wrong.into_iter().collect();
    if wrong == word {
        steps.push(Step::Type(word.into()));
        return None;
    }
    if rng.chance(h.late_fix) {
        steps.push(Step::Type(wrong.clone()));
        return Some(wrong);
    }
    // Noticed at once: back up over the mistake and retype.
    let common = wrong
        .chars()
        .zip(word.chars())
        .take_while(|(a, b)| a == b)
        .count();
    steps.push(Step::Type(wrong.clone()));
    let back = wrong.chars().count() - common;
    steps.push(Step::Keys(vec!["backspace"; back].join(" ")));
    steps.push(Step::Type(word.chars().skip(common).collect()));
    None
}

/// Text that follows a mistake, to find it again: plain words only, as
/// Org syntax like `~code~` is not what the page shows.
fn anchor(rest: &str, note: &str) -> Option<String> {
    let plain: String = rest
        .chars()
        .take_while(|c| !"*/_~=+[]<>$\\{}|".contains(*c))
        .take(24)
        .collect();
    (plain.trim().len() >= 6 && note.matches(plain.as_str()).count() == 1).then_some(plain)
}

/// Type a line of text with typos and skipped words. Returns late fixes.
///
/// `note` is the whole note's visible text: a late fix needs text after
/// the mistake that occurs only once, to find its way back.
pub fn type_text(
    text: &str,
    note: &str,
    rng: &mut Rng,
    h: &Habits,
    steps: &mut Vec<Step>,
) -> Vec<Pending> {
    let mut pending = Vec::new();
    let words: Vec<&str> = text.split_inclusive(' ').collect();
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        let bare = w.trim_end();
        // Skip a word now and add it during the review, if the next word
        // makes a unique enough anchor.
        let plain = bare.len() >= 3 && bare.chars().all(|c| c.is_alphabetic());
        if i + 1 < words.len()
            && plain
            && rng.chance(h.skip_word)
            && let Some(anchor) = anchor(&words[i + 1..].concat(), note)
        {
            pending.push(Pending {
                wrong: String::new(),
                right: w.into(),
                anchor,
            });
            i += 1;
            continue;
        }
        if let Some(wrong) = type_word(bare, rng, h, steps) {
            let rest = w[bare.len()..].to_owned() + &words[i + 1..].concat();
            if let Some(anchor) = anchor(&rest, note) {
                pending.push(Pending {
                    wrong,
                    right: bare.into(),
                    anchor,
                });
            } else {
                // Too close to the end to find again: fix it now.
                steps.push(Step::Keys("ctrl-backspace".into()));
                steps.push(Step::Type(bare.into()));
            }
        }
        let space = &w[bare.len()..];
        if !space.is_empty() {
            steps.push(Step::Type(space.into()));
        }
        i += 1;
    }
    pending
}

/// Steps that go back and fix a late typo or insert a skipped word, using
/// one of the ways a person moves and deletes.
pub fn fix(p: &Pending, rng: &mut Rng, h: &Habits) -> Vec<Step> {
    let at = Target::Text {
        text: format!("{}{}", p.wrong, p.anchor),
        nth: 0,
        end: false,
    };
    let mut steps = vec![Step::Say(format!("Fixing {:?} → {:?}", p.wrong, p.right))];
    if rng.chance(0.3) {
        steps.push(Step::Click {
            target: at,
            count: 1,
        });
    } else {
        steps.push(Step::GoTo(at));
    }
    let len = p.wrong.chars().count();
    if len > 0 {
        let how = rng.below(3);
        let select = match how {
            0 => vec!["shift-right"; len].join(" "),
            1 => "ctrl-shift-right".to_owned(),
            _ => vec!["delete"; len].join(" "),
        };
        steps.push(Step::Keys(select));
    }
    let right = p.right.trim_end();
    steps.push(Step::Type(right.into()));
    if p.wrong.is_empty() && p.right.ends_with(' ') {
        steps.push(Step::Type(" ".into()));
    }
    if rng.chance(h.undo_redo) {
        steps.push(Step::Keys("ctrl-z ctrl-y".into()));
    }
    steps
}
