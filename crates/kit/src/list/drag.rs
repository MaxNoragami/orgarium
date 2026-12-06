//! Dragging rows of a list onto its folders.
use super::{ListState, ROW};
use crate::{Icon, Palette};
use gpui::{
    AppContext, Context, Entity, EntityId, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

/// A row being dragged, drawn under the pointer as its icon and first cell.
#[derive(Clone)]
pub(crate) struct Dragged {
    list: EntityId,
    id: SharedString,
    label: SharedString,
    icon: Option<Icon>,
    p: Palette,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.p;
        div()
            .h(px(ROW))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(crate::RADIUS))
            .border_1()
            .border_color(p.edge)
            .bg(p.paper)
            .opacity(0.9)
            .font_family(p.font)
            .text_size(px(13.))
            .text_color(p.ink)
            .children(self.icon.map(|i| i.draw(14., p.muted)))
            .child(self.label.clone())
    }
}

/// `el`, the row `id` of `state`, made to drag and to take rows dropped on it.
pub(crate) fn row<E: StatefulInteractiveElement>(
    el: E,
    state: &Entity<ListState>,
    id: &SharedString,
    label: SharedString,
    icon: Option<Icon>,
    p: Palette,
) -> E {
    let list = state.entity_id();
    let dragged = Dragged {
        list,
        id: id.clone(),
        label,
        icon,
        p,
    };
    let (me, onto, weak) = (id.clone(), id.clone(), state.downgrade());
    let tint = p.accent.opacity(0.15);
    el.on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
        .drag_over::<Dragged>(move |s, d, _, _| match d.list == list && d.id != me {
            true => s.bg(tint),
            false => s,
        })
        .can_drop(move |d, _, _| d.downcast_ref::<Dragged>().is_some_and(|d| d.list == list))
        .on_drop(move |d: &Dragged, _, cx| {
            _ = weak.update(cx, |s, cx| s.drop_onto(&d.id, Some(&onto), cx));
        })
}

/// `el`, the space around the rows of `state`, taking rows dropped on it to the top level.
pub(crate) fn top<E: InteractiveElement>(el: E, state: &Entity<ListState>) -> E {
    let (list, weak) = (state.entity_id(), state.downgrade());
    el.can_drop(move |d, _, _| d.downcast_ref::<Dragged>().is_some_and(|d| d.list == list))
        .on_drop(move |d: &Dragged, _, cx| {
            _ = weak.update(cx, |s, cx| s.drop_onto(&d.id, None, cx));
        })
}
