//! Window shell: client-side frame, draggable header, autosave.
#[cfg(test)]
mod tests;

use gpui::{
    AppContext, Context, CursorStyle, Decorations, Entity, Focusable, FontWeight, HitboxBehavior,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, Render, ResizeEdge,
    Size, Styled, Subscription, Task, Window, actions, canvas, div, point, prelude::FluentBuilder,
    px,
};
use note_page::{NoteRef, PageEvent, TextPage, style};
use notebook::{Destination, Index, Place};
use std::path::{Path, PathBuf};
use std::time::Duration;

actions!(app, [Quit, SaveNow, GoBack]);

const FRAME: Pixels = px(8.);
const HEADER: Pixels = px(40.);

pub struct Shell {
    path: PathBuf,
    page: Entity<TextPage>,
    saved: String,
    error: Option<String>,
    pending: Option<Task<()>>,
    index: Index,
    /// Notes left by following links, with the caret to restore.
    history: Vec<(PathBuf, usize)>,
    _events: Subscription,
}

/// The note at `path`, empty when it does not exist yet.
fn read(path: &Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        r => r,
    }
}

impl Shell {
    /// Open `path` in a new shell. Fails if the file exists but can't be read.
    pub fn open(
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<Self> {
        let path = std::path::absolute(path)?;
        let saved = read(&path)?;
        let index = Index::scan(&notebook::root_for(&path));
        let page = Self::page(&path, saved.clone(), &index, cx);
        window.focus(&page.focus_handle(cx), cx);
        let events = cx.subscribe_in(&page, window, Self::on_page);
        Ok(Self {
            path,
            page,
            saved,
            error: None,
            pending: None,
            index,
            history: Vec::new(),
            _events: events,
        })
    }

    /// A page for `text`, offering the notes `path` can link to.
    fn page(path: &Path, text: String, index: &Index, cx: &mut Context<Self>) -> Entity<TextPage> {
        let notes = notes_for(index, path);
        cx.new(|cx| {
            let mut page = TextPage::new(text, cx);
            page.set_notes(notes, cx);
            page
        })
    }

    fn on_page(
        &mut self,
        _: &Entity<TextPage>,
        event: &PageEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PageEvent::Changed(_) => self.schedule(cx),
            PageEvent::Open(target) => self.follow(target, window, cx),
        }
    }

    /// Follow a link: notes open here, everything else in the system.
    pub fn follow(&mut self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.save(cx) {
            return;
        }
        match self.index.resolve(target, &self.path) {
            Some(Destination::Note { path, id }) => {
                let previous = (self.path.clone(), self.page.read(cx).editor.sel.head);
                if self.go(path, Arrival::Id(id), window, cx) {
                    self.history.push(previous);
                }
            }
            Some(Destination::External(url)) => cx.open_url(&url),
            None => self.fail(format!("No note for {target}"), cx),
        }
    }

    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, caret)) = self.history.last().cloned()
            && self.save(cx)
            && self.go(path, Arrival::Caret(caret), window, cx)
        {
            self.history.pop();
        }
    }

    /// Open the note at `path`, read now, at `arrival`; on failure keep the page and say why.
    fn go(
        &mut self,
        path: PathBuf,
        arrival: Arrival,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.fail(format!("{}: {e}", path.display()), cx);
                return false;
            }
        };
        let page = Self::page(&path, text.clone(), &self.index, cx);
        self.index.update(&path, page.read(cx).editor.note.doc());
        let at = match arrival {
            Arrival::Caret(at) => Some(at),
            Arrival::Id(id) => match find(&page, &path, id.as_deref(), cx) {
                Ok(at) => at,
                Err(e) => {
                    self.fail(e, cx);
                    return false;
                }
            },
        };
        let notes = notes_for(&self.index, &path);
        page.update(cx, |p, cx| {
            p.set_notes(notes, cx);
            if let Some(at) = at {
                p.set_caret(at, cx);
            }
        });
        window.focus(&page.focus_handle(cx), cx);
        self._events = cx.subscribe_in(&page, window, Self::on_page);
        self.page = page;
        self.path = path;
        self.saved = text;
        self.error = None;
        cx.notify();
        true
    }

    fn fail(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            this.update(cx, |shell, cx| shell.save(cx)).ok();
        }));
    }

    /// Write the note if it changed, atomically.
    pub fn save(&mut self, cx: &mut Context<Self>) -> bool {
        self.pending = None;
        let text = self.page.read(cx).text();
        if text == self.saved {
            return true;
        }
        let tmp = self.path.with_extension("org.notes-tmp");
        let result = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &self.path));
        self.error = result.err().map(|e| format!("Not saved: {e}"));
        if self.error.is_none() {
            self.index
                .update(&self.path, self.page.read(cx).editor.note.doc());
            self.saved = text.to_owned();
            let notes = notes_for(&self.index, &self.path);
            self.page.update(cx, |p, cx| p.set_notes(notes, cx));
        }
        cx.notify();
        self.error.is_none()
    }

    /// The file's name: the header shows where the note lives; its title
    /// is on the page.
    fn name(&self) -> String {
        self.path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let control = |id: &'static str, icon: ui_kit::Icon, name: &'static str| {
            let pal = ui_kit::Palette {
                ink: style::muted(),
                ..style::palette()
            };
            ui_kit::Button::new(id, "", pal)
                .icon(icon)
                .label(name)
                .min_w(px(36.))
                .h(px(28.))
                .text_color(style::muted())
        };
        div()
            .id("header")
            .h(HEADER)
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .font_family(style::SANS)
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, |e, window, _| {
                if e.click_count == 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .text_color(style::muted())
                    .child(self.name())
                    .children(self.error.as_ref().map(|e| {
                        div()
                            .id("error")
                            .text_color(gpui::rgb(0xb3261e))
                            .font_weight(FontWeight::MEDIUM)
                            .child(e.clone())
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        control("minimize", ui_kit::Icon::Minus, "Minimize")
                            .on_click(|_, window, _| window.minimize_window()),
                    )
                    .child(
                        control("maximize", ui_kit::Icon::Square, "Maximize")
                            .on_click(|_, window, _| window.zoom_window()),
                    )
                    .child(
                        control("close", ui_kit::Icon::X, "Close").on_click(cx.listener(
                            |shell, _, window, cx| {
                                if shell.save(cx) {
                                    window.remove_window();
                                }
                            },
                        )),
                    ),
            )
    }
}

fn resize_edge(p: Point<Pixels>, size: Size<Pixels>) -> Option<ResizeEdge> {
    let (l, r) = (p.x < FRAME, p.x > size.width - FRAME);
    let (t, b) = (p.y < FRAME, p.y > size.height - FRAME);
    Some(match (t, b, l, r) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (true, _, _, true) => ResizeEdge::TopRight,
        (_, true, true, _) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, ..) => ResizeEdge::Top,
        (_, true, ..) => ResizeEdge::Bottom,
        (_, _, true, _) => ResizeEdge::Left,
        (_, _, _, true) => ResizeEdge::Right,
        _ => return None,
    })
}

