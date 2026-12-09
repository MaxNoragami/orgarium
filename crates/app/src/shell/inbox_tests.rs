use super::frame::{Frame, Shown};
use super::notebook_page_tests::notebook;
use super::tabs::Key;
use super::tests::{app, cmd, real, under};
use gpui::{Entity, VisualTestContext, px, size};
use std::path::{Path, PathBuf};
#[derive(Clone, Copy, Debug)]
enum At {
    Home,
    Page(&'static str),
    Note,
}

fn dashboard(
    app: &mut gpui::TestAppContext,
    tabs: Vec<runtime::Tab>,
) -> (Entity<Frame>, &mut VisualTestContext) {
    app.update(|cx| {
        crate::init(cx);
        super::registry::set_tabs(tabs, None, cx);
    });
    let (frame, cx) = app.add_window_view(Frame::dashboard);
    cx.simulate_resize(size(px(980.), px(760.)));
    cx.run_until_parked();
    (frame, cx)
}

fn go(frame: &Entity<Frame>, at: At, work: &Path, cx: &mut VisualTestContext) {
    let page = |key: &str| match key {
        "Inbox" => Key::Inbox,
        _ => Key::Notebook(work.to_path_buf()),
    };
    let note = under(work, "meetings/plan.org");
    cx.update(|window, cx| {
        frame.update(cx, |f, cx| match at {
            At::Home => {}
            At::Page(key) => f.show_page(page(key), window, cx),
            At::Note => f.open_note(note, window, cx),
        })
    });
    cx.run_until_parked();
}
fn draft(frame: &Entity<Frame>, cx: &mut VisualTestContext) -> Option<String> {
    frame.read_with(cx, |f, _| f.draft.as_ref().map(|d| d.place.clone()))
}

#[test]
fn ctrl_n_names_a_note_in_the_lit_tab_s_inbox_and_escape_leaves_no_file() {
    let cases = [
        (None, At::Home, "inbox", Some("Inbox"), "Inbox"),
        (Some("new"), At::Home, "inbox", Some("Inbox"), "Inbox"),
        (None, At::Page("Inbox"), "inbox", None, "Inbox"),
        (None, At::Page("work"), "", None, "work"),
        (Some("new"), At::Page("work"), "new", None, "work"),
        (Some("new"), At::Note, "new", Some("work"), "work"),
    ];
    for (own, at, into, place, lit) in cases {
        let dir = tempfile::tempdir().unwrap();
        let work = runtime::canonicalize(&notebook(&real(&dir))).unwrap();
        let inbox = own.map(|d| runtime::Folder {
            notebook: work.clone(),
            dir: PathBuf::from(d),
        });
        let tab = runtime::Tab::Notebook {
            root: work.clone(),
            inbox,
            look: runtime::Look::default(),
        };
        let mut app = app();
        let (frame, cx) = dashboard(&mut app, vec![tab]);
        let made = under(&work, into).join("Idea.org");
        let case = format!("{own:?} at {at:?}");
        go(&frame, at, &work, cx);
        cx.simulate_keystrokes(&cmd("n"));
        cx.run_until_parked();
        assert_eq!(draft(&frame, cx).as_deref(), place, "{case}");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(draft(&frame, cx), None, "{case}");
        let inbox_made = !into.is_empty() && under(&work, into).exists();
        assert!(!made.exists() && !inbox_made, "{case}");

        cx.simulate_keystrokes(&cmd("n"));
        cx.run_until_parked();
        cx.simulate_input("Idea");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let (shown, key) = frame.read_with(cx, |f, cx| {
            let shown = f.shell().map(|s| s.read(cx).path.as_path().to_path_buf());
            (shown, f.lit(cx))
        });
        assert_eq!(shown, Some(made.clone()), "{case}");
        let want = match lit {
            "Inbox" => Key::Inbox,
            _ => Key::Notebook(work.clone()),
        };
        assert_eq!(key, want, "{case}");
        super::tests::close_windows(&app);
    }
}

#[test]
fn with_no_notebook_ctrl_n_and_new_note_open_the_inbox_s_page_which_says_why() {
    let mut app = app();
    let (frame, cx) = dashboard(&mut app, Vec::new());
    for press in [cmd("n"), String::new()] {
        cx.update(|window, cx| frame.update(cx, |f, cx| f.go_home(window, cx)));
        cx.run_until_parked();
        match press.is_empty() {
            true => {
                cx.update(|window, cx| frame.update(cx, |f, cx| f.new_note(Key::Home, window, cx)))
            }
            false => cx.simulate_keystrokes(&press),
        }
        cx.run_until_parked();
        let page = frame.read_with(cx, |f, cx| match &f.shown {
            Shown::Notebook(p) => Some((p.read(cx).tab.clone(), p.read(cx).tree.is_some())),
            _ => None,
        });
        assert_eq!(page, Some((Key::Inbox, false)), "{press:?}");
        assert_eq!(draft(&frame, cx), None);
    }
}
