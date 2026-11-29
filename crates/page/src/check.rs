//! What the page shows, checked against what its Org says and against how
//! a page should look. Playbooks run these at every narration and at the
//! end; each problem names the block and what is wrong with it.
use crate::chips::ChipKind;
use crate::layout::BlockLayout;
use crate::markers::Marker;
use crate::style;
use crate::view::PageView;
use gpui::{App, Pixels, Size, px};
use org_model::BlockKind;

/// Where a row's text is centred, from the font GPUI laid it out with: the
/// baseline less `fraction` of the size.
fn text_middle(b: &BlockLayout, fraction: f32) -> Option<Pixels> {
    let line = &b.lines.first()?.wrapped.unwrapped_layout;
    let pad = (b.line_height - line.ascent - line.descent) / 2.;
    Some(pad + line.ascent - line.font_size * fraction)
}

fn snippet(s: &str) -> String {
    let s: String = s.chars().take(32).collect();
    format!("{s:?}")
}

impl PageView {
    /// How block `i` is shown: `heading 2`, `quote`, `code`, `bullet`,
    /// `number`, `checkbox`, `title`, `hidden`, `paragraph`.
    pub fn shown_as(&self, i: usize) -> Vec<String> {
        let Some(b) = self.layout.block(i) else {
            return vec![];
        };
        let mut out = Vec::new();
        if b.height == px(0.) {
            out.push("hidden".into());
        }
        match b.gutter.as_ref().map(|g| &g.marker) {
            Some(Marker::Heading(n)) => out.push(format!("heading {n}")),
            Some(Marker::Bullet(_)) => out.push("bullet".into()),
            Some(Marker::Number(_)) => out.push("number".into()),
            Some(Marker::Check(_)) => out.push("checkbox".into()),
            None => {}
        }
        if b.style.family == style::MONO {
            out.push("code".into());
        }
        if self
            .layout
            .quotes
            .iter()
            .any(|q| b.top >= q.top && b.top + b.height <= q.bottom + px(0.5))
            && b.height > px(0.)
        {
            out.push("quote".into());
        }
        match self.editor.doc.blocks.get(i).map(|x| &x.kind) {
            Some(BlockKind::Title(_)) => out.push("title".into()),
            Some(BlockKind::Paragraph(_)) => out.push("paragraph".into()),
            _ => {}
        }
        out
    }

