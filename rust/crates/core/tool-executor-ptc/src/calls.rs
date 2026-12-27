//! Cancellation and settlement of complete `run_code` calls, including their
//! nested tools (`packages/core/tool-executor-ptc/src/ptc-calls.ts`).
//!
//! A call that started under one standing sandbox mode is aborted when its
//! Session appends a `sandbox/mode` event naming a different mode. A host reset
//! aborts every call of one Session, releases the retained program environment,
//! and blocks new calls until that cleanup settled.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use dsh_core_agent::Agent;
use dsh_core_tools::units::u022b::{HarnessError, TOOL_ABORTED, ToolSignal};
use dsh_ptc_runtime_ptc_runtime::units::u107b::{PtcStateOwner, SandboxMode};
use tokio::sync::watch;

use crate::run_code::code_run_failed;

/// Session event kind that changes the standing sandbox mode.
pub const SANDBOX_MODE_EVENT: &str = "sandbox/mode";

/// Abort reason of a call whose standing sandbox mode changed while it ran.
pub const SANDBOX_MODE_CHANGED: &str = "sandbox mode changed";

/// Failure of a host reset (`CODE_RESET_FAILED`).
pub fn code_reset_failed(message: impl Into<String>) -> HarnessError {
    HarnessError::named("CodeResetFailedError", message, "CODE_RESET_FAILED")
}

/// Completion flag awaited by calls and resets that wait on a predecessor.
#[derive(Clone)]
struct Done(watch::Sender<bool>);

impl Done {
    fn new() -> Self {
        Self(watch::channel(false).0)
    }

    fn finish(&self) {
        self.0.send_replace(true);
    }

    async fn wait(&self) {
        let mut done = self.0.subscribe();
        let _ = done.wait_for(|done| *done).await;
    }
}

/// Runs its action when dropped.
struct Finish<F: FnOnce()>(Option<F>);

impl<F: FnOnce()> Drop for Finish<F> {
    fn drop(&mut self) {
        if let Some(finish) = self.0.take() {
            finish();
        }
    }
}

struct Call {
    mode: Option<SandboxMode>,
    /// Aborts only this call; the caller's signal is followed separately.
    signal: ToolSignal,
    done: Done,
}

struct Reset {
    done: watch::Sender<Option<Result<(), String>>>,
}

#[derive(Default)]
struct State {
    calls: HashMap<String, Vec<Arc<Call>>>,
    resets: HashMap<String, Arc<Reset>>,
    owners: HashMap<String, PtcStateOwner>,
    /// Sessions whose retained environment is already released on agent disposal.
    disposal_release: std::collections::HashSet<String>,
}

/// Serializes recovery with complete calls, including their nested-tool cleanup.
#[derive(Default)]
pub struct PtcCalls {
    state: Mutex<State>,
    disposed: AtomicBool,
}

