//! Blocking question expiry, independent of the foreground continuation wait.
//! Only the host settles a timeout. Watching never claims or extends it.
use super::*;
use crate::units::u006c::signal::AbortController;
use crate::units::u006c::types::QuestionTimeout;
use futures::StreamExt;
use tokio::time::{Duration, Instant};

pub type TimeoutStream = futures::stream::BoxStream<'static, Value>;

// The signals wake observers, but they cannot arbitrate simultaneous hold,
// expiry and completion. All three commit under one lock, before notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Running,
    Held,
    Expired,
    Closed,
}

impl Phase {
    fn observe(&mut self, now: Instant, end: Instant) -> Self {
        if *self == Self::Running && now >= end {
            *self = Self::Expired;
        }
        *self
    }

    fn hold(&mut self, now: Instant, end: Instant) -> bool {
        match self.observe(now, end) {
            Self::Running | Self::Held => {
                *self = Self::Held;
                true
            }
            Self::Expired | Self::Closed => false,
        }
    }

    fn finish(&mut self, now: Instant, end: Instant) -> Self {
        let outcome = self.observe(now, end);
        *self = Self::Closed;
        outcome
    }
}

pub(super) struct Deadline {
    owner: Arc<dyn AgentRuntime>,
    end: Instant,
    phase: Mutex<Phase>,
    held: AbortController,
    closed: AbortController,
}

impl Deadline {
    // Sample time only after acquiring the guard: a caller queued before
    // expiry cannot use a stale timestamp to revive an elapsed deadline.
    fn phase(&self) -> Phase {
        let mut phase = self.phase.lock().expect("question deadline poisoned");
        phase.observe(Instant::now(), self.end)
    }

    fn hold(&self) -> bool {
        let accepted = {
            let mut phase = self.phase.lock().expect("question deadline poisoned");
            phase.hold(Instant::now(), self.end)
        };
        if accepted {
            self.held.abort_without_reason();
        }
        accepted
    }

    fn finish(&self) -> Phase {
        let mut phase = self.phase.lock().expect("question deadline poisoned");
        phase.finish(Instant::now(), self.end)
    }

    pub(super) fn close(&self) {
        *self.phase.lock().expect("question deadline poisoned") = Phase::Closed;
        self.closed.abort_without_reason();
    }
}

/// Also release the timer and observers if a caller drops the in-flight future.
struct Registration<'a> {
    service: &'a ServiceInner,
    id: String,
    deadline: &'a Deadline,
}
impl Drop for Registration<'_> {
    fn drop(&mut self) {
        // Another caller may already have cloned the registry entry.
        self.deadline.close();
        if let Ok(mut entries) = self.service.deadlines.lock() {
            entries.remove(&self.id);
        }
    }
}

impl UserQuestionService {
    fn deadline(&self, agent: &str, id: &str) -> Result<Option<Arc<Deadline>>, String> {
        let Some(agents) = self.inner.agents.as_ref() else {
            return Err("question agent registry unavailable".into());
        };
        let live = agents
            .get(&AgentId::from(agent))
            .ok_or("question owner unavailable")?;
        self.assert_live_root(&live).map_err(|e| e.to_string())?;
        let entries = self
            .inner
            .deadlines
            .lock()
            .map_err(|_| "question deadline unavailable")?;
        Ok(entries
            .get(id)
            .filter(|deadline| {
                deadline.owner.id() == live.id() && agents.is_exact_live(&deadline.owner)
            })
            .cloned())
    }

    /// Disable expiry permanently, never the question itself. A late hold cannot revive it.
    pub fn hold_timeout(&self, agent: &str, id: &str) -> Result<bool, String> {
        let Some(deadline) = self.deadline(agent, id)? else {
            return Ok(false);
        };
        Ok(deadline.hold())
    }

    /// Reconnecting after a hold yields only the held frame. Dropping the stream
    /// releases its listeners, without affecting another observer or the deadline.
    pub fn watch_timeout(&self, agent: &str, id: &str) -> Result<TimeoutStream, String> {
        let Some(deadline) = self.deadline(agent, id)? else {
            return Ok(stream::empty().boxed());
        };
        Ok(async_stream::stream! {
            let held = deadline.held.signal();
            let closed = deadline.closed.signal();
            let phase = deadline.phase();
            if matches!(phase, Phase::Expired | Phase::Closed) { return; }
            if phase == Phase::Running {
                let remaining = deadline.end.saturating_duration_since(Instant::now()).as_millis() as u64;
                yield serde_json::json!({"remainingMs":remaining});
                tokio::select! { _ = closed.wait() => return, _ = held.wait() => {} }
            }
            if deadline.phase() == Phase::Held { yield serde_json::json!({"held":true}); }
        }.boxed())
    }

