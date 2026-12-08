//! The config as tabs: notebook tabs and views, and the spine's edits.
use super::setup;
use runtime::{Config, ConfigFile, Look, Place, Problem, Removal, Sources, Tab, View};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const NOTEBOOKS: &str = "notebooks = \"~/Notes\"\ninbox = \"~/notes/inbox\"\n\n\
    [[tab]]\nnotebook = \"~/notes\"\nname = \"Notes\"\ntheme = \"orange\"\n\n\
    [[tab]]\nnotebook = \"~/school\"\n";

const VIEWS: &str = "\n[[tab]]\nin = \"~/notes\"\nfolder = \"work\"\n\n\
    [[tab]]\nin = \"~/notes\"\nfilter = \"#travel\"\nplace = \"travel\"\nname = \"Travel\"\n\n\
    [[tab]]\nin = [\"~/notes\", \"~/school\"]\nfilter = \"#exam\"\nplace = \"~/school/exams\"\ntheme = \"red\"\n\n\
    [[tab]]\nin = \"*\"\nfilter = \"#todo\"\n";

fn put(file: &ConfigFile, text: &str) {
    fs::create_dir_all(file.path.parent().unwrap()).unwrap();
    fs::write(&file.path, text).unwrap();
}

fn text(file: &ConfigFile) -> String {
    fs::read_to_string(&file.path).unwrap()
}

fn place(notebook: &Path, dir: &str) -> Option<Place> {
    Some(Place {
        notebook: notebook.to_path_buf(),
        dir: PathBuf::from(dir),
    })
}

fn look(name: Option<&str>, theme: Option<&str>) -> Look {
    Look {
        name: name.map(Into::into),
        theme: theme.map(Into::into),
    }
}

/// The tabs by name, or by notebook or filter when they have none.
fn names(config: &Config) -> Vec<String> {
    let name = |tab: &Tab| match tab {
        Tab::Notebook { look, root } => look
            .name
            .clone()
            .unwrap_or_else(|| root.file_name().unwrap().to_string_lossy().into_owned()),
        Tab::View(v) => v.look.name.clone().or(v.filter.clone()).unwrap_or_default(),
    };
    config.tabs.iter().map(name).collect()
}

#[test]
fn the_tabs_read_as_written_and_views_written_by_the_app_read_back_the_same() {
    let (_dir, file) = setup();
    let home = file.home.clone().unwrap();
    let (notes, school) = (home.join("notes"), home.join("school"));
    put(&file, &format!("{NOTEBOOKS}{VIEWS}"));
    let view = |sources, folder, filter: &str, place, look| {
        Tab::View(View {
            sources,
            folder,
            filter: Some(filter.to_owned()).filter(|f| !f.is_empty()),
            place,
            look,
        })
    };
    let want = Config {
        notebooks_folder: Some(home.join("Notes")),
        inbox: Some(home.join("notes/inbox")),
        tabs: vec![
            Tab::Notebook {
                root: notes.clone(),
                look: look(Some("Notes"), Some("orange")),
            },
            Tab::Notebook {
                root: school.clone(),
                look: Look::default(),
            },
            view(
                Sources::Notebooks(vec![notes.clone()]),
                place(&notes, "work"),
                "",
                place(&notes, "work"),
                Look::default(),
            ),
            view(
                Sources::Notebooks(vec![notes.clone()]),
                None,
                "#travel",
                place(&notes, "travel"),
                look(Some("Travel"), None),
            ),
            view(
                Sources::Notebooks(vec![notes.clone(), school.clone()]),
                None,
                "#exam",
                place(&school, "exams"),
                look(None, Some("red")),
            ),
            view(Sources::All, None, "#todo", None, Look::default()),
        ],
        problems: Vec::new(),
    };
    let config = file.load().unwrap();
    assert_eq!(config, want);
    put(&file, NOTEBOOKS);
    for tab in &config.tabs[2..] {
        let Tab::View(v) = tab else { unreachable!() };
        file.add_view(v).unwrap();
    }
    assert_eq!(text(&file), format!("{NOTEBOOKS}{VIEWS}"));
    assert_eq!(file.load().unwrap(), want);
}

