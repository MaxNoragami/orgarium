//! Undo and redo as whole-text snapshots. A run of typing, of Backspace
//! or of Delete stays one step until the caret moves, the run stops
//! being adjacent, a new word starts after a space, or the page says the
//! typing paused.
use crate::Selection;
use std::ops::Range;

/// What an undo step groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Typing,
    Backspace,
    Forward,
    Other,
}

/// The run an edit may continue: its kind, where the next edit of the
/// same kind would happen, and whether the last thing typed was a space.
#[derive(Clone, Copy, Debug)]
struct Run {
    group: Group,
    at: usize,
    after_space: bool,
}

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<(String, Selection)>,
    redo: Vec<(String, Selection)>,
    run: Option<Run>,
    /// Inside one command: its edits are one step, recorded at the first.
    command: Option<bool>,
}

impl History {
    /// Before replacing `range` with `with`: start a new step from `text`
    /// and `sel` unless this edit continues the open run.
    pub fn record(
        &mut self,
        text: &str,
        sel: Selection,
        range: &Range<usize>,
        with: &str,
        group: Group,
    ) {
        if let Some(recorded) = self.command.as_mut() {
            if !*recorded {
                *recorded = true;
                self.undo.push((text.to_owned(), sel));
                self.redo.clear();
            }
            self.run = None;
            return;
        }
        if !self.continues(range, with, group) {
            self.undo.push((text.to_owned(), sel));
            self.redo.clear();
        }
        self.run = match group {
            Group::Typing if !with.contains('\n') => Some(Run {
                group,
                at: range.start + with.len(),
                after_space: with.ends_with(char::is_whitespace),
            }),
            Group::Backspace | Group::Forward => Some(Run {
                group,
                at: range.start,
                after_space: false,
            }),
            _ => None,
        };
    }

    fn continues(&self, range: &Range<usize>, with: &str, group: Group) -> bool {
        let Some(run) = self.run.filter(|r| r.group == group) else {
            return false;
        };
        match group {
            Group::Typing => {
                let new_word = run.after_space && with.starts_with(char::is_alphanumeric);
                range.is_empty() && range.start == run.at && !new_word
            }
            Group::Backspace => with.is_empty() && range.end == run.at,
            Group::Forward => with.is_empty() && range.start == run.at,
            Group::Other => false,
        }
    }

    /// The next edit starts a step of its own.
    pub fn close(&mut self) {
        self.run = None;
    }

    /// Start or end one command: its edits make one step.
    pub fn command(&mut self, open: bool) {
        self.run = None;
        self.command = open.then_some(false);
    }

    pub fn in_command(&self) -> bool {
        self.command.is_some()
    }

    pub fn undo(&mut self, text: &str, sel: Selection) -> Option<(String, Selection)> {
        let step = self.undo.pop()?;
        self.redo.push((text.to_owned(), sel));
        self.run = None;
        Some(step)
    }

    pub fn redo(&mut self, text: &str, sel: Selection) -> Option<(String, Selection)> {
        let step = self.redo.pop()?;
        self.undo.push((text.to_owned(), sel));
        self.run = None;
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Dir, Selection, TextEditor, Unit};

    fn typed(keys: &[&str]) -> TextEditor {
        let mut e = TextEditor::new("");
        for k in keys {
            e.type_text(k);
        }
        e
    }

    #[test]
    fn a_new_word_after_a_space_is_a_new_step() {
        let mut e = typed(&["h", "i", " ", "y", "o", "u"]);
        e.undo();
        assert_eq!(e.text(), "hi ");
        e.undo();
        assert_eq!(e.text(), "");
    }

    #[test]
    fn moving_the_caret_or_a_pause_breaks_the_run() {
        let mut e = typed(&["a", "b"]);
        e.set_selection(Selection::caret(1));
        e.type_text("x");
        e.undo();
        assert_eq!(e.text(), "ab");
        let mut e = typed(&["a", "b"]);
        e.break_undo_group();
        e.type_text("c");
        e.undo();
        assert_eq!(e.text(), "ab");
    }

    #[test]
    fn a_run_of_backspace_or_delete_is_one_step() {
        let mut e = TextEditor::new("one two\n");
        e.set_selection(Selection::caret(7));
        for _ in 0..3 {
            e.delete(Dir::Back, Unit::Grapheme);
        }
        assert_eq!(e.text(), "one \n");
        e.set_selection(Selection::caret(0));
        e.delete(Dir::Forward, Unit::Grapheme);
        e.delete(Dir::Forward, Unit::Grapheme);
        assert_eq!(e.text(), "e \n");
        e.undo();
        assert_eq!(e.text(), "one \n");
        e.undo();
        assert_eq!(e.text(), "one two\n");
        assert_eq!(e.sel, Selection::caret(7), "the caret where the run began");
    }
}
