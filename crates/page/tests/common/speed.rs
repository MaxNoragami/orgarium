use super::{app, open};
use org_text::Selection;
use std::time::{Duration, Instant};

pub const KEYS: usize = 40;

pub const FRAME: Duration = Duration::from_millis(16);

pub struct Case {
    pub name: String,
    pub text: String,
    pub at: usize,
    pub elsewhere: Option<usize>,
}

fn end_line(text: &str) -> Option<usize> {
    text.rfind("\nEnd.").map(|n| n + 1)
}

fn section(n: usize) -> String {
    let state = ["TODO ", "DONE ", ""][n % 3];
    format!(
        "* {state}Section {n} about the *harbour* :work:\n\
         SCHEDULED: <2026-11-{day:02} Sat>\n\
         Paragraph {n} talks about [[https://example.com/{n}][a link]], ~code~ and\n\
         /emphasis/ over a second line, with a date <2026-12-{day:02} Tue> in it.\n\
         \n\
         - first item with =verbatim= text\n\
         - [ ] a box to tick\n\
         - [X] a ticked box\n  that goes on\n\
         \n\
         ** Notes on {n}\n\
         #+begin_src rust\n\
         fn main() {{\n    println!(\"{n}\");\n}}\n\
         #+end_src\n\
         \n\
         | Name | Value |\n\
         |------+-------|\n\
         | a    | {n}   |\n\
         \n\
         #+begin_quote\n\
         A quote that runs on for a while.\n\
         #+end_quote\n\
         \n",
        day = n % 28 + 1,
    )
}

pub fn long_note(lines: usize) -> String {
    let mut note = String::from("#+title: Long note\n\n");
    let mut n = 0;
    while note.lines().count() < lines {
        note.push_str(&section(n));
        n += 1;
    }
    note
}

pub fn in_note(lines: usize, place: &str) -> Case {
    let text = long_note(lines);
    let half = text.len() / 2;
    let at = match place {
        "start" => text.find("Paragraph").expect("a paragraph"),
        "middle" => text[half..].find("\nParagraph").expect("a paragraph") + half + 1,
        _ => text.len(),
    };
    let name = format!("{lines}-line note, {place}");
    Case {
        name,
        text,
        at,
        elsewhere: None,
    }
}

pub fn in_paragraph(len: usize) -> Case {
    let words = [
        "the", "river", "runs", "past", "*the*", "old", "~mill~", "weir",
    ];
    let mut para = String::new();
    for word in words.iter().cycle() {
        if para.len() >= len {
            break;
        }
        para.push_str(word);
        para.push(' ');
    }
    let text = format!("#+title: Long paragraph\n\n{para}\n\nEnd.\n");
    let at = text.find("the river").expect("the paragraph");
    let name = format!("{len}-byte paragraph");
    let elsewhere = end_line(&text);
    Case {
        name,
        text,
        at,
        elsewhere,
    }
}

pub fn in_openers(len: usize) -> Case {
    let words = [
        "the", "{{{m(", "river", "src_sh{", "runs", "[fn::", "past", "call_f(", "[a", "\\(",
        "*old", "[[mill", "weir",
    ];
    let mut para = String::new();
    for word in words.iter().cycle() {
        if para.len() >= len {
            break;
        }
        para.push_str(word);
        para.push(' ');
    }
    let text = format!("#+title: Open paragraph\n\n{para}\n\nEnd.\n");
    let at = text.find("\n\nEnd.").expect("the paragraph's end");
    let name = format!("{len}-byte paragraph of openers");
    let elsewhere = end_line(&text);
    Case {
        name,
        text,
        at,
        elsewhere,
    }
}

pub fn in_shape(shape: &str, len: usize) -> Case {
    let n = len / 6;
    let para = match shape {
        "nested" => format!("{}x{}", "[fn::".repeat(n), "]".repeat(n)),
        "[x" => format!("{}]", "[x ".repeat(2 * n)),
        _ => "src_".repeat(len / 4),
    };
    let text = format!("#+title: Shapes\n\n{para}\n\nEnd.\n");
    let at = match shape {
        "nested" => text.find('x').expect("the innermost footnote") + 1,
        _ => text.find("\n\nEnd.").expect("the paragraph's end"),
    };
    let name = format!("{len}-byte paragraph of {shape}");
    let elsewhere = end_line(&text);
    Case {
        name,
        text,
        at,
        elsewhere,
    }
}

pub fn in_list(n: usize) -> Case {
    let mut text = String::from("#+title: Nested list\n\n- the parent\n");
    for k in 0..n {
        text.push_str(&format!("  - sub-item {k}\n"));
        if k % 10 == 0 {
            text.push_str(&format!("    - under {k}\n"));
        }
    }
    text.push_str("\nEnd.\n");
    let at = text
        .find(&format!("- sub-item {}\n", n / 2))
        .expect("the item")
        + 2;
    let name = format!("list of {n} sub-items");
    let elsewhere = end_line(&text);
    Case {
        name,
        text,
        at,
        elsewhere,
    }
}

pub fn in_code(n: usize) -> Case {
    let mut text = String::from("#+title: Code\n\n- An item with code:\n\n  #+begin_src rust\n");
    for k in 0..n {
        text.push_str(&format!("  \tlet value_{k} = compute({k}); // line {k}\n"));
    }
    text.push_str("  #+end_src\n\nEnd.\n");
    let at = text
        .find(&format!("let value_{} ", n / 2))
        .expect("the line");
    let name = format!("{n}-line code block");
    let elsewhere = end_line(&text);
    Case {
        name,
        text,
        at,
        elsewhere,
    }
}

