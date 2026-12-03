//! Back, Forward, and F6 leave no open picker, menu, or link field behind.
use super::Shell;
use super::history::Step;
use super::nav_tests::{B, chain, focused, path};
use super::tests::{app, cmd, follow, open, real, step_key};
use gpui::{Entity, Focusable, Modifiers, MouseButton, NavigationDirection, VisualTestContext};

/// The platform's key for inserting a date: Alt on Linux, Ctrl on macOS.
pub(super) fn date_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "ctrl-."
    } else {
        "alt-."
    }
}

fn open_overlay(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |s, cx| s.page.read(cx).has_overlay())
}

fn page_focused(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        let page = shell.read(cx).page.clone();
        page.focus_handle(cx).is_focused(window)
    })
}

/// Press the mouse's Back side button over the page.
fn side_back(cx: &mut VisualTestContext) {
    let at = gpui::point(gpui::px(400.), gpui::px(300.));
    let back = MouseButton::Navigate(NavigationDirection::Back);
    cx.simulate_mouse_down(at, back, Modifiers::none());
    cx.simulate_mouse_up(at, back, Modifiers::none());
    cx.run_until_parked();
}

/// Open b from a, so there is a note to go back to.
fn at_b(dir: &std::path::Path) -> (TestApp, std::path::PathBuf, std::path::PathBuf) {
    let [a, b, _, _] = chain(dir);
    (app(), a, b)
}

type TestApp = gpui::TestAppContext;

/// Back and Forward from the keys and the mouse stay on the note while an overlay is open, and leave its focus alone.
fn stays_while_open(shell: &Entity<Shell>, cx: &mut VisualTestContext, b: &std::path::Path) {
    assert!(open_overlay(shell, cx));
    let focus_on_page = page_focused(shell, cx);
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!(path(shell, cx), b, "the key leaves the draft open");
    side_back(cx);
    assert_eq!(path(shell, cx), b, "the side button leaves the draft open");
    assert!(open_overlay(shell, cx));
    assert_eq!(page_focused(shell, cx), focus_on_page, "the focus stays");
    cx.simulate_keystrokes("escape");
    assert!(!open_overlay(shell, cx), "Escape closes it");
}

#[test]
fn back_waits_while_the_link_field_holds_a_draft() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, b) = at_b(&real(&dir));
    let (shell, cx) = open(&mut app, a.clone());
    follow(&shell, cx, "to b");
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(B.find("to c").unwrap() + 1, cx));
    cx.simulate_keystrokes(&cmd("k"));
    cx.run_until_parked();
    cx.simulate_input("draft");
    stays_while_open(&shell, cx, &b);
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!(path(&shell, cx), a);
}

#[test]
fn back_waits_while_the_date_picker_is_open() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, b) = at_b(&real(&dir));
    let (shell, cx) = open(&mut app, a.clone());
    follow(&shell, cx, "to b");
    cx.simulate_keystrokes(date_key());
    cx.run_until_parked();
    stays_while_open(&shell, cx, &b);
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!(path(&shell, cx), a);
}
#[test]
fn f6_leaves_an_open_picker_where_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, _) = at_b(&real(&dir));
    let (shell, cx) = open(&mut app, a);
    cx.simulate_keystrokes(date_key());
    cx.run_until_parked();
    assert!(open_overlay(&shell, cx));
    let on_page = page_focused(&shell, cx);
    for keys in ["f6", "f6", "f6 escape"] {
        cx.simulate_keystrokes(keys);
        if keys == "f6 escape" {
            assert!(!open_overlay(&shell, cx), "Escape still reaches the picker");
            break;
        }
        assert!(open_overlay(&shell, cx));
        assert_eq!(focused(&shell, cx), None, "the header takes no focus");
        assert_eq!(page_focused(&shell, cx), on_page, "the focus stays");
    }
    cx.simulate_keystrokes("f6");
    assert!(
        focused(&shell, cx).is_some(),
        "with nothing open, F6 reaches the header"
    );
}

