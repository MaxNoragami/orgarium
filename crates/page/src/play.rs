//! Playing a playbook against the page through the window's own event
//! dispatch: the same path a keyboard and mouse take.
use crate::PageView;
use folio_edit::Pos;
use folio_play::{Expect, Step, Target};
use gpui::{
    App, Entity, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, Window, px,
};
use std::collections::VecDeque;

enum Act {
    Key(Keystroke),
    Click(Target, usize, usize),
    GoTo(Target, usize),
    Check(Expect),
    Say(String),
    Pause(u64),
    /// Check what the page shows.
    Look,
}

/// What the caller should do after a tick.
pub enum Tick {
    /// Wait this long (when playing visibly), then tick again.
    Next(u64),
    Done,
}

pub struct Player {
    steps: VecDeque<Step>,
    acts: VecDeque<Act>,
    /// Narration and failures, in order.
    pub log: Vec<String>,
    pub failures: Vec<String>,
    /// Pause between keystrokes when playing visibly.
    pub key_delay: u64,
    /// Problems with what the page showed, each reported once.
    shown: std::collections::BTreeSet<String>,
    checked_end: bool,
}

fn key(c: char) -> Keystroke {
    let name = match c {
        ' ' => "space".to_owned(),
        c => c.to_lowercase().collect(),
    };
    Keystroke {
        modifiers: Modifiers::default(),
        key: name,
        key_char: Some(c.to_string()),
    }
}

/// The model position of `target` in the page.
fn find(view: &PageView, target: &Target) -> Option<Pos> {
    let Target::Text { text, nth, end } = target else {
        return None;
    };
    let e = &view.editor;
    let mut seen = 0;
    for i in 0..e.doc.blocks.len() {
        if !e.editable(i) {
            continue;
        }
        for (at, _) in e.rich(i).text.match_indices(text.as_str()) {
            if seen == *nth {
                return Some(Pos::new(i, if *end { at + text.len() } else { at }));
            }
            seen += 1;
        }
    }
    None
}

impl Player {
    pub fn new(steps: Vec<Step>) -> Self {
        Self {
            steps: steps.into(),
            acts: VecDeque::new(),
            log: Vec::new(),
            failures: Vec::new(),
            key_delay: 0,
            shown: Default::default(),
            checked_end: false,
        }
    }

    fn expand(&mut self, step: Step) {
        match step {
            Step::Say(t) => self.acts.push_back(Act::Say(t)),
            Step::Type(text) => self.acts.extend(text.chars().map(|c| Act::Key(key(c)))),
            Step::Keys(keys) => {
                for k in keys.split_whitespace() {
                    match Keystroke::parse(k) {
                        Ok(k) => self.acts.push_back(Act::Key(k)),
                        Err(_) => self.failures.push(format!("not a key: {k}")),
                    }
                }
            }
            Step::GoTo(t) => self.acts.push_back(Act::GoTo(t, 0)),
            Step::Click { target, count } => self.acts.push_back(Act::Click(target, count, 0)),
            Step::Expect(e) => self.acts.push_back(Act::Check(e)),
            Step::Pause(ms) => self.acts.push_back(Act::Pause(ms)),
        }
    }