fn cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let client = matches!(window.window_decorations(), Decorations::Client { .. });
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(style::paper())
            .when(client, |d| {
                d.border_1().border_color(style::faint()).rounded(px(10.))
            })
            .overflow_hidden()
            .child(self.header(cx))
            .child(div().flex_1().min_h_0().child(self.page.clone()));
        div()
            .key_context("App")
            .size_full()
            .on_action(cx.listener(|shell, _: &SaveNow, _, cx| {
                shell.save(cx);
            }))
            .on_action(cx.listener(|shell, _: &GoBack, window, cx| shell.back(window, cx)))
            .on_action(cx.listener(|shell, _: &Quit, _, cx| {
                if shell.save(cx) {
                    cx.quit();
                }
            }))
            .when(client, |d| {
                window.set_client_inset(FRAME);
                d.p(FRAME)
                    .child(
                        canvas(
                            |_, window, _| {
                                let size = window.window_bounds().get_bounds().size;
                                window.insert_hitbox(
                                    gpui::Bounds::new(point(px(0.), px(0.)), size),
                                    HitboxBehavior::Normal,
                                )
                            },
                            |_, hitbox, window, _| {
                                let size = window.window_bounds().get_bounds().size;
                                if let Some(edge) = resize_edge(window.mouse_position(), size) {
                                    window.set_cursor_style(cursor(edge), &hitbox);
                                }
                            },
                        )
                        .size_full()
                        .absolute(),
                    )
                    .on_mouse_down(MouseButton::Left, |e, window, _| {
                        let size = window.window_bounds().get_bounds().size;
                        if let Some(edge) = resize_edge(e.position, size) {
                            window.start_window_resize(edge);
                        }
                    })
            })
            .child(body)
    }
}

/// Where `id` is on `page`, as just read from `path`.
fn find(
    page: &Entity<TextPage>,
    path: &Path,
    id: Option<&str>,
    cx: &Context<Shell>,
) -> Result<Option<usize>, String> {
    let note = &page.read(cx).editor.note;
    let Some(id) = id else { return Ok(None) };
    match notebook::locate(note.doc(), id) {
        Some(Place::Note) => Ok(None),
        Some(Place::Heading(i)) => Ok(note.block(i).map(|(_, r)| r.start)),
        None => Err(format!("{}: no ID {id}", path.display())),
    }
}

/// Where the caret goes in a note opened by navigation.
enum Arrival {
    /// At the heading with this ID, or at the top for the note's own ID or none.
    Id(Option<String>),
    /// Back at a caret left earlier.
    Caret(usize),
}

/// Link targets offered by `[[` completion in the note at `from`.
fn notes_for(index: &Index, from: &Path) -> Vec<NoteRef> {
    index
        .notes
        .iter()
        .filter(|n| n.path != from || n.heading)
        .map(|n| {
            let rel = n.path.strip_prefix(&index.root).unwrap_or(&n.path);
            let detail = rel.with_extension("").display().to_string();
            NoteRef {
                title: n.title.clone().into(),
                target: Index::target(n, from),
                detail: detail.into(),
            }
        })
        .collect()
}
