//! Window shell: client-side frame, draggable header, autosave.
use folio_page::{PageEvent, PageView, style};
use gpui::{
    App, Context, CursorStyle, Decorations, Entity, FontWeight, HitboxBehavior, IntoElement,
    MouseButton, Pixels, Point, ResizeEdge, Size, Task, Window, actions, canvas, div, point,
    prelude::*, px,
};
use std::path::PathBuf;
use std::time::Duration;

actions!(folio, [Quit, SaveNow]);

const FRAME: Pixels = px(8.);
const HEADER: Pixels = px(40.);

pub struct Shell {
    path: PathBuf,
    page: Entity<PageView>,
    saved: String,
    error: Option<String>,
    pending: Option<Task<()>>,
}

impl Shell {
    pub fn new(
        path: PathBuf,
        saved: String,
        page: Entity<PageView>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&page, |shell, _, event, cx| match event {
            PageEvent::Changed(_) => shell.schedule(cx),
        })
        .detach();
        Self {
            path,
            page,
            saved,
            error: None,
            pending: None,
        }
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
    pub fn save(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        let text = self.page.read(cx).editor.org();
        if text == self.saved {
            return;
        }
        let tmp = self.path.with_extension("org.folio-tmp");
        let result = std::fs::write(&tmp, &text).and_then(|_| std::fs::rename(&tmp, &self.path));
        self.error = result.err().map(|e| e.to_string());
        if self.error.is_none() {
            self.saved = text;
        }
        cx.notify();
    }

    fn title(&self, cx: &App) -> String {
        let doc = &self.page.read(cx).editor.doc;
        let keyword = doc.blocks.iter().find_map(|b| match &b.kind {
            folio_doc::BlockKind::Keyword(k) if k.key.eq_ignore_ascii_case("title") => {
                Some(k.value.trim().to_owned())
            }
            _ => None,
        });
        keyword.filter(|t| !t.is_empty()).unwrap_or_else(|| {
            self.path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let control = |id: &'static str, glyph: &'static str| {
            div()
                .id(id)
                .w(px(36.))
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .text_color(style::muted())
                .hover(|s| s.bg(style::chip()).text_color(style::ink()))
                .cursor(CursorStyle::PointingHand)
                .child(glyph)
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
                    .child(self.title(cx))
                    .children(self.error.as_ref().map(|e| {
                        div()
                            .id("save-error")
                            .text_color(gpui::rgb(0xb3261e))
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("Not saved: {e}"))
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        control("minimize", "–").on_click(|_, window, _| window.minimize_window()),
                    )
                    .child(control("maximize", "□").on_click(|_, window, _| window.zoom_window()))
                    .child(
                        control("close", "×").on_click(cx.listener(|shell, _, window, cx| {
                            shell.save(cx);
                            window.remove_window();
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
            .key_context("Folio")
            .size_full()
            .on_action(cx.listener(|shell, _: &SaveNow, _, cx| shell.save(cx)))
            .on_action(cx.listener(|shell, _: &Quit, _, cx| {
                shell.save(cx);
                cx.quit();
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
