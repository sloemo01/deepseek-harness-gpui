// SPDX-License-Identifier: MIT

//! The tool of the batch step that runs now, for a host that shows it while
//! the batch goes on. Outside a [`scope`] nothing is kept.

use std::future::Future;
use std::sync::{Arc, Mutex};

/// The running step's tool; empty before the first step.
#[derive(Clone, Default)]
pub struct Running(Arc<Mutex<Option<&'static str>>>);

impl Running {
    pub fn tool(&self) -> Option<&'static str> {
        *self.0.lock().unwrap()
    }
}

tokio::task_local! {
    static CALL: Running;
}

/// Run `future`, whose batch notes its steps in `running`.
pub async fn scope<F: Future>(running: Running, future: F) -> F::Output {
    CALL.scope(running, future).await
}

/// A step that runs `tool` begins.
pub(crate) fn begin(tool: &'static str) {
    _ = CALL.try_with(|running| *running.0.lock().unwrap() = Some(tool));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_running_step_is_seen_from_outside_the_batch() {
        begin("click");
        let running = Running::default();
        assert_eq!(running.tool(), None);
        scope(running.clone(), async {
            begin("hotkey");
            begin("type_text");
        })
        .await;
        assert_eq!(running.tool(), Some("type_text"));
    }
}
