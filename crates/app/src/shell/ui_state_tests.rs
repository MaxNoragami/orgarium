use super::notebook_tree::Key;
use super::ui_state::{UiState, get, id, load_for_test, parse, render, update};
use runtime::spine::Key as Tab;

#[test]
fn a_change_is_written_to_the_file_read_at_the_next_launch_and_odd_lines_are_skipped() {
    let state = UiState {
        pinned: true,
        width: 312.,
        float_width: 420.,
        ..UiState::default()
    };
    assert_eq!(parse(&render(&state)), state);
    let mut sorted = state.clone();
    let tab = |path: &str| (id(&Tab::Notebook(path.into())).unwrap(), false);
    sorted
        .sorts
        .insert(tab("/home/a b/Notes"), (Key::Title, false));
    sorted.sorts.insert(tab("/home/notes  "), (Key::Tags, true));
    sorted
        .sorts
        .insert(tab("/home/two\nlines = é"), (Key::Folder, false));
    sorted
        .sorts
        .insert(("inbox".into(), true), (Key::Modified, true));
    assert_eq!(
        parse(&render(&sorted)),
        sorted,
        "a path with spaces too, at its end as well, or a new line"
    );
    let odd = parse("drawer = sideways\ndrawer-width = wide\ncolour = red\n");
    assert_eq!(odd, UiState::default());

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("state").join("ui");
    let app = super::tests::app();
    app.update(|cx| load_for_test(file.clone(), cx));
    assert_eq!(app.update(|cx| get(cx)), UiState::default(), "no file yet");
    app.update(|cx| super::ui_state::keep_sort(&Tab::View(0), false, (Key::Tags, true), cx));
    assert_eq!(
        app.update(|cx| get(cx)),
        UiState::default(),
        "a view keeps nothing"
    );
    app.update(|cx| {
        update(
            |s| (s.pinned, s.width, s.float_width) = (true, 300., 450.),
            cx,
        )
    });
    app.run_until_parked();
    let next = super::tests::app();
    next.update(|cx| load_for_test(file, cx));
    assert_eq!(
        next.update(|cx| get(cx)),
        UiState {
            pinned: true,
            width: 300.,
            float_width: 450.,
            ..UiState::default()
        }
    );
}
