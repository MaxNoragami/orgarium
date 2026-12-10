use super::setup;
use runtime::{Config, ConfigFile, Folder, Look, Problem, Query, Removal, Sources, Tab};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

const NOTEBOOKS: &str = "new_notebooks = \"~/Notes\"\ninbox = \"~/notes/inbox\"\n\n\
    [[tab]]\nnotebook = \"~/notes\"\nname = \"Notes\"\ntheme = \"orange\"\n\n\
    [[tab]]\nnotebook = \"~/school\"\ninbox = \"~/school/new\"\n";

const VIEWS: &str = "\n[[tab]]\nin = \"~/notes/work\"\n\n\
    [[tab]]\nin = \"~/notes\"\nfilter = \"#travel\"\ninbox = \"~/notes/travel\"\nname = \"Travel\"\n\n\
    [[tab]]\nin = [\"~/notes\", \"~/school\"]\nfilter = \"#exam\"\ninbox = \"~/school/exams\"\ntheme = \"red\"\n\n\
    [[tab]]\nfilter = \"#todo\"\n\n\
    [[tab]]\nin = [\"~/notes/a\", \"~/school/b\"]\n\n\
    [[tab]]\nin = \"~/notes/c\"\ninbox = \"~/school/d\"\n";

fn put(file: &ConfigFile, text: &str) {
    fs::create_dir_all(file.path.parent().unwrap()).unwrap();
    fs::write(&file.path, text).unwrap();
}

fn text(file: &ConfigFile) -> String {
    fs::read_to_string(&file.path).unwrap()
}

fn inbox(notebook: &Path, dir: &str) -> Option<Folder> {
    Some(Folder {
        notebook: notebook.to_path_buf(),
        dir: dir.into(),
    })
}

fn look(name: Option<&str>, theme: Option<&str>) -> Look {
    Look {
        name: name.map(Into::into),
        theme: theme.map(Into::into),
    }
}

fn view(sources: Sources, filter: Option<&str>, inbox: Option<Folder>, look: Look) -> Tab {
    let filter = filter.map(Into::into);
    Tab::View {
        query: Query { sources, filter },
        inbox,
        look,
    }
}

fn names(config: &Config) -> Vec<String> {
    let name = |tab: &Tab| match tab {
        Tab::Notebook { look, root, .. } => look
            .name
            .clone()
            .unwrap_or_else(|| root.file_name().unwrap().to_string_lossy().into_owned()),
        Tab::View { query, look, .. } => look
            .name
            .clone()
            .or(query.filter.clone())
            .unwrap_or_default(),
    };
    config.tabs.iter().map(name).collect()
}

#[test]
fn the_tabs_read_as_written_and_views_written_by_the_app_read_back_the_same() {
    let (_dir, file) = setup();
    let home = file.home.clone().unwrap();
    let (notes, school) = (home.join("notes"), home.join("school"));
    put(&file, &format!("{NOTEBOOKS}{VIEWS}"));
    let folders = |f: &[(&Path, &str)]| {
        Sources::Folders(f.iter().map(|(n, d)| inbox(n, d).unwrap()).collect())
    };
    let want = Config {
        new_notebooks: Some(home.join("Notes")),
        inbox: inbox(&notes, "inbox"),
        tabs: vec![
            Tab::Notebook {
                root: notes.clone(),
                inbox: None,
                look: look(Some("Notes"), Some("orange")),
            },
            Tab::Notebook {
                root: school.clone(),
                inbox: inbox(&school, "new"),
                look: Look::default(),
            },
            view(
                folders(&[(&notes, "work")]),
                None,
                inbox(&notes, "work"),
                Look::default(),
            ),
            view(
                folders(&[(&notes, "")]),
                Some("#travel"),
                inbox(&notes, "travel"),
                look(Some("Travel"), None),
            ),
            view(
                folders(&[(&notes, ""), (&school, "")]),
                Some("#exam"),
                inbox(&school, "exams"),
                look(None, Some("red")),
            ),
            view(Sources::All, Some("#todo"), None, Look::default()),
            view(
                folders(&[(&notes, "a"), (&school, "b")]),
                None,
                None,
                Look::default(),
            ),
            view(
                folders(&[(&notes, "c")]),
                None,
                inbox(&school, "d"),
                Look::default(),
            ),
        ],
        listed_notebooks: vec![notes.clone(), school.clone()],
        problems: Vec::new(),
    };
    let config = file.load().unwrap();
    assert_eq!(config, want);
    let own: Vec<_> = config.tabs.iter().map(Tab::own_inbox).collect();
    assert_eq!(own[0], inbox(&notes, ""));
    assert_eq!(own[1], inbox(&school, "new"));
    assert_eq!(
        (own[5].clone(), own[6].clone()),
        (None, None),
        "the app's Inbox"
    );
    assert_eq!(own[2], inbox(&notes, "work"));
    put(&file, NOTEBOOKS);
    for tab in &config.tabs[2..] {
        let Tab::View { query, inbox, look } = tab else {
            unreachable!()
        };
        file.add_view(query, inbox.as_ref(), look).unwrap();
    }
    assert_eq!(text(&file), format!("{NOTEBOOKS}{VIEWS}"));
    assert_eq!(file.load().unwrap(), want);
}

