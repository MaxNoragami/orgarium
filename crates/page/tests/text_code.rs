//! Inline code and code blocks set in one face: IBM Plex Mono, at the size that gives it the x-height of the text around it.
mod common;
use common::{app, open, put_caret};
use gpui::px;
use note_page::style::{self, MONO, SERIF};

#[test]
fn inline_code_is_set_as_a_code_block_is() {
    let org = "* A ~heading~ with code\n\nProse with ~inline~ and =verbatim= code.\n\n#+begin_src sh\nblock\n#+end_src\n\nEnd.\n";
    let mut cx = app();
    let (view, cx) = open(&mut cx, org);
    put_caret(&view, cx, org.len());
    let face = |at: &str| {
        view.read_with(cx, |v, _| v.face_at(org.find(at).unwrap() + 1))
            .unwrap()
    };
    let (block, inline, verbatim) = (face("block"), face("inline"), face("verbatim"));
    let prose = face("Prose");
    assert_eq!(block.0, MONO);
    assert_eq!(inline, block, "the same family and size in prose");
    assert_eq!(verbatim, block);
    assert_eq!(prose, (SERIF.to_owned(), px(style::BODY)));
    assert_eq!(block.1, style::code_size(SERIF, px(style::BODY)));
    let heading = face("heading");
    assert_eq!(heading.0, MONO);
    assert_eq!(
        heading.1,
        style::code_size(SERIF, style::heading(1).size),
        "in a heading"
    );
    assert!(heading.1 > inline.1);
}

#[test]
fn code_takes_the_x_height_of_the_text_around_it() {
    let size = style::code_size(SERIF, px(17.));
    let x = |family, size: gpui::Pixels| f32::from(size) * style::x_height(family);
    assert!((x(MONO, size) - x(SERIF, px(17.))).abs() < 0.15, "{size:?}");
    assert_eq!(
        f32::from(size) * 4.,
        (f32::from(size) * 4.).round(),
        "a quarter pixel"
    );
}