impl PtcCalls {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("ptc calls poisoned")
    }

    /// Whether no call is running or waiting for cleanup.
    pub fn is_idle(&self) -> bool {
        let state = self.state();
        state.calls.is_empty() && state.resets.is_empty()
    }

    /// The retained-environment owner of `session_id`; one identity per Session.
    pub fn state_owner(&self, session_id: &str) -> PtcStateOwner {
        self.state()
            .owners
            .entry(session_id.to_owned())
            .or_insert_with(PtcStateOwner::anonymous)
            .clone()
    }

    /// Whether the caller must register release of `session_id`'s retained
    /// environment on agent disposal; true once per Session until [`Self::forget_owner`].
    pub fn claim_disposal_release(&self, session_id: &str) -> bool {
        self.state().disposal_release.insert(session_id.to_owned())
    }

    /// Drop the retained-environment identity of `session_id` after its release.
    pub fn forget_owner(&self, session_id: &str) {
        let mut state = self.state();
        state.owners.remove(session_id);
        state.disposal_release.remove(session_id);
    }

    /// Abort every call of `session_id` that started under a mode other than `mode`.
    pub fn sandbox_mode_changed(&self, session_id: &str, mode: &str) {
        let state = self.state();
        for call in state.calls.get(session_id).into_iter().flatten() {
            if call.mode.is_some_and(|started| started.as_str() != mode) {
                call.signal
                    .abort(HarnessError::abort(SANDBOX_MODE_CHANGED, TOOL_ABORTED));
            }
        }
    }

    /// Abort all calls and wait for them and for pending resets; later calls are refused.
    pub async fn dispose(&self) {
        self.disposed.store(true, Ordering::SeqCst);
        let (calls, resets) = {
            let state = self.state();
            (
                state.calls.values().flatten().cloned().collect::<Vec<_>>(),
                state.resets.values().cloned().collect::<Vec<_>>(),
            )
        };
        for call in &calls {
            call.signal
                .abort(HarnessError::abort("PTC tool executor disposed", TOOL_ABORTED));
        }
        for call in &calls {
            call.done.wait().await;
        }
        for reset in resets {
            let _ = wait_reset(&reset).await;
        }
    }

    /// Await canceled predecessors before resolving authority and admitting a call.
    ///
    /// `agent` supplies the Session whose `sandbox/mode` events abort the call.
    /// `mode` reads the standing mode after preceding cleanup. `run` receives a
    /// signal that follows `signal` and every abort source above.
    pub async fn run<T, F, Fut>(
        self: &Arc<Self>,
        agent: &Arc<Agent>,
        signal: ToolSignal,
        mode: impl FnOnce() -> Result<Option<SandboxMode>, HarnessError>,
        run: F,
    ) -> Result<T, HarnessError>
    where
        F: FnOnce(ToolSignal) -> Fut,
        Fut: Future<Output = Result<T, HarnessError>>,
    {
        let session_id = agent.session().id().to_string();
        loop {
            let reset = self.state().resets.get(&session_id).cloned();
            if let Some(reset) = reset {
                if let Err(message) = wait_reset(&reset).await {
                    return Err(code_run_failed(format!(
                        "Program environment unavailable: {message}. Ask the host to reset it before running more code."
                    )));
                }
                continue;
            }
            let pending: Vec<Arc<Call>> = self
                .state()
                .calls
                .get(&session_id)
                .into_iter()
                .flatten()
                .filter(|call| call.signal.aborted())
                .cloned()
                .collect();
            if pending.is_empty() {
                break;
            }
            for call in pending {
                call.done.wait().await;
            }
        }
        if signal.aborted() {
            return Err(signal
                .reason()
                .unwrap_or_else(|| HarnessError::abort("tool call aborted", TOOL_ABORTED)));
        }
        if self.disposed.load(Ordering::SeqCst) {
            return Err(HarnessError::named(
                "CodeRunFailedError",
                "PTC tool executor disposed",
                "CODE_RUN_UNAVAILABLE",
            ));
        }
        let call = Arc::new(Call {
            mode: mode()?,
            signal: ToolSignal::new(),
            done: Done::new(),
        });
        self.state()
            .calls
            .entry(session_id.clone())
            .or_default()
            .push(call.clone());
        let combined = ToolSignal::new();
        let follow = follow_signals(&combined, [signal, call.signal.clone()]);
        let observer = call.mode.map(|_| {
            let calls = Arc::downgrade(self);
            let id = session_id.clone();
            agent.session().observe(Arc::new(move |event| {
                if event.kind != SANDBOX_MODE_EVENT {
                    return;
                }
                if let (Some(calls), Some(mode)) =
                    (calls.upgrade(), event.data.get("mode").and_then(|mode| mode.as_str()))
                {
                    calls.sandbox_mode_changed(&id, mode);
                }
            }))
        });
        let mut follow = Some(follow);
        // Also when Stop drops this call before it returns: the next call of
        // the Session waits for `done`.
        let _finish = Finish(Some(|| {
            if let Some(observer) = observer {
                agent.session().unobserve(observer);
            }
            if let Some(follow) = follow.take() {
                follow.abort();
            }
            let mut state = self.state();
            if let Some(calls) = state.calls.get_mut(&session_id) {
                calls.retain(|candidate| !Arc::ptr_eq(candidate, &call));
                if calls.is_empty() {
                    state.calls.remove(&session_id);
                }
            }
            drop(state);
            call.done.finish();
        }));
        run(combined).await
    }

    /// Cancel calls and release their environment independently of program cooperation.
    ///
    /// A failed release blocks new calls until a later reset succeeds. `notify`
    /// queues the state-loss notice after cleanup and before admitting new calls.
    /// Concurrent resets of one Session share one outcome.
    ///
    /// # Errors
    /// Fails when the executor is disposed or when release or `notify` fails.
    pub async fn reset<R, N>(
        self: &Arc<Self>,
        session_id: &str,
        release: R,
        notify: N,
    ) -> Result<(), String>
    where
        R: Future<Output = Result<(), String>> + Send + 'static,
        N: FnOnce() -> Result<(), String> + Send + 'static,
    {
        if self.disposed.load(Ordering::SeqCst) {
            return Err("PTC tool executor disposed".into());
        }
        let (reset, calls) = {
            let mut state = self.state();
            if let Some(previous) = state.resets.get(session_id)
                && previous.done.borrow().is_none()
            {
                let previous = previous.clone();
                drop(state);
                return wait_reset(&previous).await;
            }
            let reset = Arc::new(Reset { done: watch::channel(None).0 });
            state.resets.insert(session_id.to_owned(), reset.clone());
            let calls: Vec<Arc<Call>> = state.calls.get(session_id).cloned().unwrap_or_default();
            (reset, calls)
        };
        for call in &calls {
            call.signal
                .abort(HarnessError::abort("PTC environment reset", TOOL_ABORTED));
        }
        let released = tokio::spawn(release);
        for call in &calls {
            call.done.wait().await;
        }
        let outcome = match released.await {
            Ok(Ok(())) => notify(),
            Ok(Err(message)) => Err(message),
            Err(error) => Err(error.to_string()),
        };
        if outcome.is_ok() {
            self.state().resets.remove(session_id);
        }
        reset.done.send_replace(Some(outcome.clone()));
        outcome
    }
}

