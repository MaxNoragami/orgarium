//! Quotes as cards: a tinted, rounded card in the body face, its fence rows its padding, a center block in a quote inset, and revealing a fence moves nothing.
mod common;
use common::{app, open, put_caret};
use gpui::px;
use note_page::style::{self, SERIF};

const NOTE: &str = "Before.\n\n#+begin_quote\nOne line.\n#+end_quote\n\n#+begin_quote\nOuter.\n#+begin_center\nInner.\n#+end_center\n#+end_quote\n\nAfter.\n";

#[test]
fn a_one_line_quote_is_a_compact_card_from_fence_to_fence() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    put_caret(&view, cx, 0);
    let (cards, boxes, rows) =
        view.read_with(cx, |v, _| (v.quote_cards(), v.block_boxes(), v.rows()));
    let [top, bottom, _] = cards[0];
    let (open, line, close) = (boxes[1], boxes[2], boxes[3]);
    assert_eq!(top, open.0, "the card starts at its opening fence");
    assert_eq!(bottom, close.0 + close.1, "and ends with its closing fence");
    let text_row = rows.iter().find(|r| r.0 == line.0).unwrap().1;
    assert!(
        bottom - top <= text_row + px(36.),
        "compact: {:?}",
        bottom - top
    );
    let face = view
        .read_with(cx, |v, _| v.face_at(NOTE.find("One").unwrap()))
        .unwrap();
    assert_eq!(
        face,
        (SERIF.to_owned(), px(style::BODY)),
        "in the body face"
    );
}

#[test]
fn a_nested_quote_is_a_card_inside_its_card() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    put_caret(&view, cx, 0);
    let cards = view.read_with(cx, |v, _| v.quote_cards());
    assert_eq!(cards.len(), 3);
    let (outer, inner) = (cards[1], cards[2]);
    assert!(
        inner[0] > outer[0] && inner[1] < outer[1],
        "{outer:?} holds {inner:?}"
    );
    assert!(inner[2] > outer[2], "inset");
}

#[test]
fn revealing_a_fence_moves_nothing() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, NOTE);
    put_caret(&view, cx, 0);
    let before = view.read_with(cx, |v, _| (v.block_boxes(), v.quote_cards()));
    for fence in [
        "#+begin_quote\nOne",
        "#+end_quote\n\n#+begin",
        "#+begin_center",
        "#+end_center",
    ] {
        put_caret(&view, cx, NOTE.find(fence).unwrap() + 3);
        let shown = view.read_with(cx, |v, _| v.shown_at(NOTE.find(fence).unwrap()));
        assert!(shown.starts_with("#+"), "{fence:?} shows as text");
        let now = view.read_with(cx, |v, _| (v.block_boxes(), v.quote_cards()));
        assert_eq!(now, before, "{fence:?}");
    }
}
