//! Playbooks: scripts of a person writing and editing a note.
//!
//! One step per line:
//!
//! ```text
//! say Writing the title          narration, shown while playing
//! type * TODO Buy milk           typed one key at a time
//! key enter                      keystrokes, space separated: `ctrl-b left`
//! newline                        Shift+Enter (a line break inside a block)
//! goto "milk"                    move there with arrow keys (start of word)
//! goto end "milk"                … or its end
//! click "milk"                   click the word; `double-click` selects it
//! click chip todo "Buy"          click a chip on the block containing "Buy"
//! click control "day-2025-06-13" click a named control (picker, menus)
//! click control "dial" 0 -92     … at an offset from its centre
//! expect org "* TODO"            the saved Org contains this
//! expect popover picker          picker | menu | field | completion | none
//! expect shown quote "Not all"   the block with this text is shown so:
//!                                heading N, quote, code, bullet, number,
//!                                checkbox, title, hidden, paragraph
//! pause 400                      milliseconds, when playing visibly
//! ```
//!
//! Quoted text may use `\n` and `\"`.
pub mod compare;
pub mod generate;
pub mod human;
pub mod picking;
mod revise;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The `nth` occurrence of `text` in editable text.
    Text { text: String, nth: usize, end: bool },
    /// A chip of `kind` on the first block containing `near`.
    Chip { kind: String, near: String },
    /// A named control, at an offset from its centre.
    Control { name: String, dx: i32, dy: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expect {
    OrgContains(String),
    Popover(String),
    /// The block showing `text` is shown as `kind`.
    Shown {
        kind: String,
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Say(String),
    Type(String),
    Keys(String),
    GoTo(Target),
    Click { target: Target, count: usize },
    Expect(Expect),
    Pause(u64),
}

fn unquote(s: &str) -> Option<String> {
    let inner = s.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\\n", "\n").replace("\\\"", "\""))
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\\\"").replace('\n', "\\n"))
}

fn target(rest: &str) -> Option<Target> {
    let rest = rest.trim();
    if let Some(control) = rest.strip_prefix("control ") {
        let control = control.trim();
        let close = control[1..].find('"')? + 2;
        let name = unquote(&control[..close])?;
        let mut offset = control[close..]
            .split_whitespace()
            .map(|n| n.parse::<i32>());
        let dx = offset.next().unwrap_or(Ok(0)).ok()?;
        let dy = offset.next().unwrap_or(Ok(0)).ok()?;
        return Some(Target::Control { name, dx, dy });
    }
    if let Some(chip) = rest.strip_prefix("chip ") {
        let (kind, near) = chip.trim().split_once(' ')?;
        return Some(Target::Chip {
            kind: kind.into(),
            near: unquote(near)?,
        });
    }
    let (end, rest) = match rest.strip_prefix("end ") {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let (nth, rest) = match rest
        .split_once(' ')
        .filter(|(n, _)| n.parse::<usize>().is_ok())
    {
        Some((n, r)) => (n.parse().ok()?, r),
        None => (0, rest),
    };
    Some(Target::Text {
        text: unquote(rest)?,
        nth,
        end,
    })
}

/// Parse a playbook. Errors name the line.
pub fn parse(src: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (n, line) in src.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        // `type` keeps its text exactly, spaces included.
        let (word, rest) = line.split_once(' ').unwrap_or((line.trim_end(), ""));
        let rest = if word == "type" {
            rest
        } else {
            rest.trim_end()
        };
        let bad = || format!("line {}: can't read `{line}`", n + 1);
        let step = match word {
            "say" => Step::Say(rest.into()),
            "type" => Step::Type(rest.into()),
            "key" => Step::Keys(rest.trim().into()),
            "newline" => Step::Keys("shift-enter".into()),
            "goto" => Step::GoTo(target(rest).ok_or_else(bad)?),
            "click" => Step::Click {
                target: target(rest).ok_or_else(bad)?,
                count: 1,
            },
            "double-click" => Step::Click {
                target: target(rest).ok_or_else(bad)?,
                count: 2,
            },
            "expect" => match rest.split_once(' ') {
                Some(("org", text)) => {
                    Step::Expect(Expect::OrgContains(unquote(text).ok_or_else(bad)?))
                }
                Some(("popover", kind)) => Step::Expect(Expect::Popover(kind.trim().into())),
                Some(("shown", what)) => {
                    let q = what.find('"').ok_or_else(bad)?;
                    Step::Expect(Expect::Shown {
                        kind: what[..q].trim().into(),
                        text: unquote(&what[q..]).ok_or_else(bad)?,
                    })
                }
                _ => return Err(bad()),
            },
            "pause" => Step::Pause(rest.trim().parse().map_err(|_| bad())?),
            _ => return Err(bad()),
        };
        steps.push(step);
    }
    Ok(steps)
}

/// Write steps back as a playbook.
pub fn format(steps: &[Step]) -> String {
    let target = |t: &Target| match t {
        Target::Text { text, nth, end } => {
            let end = if *end { "end " } else { "" };
            let nth = if *nth > 0 {
                format!("{nth} ")
            } else {
                String::new()
            };
            format!("{end}{nth}{}", quote(text))
        }
        Target::Chip { kind, near } => format!("chip {kind} {}", quote(near)),
        Target::Control { name, dx: 0, dy: 0 } => format!("control {}", quote(name)),
        Target::Control { name, dx, dy } => format!("control {} {dx} {dy}", quote(name)),
    };
    let mut out = String::new();
    for s in steps {
        let line = match s {
            Step::Say(t) => format!("say {t}"),
            Step::Type(t) => format!("type {t}"),
            Step::Keys(k) if k == "shift-enter" => "newline".into(),
            Step::Keys(k) => format!("key {k}"),
            Step::GoTo(t) => format!("goto {}", target(t)),
            Step::Click {
                target: t,
                count: 2,
            } => format!("double-click {}", target(t)),
            Step::Click { target: t, .. } => format!("click {}", target(t)),
            Step::Expect(Expect::OrgContains(t)) => format!("expect org {}", quote(t)),
            Step::Expect(Expect::Popover(k)) => format!("expect popover {k}"),
            Step::Expect(Expect::Shown { kind, text }) => {
                format!("expect shown {kind} {}", quote(text))
            }
            Step::Pause(ms) => format!("pause {ms}"),
        };
        out.push_str(&line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let src = "say Hi\ntype * TODO a\nkey enter ctrl-b\nnewline\ngoto end 1 \"a \\\"b\\\"\"\nclick chip todo \"a\"\nclick control \"dial\" 0 -92\nexpect shown heading 1 \"a\"\ndouble-click \"x\"\nexpect org \"* TODO\"\nexpect popover picker\npause 300\n";
        let steps = parse(src).unwrap();
        assert_eq!(
            steps[4],
            Step::GoTo(Target::Text {
                text: "a \"b\"".into(),
                nth: 1,
                end: true
            })
        );
        assert_eq!(format(&steps), src);
        assert!(parse("jump").is_err());
    }
}
