//! Dragging rows of a list onto its folders.
use super::{ListEvent, ListState, ROW};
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
    let (me, onto, weak, check) = (id.clone(), id.clone(), state.downgrade(), state.downgrade());
    let tint = p.accent.opacity(0.15);
    el.on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
        .drag_over::<Dragged>(move |s, d, _, cx| {
            let valid = d.list == list
                && check
                    .upgrade()
                    .is_some_and(|st| st.read(cx).can_drop_onto(&d.id, Some(&me)));
            match valid {
                true => s.bg(tint),
                false => s,
            }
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

impl ListState {
    /// Where dropping `id` onto `onto` would move it, or `None` if dropping there is a no-op or invalid.
    fn drop_target(
        &self,
        id: &SharedString,
        onto: Option<&SharedString>,
    ) -> Option<Option<SharedString>> {
        let into = match onto {
            Some(row) if self.folders().contains(row) => Some(row.clone()),
            Some(row) => self.parents().get(row).cloned(),
            None => None,
        };
        let mut up = into.clone();
        while let Some(folder) = up {
            if &folder == id {
                return None;
            }
            up = self.parents().get(&folder).cloned();
        }
        (self.parents().get(id) != into.as_ref()).then_some(into)
    }

    /// Whether dropping `id` onto `onto` would perform a valid move.
    pub(crate) fn can_drop_onto(&self, id: &SharedString, onto: Option<&SharedString>) -> bool {
        self.drop_target(id, onto).is_some()
    }

    /// `id` dropped on the row `onto`, or on no row: it moves into that folder, the folder that holds that row, or
    /// to the top. Nothing happens if it is already there, or if the folder is `id` or inside it.
    pub(crate) fn drop_onto(
        &mut self,
        id: &SharedString,
        onto: Option<&SharedString>,
        cx: &mut Context<Self>,
    ) {
        if let Some(into) = self.drop_target(id, onto) {
            cx.emit(ListEvent::Moved {
                id: id.clone(),
                into,
            });
        }
    }
}
