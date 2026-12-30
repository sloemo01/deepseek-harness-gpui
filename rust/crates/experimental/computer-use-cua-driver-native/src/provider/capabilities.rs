//! The `get_capabilities` tool: what computer use may do on this Mac now, so
//! the model learns it without trying and being refused.

use super::*;

impl ComputerUse {
    /// A permission the helper cannot report is `null`.
    pub(super) async fn capabilities(&self, session: &str) -> Value {
        let status = self.helper.once(&["permissions"]).await.unwrap_or_default();
        json!({
            "accessibility": status["accessibility"],
            "screenRecording": status["screenRecording"],
            "systemInput": self.system_input_allowed(),
            "fullControl": live::full_control(session),
            "parkWindows": crate::rollout::rollout().park,
        })
    }
}
