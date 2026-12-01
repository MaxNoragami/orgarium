//! Window shell: client-side frame, draggable header, autosave.
#[cfg(test)]
mod alias_tests;
#[cfg(test)]
mod corpus_tests;
#[cfg(test)]
mod guard_matrix_tests;
#[cfg(test)]
mod guard_tests;
pub mod header;
mod history;
#[cfg(test)]
mod labels_tests;
#[cfg(test)]
mod nav_tests;
#[cfg(test)]
mod tests;

use gpui::{
    AppContext, Context, CursorStyle, Decorations, Entity, FocusHandle, Focusable, FontWeight,
    HitboxBehavior, InteractiveElement, IntoElement, MouseButton, NavigationDirection,
    ParentElement, Pixels, Point, Render, ResizeEdge, Size, Styled, Subscription, Task, Window,
    actions, canvas, div, point, prelude::FluentBuilder, px,
};
use header::{Control, FocusPage, NextControl, PrevControl, SwitchFocus};
use history::{History, Step};
use note_page::{NoteRef, PageEvent, TextPage, style};
use notebook::{Index, Place};
use std::path::{Path, PathBuf};
use std::time::Duration;

actions!(app, [Quit, SaveNow, GoBack, GoForward]);

const FRAME: Pixels = px(8.);
const HEADER: Pixels = px(40.);

pub struct Shell {
    path: PathBuf,
    page: Entity<TextPage>,
    saved: String,
    error: Option<String>,
    pending: Option<Task<()>>,
    index: Index,
    /// Notes behind and ahead, with the caret to restore.
    history: History,
    /// Focus of each header button, in `Control::ALL` order.
    controls: Vec<FocusHandle>,
    _events: Subscription,
}

/// The file `path` names, with symbolic links resolved, so an alias and its note are one note and a save writes the note; for a file not there yet, its folder resolved.
fn real(path: &Path) -> PathBuf {
    if let Ok(p) = std::fs::canonicalize(path) {
        return p;
    }
    let dir = path.parent().and_then(|d| std::fs::canonicalize(d).ok());
    match (dir, path.file_name()) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => path.to_path_buf(),
    }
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
        let path = real(&std::path::absolute(path)?);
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
            history: History::default(),
            controls: Control::ALL.iter().map(|_| cx.focus_handle()).collect(),
            _events: events,
        })
    }

    /// A page for `text`, offering the notes `path` can link to.
    fn page(path: &Path, text: String, index: &Index, cx: &mut Context<Self>) -> Entity<TextPage> {
        cx.new(|cx| {
            let mut page = TextPage::new(text, cx);
            offer(&mut page, index, path, cx);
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

    /// Open the note at `path`, read now, at `arrival`; on failure keep the page and say why.
    fn go(
        &mut self,
        path: PathBuf,
        arrival: Arrival,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Miss> {
        let path = real(&path);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.fail(format!("{}: {e}", path.display()), cx);
                return Err(match e.kind() {
                    std::io::ErrorKind::NotFound => Miss::Gone,
                    _ => Miss::Unread,
                });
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
                    return Err(Miss::NoId);
                }
            },
        };
        let index = &self.index;
        page.update(cx, |p, cx| {
            offer(p, index, &path, cx);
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
        Ok(())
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
            let (index, path) = (&self.index, &self.path);
            self.page.update(cx, |p, cx| offer(p, index, path, cx));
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

    /// The icon button for `control`, named `name`, focusable from the keyboard.
    fn control(&self, control: Control, icon: ui_kit::Icon, name: &'static str) -> ui_kit::Button {
        let pal = ui_kit::Palette {
            ink: style::muted(),
            ..style::palette()
        };
        ui_kit::Button::new(control.id(), "", pal)
            .icon(icon)
            .label(name)
            .disabled(!self.enabled(control))
            .track_focus(self.focus_of(control))
            .min_w(px(36.))
            .h(px(28.))
    }

    /// Back and Forward, each with its key in the tooltip.
    fn steps(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let step = |shell: &Self, s: Step, control, icon, name| {
            shell
                .control(control, icon, name)
                .about(header::about(s))
                .on_click(cx.listener(move |shell, _, window, cx| shell.step(s, window, cx)))
        };
        div()
            .flex()
            .gap_1()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(step(
                self,
                Step::Back,
                Control::Back,
                ui_kit::Icon::ChevronLeft,
                "Back",
            ))
            .child(step(
                self,
                Step::Forward,
                Control::Forward,
                ui_kit::Icon::ChevronRight,
                "Forward",
            ))
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("header")
            .key_context(header::HEADER)
            .on_action(cx.listener(|s, _: &NextControl, w, cx| s.next_control(1, w, cx)))
            .on_action(cx.listener(|s, _: &PrevControl, w, cx| s.next_control(-1, w, cx)))
            .on_action(cx.listener(|s, _: &FocusPage, w, cx| s.focus_page(w, cx)))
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
                    .child(self.steps(cx))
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
                        self.control(Control::Minimize, ui_kit::Icon::Minus, "Minimize")
                            .on_click(|_, window, _| window.minimize_window()),
                    )
                    .child(
                        self.control(Control::Maximize, ui_kit::Icon::Square, "Maximize")
                            .on_click(|_, window, _| window.zoom_window()),
                    )
                    .child(
                        self.control(Control::Close, ui_kit::Icon::X, "Close")
                            .on_click(cx.listener(|shell, _, window, cx| {
                                if shell.save(cx) {
                                    window.remove_window();
                                }
                            })),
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
            .on_action(cx.listener(|s, _: &GoBack, w, cx| s.step(Step::Back, w, cx)))
            .on_action(cx.listener(|s, _: &GoForward, w, cx| s.step(Step::Forward, w, cx)))
            .on_action(cx.listener(|s, _: &SwitchFocus, w, cx| s.switch_focus(w, cx)))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|s, _, w, cx| s.step(Step::Back, w, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|s, _, w, cx| s.step(Step::Forward, w, cx)),
            )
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

/// Why a note did not open.
#[derive(Debug, PartialEq, Eq)]
enum Miss {
    /// Its file is not there.
    Gone,
    /// Its file is there but could not be read.
    Unread,
    /// It does not hold the ID the link names.
    NoId,
}

/// Where the caret goes in a note opened by navigation.
enum Arrival {
    /// At the heading with this ID, or at the top for the note's own ID or none.
    Id(Option<String>),
    /// Back at a caret left earlier.
    Caret(usize),
}

/// Give `page`, the note at `from`, the notes it can link to and the names of the notes its links lead to, from `index` as it is now.
fn offer(page: &mut TextPage, index: &Index, from: &Path, cx: &mut Context<TextPage>) {
    page.set_notes(notes_for(index, from), cx);
    let (index, from) = (index.clone(), from.to_path_buf());
    page.set_link_names(move |target| index.title_of(target, &from), cx);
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
