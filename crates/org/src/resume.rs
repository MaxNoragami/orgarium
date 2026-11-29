//! Reading blocks again from a point in the text, after an edit.
use crate::lines::{blank, keyword, split_indent};
use crate::parse::{Context, blocks_until};
use org_model::{Block, BlockKind, Document, LiteralKind};

impl Context {
    /// The keywords the `#+TODO:` style lines of `src` add, in order.
    pub fn words(src: &str) -> Vec<String> {
        let mut todo: Vec<String> = Vec::new();
        for line in src.lines() {
            let Some((key, _, value)) = keyword(line.trim_start()) else {
                continue;
            };
            if ["todo", "seq_todo", "typ_todo"].contains(&key.to_ascii_lowercase().as_str()) {
                let words = value.split_whitespace().filter(|w| *w != "|");
                todo.extend(words.map(|w| w.split('(').next().unwrap_or(w).to_owned()));
            }
        }
        todo
    }
}

/// Can the block opened on `line` run past a heading on the next line?
pub fn opens_past_heading(line: &str) -> bool {
    let rest = split_indent(line).1;
    rest.get(..8)
        .is_some_and(|r| r.eq_ignore_ascii_case("#+begin_") || r.eq_ignore_ascii_case("#+begin:"))
}

fn comment(b: &Block) -> bool {
    matches!(&b.kind, BlockKind::Literal(l) if l.kind == LiteralKind::Comment)
}

/// What the parser carries from the blocks above a line into it.
#[derive(Debug, PartialEq)]
pub struct Above<'a> {
    last: [Option<&'a Block>; 2],
    comments_only: bool,
}

impl<'a> Above<'a> {
    pub fn of(blocks: &'a [Block]) -> Self {
        let n = blocks.len();
        Self {
            last: [blocks.get(n.wrapping_sub(1)), blocks.get(n.wrapping_sub(2))],
            comments_only: blocks.iter().all(comment),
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
    pub final_newline: bool,
}

/// Blocks of `src` from top-level block start `from`, after `above`, until `stop` holds at one.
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
    let mut lines: Vec<&str> = src[from..].split_inclusive('\n').collect();
    if let (Some(l), Some(own)) = (lines.last_mut(), &last) {
        *l = own;
    }
    let mut starts = Vec::with_capacity(lines.len() + 1);
    let mut at = from;
    for l in &lines {
        starts.push(at);
        at += l.len();
    }
    starts.push(src.len());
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
    let end = blocks_until(&lines, i, cx, &mut doc, &mut |i, blocks| {
        stop(starts[i], Above::of(blocks))
    });
    Partial {
        leading,
        blocks: doc.blocks.split_off(above.len() - seed),
        end: starts[end],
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
        let cx = Context::scan(NOTE);
        let all = parse_from(NOTE, &cx, 0, &[], |_, _| false);
        assert_eq!(all.leading.as_deref(), Some(whole.leading.as_str()));
        assert_eq!(all.blocks, whole.blocks);
        assert!(!all.final_newline);
        let b = NOTE.find("* B").unwrap();
        let tail = parse_from(NOTE, &cx, b, &whole.blocks[..3], |_, _| false);
        assert_eq!(tail.blocks, whole.blocks[3..]);
        assert_eq!(tail.end, NOTE.len());
    }

    #[test]
    fn only_openers_run_past_a_heading_below_them() {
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
            let fenced = matches!(first.kind, BlockKind::Begin(_));
            let past = fenced || first.source.as_deref().unwrap().contains("* H");
            assert_eq!(opens_past_heading(open), past, "{open}");
        }
    }

    #[test]
    fn reading_stops_where_asked() {
        let cx = Context::scan(NOTE);
        let b = NOTE.find("* B").unwrap();
        let part = parse_from(NOTE, &cx, 0, &[], |at, _| at == b);
        assert_eq!(part.end, b);
        assert_eq!(part.blocks.len(), 3, "the comment, A and its text");
    }
}
