use super::notebook_tree::Key;
use super::ui_state::{UiState, get, id, keep, load_for_test, parse, render, update};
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
    let mut kept = state.clone();
    let listed = |path: &str| Tab::Notebook(path.into());
    let tabs = [
        (listed("/home/a b/Notes"), false, (Key::Title, false), true),
        (listed("/home/notes  "), false, (Key::Tags, true), false),
        (
            listed("/home/two\nlines = é"),
            true,
            (Key::Folder, false),
            false,
        ),
        (Tab::Inbox, true, (Key::Modified, true), false),
    ];
    for (tab, drawer, sort, tree) in &tabs {
        let side = kept.tabs.entry(id(tab).unwrap()).or_default().side(*drawer);
        (side.sort, side.tree) = (*sort, *tree);
    }
    assert_eq!(
        parse(&render(&kept)),
        kept,
        "a path with spaces too, at its end as well, or a new line"
    );
    let odd = parse("drawer = sideways\ndrawer-width = wide\ncolour = red\n");
    assert_eq!(odd, UiState::default());

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("state").join("ui");
    let app = super::tests::app();
    app.update(|cx| load_for_test(file.clone(), None, cx));
    assert_eq!(app.update(|cx| get(cx)), UiState::default(), "no file yet");
    app.update(|cx| keep(&Tab::View(0), false, |s| s.tree = false, cx));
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
    next.update(|cx| load_for_test(file, None, cx));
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

#[test]
fn a_tab_s_saved_state_is_dropped_only_by_a_config_that_read_without_it() {
    let rows: [(&str, Option<&str>, &str, bool); 8] = [
        (
            "listed",
            Some("[[tab]]\nnotebook = '{work}'\n"),
            "work",
            true,
        ),
        ("a config with no tabs", Some(""), "work", false),
        (
            "listing another",
            Some("[[tab]]\nnotebook = '{root}/other'\n"),
            "work",
            false,
        ),
        (
            "a config that fails to parse",
            Some("tab = ["),
            "work",
            true,
        ),
        ("no config file", None, "work", true),
        (
            "listed, its folder not there",
            Some("[[tab]]\nnotebook = '{root}/gone'\n"),
            "gone",
            true,
        ),
        (
            "listed with a problem",
            Some("[[tab]]\nnotebook = '{work}'\ninbox = '{root}/elsewhere'\ncolour = 'red'\n"),
            "work",
            true,
        ),
        (
            "listed inside another notebook",
            Some("[[tab]]\nnotebook = '{root}'\n[[tab]]\nnotebook = '{work}'\n"),
            "work",
            true,
        ),
    ];
    for (why, config, folder, kept) in rows {
        let dir = tempfile::tempdir().unwrap();
        let root = super::tests::real(&dir);
        for made in ["work", "other"] {
            std::fs::create_dir_all(root.join(made)).unwrap();
        }
        let file = runtime::ConfigFile {
            path: root.join("config.toml"),
            home: Some(root.clone()),
        };
        if let Some(text) = config {
            let text = text.replace("{work}", &root.join("work").to_string_lossy());
            let text = text.replace("{root}", &root.to_string_lossy());
            std::fs::write(&file.path, text).unwrap();
        }
        let ui = root.join("ui");
        let notebook = id(&Tab::Notebook(root.join(folder))).unwrap();
        let saved = format!("tab = page title asc list {notebook}\n");
        std::fs::write(&ui, &saved).unwrap();
        let read = super::notebooks::read_config_in(Some(file));
        let app = super::tests::app();
        app.update(|cx| load_for_test(ui.clone(), read.as_ref(), cx));
        app.run_until_parked();
        let text = std::fs::read_to_string(&ui).unwrap();
        assert_eq!(text.contains(&notebook), kept, "{why}: {text}");
    }
}
