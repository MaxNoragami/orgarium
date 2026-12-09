//! Which tab a note lights.
use super::tabs::{Key, Note, Tab, inbox_folder, lit};
use runtime::{Folder, Look, Query, Sources};
use std::path::{Path, PathBuf};

fn notebook(root: &str) -> runtime::Tab {
    runtime::Tab::Notebook {
        root: PathBuf::from(root),
        inbox: None,
        look: Look::default(),
    }
}

fn view(name: &str, sources: Sources, filter: Option<&str>) -> runtime::Tab {
    runtime::Tab::View {
        query: Query {
            sources,
            filter: filter.map(str::to_owned),
        },
        inbox: None,
        look: Look {
            name: Some(name.to_owned()),
            theme: None,
        },
    }
}

fn folders(of: &[(&str, &str)]) -> Sources {
    let folder = |&(notebook, dir): &(&str, &str)| Folder {
        notebook: PathBuf::from(notebook),
        dir: PathBuf::from(dir),
    };
    Sources::Folders(of.iter().map(folder).collect())
}

/// Home and the Inbox, then `config` in order, and how a test names each.
fn spine(config: Vec<runtime::Tab>) -> (Vec<Tab>, Vec<String>) {
    let labels = config.iter().map(|t| match (t.root(), &t.look().name) {
        (Some(root), _) => root.display().to_string(),
        (None, name) => name.clone().unwrap_or_default(),
    });
    let built_in = ["Home".to_owned(), "Inbox".to_owned()].into_iter();
    let labels = built_in.chain(labels).collect();
    let inbox = Tab::inbox(inbox_folder(None, &config));
    let tabs = config.into_iter().enumerate();
    let tabs = tabs.map(|(at, t)| Tab::of_config(at, t));
    ([Tab::HOME, inbox].into_iter().chain(tabs).collect(), labels)
}

fn label(tab: &Tab, spine: &[Tab], labels: &[String]) -> String {
    match spine.iter().position(|t| t.key() == tab.key()) {
        Some(at) => labels[at].clone(),
        None => tab.key().root().unwrap().display().to_string(),
    }
}

#[test]
fn a_note_lights_the_tab_it_came_from_else_the_first_that_shows_it_else_its_notebook_s_else_home() {
    let (spine, labels) = spine(vec![
        view("work", folders(&[("/a", "work")]), None),
        notebook("/a"),
        notebook("/b"),
        view("travel", Sources::All, Some("#travel")),
        view("exams", folders(&[("/b", "")]), Some("#exam")),
        view("everything", Sources::All, None),
    ]);
    let at = |name: &str| &spine[labels.iter().position(|l| l == name).unwrap()];
    let cases: [(&str, Option<&str>, Option<&str>, &str); 14] = [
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
        ("/a/inbox/n.org", Some("/a"), Some("Inbox"), "Inbox"),
        ("/a/inbox/n.org", Some("/a"), None, "Inbox"),
        ("/a/inbox/n.org", Some("/a"), Some("/a"), "/a"),
        ("/b/z.org", Some("/b"), Some("Inbox"), "/b"),
    ];
    for (path, notebook, from, want) in cases {
        let note = Note {
            path: Path::new(path),
            notebook: notebook.map(Path::new),
        };
        let got = lit(note, from.map(at), &spine);
        assert_eq!(label(&got, &spine, &labels), want, "{path} from {from:?}");
    }
}

#[test]
fn with_notebook_tabs_alone_a_note_lights_its_notebook_s_tab() {
    let (spine, _) = spine(vec![notebook("/a"), notebook("/b")]);
    let cases = [
        (Some("/a"), Key::Notebook("/a".into())),
        (Some("/b"), Key::Notebook("/b".into())),
        (None, Key::Home),
    ];
    for (notebook, want) in cases {
        let note = Note {
            path: Path::new("/a/b/x.org"),
            notebook: notebook.map(Path::new),
        };
        for from in [None, Some(&spine[0]), Some(&spine[1]), Some(&spine[2])] {
            assert_eq!(*lit(note, from, &spine).key(), want, "{notebook:?}");
        }
    }
}

#[test]
fn the_inbox_is_the_config_s_when_a_notebook_holds_it_else_inbox_in_the_first_notebook() {
    let two = [notebook("/a"), notebook("/b")];
    let (two, none): (&[runtime::Tab], &[runtime::Tab]) = (&two, &[]);
    let cases = [
        (None, two, Some(("/a", "inbox"))),
        (Some("/b/new"), two, Some(("/b", "new"))),
        (Some("/c/new"), two, Some(("/a", "inbox"))),
        (None, none, None),
        (Some("/c/new"), none, None),
    ];
    for (written, tabs, want) in cases {
        let got = inbox_folder(written.map(Path::new), tabs);
        let want = want.map(|(notebook, dir)| Folder {
            notebook: PathBuf::from(notebook),
            dir: PathBuf::from(dir),
        });
        assert_eq!(got, want, "{written:?} with {} notebooks", tabs.len());
    }
}

#[test]
fn a_tab_s_new_notes_go_to_its_own_inbox_else_the_inbox() {
    let own = runtime::Tab::Notebook {
        root: PathBuf::from("/b"),
        inbox: Some(Folder {
            notebook: PathBuf::from("/b"),
            dir: PathBuf::from("new"),
        }),
        look: Look::default(),
    };
    let (tabs, labels) = spine(vec![
        notebook("/a"),
        own,
        view("work", folders(&[("/a", "work")]), None),
        view("travel", Sources::All, Some("#travel")),
    ]);
    let cases = [
        ("Home", Some("/a/inbox")),
        ("Inbox", Some("/a/inbox")),
        ("/a", Some("/a")),
        ("/b", Some("/b/new")),
        ("work", Some("/a/inbox")),
        ("travel", Some("/a/inbox")),
    ];
    for (tab, want) in cases {
        let tab = &tabs[labels.iter().position(|l| l == tab).unwrap()];
        let got = tab.inbox_in(&tabs).map(|f| f.path());
        assert_eq!(got, want.map(PathBuf::from), "{:?}", tab.key());
    }
    let (alone, _) = spine(Vec::new());
    assert_eq!(alone[0].inbox_in(&alone), None);
}
