//! Heading tags in one column at the right of the text column, in either direction.
mod common;
use common::{app, open, put_caret};
use gpui::{Entity, Pixels, VisualTestContext, px};
use note_page::TextPage;
use org_text::Selection;

#[test]
fn heading_tags_end_in_one_column_at_the_right() {
    let long = "A heading with a title long enough to need the whole row of the column, and more";
    let org = format!("* Short :a:\n** Longer heading here :bb:cc:\n* {long} :dd:\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    put_caret(&view, cx, org.len());
    let chips = view.read_with(cx, |v, _| v.chip_boxes());
    let rights: Vec<Pixels> = [0, 2, 3].iter().map(|&k| chips[k].right()).collect();
    assert!(rights.windows(2).all(|w| w[0] == w[1]), "{rights:?}");
    assert!(chips[1].right() < chips[2].left(), "tags in order");
    let boxes = view.read_with(cx, |v, _| v.block_boxes());
    let last = boxes[2];
    assert!(
        chips[3].bottom() <= last.0 + last.1,
        "the block holds its tags' row"
    );
}

/// The same heading with and without tags: whether the tags took a row of their own, and whether the title's drawn end reaches where they would sit beside it.
fn tag_row(cx: &mut VisualTestContext, view: &Entity<TextPage>, title: &str) -> (bool, bool) {
    let (start, end) = (2, 2 + title.len());
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection {
            anchor: start,
            head: end,
        });
        cx.notify();
    });
    cx.run_until_parked();
    let (drawn, chip, boxes) = view.read_with(cx, |v, _| {
        (v.selection_boxes(), v.chip_boxes()[0], v.block_boxes())
    });
    let last_row = drawn.iter().map(|r| r[1]).fold(px(f32::MIN), Pixels::max);
    let rows = drawn.iter().filter(|r| r[1] == last_row);
    let reach = rows.map(|r| r[2]).fold(px(0.), Pixels::max);
    let column = chip.right() - chip.size.width;
    (boxes[0].1 > boxes[1].1, reach + px(10.) > column)
}

#[test]
fn tags_take_a_row_of_their_own_only_when_the_title_reaches_their_column() {
    let (mut own, mut beside) = (0, 0);
    for n in 20..90 {
        let title = format!("Words{}", " w".repeat(n));
        let org = format!("* {title} :tag:\n* {title}\n");
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        let (own_row, reaches) = tag_row(cx, &view, &title);
        assert_eq!(own_row, reaches, "{n} words");
        if own_row {
            own += 1;
        } else {
            beside += 1;
        }
    }
    assert!(own > 0 && beside > 0, "both cases met: {own} {beside}");
}

#[test]
fn a_right_to_left_title_never_runs_under_its_tags() {
    for n in 1..40 {
        let title = "שלום ".repeat(n);
        let org = format!("* {}:work:\n", title);
        let mut cx = app();
        let (view, cx) = open(&mut cx, &org);
        let end = 2 + title.trim_end().len();
        view.update(cx, |v, cx| {
            v.editor.set_selection(Selection {
                anchor: 2,
                head: end,
            });
            cx.notify();
        });
        cx.run_until_parked();
        let (drawn, chips) = view.read_with(cx, |v, _| (v.selection_boxes(), v.chip_boxes()));
        let tag = chips[0];
        for [left, top, right, bottom] in drawn {
            let same_row = top < tag.bottom() && tag.top() < bottom;
            assert!(
                !same_row || right <= tag.left() || left >= tag.right(),
                "{n} words: the title {:?} under the tag {tag:?}",
                [left, top, right, bottom]
            );
        }
    }
}

#[test]
fn a_heading_of_tags_alone_has_them_in_the_tag_column() {
    let org = "* :work:\n* Title :a:\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let chips = view.read_with(cx, |v, _| v.chip_boxes());
    assert_eq!(chips[0].right(), chips[1].right());
}

#[test]
fn every_row_of_tags_ends_at_the_column_edge_in_a_narrow_column() {
    let tags = ":alpha:beta:gamma:delta:epsilon:zeta:eta:theta:iota:kappa:";
    let org = format!("* A heading with many tags {tags}\n* Short :one:\n");
    let mut cx = app();
    let (view, cx) = open(&mut cx, &org);
    cx.simulate_resize(gpui::size(px(420.), px(800.)));
    put_caret(&view, cx, org.len());
    let (ends, width) = view.read_with(cx, |v, _| (v.heading_tag_ends(), v.column_width()));
    assert!(ends.len() >= 3, "the tags take rows of their own: {ends:?}");
    assert!(ends.iter().all(|e| *e == width), "{ends:?} at {width:?}");
}

#[test]
fn a_date_in_a_heading_is_a_pill_like_the_chips_beside_it_and_leaves_the_tags_beside_the_title() {
    let org = "* TODO Lab session <2026-12-03 Thu 08:00-09:30 +1w> :lab:\n** Trip <2026-12-12 Sat>--<2026-12-14 Mon>\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let (pills, chips, rows) =
        view.read_with(cx, |v, _| (v.pills_drawn(), v.chip_boxes(), v.rows()));
    assert_eq!(pills.len(), 2, "a pill for each heading's date");
    assert_eq!(rows.len(), 3, "a row a heading and the end: {rows:?}");
    let page = |b: gpui::Bounds<Pixels>| view.read_with(cx, |v, _| v.to_page_point(b.center()));
    let todo = chips[0];
    let lab = page(pills[0]);
    for p in &pills {
        assert_eq!(p.size.height, todo.size.height, "as tall as a chip");
    }
    assert!(
        (lab.y - todo.center().y).abs() < px(0.5),
        "centred where the chips are"
    );
    for date in ["2026-12-03", "2026-12-12"] {
        let at = org.find(date).unwrap();
        let face = view.read_with(cx, |v, _| v.face_at(at)).expect("drawn");
        assert_eq!(face, ("Noto Sans".to_owned(), px(12.)), "{date}");
    }
}