    /// Perform one action: one keystroke, one click or one check.
    pub fn tick(&mut self, view: &Entity<PageView>, window: &mut Window, cx: &mut App) -> Tick {
        while self.acts.is_empty() {
            match self.steps.pop_front() {
                Some(step) => self.expand(step),
                None if !self.checked_end => {
                    // One more frame, then look at the finished page.
                    self.checked_end = true;
                    self.acts.push_back(Act::Look);
                }
                None => return Tick::Done,
            }
        }
        let Some(act) = self.acts.pop_front() else {
            return Tick::Done;
        };
        match act {
            Act::Say(t) => {
                self.look(view, window, cx);
                self.log.push(t);
                Tick::Next(self.key_delay * 10)
            }
            Act::Look => {
                self.look(view, window, cx);
                Tick::Next(0)
            }
            Act::Pause(ms) => Tick::Next(ms),
            Act::Key(k) => {
                window.dispatch_keystroke(k, cx);
                Tick::Next(self.key_delay)
            }
            Act::Check(e) => {
                if let Err(why) = check(view.read(cx), &e) {
                    self.failures.push(why);
                }
                Tick::Next(0)
            }
            Act::Click(t, count, tries) => {
                // Scroll the target into view first, like a person would.
                let at = target_pos(view.read(cx), &t);
                if let Some(pos) = at
                    && !view.read(cx).is_visible(pos)
                {
                    if tries > 3 {
                        self.failures.push(format!("couldn't scroll to {t:?}"));
                        return Tick::Next(0);
                    }
                    view.update(cx, |v, cx| v.reveal(pos, cx));
                    self.acts.push_front(Act::Click(t, count, tries + 1));
                    return Tick::Next(self.key_delay * 4);
                }
                // A double-click aims at the middle of the word.
                let at = match (&t, count) {
                    (Target::Text { text, nth, .. }, 2) => {
                        let mid = Target::Text {
                            text: text.clone(),
                            nth: *nth,
                            end: false,
                        };
                        find(view.read(cx), &mid).and_then(|p| {
                            view.read(cx)
                                .point_of(Pos::new(p.block, p.offset + text.len() / 2))
                        })
                    }
                    _ => click_point(view.read(cx), &t, cx),
                };
                // Look at what's shown before each click: popovers are open
                // then, and their controls must be usable.
                self.look(view, window, cx);
                match at {
                    Some(p) => click(window, cx, p, count),
                    None => {
                        let drawn = cx
                            .try_global::<folio_kit::Controls>()
                            .map(|c| c.drawn.keys().map(|k| k.to_string()).collect::<Vec<_>>())
                            .unwrap_or_default();
                        let hint = match &t {
                            Target::Control { .. } => format!(" (drawn: {})", drawn.join(", ")),
                            _ => String::new(),
                        };
                        self.failures
                            .push(format!("nothing to click for {t:?}{hint}"));
                        self.skip_to_next_say();
                    }
                }
                Tick::Next(self.key_delay * 4)
            }
            Act::GoTo(t, tries) => {
                let failed = self.failures.len();
                let tick = self.go_to(view, window, cx, t, tries);
                if self.failures.len() > failed {
                    self.skip_to_next_say();
                }
                tick
            }
        }
    }

    /// Report what is wrong with what the page shows, once per problem.
    fn look(&mut self, view: &Entity<PageView>, window: &mut Window, cx: &mut App) {
        let size = window.viewport_size();
        for p in view.read(cx).render_problems(size, cx) {
            if self.shown.insert(p.clone()) {
                self.failures.push(format!("shown: {p}"));
            }
        }
    }

    /// After a failed move, the rest of that part of the script would act
    /// in the wrong place: skip to the next narration.
    fn skip_to_next_say(&mut self) {
        while self.acts.front().is_some_and(|a| !matches!(a, Act::Say(_))) {
            self.acts.pop_front();
        }
        while self
            .steps
            .front()
            .is_some_and(|s| !matches!(s, Step::Say(_)))
        {
            self.steps.pop_front();
        }
    }

