//! Which tab a note lights.
use super::tabs::{Note, Tab, lit};
use runtime::{Folder, Look, Query, Sources};
use std::path::{Path, PathBuf};

fn notebook(root: &str) -> Tab {
    Tab::notebook(PathBuf::from(root))
}

fn view(name: &str, sources: Sources, filter: Option<&str>) -> Tab {
    Tab::User(runtime::Tab::View {
        query: Query {
            sources,
            filter: filter.map(str::to_owned),
        },
        inbox: None,
        look: Look {
            name: Some(name.to_owned()),
            theme: None,
        },
    })
}

fn folders(of: &[(&str, &str)]) -> Sources {
    let folder = |&(notebook, dir): &(&str, &str)| Folder {
        notebook: PathBuf::from(notebook),
        dir: PathBuf::from(dir),
    };
    Sources::Folders(of.iter().map(folder).collect())
}

fn label(tab: &Tab) -> String {
    match tab {
        Tab::Home => "Home".to_owned(),
        Tab::User(t) => match (t.root(), &t.look().name) {
            (Some(root), _) => root.display().to_string(),
            (None, name) => name.clone().unwrap_or_default(),
        },
    }
}

#[test]
fn a_note_lights_the_tab_it_came_from_else_the_first_that_shows_it_else_its_notebook_s_else_home() {
    let spine = [
        Tab::Home,
        view("work", folders(&[("/a", "work")]), None),
        notebook("/a"),
        notebook("/b"),
        view("travel", Sources::All, Some("#travel")),
        view("exams", folders(&[("/b", "")]), Some("#exam")),
        view("everything", Sources::All, None),
    ];
    let at = |name: &str| spine.iter().find(|t| label(t) == name).unwrap();
    let cases: [(&str, Option<&str>, Option<&str>, &str); 10] = [
        ("/a/x.org", Some("/a"), None, "/a"),
        ("/a/work/y.org", Some("/a"), None, "work"),
        ("/a/work/y.org", Some("/a"), Some("/a"), "/a"),
        ("/a/workshop.org", Some("/a"), None, "/a"),
        ("/a/x.org", Some("/a"), Some("work"), "/a"),
        ("/b/z.org", Some("/b"), Some("Home"), "/b"),
        ("/b/z.org", Some("/b"), Some("exams"), "/b"),
        ("/b/z.org", Some("/b"), Some("everything"), "everything"),
        ("/g/n.org", Some("/g"), Some("everything"), "/g"),
        ("/c/l.org", None, None, "Home"),
    ];
    for (path, notebook, from, want) in cases {
        let note = Note {
            path: Path::new(path),
            notebook: notebook.map(Path::new),
        };
        let got = lit(note, from.map(at), &spine);
        assert_eq!(label(&got), want, "{path} from {from:?}");
    }
}

#[test]
fn with_notebook_tabs_alone_a_note_lights_its_notebook_s_tab() {
    let spine = [Tab::Home, notebook("/a"), notebook("/b")];
    for (notebook, want) in [(Some("/a"), "/a"), (Some("/b"), "/b"), (None, "Home")] {
        let note = Note {
            path: Path::new("/a/b/x.org"),
            notebook: notebook.map(Path::new),
        };
        for from in [None, Some(&spine[0]), Some(&spine[1]), Some(&spine[2])] {
            assert_eq!(label(&lit(note, from, &spine)), want, "{notebook:?}");
        }
    }
}
