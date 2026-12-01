//! Reading blocks again from a point in the text, after an edit.
use crate::lines::{blank, heading};
use crate::parse::{Context, blocks_until};
use org_model::{Block, BlockKind, Document, LiteralKind};

fn comment(b: &Block) -> bool {
    matches!(&b.kind, BlockKind::Literal(l) if l.kind == LiteralKind::Comment)
}

/// Whether a line below `block` can change how it reads: it opens a fence that looks ahead for its closer and found none.
pub fn open_ended(block: &Block) -> bool {
    let closed = match &block.kind {
        BlockKind::Begin(_) | BlockKind::Verbatim(_) | BlockKind::Drawer(_) => true,
        BlockKind::Literal(l) => matches!(l.kind, LiteralKind::Dynamic | LiteralKind::LatexEnv),
        _ => false,
    };
    let first = block.source.split('\n').next().unwrap_or("");
    let (_, rest) = crate::lines::split_indent(crate::lines::content(first));
    crate::lines::opener(rest).is_some() && !closed
}

/// What the parser carries from the blocks above a line into it.
#[derive(Debug, PartialEq)]
pub struct Above<'a> {
    last: [Option<&'a Block>; 2],
    properties_may_follow: bool,
}

impl<'a> Above<'a> {
    pub fn of(blocks: &'a [Block]) -> Self {
        let n = blocks.len();
        Self {
            last: [blocks.get(n.wrapping_sub(1)), blocks.get(n.wrapping_sub(2))],
            properties_may_follow: crate::parse::file_properties_may_follow(blocks),
        }
    }
}

/// Blocks read again from a point in the text.
#[derive(Debug, Default)]
pub struct Partial {
    /// Blank lines at the top, when read from the start.
    pub leading: Option<String>,
    pub blocks: Vec<Block>,
    /// Where reading stopped: the start of the next block, or the end.
    pub end: usize,
    /// How far the text was split into lines to read it.
    pub split: usize,
    pub final_newline: bool,
}

/// The lines of a text from a point, read a section at a time.
struct Lines<'a> {
    rest: std::str::SplitInclusive<'a, char>,
    at: usize,
    len: usize,
    /// The last line with the newline it lacks, when it lacks one.
    last: Option<&'a str>,
}

impl<'a> Lines<'a> {
    /// Read lines into `lines` until one at index `from` or later is a heading, which no block reads past; returns its index, or `None` at the end of the text.
    fn grow(
        &mut self,
        lines: &mut Vec<&'a str>,
        starts: &mut Vec<usize>,
        from: usize,
    ) -> Option<usize> {
        for line in self.rest.by_ref() {
            let i = lines.len();
            starts.push(self.at);
            self.at += line.len();
            let line = match self.last {
                Some(own) if self.at == self.len => own,
                _ => line,
            };
            lines.push(line);
            if i >= from && heading(line).is_some() {
                return Some(i);
            }
        }
        if starts.last() != Some(&self.len) {
            starts.push(self.len);
        }
        None
    }
}

