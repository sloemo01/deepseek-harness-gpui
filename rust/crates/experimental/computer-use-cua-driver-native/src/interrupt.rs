//! Ending a call early: the person pressed Stop, or sent a message while a
//! batch runs.
//!
//! The call is not dropped at once: the helper is told to end the work, lets
//! go of what is held and answers which steps ran, and the result says so.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use dsh_core_agent::Agent;
use dsh_core_tools::units::u022b::HarnessError;
use dsh_prelude::serde_json::Value;
use dsh_prelude::tokio;
use tokio::sync::watch;

/// The person stopped a call that may already have sent input. The message
/// says how far it got.
pub const STOPPED: &str = "COMPUTER_USE_STOPPED";

/// What the helper answers for a single call it ended partway.
const CANCELLED: &str = "cancelled";

/// How long a stopped call may take to say how far it got. The agent loop
/// abandons a tool that has not ended 5 s after Stop.
const LAST_WORD: Duration = Duration::from_millis(1500);

/// How often a running batch looks for a new message of the person.
const LOOK: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Asked {
    #[default]
    Nothing,
    /// Finish the step in progress and start no other.
    AfterStep,
    Now,
}

struct Inner {
    asked: watch::Sender<Asked>,
    /// Something was sent that may have acted.
    acted: AtomicBool,
}

/// One call's request to end early. Clones share it.
#[derive(Clone)]
pub(crate) struct Interrupt(Arc<Inner>);

impl Default for Interrupt {
    fn default() -> Self {
        Self(Arc::new(Inner {
            asked: watch::Sender::new(Asked::Nothing),
            acted: AtomicBool::new(false),
        }))
    }
}

tokio::task_local! {
    static CALL: Interrupt;
}

impl Interrupt {
    /// The interrupt of the running call, or one that nobody raises.
    pub(crate) fn current() -> Self {
        CALL.try_with(Clone::clone).unwrap_or_default()
    }

    pub(crate) fn scope<F: Future>(&self, call: F) -> impl Future<Output = F::Output> {
        CALL.scope(self.clone(), call)
    }

    pub(crate) fn raise(&self, asked: Asked) {
        self.0.asked.send_if_modified(|now| {
            let more = asked > *now;
            if more {
                *now = asked;
            }
            more
        });
    }

    pub(crate) fn asked(&self) -> Asked {
        *self.0.asked.borrow()
    }

    pub(crate) fn acting(&self) {
        self.0.acted.store(true, Ordering::Relaxed);
    }

    /// Resolves when more than `known` is asked.
    pub(crate) async fn more_than(&self, known: Asked) -> Asked {
        let mut asked = self.0.asked.subscribe();
        let now = asked.wait_for(|asked| *asked > known).await.map(|asked| *asked);
        // `self` keeps the channel open.
        now.unwrap_or(known)
    }

    /// Run a call until it ends or `stop` resolves. A call that sent nothing
    /// ends with `reason`, as any cancelled tool does; one that did says how
    /// far it got.
    pub(crate) async fn until<R: Future<Output = Result<Value, HarnessError>>>(
        &self,
        stop: impl Future<Output = ()>,
        reason: impl FnOnce() -> HarnessError,
        call: R,
    ) -> Result<Value, HarnessError> {
        let call = self.scope(call);
        tokio::pin!(call);
        tokio::select! {
            result = &mut call => return result,
            () = stop => {}
        }
        if !self.0.acted.load(Ordering::Relaxed) {
            return Err(reason());
        }
        self.raise(Asked::Now);
        let said = match tokio::time::timeout(LAST_WORD, call).await {
            Ok(Ok(answer)) => format!(
                "The person pressed Stop after the action had run. {}",
                answer["content"][0]["text"].as_str().unwrap_or_default()
            ),
            Ok(Err(error)) if error.message == CANCELLED => {
                "The person pressed Stop while the action ran, and it was ended partway. Part of it may have reached the application: read the window before repeating it.".to_owned()
            }
            Ok(Err(error)) => format!("The person pressed Stop. {}", error.message),
            Err(_) => "The person pressed Stop, and the action was cancelled. How far it got is not known: read the window before repeating it.".to_owned(),
        };
        Err(HarnessError::abort(said.trim_end(), STOPPED))
    }
}

/// Whether the call in progress must end now.
pub(crate) fn now() -> bool {
    Interrupt::current().asked() == Asked::Now
}

/// Whether the call in progress may start no other step.
pub(crate) fn asked() -> bool {
    Interrupt::current().asked() != Asked::Nothing
}

/// Note that the call is about to send something that may act.
pub(crate) fn acting() {
    Interrupt::current().acting();
}

/// Wait, or less when the call must end now.
pub(crate) async fn sleep(wait: Duration) {
    let interrupt = Interrupt::current();
    tokio::select! {
        () = tokio::time::sleep(wait) => {}
        _ = interrupt.more_than(Asked::AfterStep) => {}
    }
}

/// Whether the person sent a message that the model reads before its next
/// request. A message queued for the next turn does not count: it does not
/// change this one.
pub(crate) fn message_waits(agent: &Agent) -> bool {
    agent
        .inbox_state()
        .next_step
        .iter()
        .any(|message| message.as_value()["source"]["kind"] == "user")
}

/// End `call` after the step in progress once the person sent a message. The
/// message itself stays where it is: the agent loop delivers it with the
/// result.
pub(crate) async fn until_message<T>(agent: &Agent, call: impl Future<Output = T>) -> T {
    let interrupt = Interrupt::current();
    let watch = async {
        while !message_waits(agent) {
            tokio::time::sleep(LOOK).await;
        }
        interrupt.raise(Asked::AfterStep);
        std::future::pending::<()>().await;
    };
    tokio::select! {
        // First, so that a message sent before the batch stops its first step.
        biased;
        () = watch => unreachable!("the watch never ends"),
        result = call => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    fn reason() -> HarnessError {
        HarnessError::abort("tool call aborted", "TOOL_ABORTED")
    }

    #[tokio::test]
    async fn a_stop_drops_a_call_that_sent_nothing_and_hears_out_one_that_did() {
        let waiting = Interrupt::default();
        let error = waiting
            .until(async {}, reason, std::future::pending())
            .await
            .unwrap_err();
        assert_eq!(error.code.as_deref(), Some("TOOL_ABORTED"));

        let batch = Interrupt::default();
        let error = batch
            .until(tokio::task::yield_now(), reason, async {
                acting();
                Interrupt::current().more_than(Asked::Nothing).await;
                assert!(now());
                Err(HarnessError::harness("2 of 5 steps ran.", "X"))
            })
            .await
            .unwrap_err();
        assert_eq!(error.code.as_deref(), Some(STOPPED));
        assert_eq!(error.message, "The person pressed Stop. 2 of 5 steps ran.");
    }

    #[tokio::test]
    async fn a_stopped_call_that_says_nothing_ends_soon_and_claims_nothing() {
        let started = std::time::Instant::now();
        let error = Interrupt::default()
            .until(tokio::task::yield_now(), reason, async {
                acting();
                std::future::pending().await
            })
            .await
            .unwrap_err();
        assert!(error.message.contains("not known"), "{}", error.message);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn an_action_that_ended_first_is_said_to_have_run() {
        let error = Interrupt::default()
            .until(tokio::task::yield_now(), reason, async {
                acting();
                Interrupt::current().more_than(Asked::Nothing).await;
                Ok(json!({ "content": [{ "type": "text", "text": "Confirmed." }] }))
            })
            .await
            .unwrap_err();
        assert!(error.message.contains("after the action had run. Confirmed."));
    }
}
