//! Failures are reported in a dialog, not in the header.
use super::Shell;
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