#[test]
fn date_picker_defers_external_reload_until_closed() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    std::fs::write(&path, "original\n").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, path.clone());

    // Open the real date picker overlay on TextPage.
    cx.simulate_keystrokes(date_key());
    cx.run_until_parked();
    assert!(open_overlay(&shell, cx));

    // External tool updates the file on disk while the picker is open.
    std::fs::write(&path, "updated externally\n").unwrap();
    shell.update(cx, |s, cx| {
        let ev = runtime::WatchEvent::Changed(vec![path.clone()]);
        s.notebook
            .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
    });
    cx.run_until_parked();
    assert_eq!(
        super::tests::text(&shell, cx),
        "original\n",
        "picker overlay must hold back reload"
    );

    // Closing the picker with Escape immediately triggers the deferred reload.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!open_overlay(&shell, cx));
    assert_eq!(super::tests::text(&shell, cx), "updated externally\n");
}

#[test]
fn reload_not_dropped_when_overlay_opens_before_store_event_delivery() {
    use runtime::{CanonicalPath, Input, StoreEvent, WatchEvent};
    use std::cell::RefCell;
    use std::rc::Rc;

    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    std::fs::write(&path, "original\n").unwrap();
    let canon = CanonicalPath::resolve(&path).unwrap();

    let app = app();
    let target = canon.clone();
    let triggered = Rc::new(RefCell::new(false));
    let trig = Rc::clone(&triggered);
    let _sub = app.update(|cx| {
        crate::init(cx);
        let store = super::registry::store(cx);
        // Subscribed before Shell opens so this runs before Shell::on_store on StoreEvent::Reload.
        cx.subscribe(&store, move |st, ev: &StoreEvent, cx| {
            if let StoreEvent::Reload { path, .. } = ev
                && *path == target
                && !*trig.borrow()
            {
                *trig.borrow_mut() = true;
                let p = path.clone();
                st.update(cx, |s, cx| {
                    s.send(&p, Input::LeaseChanged { leased: true }, cx)
                });
            }
        })
    });

    app.update(|cx| crate::open_or_focus(canon.clone(), cx));
    app.run_until_parked();
    let win = app.update(|cx| {
        cx.windows()
            .into_iter()
            .filter_map(|w| w.downcast::<Shell>())
            .next()
            .unwrap()
    });

    // External change triggers NoteState reload; lease flips true before Shell::on_store runs.
    std::fs::write(&path, "updated externally\n").unwrap();
    app.update(|cx| {
        let _ = win.update(cx, |s, _, cx| {
            let ev = WatchEvent::Changed(vec![path.clone()]);
            s.notebook
                .update(cx, |nb, cx| nb.dispatch_watch_event(&ev, cx));
        });
    });
    app.run_until_parked();
    assert!(*triggered.borrow());

    // Close the overlay (release lease); page must show the external text and not overwrite it.
    app.update(|cx| {
        let _ = win.update(cx, |s, _, cx| {
            s.store.update(cx, |st, cx| {
                st.send(&canon, Input::LeaseChanged { leased: false }, cx)
            });
        });
    });
    app.run_until_parked();

    let shown = app.update(|cx| {
        win.read_with(cx, |s, cx| s.page.read(cx).text().to_owned())
            .unwrap()
    });
    assert_eq!(
        shown, "updated externally\n",
        "page must agree with NoteState and show the external reload"
    );

    // Subsequent edit and save must build on the external text, not overwrite it with old text.
    app.update(|cx| {
        let _ = win.update(cx, |s, _, cx| {
            s.page.update(cx, |p, cx| {
                p.editor.type_text("!");
                cx.emit(note_page::PageEvent::Changed(p.editor.note.revision()));
            });
            s.save_now(cx);
        });
    });
    app.run_until_parked();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "!updated externally\n",
        "saving after reload must not overwrite external text with stale page content"
    );

    app.update(|cx| {
        for w in cx.windows() {
            let _ = w.update(cx, |_, window, _| window.remove_window());
        }
    });
    app.run_until_parked();
}