#[test]
fn a_one_item_list_reads_as_the_plain_string() {
    let (_dir, file) = setup();
    let base = "[[tab]]\nnotebook = \"~/a\"\n[[tab]]\n";
    for rest in [
        "",
        "filter = \"t\"\n",
        "filter = \"t\"\ninbox = \"~/a/p\"\n",
    ] {
        put(&file, &format!("{base}in = \"~/a/x\"\n{rest}"));
        let plain = file.load().unwrap();
        put(&file, &format!("{base}in = [\"~/a/x\"]\n{rest}"));
        assert_eq!(file.load().unwrap(), plain, "{rest}");
        assert_eq!((plain.tabs.len(), plain.problems.len()), (2, 0), "{rest}");
    }
}

#[test]
fn an_entry_with_a_problem_is_reported_and_left_out() {
    let serde = "tab 3: a tab is a notebook (notebook, inbox, name, theme) or a view";
    let no_notebook = "\"~/c\" is not inside any notebook";
    let cases: [(&str, Option<&str>); 28] = [
        ("in = \"~/a/x/y\"", None),
        ("in = \"~/a\"", None),
        ("filter = \"t\"", None),
        ("filter = \"t\"\ninbox = \"~/b/x\"", None),
        ("in = \"~/a\"\nfilter = \"t\"\ninbox = \"~/b/x\"", None),
        ("in = \"~/a/x\"\ninbox = \"~/b/y\"", None),
        ("in = \"~/c\"\nfilter = \"t\"", Some(no_notebook)),
        ("in = [\"~/a\", \"~/c\"]", Some(no_notebook)),
        ("filter = \"t\"\ninbox = \"~/c\"", Some(no_notebook)),
        (
            "name = \"Nothing\"",
            Some("tab 3: a view needs in or filter"),
        ),
        ("in = []", Some("tab 3: a view needs in or filter")),
        ("notebook = \"~/c\"\nin = \"~/a\"", Some(serde)),
        ("notebook = \"~/c\"\nfilter = \"t\"", Some(serde)),
        ("notebook = \"~/c\"\ninbox = \"~/c/p\"", None),
        ("notebook = \"~/c\"\ninbox = \"~/c\"", None),
        (
            "notebook = \"~/c\"\ninbox = \"~/a/x\"",
            Some("tab 3: inbox \"~/a/x\" is not inside this notebook"),
        ),
        (
            "notebook = \"~/c\"\ninbox = \"~/d\"",
            Some("tab 3: \"~/d\" is not inside any notebook"),
        ),
        (
            "notebook = \"~/c\"\ninbox = \"\"",
            Some("tab 3: inbox names an empty path"),
        ),
        ("in = \"~/a\"\nfolder = \"x\"", Some(serde)),
        ("notebook = \"~/c\"\nname = true", Some(serde)),
        ("in = [\"~/a\", 1]", Some(serde)),
        ("filter = 2", Some(serde)),
        (
            "notebook = \"\"",
            Some("tab 3: notebook names an empty path"),
        ),
        ("in = \"\"", Some("tab 3: in names an empty path")),
        (
            "in = [\"~/a\", \"\"]",
            Some("tab 3: in names an empty path"),
        ),
        (
            "filter = \"t\"\ninbox = \"\"",
            Some("tab 3: inbox names an empty path"),
        ),
        ("notebook = \"~/a/.\"", Some(" has a tab already")),
        ("notebook = \"~/b/in\"", Some(" is inside the notebook")),
    ];
    let (_dir, file) = setup();
    for (tab, says) in cases {
        let text =
            format!("[[tab]]\nnotebook = \"~/a\"\n[[tab]]\nnotebook = \"~/b\"\n[[tab]]\n{tab}\n");
        put(&file, &text);
        let config = file.load().unwrap();
        let problems: Vec<_> = config.problems.iter().map(ToString::to_string).collect();
        match says {
            None => assert_eq!(
                (config.tabs.len(), problems.len()),
                (3, 0),
                "{tab}: {problems:?}"
            ),
            Some(says) => {
                assert_eq!(config.tabs.len(), 2, "{tab}");
                assert!(
                    problems.len() == 1 && problems[0].contains(says),
                    "{tab}: {problems:?}"
                );
            }
        }
    }
}

