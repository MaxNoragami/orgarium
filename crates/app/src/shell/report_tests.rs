//! Failures are reported in a dialog, not in the header.
use super::Shell;
use super::tests::{app, follow, notes, open, real};
use gpui::VisualTestContext;

/// The message of the dialog the window shows, if any, answered with OK so the next one can come.
pub(super) fn alerted(cx: &mut VisualTestContext) -> Option<String> {
    cx.run_until_parked();
    let message = cx.pending_prompt().map(|(message, _)| message);
    if message.is_some() {
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
    }
    message
}

/// Whether the note's last save failed, as the store says.
pub(super) fn save_failed(s: &Shell, cx: &gpui::App) -> bool {
    let phase = s.store.read(cx).state(&s.path).map(|st| &st.phase);
    matches!(phase, Some(runtime::Phase::Error(_)))
}

#[test]
fn a_link_with_no_note_is_reported_once_in_a_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _) = notes(&real(&dir), "See [[id:nowhere][gone]].\n", "B\n");
    let mut app = app();
    let (shell, cx) = open(&mut app, a);
    follow(&shell, cx, "gone");
    let message = alerted(cx).expect("a dialog says why");
    assert!(message.contains("nowhere"), "{message}");
    assert_eq!(alerted(cx), None, "and only one");
}
