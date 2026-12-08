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

/// Each heading, with no title or with odd spaces, and the text of each chip it shows.
const CHIPS: [(&str, &[&str]); 17] = [
    ("* TODO", &["TODO"]),
    ("* TODO ", &["TODO"]),
    ("* TODO \n", &["TODO"]),
    ("* TODO  \r\n", &["TODO"]),
    ("* TODO \t\n", &["TODO"]),
    ("* TODO \r\nText\n", &["TODO"]),
    ("*  :a:b: \r\n", &[":a", ":b:"]),
    ("* [#A] ", &["[#A]"]),
    ("* TODO [#A] \n", &["TODO", "[#A]"]),
    ("* TODO [#B]  \r\n", &["TODO", "[#B]"]),
    ("** [#C] \r\n", &["[#C]"]),
    ("* [#A] \r\n", &["[#A]"]),
    ("*  ", &[]),
    ("* \r\n", &[]),
    ("* TODO  :a:\r\n", &["TODO", ":a:"]),
    ("*  TODO \t[#A]\tx\n", &["TODO", "[#A]"]),
    ("*  TODO \t[#字]\tx\n", &["TODO"]),
];

#[test]
fn chips_follow_the_parser_and_every_heading_shows() {
    for (text, chips) in CHIPS {
        let found = widgets(text);
        let texts: Vec<&str> = found.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(texts, chips, "{text:?}");
        for (s, w) in &found {
            match s.as_str() {
                "TODO" => assert_eq!(*w, Widget::Todo("TODO".into(), false), "{text:?}"),
                p if p.starts_with("[#") => assert!(matches!(w, Widget::Priority(_)), "{text:?}"),
                _ => assert!(matches!(w, Widget::Tag(_)), "{text:?}: {w:?}"),
            }
        }
        let note = Note::new(text);
        let _ = note.shown(0, &note.reveal_at(0), &|_| "w".into());
        let _ = note.shown(0, &Default::default(), &|_| "w".into());
    }
}