#[test]
fn tabs_are_added_moved_and_removed_and_a_bad_entry_stays_in_the_file() {
    let (_dir, file) = setup();
    let home = file.home.clone().unwrap();
    let start = "[[tab]]\nnotebook = \"~/a\"\n[[tab]]\nin = \"~/a\"\nfilter = \"one\"\n\
                 [[tab]]\nin = \"~/gone\"\nfilter = \"bad\"\n\
                 [[tab]]\nnotebook = \"~/b\"\n[[tab]]\nfilter = \"two\"\n";
    let moves: [((usize, usize), [&str; 4]); 5] = [
        ((0, 0), ["a", "one", "b", "two"]),
        ((0, 3), ["one", "b", "two", "a"]),
        ((3, 0), ["two", "a", "one", "b"]),
        ((1, 2), ["a", "b", "one", "two"]),
        ((2, 1), ["a", "b", "one", "two"]),
    ];
    for ((from, to), want) in moves {
        put(&file, start);
        assert_eq!(file.move_tab(from, to).unwrap(), from != to);
        let config = file.load().unwrap();
        assert_eq!(names(&config), want, "{from} to {to}:\n{}", text(&file));
        assert_eq!(config.problems.len(), 1, "the bad entry is still there");
    }
    put(&file, start);
    assert_eq!(
        file.move_tab(0, 4).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    assert_eq!(
        file.remove_tab(4).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
    let bad = Query {
        sources: Sources::Folders(vec![Folder {
            notebook: home.join("c"),
            dir: "".into(),
        }]),
        filter: Some("t".into()),
    };
    let err = file.add_view(&bad, None, &Look::default()).unwrap_err();
    assert!(
        err.to_string()
            .contains("tab 6: \"~/c\" is not inside any notebook"),
        "{err}"
    );
    assert_eq!(text(&file), start, "a refused view writes nothing");
    let removed = file.remove_tab(1).unwrap();
    assert!(
        matches!(removed.tab, Tab::View { query, .. } if query.filter.as_deref() == Some("one"))
    );
    assert_eq!(names(&file.load().unwrap()), ["a", "b", "two"]);
    assert!(text(&file).contains("bad"));
}

#[test]
fn removing_a_notebook_s_tab_drops_what_its_views_read_there_and_rewrites_no_path() {
    let (_dir, file) = setup();
    let home = file.home.clone().unwrap();
    let b = home.join("b");
    let before_text = "inbox = \"~/a/inbox\" # mine\n\
         [[tab]]\nnotebook = \"~/a\"\n[[tab]]\nnotebook = \"~/b\"\n\
         [[tab]]\nin = \"~/a/work\"\n\
         [[tab]]\nin = \"~/a\"\nfilter = \"only a\"\n\
         [[tab]]\nin = [\"~/a/x\", \"~/b\"] # both\nfilter = \"both\"\n\
         [[tab]]\nfilter = \"all\"\ninbox = \"~/a/x\"\n\
         [[tab]]\nin = [\"~/b/y\", \"~/a/z\"]\ninbox = \"~/b/p\"\nname = \"two folders\"\n\
         [[tab]]\nin = [\"~/a/z\"]\nfilter = \"t\"\ninbox = \"~/a/z\"\n\
         [[tab]]\nin = \"~/b\"\nfilter = \"only b\"\n\
         [[tab]]\nfilter = \"keep\"\ninbox = \"~/b/q\"\n";
    put(&file, before_text);
    let before = file.load().unwrap();
    let tab = |i: usize| before.tabs[i].clone();
    let with = |i: usize, sources: Option<Sources>, inbox: Option<Folder>| match tab(i) {
        Tab::View { query, look, .. } => Tab::View {
            query: Query {
                sources: sources.unwrap_or(query.sources),
                ..query
            },
            inbox,
            look,
        },
        Tab::Notebook { .. } => unreachable!(),
    };
    let removal = file.remove_tab(0).unwrap();
    let only = |d: &str| Some(Sources::Folders(vec![inbox(&b, d).unwrap()]));
    let want = Removal {
        tab: tab(0),
        views_gone: vec![tab(2), tab(3), tab(7)],
        views_changed: vec![
            (tab(4), with(4, only(""), None)),
            (tab(5), with(5, None, None)),
            (tab(6), with(6, only("y"), inbox(&b, "p"))),
        ],
        inbox_moves: true,
    };
    assert_eq!(removal, want);
    let config = file.load().unwrap();
    let mut left = vec![tab(1)];
    left.extend(want.views_changed.into_iter().map(|(_, v)| v));
    left.extend([tab(8), tab(9)]);
    let after = text(&file);
    assert_eq!(config.tabs, left, "{after}");
    assert_eq!((config.inbox, config.problems.len()), (None, 0));
    assert!(
        after.contains("# both") && !after.contains("# mine"),
        "{after}"
    );
    for path in after.split('"').filter(|s| s.starts_with('~')) {
        assert!(!path.starts_with("~/a"), "{after}");
        assert!(
            before_text.contains(&format!("\"{path}\"")),
            "{path} was rewritten:\n{after}"
        );
    }
}

#[test]
fn the_inbox_is_the_written_folder_inside_a_notebook_else_inbox_in_the_first() {
    let (_dir, file) = setup();
    let home = file.home.clone().unwrap();
    let (a, b) = (home.join("a"), home.join("b"));
    let two = "[[tab]]\nnotebook = \"~/a\"\n\n[[tab]]\nnotebook = \"~/b\"\n";
    let cases = [
        ("", two, None, inbox(&a, "inbox"), None),
        (
            "inbox = \"~/b/new\"\n",
            two,
            inbox(&b, "new"),
            inbox(&b, "new"),
            None,
        ),
        ("inbox = \"~/b\"\n", two, inbox(&b, ""), inbox(&b, ""), None),
        (
            "inbox = \"~/c/new\"\n",
            two,
            None,
            inbox(&a, "inbox"),
            Some("~/c/new"),
        ),
        ("", "", None, None, None),
        ("inbox = \"~/c/new\"\n", "", None, None, Some("~/c/new")),
    ];
    for (top, tabs, written, default, outside) in cases {
        put(&file, &format!("{top}{tabs}"));
        let config = file.load().unwrap();
        let problems = outside.map(|w| Problem::Inbox(home.join(&w[2..])));
        assert_eq!(config.inbox, written, "{top}{tabs}");
        assert_eq!(config.inbox_folder(), default, "{top}{tabs}");
        assert_eq!(
            config.problems,
            problems.into_iter().collect::<Vec<_>>(),
            "{top}{tabs}"
        );
    }
}
