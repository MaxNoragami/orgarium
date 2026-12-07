//! A notebook's theme: a built-in by name, in any case, else one of the 12 hues picked from its folder's name by a
//! fixed hash.
use note_page::theme::{HUES, Theme, fnv1a, for_folder, named, names};

#[test]
fn fnv1a_is_the_standard_32_bit_hash() {
    assert_eq!(fnv1a(""), 0x811c_9dc5);
    assert_eq!(fnv1a("a"), 0xe40c_292c);
    assert_eq!(fnv1a("foobar"), 0xbf9c_f968);
}

#[test]
fn a_theme_is_named_in_any_case_and_any_other_name_is_refused() {
    assert_eq!(named("Teal"), named("teal"));
    assert_ne!(named("teal"), named("pink"));
    assert_eq!(
        named("WARM"),
        Some(Theme::warm()),
        "the warm theme is a built-in too"
    );
    assert_eq!(named("mauve"), None);
    assert_eq!(names().len(), 13, "the warm theme and the 12 hues");
}

#[test]
fn without_a_name_the_folder_picks_the_same_theme_every_time_among_the_12() {
    assert_eq!(for_folder("work"), for_folder("work"));
    assert_eq!(Some(for_folder("work")), named("red"));
    assert_eq!(Some(for_folder("notes")), named("violet"));
    let all: std::collections::HashSet<String> = (0..200)
        .map(|i| format!("{:?}", for_folder(&format!("folder-{i}")).hue))
        .collect();
    assert_eq!(all.len(), HUES.len(), "every hue is reached");
}

#[test]
fn a_notebook_s_tab_is_a_chip_of_its_theme_s_hue() {
    let violet = named("violet").unwrap();
    assert_eq!(violet.tab(), violet.tone.of(0.76));
    assert_eq!(Theme::warm().tab(), Theme::warm().tone.of(0.045));
}
