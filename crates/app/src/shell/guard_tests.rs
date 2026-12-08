//! An open picker or menu holds back a reload from disk until it closes, and the reload still comes.
use super::Shell;
use super::tests::{app, open, real};
use gpui::{Entity, VisualTestContext};
use runtime::{CanonicalPath, Input, StoreEvent, WatchEvent};
use std::cell::RefCell;
use std::rc::Rc;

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

/// Lease `target` the first time the store reloads it, before any window hears of the reload; true once it has.
fn lease_on_first_reload(
    app: &gpui::TestAppContext,
    target: runtime::CanonicalPath,
) -> (gpui::Subscription, Rc<RefCell<bool>>) {
    let triggered = Rc::new(RefCell::new(false));
    let trig = Rc::clone(&triggered);
    let sub = app.update(|cx| {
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
    (sub, triggered)
}

#[test]
fn reload_not_dropped_when_overlay_opens_before_store_event_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let path = real(&dir).join("note.org");
    std::fs::write(&path, "original\n").unwrap();
    let canon = CanonicalPath::resolve(&path).unwrap();

    let app = app();
    let (_sub, triggered) = lease_on_first_reload(&app, canon.clone());

    app.update(|cx| crate::open_or_focus(canon.clone(), cx));
    app.run_until_parked();
    let win = app.update(|cx| super::tests::note_windows(cx).into_iter().next().unwrap());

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

    super::tests::close_windows(&app);
}
