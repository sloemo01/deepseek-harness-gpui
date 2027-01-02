//! Keys and pointer moves for a window that draws its own controls.

use cua_driver_core::protocol::ToolResult;

use crate::apps;
use crate::window_change_detector::WindowChangeDetector;

/// Run `input` in `wid` of `pid` in the background, and leave the person's
/// keyboard and window as they were. `done` is what to say when it was sent.
pub(super) async fn act(
    pid: i32,
    wid: u32,
    input: impl FnOnce() -> anyhow::Result<String> + Send + 'static,
) -> ToolResult {
    let prior_front = apps::frontmost_pid();
    let undo = crate::focus_arbiter::UndoWatch::arm();
    let snapshot = WindowChangeDetector::snapshot_allowing_activation(prior_front, pid);
    let (_key_focus, prior_key) = tokio::task::spawn_blocking(move || {
        let held = crate::key_focus_guard::protect(pid);
        let key = prior_front
            .filter(|front| *front != pid)
            .and_then(crate::input::skylight::key_window_of_pid);
        (held, key)
    })
    .await
    .unwrap_or((None, None));
    let result = tokio::task::spawn_blocking(input).await;
    super::click::restore_user_focus_after_background_pixel(
        undo, pid, prior_front, prior_key, Some(wid), true,
    )
    .await;
    let changes = super::finish_window_observation(snapshot).await;
    match result {
        Ok(Ok(done)) => {
            let mut structured = serde_json::json!({
                "path": "cgevent", "verified": false, "effect": "unverifiable",
            });
            changes.add_window_identity(&mut structured);
            ToolResult::text(format!(
                "{done} This window draws its own controls, so the result shows only in its picture.{}",
                changes.result_suffix()
            ))
            .with_structured(structured)
        }
        Ok(Err(error)) => crate::security_prompt::tool_result(&error)
            .unwrap_or_else(|| ToolResult::error(format!("{error:#}"))),
        Err(error) => ToolResult::error(format!("background input task failed: {error}")),
    }
}
