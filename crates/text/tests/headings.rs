//! Decorations of headings with no title, which end in their keyword or priority.
use org_text::{DecoKind, Note, Widget};

/// The chips of the first block, not the bullet its stars are drawn as, with the text each covers.
fn widgets(text: &str) -> Vec<(String, Widget)> {
    let note = Note::new(text);
    note.decorations(0)
        .into_iter()
        .filter_map(|d| match d.kind {
            DecoKind::Widget {
                widget: Widget::Bullet(_),
                ..
            } => None,
            DecoKind::Widget { widget, .. } => Some((text[d.range].to_owned(), widget)),
            _ => None,
        })
        .collect()
}

#[test]
fn empty_todo_heading_has_its_state_chip() {
    for text in [
        "* TODO",
        "* TODO ",
        "* TODO \n",
        "* TODO  \r\n",
        "* TODO \t\n",
        "* TODO \r\nText\n",
    ] {
        assert_eq!(
            widgets(text),
            [("TODO".to_owned(), Widget::Todo("TODO".into(), false))],
            "{text:?}"
        );
    }
}

#[test]
fn tags_after_an_empty_title_are_chips() {
    let found = widgets("*  :a:b: \r\n");
    let tags: Vec<&str> = found.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(tags, [":a", ":b:"]);
}

#[test]
fn empty_priority_heading_has_its_chips() {
    for text in [
        "* [#A] ",
        "* TODO [#A] \n",
        "* TODO [#B]  \r\n",
        "** [#C] \r\n",
    ] {
        let found = widgets(text);
        assert!(
            found
                .iter()
                .any(|(s, w)| s.starts_with("[#") && matches!(w, Widget::Priority(_))),
            "{text:?}: {found:?}"
        );
    }
}

#[test]
fn empty_headings_show_without_panicking() {
    for text in ["* TODO ", "* [#A] \r\n", "*  ", "* \r\n", "* TODO  :a:\r\n"] {
        let note = Note::new(text);
        let _ = note.shown(0, &note.reveal_at(0), &|_| "w".into());
        let _ = note.shown(0, &Default::default(), &|_| "w".into());
    }
}

#[test]
fn chips_follow_the_parser_across_tabs_and_spaces() {
    let found = widgets("*  TODO \t[#A]\tx\n");
    let texts: Vec<&str> = found.iter().map(|(s, _)| s.as_str()).collect();
    assert_eq!(texts, ["TODO", "[#A]"]);

    let found = widgets("*  TODO \t[#字]\tx\n");
    assert_eq!(found, [("TODO".into(), Widget::Todo("TODO".into(), false))]);
}