    /// One arrow key towards `target`, re-queued until the caret is there.
    fn go_to(
        &mut self,
        view: &Entity<PageView>,
        window: &mut Window,
        cx: &mut App,
        t: Target,
        tries: usize,
    ) -> Tick {
        let v = view.read(cx);
        let Some(goal) = find(v, &t) else {
            self.failures.push(format!("can't find {t:?}"));
            return Tick::Next(0);
        };
        let sel = v.editor.sel;
        if sel.is_empty() && sel.head == goal {
            return Tick::Next(0);
        }
        if tries > 2000 {
            let kind = |i: usize| {
                v.editor
                    .doc
                    .blocks
                    .get(i)
                    .map_or("-".into(), folio_play::compare::kind)
            };
            let b = sel.head.block;
            self.failures.push(format!(
                "couldn't reach {t:?}, stuck at {:?} in a {} after a {}",
                sel.head,
                kind(b),
                kind(b.wrapping_sub(1))
            ));
            return Tick::Next(0);
        }
        let here = v.layout().caret(sel.head).map(|(p, _)| p.y);
        let there = v.layout().caret(goal).map(|(p, _)| p.y);
        let head = sel.head;
        let name = if !sel.is_empty() {
            "right"
        } else if let (Some(a), Some(b)) = (here, there)
            && (a - b).abs() > px(4.)
        {
            if b > a { "down" } else { "up" }
        } else if head.block != goal.block {
            if goal > head { "down" } else { "up" }
        } else if goal.offset > head.offset + 12 {
            "ctrl-right"
        } else if head.offset > goal.offset + 12 {
            "ctrl-left"
        } else if goal.offset > head.offset {
            "right"
        } else {
            "left"
        };
        if std::env::var_os("FOLIO_PLAY_TRACE").is_some() {
            eprintln!("goto {t:?}: {name} at {head:?} y {here:?} (goal {goal:?} y {there:?})");
        }
        window.dispatch_keystroke(Keystroke::parse(name).expect("key name"), cx);
        self.acts.push_front(Act::GoTo(t, tries + 1));
        Tick::Next(self.key_delay)
    }
}

/// The block position a click target sits at, for scrolling.
fn target_pos(v: &PageView, t: &Target) -> Option<Pos> {
    match t {
        Target::Text { .. } => find(v, t),
        Target::Chip { near, .. } => {
            let e = &v.editor;
            (0..e.doc.blocks.len())
                .find(|&i| e.editable(i) && e.rich(i).text.contains(near.as_str()))
                .map(|b| Pos::new(b, 0))
        }
        // Controls float over the page, where they were drawn.
        Target::Control { .. } => None,
    }
}

fn click_point(v: &PageView, t: &Target, cx: &App) -> Option<Point<Pixels>> {
    match t {
        Target::Control { name, dx, dy } => {
            let c = folio_kit::Controls::get(cx, name)?.center();
            Some(gpui::point(c.x + px(*dx as f32), c.y + px(*dy as f32)))
        }
        Target::Text { .. } => v.point_of(find(v, t)?),
        Target::Chip { kind, near } => {
            let e = &v.editor;
            let block = (0..e.doc.blocks.len())
                .find(|&i| e.editable(i) && e.rich(i).text.contains(near.as_str()))?;
            // A planning line's chips belong to the block after the heading.
            let blocks = [block, block + 1];
            blocks.iter().find_map(|&b| {
                let n = v.chip_kinds(b).iter().position(|k| k == kind)?;
                v.chip_point(b, n)
            })
        }
    }
}

fn click(window: &mut Window, cx: &mut App, position: Point<Pixels>, count: usize) {
    let modifiers = Modifiers::default();
    let button = MouseButton::Left;
    let down = MouseDownEvent {
        button,
        position,
        modifiers,
        click_count: count,
        first_mouse: false,
    };
    window.dispatch_event(PlatformInput::MouseDown(down), cx);
    let up = MouseUpEvent {
        button,
        position,
        modifiers,
        click_count: count,
    };
    window.dispatch_event(PlatformInput::MouseUp(up), cx);
}

fn check(v: &PageView, e: &Expect) -> Result<(), String> {
    match e {
        Expect::OrgContains(s) => {
            let org = v.editor.org();
            org.contains(s.as_str())
                .then_some(())
                .ok_or_else(|| format!("expected Org to contain {s:?}, got:\n{org}"))
        }
        Expect::Shown { kind, text } => {
            let e = &v.editor;
            let i = (0..e.doc.blocks.len())
                .find(|&i| v.shown_text(i).contains(text.as_str()))
                .ok_or_else(|| format!("no block shows {text:?}"))?;
            let shown = v.shown_as(i);
            shown
                .iter()
                .any(|s| s == kind)
                .then_some(())
                .ok_or_else(|| format!("{text:?} is shown as {shown:?}, not {kind}"))
        }
        Expect::Popover(kind) => {
            let open = v.popover();
            (open == kind.as_str())
                .then_some(())
                .ok_or_else(|| format!("expected popover {kind}, found {open}"))
        }
    }
}