/// Blocks of `src` from top-level block start `from`, after `above`, until `stop` holds at one. It reads the text a section at a time, so it reads no further than the section where it stops.
pub fn parse_from(
    src: &str,
    cx: &Context,
    from: usize,
    above: &[Block],
    mut stop: impl FnMut(usize, Above) -> bool,
) -> Partial {
    let final_newline = src.is_empty() || src.ends_with('\n');
    let last =
        (!final_newline).then(|| format!("{}\n", &src[src.rfind('\n').map_or(0, |n| n + 1)..]));
    let mut text = Lines {
        rest: src[from..].split_inclusive('\n'),
        at: from,
        len: src.len(),
        last: last.as_deref(),
    };
    let (mut lines, mut starts) = (Vec::new(), Vec::new());
    let mut pause = text.grow(&mut lines, &mut starts, 1);
    let keep = above.iter().rposition(|b| !comment(b)).unwrap_or(0);
    let seed = keep.min(above.len().saturating_sub(2));
    let mut doc = Document {
        blocks: above[seed..].to_vec(),
        ..Document::default()
    };
    let mut i = 0;
    let mut leading = None;
    if from == 0 {
        let top = lines.iter().take_while(|l| blank(l)).count();
        leading = Some(lines[..top].concat());
        i = top;
    }
    let mut asked = None;
    loop {
        let mut paused = false;
        i = blocks_until(&lines, i, cx, &mut doc, &mut |i, blocks| {
            if asked == Some(i) {
                return false;
            }
            asked = Some(i);
            let stopped = stop(starts[i], Above::of(blocks));
            paused = !stopped && Some(i) == pause;
            stopped || paused
        });
        if !paused {
            break;
        }
        pause = text.grow(&mut lines, &mut starts, i + 1);
    }
    Partial {
        leading,
        blocks: doc.blocks.split_off(above.len() - seed),
        end: starts[i],
        split: text.at,
        final_newline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "\n# c\n* A\nText\n\n* B\n- item\n#+begin_quote\nq\n#+end_quote";

    #[test]
    fn read_from_the_start_or_a_heading_as_the_whole_text_reads() {
        let whole = crate::parse(NOTE);
        let cx = Context::of(&crate::parse(NOTE));
        let all = parse_from(NOTE, &cx, 0, &[], |_, _| false);
        assert_eq!(all.leading.as_deref(), Some(whole.leading.as_str()));
        assert_eq!(all.blocks, whole.blocks);
        assert!(!all.final_newline);
        let b = NOTE.find("* B").unwrap();
        let tail = parse_from(NOTE, &cx, b, &whole.blocks[..3], |_, _| false);
        assert_eq!(tail.blocks, whole.blocks[3..]);
        assert_eq!(tail.end, NOTE.len());
    }

    /// Exactly the lines the parser reads as fence openers look ahead: an unclosed one, not a keyword that starts like one.
    #[test]
    fn only_an_unclosed_opener_is_open_ended() {
        let cases = [
            ("#+begin_src\nx\n", true),
            ("#+BEGIN_QUOTE\nx\n", true),
            ("#+begin: clocktable\nx\n", true),
            ("\\begin{equation}\nx\n", true),
            (":LOGBOOK:\nx\n", true),
            ("#+begin_src\nx\n#+end_src\n", false),
            ("#+BEGINNER: value\n", false),
            ("#+begin_\nx\n", false),
            ("\\begin{x\n", false),
            ("Text\n", false),
        ];
        for (text, open) in cases {
            let doc = crate::parse(text);
            assert_eq!(open_ended(&doc.blocks[0]), open, "{text:?}");
        }
    }

    #[test]
    fn no_block_runs_past_a_heading_below_it() {
        let lines = [
            ("#+begin_src", "#+end_src"),
            ("  #+BEGIN_EXAMPLE x", "#+END_EXAMPLE"),
            ("#+begin_quote", "#+end_quote"),
            ("#+begin_foo", "#+end_foo"),
            ("#+begin: clocktable", "#+end:"),
            (":PROPERTIES:", ":END:"),
            (":LOGBOOK:", ":END:"),
            ("\\begin{equation}", "\\end{equation}"),
            ("[fn:1] a note", "more"),
            ("- item", "  more"),
            ("| a |", "| b |"),
            ("# comment", "# more"),
            (": fixed", ": more"),
            ("#+title: T", "x"),
            ("Text", "more"),
        ];
        for (open, close) in lines {
            let doc = crate::parse(&format!("{open}\n* H\n{close}\n"));
            let first = &doc.blocks[0];
            assert!(!matches!(first.kind, BlockKind::Begin(_)), "{open}");
            assert!(!first.source.contains("* H"), "{open}");
        }
    }

    /// Stopping at a heading splits no line of the section below it.
    #[test]
    fn reading_that_stops_at_a_heading_splits_nothing_below_it() {
        let text = format!(
            "first\n\nsecond\n\nthird\n\n* Huge\n{}",
            "line\n".repeat(1000)
        );
        let huge = text.find("* Huge").unwrap();
        let cx = Context::of(&crate::parse(&text));
        let part = parse_from(&text, &cx, 0, &[], |at, _| at == huge);
        assert_eq!(part.end, huge);
        assert_eq!(
            part.split,
            huge + "* Huge\n".len(),
            "split up to the heading's line"
        );
    }

    #[test]
    fn reading_stops_where_asked() {
        let cx = Context::of(&crate::parse(NOTE));
        let b = NOTE.find("* B").unwrap();
        let part = parse_from(NOTE, &cx, 0, &[], |at, _| at == b);
        assert_eq!(part.end, b);
        assert_eq!(part.blocks.len(), 3, "the comment, A and its text");
    }
}
