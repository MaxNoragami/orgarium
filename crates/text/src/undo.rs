//! Undo and redo as the edits each step made, so a step costs what its
//! edits cost, not the whole text. A run of typing, of Backspace or of
//! Delete stays one step until the caret moves, the run stops being
//! adjacent, a new word starts after a space, or the page says the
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

/// One replacement: `old` at `at` became `new`.
#[derive(Debug)]
pub(crate) struct Edit {
    pub at: usize,
    pub old: String,
    pub new: String,
}

impl Edit {
    /// Where the edit's text is after it.
    pub fn after(&self) -> Range<usize> {
        self.at..self.at + self.new.len()
    }

    /// Where the edit's text was before it.
    pub fn before(&self) -> Range<usize> {
        self.at..self.at + self.old.len()
    }

    /// Take `next`, which follows this edit in the text, into it.
    fn absorb(&mut self, next: &Edit) -> bool {
        let end = self.at + self.new.len();
        if next.old.is_empty() && next.at == end {
            self.new.push_str(&next.new);
        } else if next.new.is_empty() && next.at + next.old.len() == end && self.new.is_empty() {
            self.old.insert_str(0, &next.old);
            self.at = next.at;
        } else if next.new.is_empty() && next.at == end && self.new.is_empty() {
            self.old.push_str(&next.old);
        } else {
            return false;
        }
        true
    }
}

/// The edits of one step, in order, the selection to come back to on undo, and once undone, the one to come back to on redo.
#[derive(Debug)]
pub(crate) struct Step {
    pub edits: Vec<Edit>,
    pub before: Selection,
    pub after: Selection,
}

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    run: Option<Run>,
    /// Inside one command: its edits are one step, opened at the first.
    command: Option<bool>,
    /// The note's revision after the last edit the steps know.
    revision: u64,
}

impl History {
    /// Replacing `range` of `text` with `with`: start a new step from
    /// `sel` unless this edit continues the open run, and add the edit.
    pub fn record(
        &mut self,
        revision: u64,
        text: &str,
        sel: Selection,
        range: &Range<usize>,
        with: &str,
        group: Group,
    ) {
        if revision != self.revision {
            self.forget();
        }
        let open = match self.command.as_mut() {
            Some(opened) => !std::mem::replace(opened, true),
            None => !self.continues(range, with, group),
        };
        if open || self.undo.is_empty() {
            self.undo.push(Step {
                edits: Vec::new(),
                before: sel,
                after: sel,
            });
        }
        self.redo.clear();
        self.run = match group {
            _ if self.command.is_some() => None,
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
        let edit = Edit {
            at: range.start,
            old: text[range.clone()].to_owned(),
            new: with.to_owned(),
        };
        let edits = &mut self.undo.last_mut().expect("a step").edits;
        if !edits.last_mut().is_some_and(|last| last.absorb(&edit)) {
            edits.push(edit);
        }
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

    /// The step to undo, moved to the redo list with `sel` to come back to.
    pub fn undo(&mut self, sel: Selection) -> Option<&Step> {
        let mut step = self.undo.pop()?;
        step.after = sel;
        self.redo.push(step);
        self.run = None;
        self.redo.last()
    }

    /// The step to redo, moved back to the undo list with `sel` to come back to.
    pub fn redo(&mut self, sel: Selection) -> Option<&Step> {
        let mut step = self.redo.pop()?;
        step.before = sel;
        self.undo.push(step);
        self.run = None;
        self.undo.last()
    }

    /// Steps there are to undo.
    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    /// The note is at `revision` after an edit the steps know.
    pub fn seen(&mut self, revision: u64) {
        self.revision = revision;
    }

    /// Whether the steps describe the note at `revision`: no edit has reached it past them.
    pub fn fits(&self, revision: u64) -> bool {
        revision == self.revision
    }

    /// Forget every step: the text changed in a way they do not describe.
    fn forget(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.run = None;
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