#[cfg(unix)]
fn on_cpu() -> Option<Duration> {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) } == 0;
    let secs = u64::try_from(t.tv_sec).ok()?;
    let nanos = u32::try_from(t.tv_nsec).ok()?;
    ok.then(|| Duration::new(secs, nanos))
}

#[cfg(not(unix))]
fn on_cpu() -> Option<Duration> {
    None
}

pub struct Typed {
    pub cpu: Option<Vec<Duration>>,
    pub wall: Vec<Duration>,
}

impl Typed {
    fn held(&self) -> &[Duration] {
        self.cpu.as_deref().unwrap_or(&self.wall)
    }

    pub fn per_key(&self) -> Duration {
        match &self.cpu {
            Some(cpu) => cpu.iter().sum::<Duration>() / cpu.len() as u32,
            None => self.wall_median(),
        }
    }

    pub fn slowest(&self) -> Duration {
        self.held().iter().copied().max().unwrap_or_default()
    }

    pub fn wall_median(&self) -> Duration {
        nearest_rank(&self.wall, 50)
    }

    pub fn wall_p90(&self) -> Duration {
        nearest_rank(&self.wall, 90)
    }
}

fn nearest_rank(times: &[Duration], p: usize) -> Duration {
    let mut t = times.to_vec();
    t.sort();
    let k = (t.len() * p).div_ceil(100).max(1) - 1;
    t.get(k).copied().unwrap_or_default()
}

pub struct Page<'a> {
    view: gpui::Entity<note_page::TextPage>,
    cx: &'a mut gpui::VisualTestContext,
    at: usize,
    typed: usize,
    elsewhere: Option<usize>,
}

impl<'a> Page<'a> {
    pub fn open(cx: &'a mut gpui::TestAppContext, case: &Case) -> Self {
        let (view, cx) = open(cx, &case.text);
        view.update(cx, |v, cx| {
            v.editor.set_selection(Selection::caret(case.at));
            cx.notify();
        });
        cx.run_until_parked();
        Self {
            view,
            cx,
            at: case.at,
            typed: 0,
            elsewhere: case.elsewhere,
        }
    }

    pub fn type_keys(&mut self) -> Typed {
        let (mut cpu, mut wall) = (Some(Vec::new()), Vec::new());
        for _ in 0..KEYS {
            let (start, clock) = (on_cpu(), Instant::now());
            self.cx.simulate_input("x");
            wall.push(clock.elapsed());
            let spent = on_cpu()
                .zip(start)
                .and_then(|(end, start)| end.checked_sub(start));
            cpu = cpu.zip(spent).map(|(mut all, t)| {
                all.push(t);
                all
            });
            self.typed += 1;
            let shown = self.view.read_with(self.cx, |v, _| v.shown_at(self.at));
            assert!(
                shown.contains(&"x".repeat(self.typed)),
                "the page drew key {}",
                self.typed
            );
        }
        let moved = cpu.as_ref().is_some_and(|c| c.iter().any(|t| !t.is_zero()));
        Typed {
            cpu: cpu.filter(|_| moved),
            wall,
        }
    }
}

impl Page<'_> {
    fn caret(&mut self, at: usize) {
        self.view.update(self.cx, |v, cx| {
            v.editor.set_selection(Selection::caret(at));
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    pub fn back_after_elsewhere(&mut self) -> Option<Duration> {
        let elsewhere = self.elsewhere? + self.typed;
        self.caret(elsewhere);
        self.cx.simulate_input("y");
        self.elsewhere = self.elsewhere.map(|e| e + 1);
        let (start, clock) = (on_cpu(), Instant::now());
        self.caret(self.at + self.typed);
        self.cx.simulate_input("x");
        let wall = clock.elapsed();
        let spent = on_cpu()
            .zip(start)
            .and_then(|(end, start)| end.checked_sub(start));
        self.typed += 1;
        let shown = self.view.read_with(self.cx, |v, _| v.shown_at(self.at));
        assert!(
            shown.contains(&"x".repeat(self.typed)),
            "the page drew the key"
        );
        Some(spent.filter(|t| !t.is_zero()).unwrap_or(wall))
    }
}

fn least(all: Vec<Typed>) -> Typed {
    all.into_iter().min_by_key(Typed::per_key).expect("one run")
}

pub struct Bench {
    pub best: Typed,
    pub slowest: Duration,
    pub back: Option<Duration>,
}

pub fn bench(case: &Case, runs: usize) -> Bench {
    let mut cx = app();
    let mut page = Page::open(&mut cx, case);
    let (mut all, mut back) = (Vec::new(), None::<Duration>);
    for _ in 0..runs {
        all.push(page.type_keys());
        if let Some(t) = page.back_after_elsewhere() {
            back = Some(back.map_or(t, |b| b.max(t)));
        }
    }
    let slowest = all.iter().map(Typed::slowest).max().unwrap_or_default();
    Bench {
        best: least(all),
        slowest,
        back,
    }
}

pub fn in_turns(short: &Case, long: &Case, runs: usize) -> (Typed, Typed) {
    let (mut a, mut b) = (app(), app());
    let (mut a, mut b) = (Page::open(&mut a, short), Page::open(&mut b, long));
    let (mut s, mut l) = (Vec::new(), Vec::new());
    for _ in 0..runs {
        s.push(a.type_keys());
        l.push(b.type_keys());
    }
    (least(s), least(l))
}