async fn wait_reset(reset: &Reset) -> Result<(), String> {
    let mut done = reset.done.subscribe();
    match done.wait_for(|outcome| outcome.is_some()).await {
        Ok(outcome) => outcome.clone().expect("outcome checked"),
        Err(_) => Err("PTC reset abandoned".into()),
    }
}

/// Abort `target` with the first abort reason among `sources`.
fn follow_signals<const N: usize>(
    target: &ToolSignal,
    sources: [ToolSignal; N],
) -> tokio::task::AbortHandle {
    let target = target.clone();
    let task = tokio::spawn(async move {
        let waits = sources.iter().map(|source| Box::pin(source.wait()));
        futures_first(waits).await;
        let reason = sources
            .iter()
            .find(|source| source.aborted())
            .and_then(|source| source.reason())
            .unwrap_or_else(|| HarnessError::abort("tool call aborted", TOOL_ABORTED));
        target.abort(reason);
    });
    task.abort_handle()
}

async fn futures_first<F: Future<Output = ()> + Unpin>(waits: impl Iterator<Item = F>) {
    let mut pending: Vec<F> = waits.collect();
    std::future::poll_fn(move |context| {
        for wait in pending.iter_mut() {
            if std::pin::Pin::new(wait).poll(context).is_ready() {
                return std::task::Poll::Ready(());
            }
        }
        std::task::Poll::Pending
    })
    .await;
}

#[cfg(test)]
mod tests {
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;

    use super::*;

    fn agent() -> Arc<Agent> {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("calls-session"),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: None,
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        Agent::compose(LiveSession::new(header, vec![]).expect("session"), AgentOptions::default())
            .expect("agent")
    }

    async fn admitted(calls: &Arc<PtcCalls>, agent: &Arc<Agent>) -> Result<u8, HarnessError> {
        calls.run(agent, ToolSignal::new(), || Ok(None), |_| async { Ok(1) }).await
    }

    #[tokio::test]
    async fn a_dropped_call_does_not_hold_up_the_next_one() {
        let calls = PtcCalls::new();
        let agent = agent();
        let stopped = tokio::time::timeout(
            std::time::Duration::from_millis(20),
            calls.run::<u8, _, _>(
                &agent,
                ToolSignal::new(),
                || Ok(Some(SandboxMode::DangerFullAccess)),
                |_| std::future::pending(),
            ),
        )
        .await;
        assert!(stopped.is_err(), "the call is dropped while it runs");
        assert!(calls.is_idle());
        calls.sandbox_mode_changed("calls-session", "read-only");
        let next = tokio::time::timeout(std::time::Duration::from_secs(5), admitted(&calls, &agent)).await;
        assert_eq!(next.expect("the next call starts").unwrap(), 1);
    }

    #[tokio::test]
    async fn a_failed_release_blocks_new_calls_until_a_reset_succeeds() {
        let calls = PtcCalls::new();
        let agent = agent();
        let failed = calls
            .reset("calls-session", async { Err("kill refused".to_owned()) }, || Ok(()))
            .await;
        assert_eq!(failed.unwrap_err(), "kill refused");
        let blocked = admitted(&calls, &agent).await.unwrap_err();
        assert_eq!(blocked.code.as_deref(), Some("CODE_RUN_FAILED"));
        assert_eq!(
            blocked.message,
            "Program environment unavailable: kill refused. Ask the host to reset it before running more code."
        );
        calls.reset("calls-session", async { Ok(()) }, || Ok(())).await.expect("retry succeeds");
        assert_eq!(admitted(&calls, &agent).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn a_failed_notice_is_a_reset_failure_and_sessions_reset_independently() {
        let calls = PtcCalls::new();
        let outcome = calls.reset("calls-session", async { Ok(()) }, || Err("inbox closed".into())).await;
        assert_eq!(outcome.unwrap_err(), "inbox closed");
        // Another Session is unaffected by this Session's blocked admission.
        let other = calls.reset("other-session", async { Ok(()) }, || Ok(())).await;
        assert!(other.is_ok());
    }

    #[tokio::test]
    async fn disposal_refuses_new_calls_and_resets() {
        let calls = PtcCalls::new();
        calls.dispose().await;
        let error = admitted(&calls, &agent()).await.unwrap_err();
        assert_eq!(error.code.as_deref(), Some("CODE_RUN_UNAVAILABLE"));
        assert_eq!(
            calls.reset("calls-session", async { Ok(()) }, || Ok(())).await.unwrap_err(),
            "PTC tool executor disposed"
        );
    }
}