    /// Everything wrong with what the page shows now.
    pub fn render_problems(&self, window: Size<Pixels>, cx: &App) -> Vec<String> {
        let e = &self.editor;
        if self.layout.blocks.len() != e.doc.blocks.len() {
            return vec![];
        }
        let caret = e.sel.head.block;
        let mut out = Vec::new();
        let mut fence = 0usize;
        for (i, block) in e.doc.blocks.iter().enumerate() {
            let b = &self.layout.blocks[i];
            let shown = &b.display.text;
            let at = |what: String| format!("block {i} {}: {what}", snippet(shown));
            let here = i == caret || e.source_line() == Some(i);
            match &block.kind {
                BlockKind::Begin(_) => fence += 1,
                BlockKind::End(_) => fence = fence.saturating_sub(1),
                _ => {}
            }
            match &block.kind {
                BlockKind::Heading(h) => {
                    if !matches!(b.gutter.as_ref().map(|g| &g.marker), Some(Marker::Heading(n)) if *n == h.level)
                    {
                        out.push(at(format!("no level-{} heading bullet", h.level)));
                    }
                    let count =
                        |k: fn(&ChipKind) -> bool| b.chips.iter().filter(|c| k(&c.kind)).count();
                    if count(|k| *k == ChipKind::Todo) != h.keyword.is_some() as usize {
                        out.push(at(format!("state {:?} without its chip", h.keyword)));
                    }
                    if count(|k| *k == ChipKind::Priority) != h.priority.is_some() as usize {
                        out.push(at(format!("priority {:?} without its chip", h.priority)));
                    }
                    if count(|k| matches!(k, ChipKind::Tags(_))) != h.tags.len() {
                        out.push(at(format!("tags {:?} without their chips", h.tags)));
                    }
                    if !here && split_tags_like(&h.title.text) {
                        out.push(at("tags shown as text, not read back".into()));
                    }
                    if let Some(BlockKind::Planning(p)) = e.doc.blocks.get(i + 1).map(|x| &x.kind) {
                        let n = count(|k| matches!(k, ChipKind::Planning(_)));
                        if n != p.items.len() && e.source_line() != Some(i) {
                            out.push(at(format!("{} planning dates, {n} chips", p.items.len())));
                        }
                    }
                    if let Some(mid) = text_middle(b, 0.34) {
                        if let Some(g) = &b.gutter
                            && (g.center.y - mid).abs() > px(1.)
                        {
                            out.push(at(format!(
                                "bullet at {:?}, text middle {mid:?}",
                                g.center.y
                            )));
                        }
                        for c in b.chips.iter().filter(|c| c.bounds.top() < b.line_height) {
                            let cy = c.bounds.center().y;
                            if (cy - mid).abs() > px(1.) {
                                out.push(at(format!(
                                    "{:?} chip centred at {cy:?}, text middle {mid:?}",
                                    c.kind
                                )));
                            }
                        }
                    }
                }
                BlockKind::Planning(_)
                    if i > 0 && matches!(e.doc.blocks[i - 1].kind, BlockKind::Heading(_)) =>
                {
                    if b.height > px(0.) && e.source_line() != Some(i - 1) {
                        out.push(at("planning line shown under its heading, not on it".into()));
                    }
                }
                BlockKind::Begin(_) | BlockKind::End(_) if b.height > px(0.) => {
                    out.push(at("fence line shown".into()));
                }
                BlockKind::Verbatim(_) if shown.starts_with("#+") => {
                    out.push(at("a code block shows its #+begin/#+end lines".into()));
                }
                BlockKind::Paragraph(p) if !here => {
                    let t = &p.text.text;
                    if t.starts_with("#+") && t.contains(':') {
                        out.push(at("a #+ line shown as text, not read back".into()));
                    }
                    if t.starts_with("#+begin_") || t.starts_with("#+BEGIN_") {
                        out.push(at("a typed block opening shown as text".into()));
                    }
                    if i > 0
                        && matches!(e.doc.blocks[i - 1].kind, BlockKind::Heading(_))
                        && ["DEADLINE:", "SCHEDULED:", "CLOSED:"]
                            .iter()
                            .any(|k| t.starts_with(k))
                    {
                        out.push(at("a planning line shown as text, not read back".into()));
                    }
                }
                _ => {}
            }
            let code = matches!(block.kind, BlockKind::Verbatim(_));
            if !here && !code && shown.contains("[[") {
                out.push(at("a link shown as Org".into()));
            }
            if fence > 0
                && !matches!(block.kind, BlockKind::Begin(_) | BlockKind::End(_))
                && b.height > px(0.)
                && !self.shown_as(i).iter().any(|s| s == "quote")
            {
                out.push(at("inside a quote, not drawn in one".into()));
            }
            // Chips: inside the column, apart, and clear of the text.
            for (n, c) in b.chips.iter().enumerate() {
                if c.bounds.right() > self.layout.width + px(1.) {
                    out.push(at(format!("{:?} chip past the column", c.kind)));
                }
                if matches!(c.kind, ChipKind::Todo | ChipKind::Priority)
                    && c.bounds.right() > b.style.indent + px(0.5)
                {
                    out.push(at(format!("{:?} chip over the text", c.kind)));
                }
                for d in &b.chips[n + 1..] {
                    if c.bounds.intersects(&d.bounds) {
                        out.push(at(format!("{:?} and {:?} chips overlap", c.kind, d.kind)));
                    }
                }
                if let Some(l) = b.lines.last()
                    && matches!(c.kind, ChipKind::Tags(_) | ChipKind::Planning(_))
                {
                    let end = l
                        .wrapped
                        .position_for_index(l.wrapped.len(), b.line_height)
                        .unwrap_or_default();
                    let row = l.top + end.y;
                    if c.bounds.top() < row + b.line_height
                        && c.bounds.bottom() > row
                        && c.bounds.left() < b.left + end.x
                    {
                        out.push(at(format!("{:?} chip over the text", c.kind)));
                    }
                }
            }
        }
        // Popovers and their controls: inside the window, big enough.
        if let Some(controls) = cx.try_global::<ui_kit::Controls>() {
            for (name, r) in &controls.drawn {
                let inside = r.left() >= px(-0.5)
                    && r.top() >= px(-0.5)
                    && r.right() <= window.width + px(0.5)
                    && r.bottom() <= window.height + px(0.5);
                if !inside {
                    out.push(format!("control {name} outside the window: {r:?}"));
                }
                if r.size.width < px(23.5) || r.size.height < px(23.5) {
                    out.push(format!("control {name} too small to hit: {:?}", r.size));
                }
            }
            // Controls side by side must not cover each other (one inside
            // another, like a button in its card, is fine, and so is an
            // open popover over the controls under it).
            let all: Vec<_> = controls.drawn.iter().collect();
            for (n, (a, ra)) in all.iter().enumerate() {
                for (b, rb) in &all[n + 1..] {
                    let inside = |x: &gpui::Bounds<Pixels>, y: &gpui::Bounds<Pixels>| {
                        x.left() >= y.left() - px(0.5)
                            && x.top() >= y.top() - px(0.5)
                            && x.right() <= y.right() + px(0.5)
                            && x.bottom() <= y.bottom() + px(0.5)
                    };
                    let overlap = ra.intersect(rb);
                    let real = overlap.size.width > px(1.) && overlap.size.height > px(1.);
                    let apart = controls.over.contains(*a) != controls.over.contains(*b);
                    if real && !apart && !inside(ra, rb) && !inside(rb, ra) {
                        out.push(format!("controls {a} and {b} cover each other"));
                    }
                }
            }
            for open in ["picker", "menu"] {
                if self.popover() == open && !controls.drawn.contains_key(open) {
                    out.push(format!("the {open} is open but not drawn"));
                }
            }
        }
        out
    }
}

/// A title that ends like Org tags, `… :a:b:`.
fn split_tags_like(t: &str) -> bool {
    let Some(body) = t.strip_suffix(':') else {
        return false;
    };
    let Some(start) = body.rfind(char::is_whitespace) else {
        return false;
    };
    let tags = &body[start + 1..];
    tags.len() > 1
        && tags.starts_with(':')
        && tags[1..]
            .chars()
            .all(|c| c.is_alphanumeric() || "_@#%:".contains(c))
}