#[test]
fn a_view_with_a_problem_is_reported_and_left_out_while_a_nesting_notebook_stays() {
    let cases: [(&str, Option<&str>); 11] = [
        ("in = \"~/a\"\nfolder = \"x/y\"", None),
        ("in = \"~/a\"\nfolder = \"\"", None),
        ("in = \"*\"\nfolder = \"~/b/x\"", None),
        (
            "in = \"~/c\"\nfilter = \"t\"",
            Some("in names \"~/c\", which has no notebook tab"),
        ),
        (
            "in = [\"~/a\", \"~/c\"]\nfilter = \"t\"",
            Some("in names \"~/c\", which has no notebook tab"),
        ),
        (
            "in = \"~/a\"\nfolder = \"../b/x\"",
            Some("folder \"../b/x\" is not in a notebook the view reads from"),
        ),
        (
            "in = [\"~/a\"]\nfilter = \"t\"\nplace = \"~/b/x\"",
            Some("place \"~/b/x\" is not in a notebook the view reads from"),
        ),
        (
            "in = \"*\"\nfolder = \"~/c\"",
            Some("folder \"~/c\" is not in a notebook the view reads from"),
        ),
        (
            "in = \"~/a\"\nname = \"Nothing\"",
            Some("a view needs a folder or a filter"),
        ),
        (
            "notebook = \"~/c\"\nin = \"~/a\"\nfilter = \"t\"",
            Some("a tab is a notebook or a view, not both"),
        ),
        ("name = \"Nothing\"", Some("a tab needs notebook or in")),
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
                assert_eq!(problems, [format!("tab 3: {says}")], "{tab}")
            }
        }
    }
    put(
        &file,
        "[[tab]]\nnotebook = \"~/a\"\n[[tab]]\nnotebook = \"~/a/b\"\n",
    );
    let config = file.load().unwrap();
    assert_eq!(config.tabs.len(), 2);
    assert!(
        matches!(config.problems[..], [Problem::Nested(_)]),
        "{:?}",
        config.problems
    );
}

#[test]
fn tabs_are_added_moved_and_removed_and_a_bad_view_stays_in_the_file() {
    let (_dir, file) = setup();
    let home = file.home.clone().unwrap();
    let start = "[[tab]]\nnotebook = \"~/a\"\n[[tab]]\nin = \"~/a\"\nfilter = \"one\"\n\
                 [[tab]]\nin = \"~/gone\"\nfilter = \"bad\"\n\
                 [[tab]]\nnotebook = \"~/b\"\n[[tab]]\nin = \"*\"\nfilter = \"two\"\n";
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
        assert_eq!(config.problems.len(), 1, "the bad view is still there");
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
    let bad = View {
        sources: Sources::Notebooks(vec![home.join("c")]),
        folder: None,
        filter: Some("t".into()),
        place: None,
        look: Look::default(),
    };
    let err = file.add_view(&bad).unwrap_err();
    assert!(err.to_string().contains("tab 6: in names"), "{err}");
    assert_eq!(text(&file), start, "a refused view writes nothing");
    let removed = file.remove_tab(1).unwrap();
    assert!(matches!(removed.tab, Tab::View(v) if v.filter.as_deref() == Some("one")));
    assert_eq!(names(&file.load().unwrap()), ["a", "b", "two"]);
    assert!(text(&file).contains("bad"));
}

#[test]
fn removing_a_notebook_s_tab_changes_the_views_that_read_from_it() {
    let (_dir, file) = setup();
    let home = file.home.clone().unwrap();
    let (a, b) = (home.join("a"), home.join("b"));
    put(
        &file,
        "inbox = \"~/a/inbox\" # mine\n\
         [[tab]]\nnotebook = \"~/a\"\n[[tab]]\nnotebook = \"~/b\"\n\
         [[tab]]\nin = \"~/a\"\nfilter = \"only a\"\n\
         [[tab]]\nin = \"~/a\"\nfolder = \"work\"\nname = \"a's folder\"\n\
         [[tab]]\nin = [\"~/a\", \"~/b\"] # both\nfilter = \"both\"\n\
         [[tab]]\nin = \"*\"\nfilter = \"all\"\nplace = \"~/a/x\"\n\
         [[tab]]\nin = [\"~/b\", \"~/a\"]\nfolder = \"~/a/y\"\nfilter = \"folder in a\"\n\
         [[tab]]\nin = [\"~/b\", \"~/a\"]\nfolder = \"~/a/y\"\nname = \"only a folder in a\"\n\
         [[tab]]\nin = \"~/b\"\nfilter = \"only b\"\n",
    );
    let before = file.load().unwrap();
    let view = |i: usize| match &before.tabs[i] {
        Tab::View(v) => v.clone(),
        Tab::Notebook { .. } => unreachable!(),
    };
    let after = |i: usize, sources: Sources, place: Option<Place>| View {
        sources,
        folder: None,
        place,
        ..view(i)
    };
    let removal = file.remove_tab(0).unwrap();
    let want = Removal {
        tab: before.tabs[0].clone(),
        views_gone: vec![view(2), view(3), view(7)],
        views_changed: vec![
            (view(4), after(4, Sources::Notebooks(vec![b.clone()]), None)),
            (view(5), after(5, Sources::All, None)),
            (view(6), after(6, Sources::Notebooks(vec![b.clone()]), None)),
        ],
        inbox_moves: true,
    };
    assert_eq!(removal, want);
    let config = file.load().unwrap();
    let changed = want.views_changed.into_iter().map(|(_, v)| Tab::View(v));
    let mut left = vec![before.tabs[1].clone()];
    left.extend(changed);
    left.push(before.tabs[8].clone());
    assert_eq!(config.tabs, left, "{}", text(&file));
    assert_eq!((config.inbox, config.problems.len()), (None, 0));
    assert!(text(&file).contains("# both"), "{}", text(&file));
    assert!(!text(&file).contains(&a.to_string_lossy().into_owned()));
}