    /// Ask a blocking question with a caller-specified host timeout, not a timed
    /// continuation. Never generate a selected answer on expiry or cancellation.
    pub async fn ask_with_timeout(
        &self,
        request: AskUserQuestionRequest,
        timeout_ms: f64,
    ) -> Result<AskUserQuestionAnswer, UserQuestionServiceError> {
        self.dispatch_with_timeout(request, timeout_ms, |request| self.ask(request))
            .await?
    }

    /// Wrap another host waterfall in the same validation and deadline lifetime.
    /// The caller forwards the generated handle, not its own timeout duration.
    pub async fn dispatch_with_timeout<T, F: Future<Output = T>>(
        &self,
        mut request: AskUserQuestionRequest,
        timeout_ms: f64,
        dispatch: impl FnOnce(AskUserQuestionRequest) -> F,
    ) -> Result<T, UserQuestionServiceError> {
        self.validate_ask(&request)?;
        if request.wait.is_some()
            || timeout_ms.fract() != 0.0
            || !(1.0..=MAX_PLATFORM_TIMER_MS).contains(&timeout_ms)
        {
            return Err(UserQuestionError::new(
                "timeout must fit a positive platform timer",
                "BAD_TIMEOUT",
            )
            .into());
        }
        let owner = request
            .agent
            .clone()
            .ok_or_else(|| UserQuestionError::new("missing question owner", "CALLER_NOT_LIVE"))?;
        let deadline = Arc::new(Deadline {
            owner,
            end: Instant::now() + Duration::from_millis(timeout_ms as u64),
            phase: Mutex::new(Phase::Running),
            held: AbortController::new(),
            closed: AbortController::new(),
        });
        let id = uuid::Uuid::new_v4().to_string();
        self.inner
            .deadlines
            .lock()
            .map_err(|_| aborted_question(None))?
            .insert(id.clone(), deadline.clone());
        let _registration = Registration {
            service: &self.inner,
            id: id.clone(),
            deadline: &deadline,
        };
        let parent = request.signal.take();
        let closed = deadline.closed.signal();
        request.signal = Some(closed.clone());
        request.timeout = Some(QuestionTimeout { id });
        let cancelled = async {
            match &parent {
                Some(signal) => signal.wait().await,
                None => futures::future::pending::<()>().await,
            }
        };
        let expires = async {
            tokio::time::sleep_until(deadline.end).await;
            if deadline.phase() != Phase::Expired {
                futures::future::pending::<()>().await;
            }
        };
        let result = tokio::select! {
            biased;
            _ = closed.wait() => return Err(aborted_question(None).into()),
            _ = cancelled => return Err(aborted_question(None).into()),
            _ = expires => None,
            result = dispatch(request) => Some(result),
        };
        // A reply can become ready before the timer future gets polled. Check
        // the clock again and close admission to further holds in one step.
        let outcome = deadline.finish();
        if outcome == Phase::Closed || parent.as_ref().is_some_and(AbortSignal::aborted) {
            return Err(aborted_question(None).into());
        }
        if let Some(result) = result
            && outcome != Phase::Expired
        {
            return Ok(result);
        }
        let expired = UserQuestionError::new(
            "user question timed out before the user answered",
            "ASK_TIMED_OUT",
        );
        deadline.closed.abort(expired.facts());
        Err(expired.into())
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Phase};

    #[test]
    fn deadline_hold_and_settlement_have_one_winner() {
        let before = Instant::now();
        let end = before + Duration::from_secs(1);
        let after = end + Duration::from_secs(1);

        // Timer wins: even a hold that began before expiry cannot revive it.
        let mut expired = Phase::Running;
        assert_eq!(expired.observe(end, end), Phase::Expired);
        assert!(!expired.hold(before, end));
        assert_eq!(expired.finish(after, end), Phase::Expired);
        assert!(!expired.hold(after, end));

        // The timer callback need not have run for either boundary check.
        let mut late_hold = Phase::Running;
        assert!(!late_hold.hold(end, end));
        let mut late_answer = Phase::Running;
        assert_eq!(late_answer.finish(end, end), Phase::Expired);

        // A hold committed in time stays idempotent past the original end,
        // but never through completion, even through a retained handle.
        let mut held = Phase::Running;
        assert!(held.hold(before, end));
        assert!(held.hold(after, end));
        assert_eq!(held.finish(after, end), Phase::Held);
        assert!(!held.hold(after, end));
        let mut answered = Phase::Running;
        assert_eq!(answered.finish(before, end), Phase::Running);
        assert!(!answered.hold(before, end));
    }
}
