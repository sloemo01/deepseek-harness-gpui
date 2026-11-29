//! Reconnecting lifecycle for one single-consumer Remote stream.
//!
//! This module ports the retry and acceptance semantics of
//! `client/remote-stream.ts` to native Rust. The physical opener is supplied by
//! the carrier; this state machine owns generation cancellation, restart
//! revision, carrier-loss retry pacing, and terminal failure conversion.
//!
//! Memory ownership deliberately matches the oracle's async-generator shape:
//! there is no supervisor task and no intermediate item queue. A physical
//! source is polled only when the logical consumer polls, so a slow consumer
//! applies backpressure instead of retaining unbounded prefetched frames. At
//! most the item currently being yielded and the source's own internal state
//! are live; dropping the stream drops both through normal RAII.

use crate::units::u001::error::RemoteFailure;
use crate::units::u001::types::CancelToken;
use async_trait::async_trait;
use futures::Stream;
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use std::fmt;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

/// Error code produced only by the local physical carrier and retried by the supervisor.
pub const REMOTE_STREAM_CARRIER_CODE: &str = "gateway/carrier-lost";

/// Whether a failure is a retryable carrier loss.
pub fn is_remote_stream_carrier_failure(error: &RemoteFailure) -> bool {
    error.code == REMOTE_STREAM_CARRIER_CODE
}

/// Construct a retryable physical carrier failure.
pub fn remote_stream_carrier_error(message: impl Into<String>) -> RemoteFailure {
    RemoteFailure::new(REMOTE_STREAM_CARRIER_CODE, message)
}

struct SharedControl {
    revision: AtomicU64,
    generation_cancel: Mutex<Option<CancelToken>>,
}

/// One item annotated with the physical generation that delivered it.
pub struct RemoteStreamItem<T> {
    /// Monotone physical generation number within this logical stream.
    pub generation: u64,
    /// Decoded item yielded by the generated Remote method.
    pub value: T,
    /// Cancellation lifetime of the generation that delivered this item.
    pub signal: CancelToken,
    accepted: Arc<AtomicBool>,
    control: Arc<SharedControl>,
    revision: u64,
}

impl<T> RemoteStreamItem<T> {
    /// Mark this generation's opening baseline or cursor as accepted. Calls for
    /// a superseded generation are inert, as in the TypeScript implementation.
    pub fn accept(&self) {
        if self.control.revision.load(Ordering::SeqCst) == self.revision {
            self.accepted.store(true, Ordering::SeqCst);
        }
    }

    /// Capture the acceptance capability before moving the wrapped value.
    pub fn acceptor(&self) -> impl Fn() + Send + Sync + 'static {
        let accepted = Arc::clone(&self.accepted);
        let control = Arc::clone(&self.control);
        let revision = self.revision;
        move || {
            if control.revision.load(Ordering::SeqCst) == revision {
                accepted.store(true, Ordering::SeqCst);
            }
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for RemoteStreamItem<T> {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("RemoteStreamItem")
            .field("generation", &self.generation)
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

/// Physical stream opener supplied by the carrier or in-process transport.
pub type RemoteStreamOpen<T> =
    Arc<dyn Fn(CancelToken) -> BoxStream<'static, Result<T, RemoteFailure>> + Send + Sync>;

/// Connection generation facade used only for retry pacing. Integration is
/// owned by `dsh-client-connection`; the Gateway must not duplicate connection
/// state or policy beyond this narrow observation point.
#[async_trait]
pub trait ConnectionGenerationFacade: Send + Sync {
    /// Whether a connected generation currently exists.
    fn connected(&self) -> bool;
    /// Wait until a connected generation exists or cancellation occurs.
    async fn wait_connected(&self, signal: CancelToken) -> Result<(), RemoteFailure>;
}

/// Domain-owned operations used by [`RemoteStream`].
pub struct RemoteStreamOptions<T> {
    /// Diagnostic owner name used in cancellation failures.
    pub name: String,
    /// Open one physical generation of the logical stream.
    pub open: RemoteStreamOpen<T>,
    /// Classify a normal generation end after or before its opening item was accepted.
    pub ended: Arc<dyn Fn(bool) -> RemoteFailure + Send + Sync>,
    /// Observe a retryable carrier loss before the supervisor waits or reopens.
    pub carrier_failed: Option<Arc<dyn Fn(RemoteFailure) + Send + Sync>>,
}

/// Clonable control surface for a running logical stream. The receiver remains
/// single-consumer while lifecycle operations stay available to owners.
#[derive(Clone)]
pub struct RemoteStreamControl {
    lifetime: CancelToken,
    control: Arc<SharedControl>,
}

impl RemoteStreamControl {
    /// Cancellation lifetime shared by the stream and sibling page requests.
    pub fn signal(&self) -> CancelToken {
        self.lifetime.clone()
    }

    /// Clonable lifecycle control retained after the receiver moves into a consumer.
    pub fn control(&self) -> RemoteStreamControl {
        RemoteStreamControl {
            lifetime: self.lifetime.clone(),
            control: Arc::clone(&self.control),
        }
    }

    /// Interrupt the current generation and immediately request a replacement.
    pub fn restart(&self) {
        if self.lifetime.is_cancelled() {
            return;
        }
        self.control.revision.fetch_add(1, Ordering::SeqCst);
        if let Ok(slot) = self.control.generation_cancel.lock() {
            if let Some(token) = slot.as_ref() {
                token.cancel("generation restarted");
            }
        }
    }

    /// Cancel the logical stream without waiting for its consumer task.
    pub fn cancel(&self) {
        self.lifetime.cancel("remote stream disposed");
        if let Ok(slot) = self.control.generation_cancel.lock() {
            if let Some(token) = slot.as_ref() {
                token.cancel("remote stream disposed");
            }
        }
    }
}

struct ReadingGeneration<T> {
    source: BoxStream<'static, Result<T, RemoteFailure>>,
    generation: u64,
    signal: CancelToken,
    accepted: Arc<AtomicBool>,
    acceptance_observed: bool,
    revision: u64,
}

struct RetryGeneration {
    wait: BoxFuture<'static, Result<(), RemoteFailure>>,
    signal: CancelToken,
    revision: u64,
}

enum Phase<T> {
    Idle,
    Reading(ReadingGeneration<T>),
    Retrying(RetryGeneration),
}

enum FailureTransition {
    Terminal(RemoteFailure),
    Retry(RetryGeneration),
}

/// Reconnecting single-consumer logical stream.
pub struct RemoteStream<T> {
    lifetime: CancelToken,
    control: Arc<SharedControl>,
    connection: Arc<dyn ConnectionGenerationFacade>,
    options: RemoteStreamOptions<T>,
    phase: Phase<T>,
    attempt: u32,
    generation: u64,
    observed_revision: u64,
    finished: bool,
}

impl<T> fmt::Debug for RemoteStream<T> {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.debug_struct("RemoteStream").finish_non_exhaustive()
    }
}

impl<T> RemoteStream<T>
where
    T: Send + 'static,
{
    /// Construct the logical stream. No physical generation opens until the
    /// consumer polls, matching the oracle's lazy async iterator exactly.
    pub fn new(
        connection: Arc<dyn ConnectionGenerationFacade>,
        options: RemoteStreamOptions<T>,
    ) -> Self {
        let lifetime = CancelToken::new();
        let control = Arc::new(SharedControl {
            revision: AtomicU64::new(0),
            generation_cancel: Mutex::new(None),
        });
        let observed_revision = control.revision.load(Ordering::SeqCst);
        Self {
            lifetime,
            control,
            connection,
            options,
            phase: Phase::Idle,
            attempt: 0,
            generation: 0,
            observed_revision,
            finished: false,
        }
    }

    /// Cancellation lifetime shared by the stream and sibling page requests.
    pub fn signal(&self) -> CancelToken {
        self.lifetime.clone()
    }

    /// Clonable lifecycle control retained after the receiver moves into a consumer.
    pub fn control(&self) -> RemoteStreamControl {
        RemoteStreamControl {
            lifetime: self.lifetime.clone(),
            control: Arc::clone(&self.control),
        }
    }

    /// Interrupt the current generation and immediately request a replacement.
    pub fn restart(&self) {
        self.control().restart()
    }

    /// Permanently stop this stream. There is no background supervisor to
    /// await; cancellation plus dropping the owned source is the quiescence
    /// boundary, so slow-consumer backpressure cannot outlive this handle.
    pub async fn dispose(self) {
        self.cancel_now();
    }

    fn cancel_now(&self) {
        self.lifetime.cancel("remote stream disposed");
        if let Ok(slot) = self.control.generation_cancel.lock() {
            if let Some(token) = slot.as_ref() {
                token.cancel("remote stream disposed");
            }
        }
    }

    fn start_generation(&mut self) {
        let current = self.control.revision.load(Ordering::SeqCst);
        if self.observed_revision != current {
            self.observed_revision = current;
            self.attempt = 0;
        }
        let revision = current;
        let signal = CancelToken::new();
        if let Ok(mut slot) = self.control.generation_cancel.lock() {
            *slot = Some(signal.clone());
        }
        self.generation += 1;
        let source = (self.options.open)(signal.clone());
        self.phase = Phase::Reading(ReadingGeneration {
            source,
            generation: self.generation,
            signal,
            accepted: Arc::new(AtomicBool::new(false)),
            acceptance_observed: false,
            revision,
        });
    }

    fn clear_generation_slot(&self) {
        if let Ok(mut slot) = self.control.generation_cancel.lock() {
            *slot = None;
        }
    }

    fn end_generation(&mut self, signal: &CancelToken) {
        signal.cancel("generation ended");
        self.clear_generation_slot();
    }

    fn finish(&mut self) {
        self.finished = true;
        self.phase = Phase::Idle;
        self.lifetime.cancel("remote stream consumer closed");
        if let Ok(slot) = self.control.generation_cancel.lock() {
            if let Some(token) = slot.as_ref() {
                token.cancel("remote stream consumer closed");
            }
        }
        self.clear_generation_slot();
    }

    fn failure_transition(
        &mut self,
        error: RemoteFailure,
        signal: CancelToken,
        revision: u64,
    ) -> FailureTransition {
        if !is_remote_stream_carrier_failure(&error) {
            return FailureTransition::Terminal(error);
        }
        if let Some(observer) = &self.options.carrier_failed {
            observer(error.clone());
        }
        self.attempt += 1;
        let attempt = self.attempt;
        let connection = Arc::clone(&self.connection);
        let wait_signal = signal.clone();
        let wait =
            Box::pin(
                async move { wait_for_retry(&*connection, error, attempt, wait_signal).await },
            );
        FailureTransition::Retry(RetryGeneration {
            wait,
            signal,
            revision,
        })
    }
}

impl<T> Drop for RemoteStream<T> {
    fn drop(&mut self) {
        self.lifetime.cancel("remote stream disposed");
        if let Ok(slot) = self.control.generation_cancel.lock() {
            if let Some(token) = slot.as_ref() {
                token.cancel("remote stream disposed");
            }
        }
    }
}

impl<T> Stream for RemoteStream<T>
where
    T: Send + 'static,
{
    type Item = Result<RemoteStreamItem<T>, RemoteFailure>;

    fn poll_next(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        if this.finished {
            return Poll::Ready(None);
        }
        loop {
            if this.lifetime.is_cancelled() {
                this.finish();
                return Poll::Ready(None);
            }
            if matches!(this.phase, Phase::Idle) {
                this.start_generation();
            }
            let phase = std::mem::replace(&mut this.phase, Phase::Idle);
            match phase {
                Phase::Idle => unreachable!("remote stream generation just started"),
                Phase::Reading(mut reading) => {
                    if reading.accepted.load(Ordering::SeqCst) && !reading.acceptance_observed {
                        reading.acceptance_observed = true;
                        this.attempt = 0;
                    }
                    match reading.source.as_mut().poll_next(context) {
                        Poll::Pending => {
                            this.phase = Phase::Reading(reading);
                            return Poll::Pending;
                        }
                        Poll::Ready(Some(Ok(value))) => {
                            if this.lifetime.is_cancelled() {
                                reading.signal.cancel("remote stream disposed");
                                this.finish();
                                return Poll::Ready(None);
                            }
                            if reading.revision != this.control.revision.load(Ordering::SeqCst) {
                                reading.signal.cancel("generation superseded");
                                this.start_generation();
                                continue;
                            }
                            let item = RemoteStreamItem {
                                generation: reading.generation,
                                value,
                                signal: reading.signal.clone(),
                                accepted: Arc::clone(&reading.accepted),
                                control: Arc::clone(&this.control),
                                revision: reading.revision,
                            };
                            this.phase = Phase::Reading(reading);
                            return Poll::Ready(Some(Ok(item)));
                        }
                        Poll::Ready(Some(Err(error))) => {
                            if this.lifetime.is_cancelled() {
                                reading.signal.cancel("remote stream disposed");
                                this.finish();
                                return Poll::Ready(None);
                            }
                            if reading.revision != this.control.revision.load(Ordering::SeqCst) {
                                reading.signal.cancel("generation superseded");
                                this.start_generation();
                                continue;
                            }
                            let signal = reading.signal.clone();
                            let revision = reading.revision;
                            match this.failure_transition(error, signal.clone(), revision) {
                                FailureTransition::Terminal(error) => {
                                    this.end_generation(&signal);
                                    this.finish();
                                    return Poll::Ready(Some(Err(error)));
                                }
                                FailureTransition::Retry(retry) => {
                                    this.phase = Phase::Retrying(retry);
                                    continue;
                                }
                            }
                        }
                        Poll::Ready(None) => {
                            if this.lifetime.is_cancelled() {
                                reading.signal.cancel("remote stream disposed");
                                this.finish();
                                return Poll::Ready(None);
                            }
                            if reading.revision != this.control.revision.load(Ordering::SeqCst) {
                                reading.signal.cancel("generation superseded");
                                this.start_generation();
                                continue;
                            }
                            let accepted = reading.accepted.load(Ordering::SeqCst);
                            let error = (this.options.ended)(accepted);
                            let signal = reading.signal.clone();
                            let revision = reading.revision;
                            match this.failure_transition(error, signal.clone(), revision) {
                                FailureTransition::Terminal(error) => {
                                    this.end_generation(&signal);
                                    this.finish();
                                    return Poll::Ready(Some(Err(error)));
                                }
                                FailureTransition::Retry(retry) => {
                                    this.phase = Phase::Retrying(retry);
                                    continue;
                                }
                            }
                        }
                    }
                }
                Phase::Retrying(mut retry) => match retry.wait.as_mut().poll(context) {
                    Poll::Pending => {
                        this.phase = Phase::Retrying(retry);
                        return Poll::Pending;
                    }
                    Poll::Ready(result) => {
                        if this.lifetime.is_cancelled() {
                            retry.signal.cancel("remote stream disposed");
                            this.finish();
                            return Poll::Ready(None);
                        }
                        if retry.revision != this.control.revision.load(Ordering::SeqCst) {
                            retry.signal.cancel("generation superseded");
                            this.start_generation();
                            continue;
                        }
                        match result {
                            Ok(()) => {
                                this.end_generation(&retry.signal);
                                this.start_generation();
                            }
                            Err(error) => {
                                this.end_generation(&retry.signal);
                                this.finish();
                                return Poll::Ready(Some(Err(error)));
                            }
                        }
                    }
                },
            }
        }
    }
}

/// Retry pacing exactly as the Connection-backed TypeScript implementation:
/// while connected, only the first carrier loss retries immediately; while
/// disconnected, wait for the next generation. Later consecutive failures are terminal.
pub async fn wait_for_retry(
    connection: &dyn ConnectionGenerationFacade,
    error: RemoteFailure,
    attempt: u32,
    signal: CancelToken,
) -> Result<(), RemoteFailure> {
    if signal.is_cancelled() {
        return Err(RemoteFailure::new(
            "gateway/cancelled",
            "Remote stream retry aborted",
        ));
    }
    if connection.connected() {
        if attempt == 1 {
            return Ok(());
        }
        return Err(error);
    }
    connection.wait_connected(signal).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::{StreamExt, stream};
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    struct Connected;

    #[async_trait]
    impl ConnectionGenerationFacade for Connected {
        fn connected(&self) -> bool {
            true
        }

        async fn wait_connected(&self, _signal: CancelToken) -> Result<(), RemoteFailure> {
            Ok(())
        }
    }

    fn counting_stream(produced: Arc<AtomicUsize>) -> RemoteStream<usize> {
        RemoteStream::new(
            Arc::new(Connected),
            RemoteStreamOptions {
                name: "test/stream".to_owned(),
                open: Arc::new(move |_| {
                    let produced = Arc::clone(&produced);
                    stream::iter(0..100)
                        .map(move |value| {
                            produced.fetch_add(1, Ordering::SeqCst);
                            Ok(value)
                        })
                        .boxed()
                }),
                ended: Arc::new(|_| RemoteFailure::new("gateway/internal", "unexpected end")),
                carrier_failed: None,
            },
        )
    }

    #[tokio::test]
    async fn physical_source_is_polled_only_when_consumer_pulls() {
        let produced = Arc::new(AtomicUsize::new(0));
        let mut stream = counting_stream(Arc::clone(&produced));
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(
            produced.load(Ordering::SeqCst),
            0,
            "construction must not prefetch physical items"
        );

        let first = stream.next().await.expect("first item").expect("first ok");
        assert_eq!(first.value, 0);
        assert_eq!(produced.load(Ordering::SeqCst), 1);
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(
            produced.load(Ordering::SeqCst),
            1,
            "a paused consumer must backpressure the physical source"
        );

        let second = stream
            .next()
            .await
            .expect("second item")
            .expect("second ok");
        assert_eq!(second.value, 1);
        assert_eq!(produced.load(Ordering::SeqCst), 2);
        stream.dispose().await;
    }

    #[tokio::test]
    async fn restart_replaces_the_physical_generation_on_the_next_pull() {
        let produced = Arc::new(AtomicUsize::new(0));
        let mut stream = counting_stream(produced);
        let first = stream.next().await.expect("first item").expect("first ok");
        assert_eq!(first.generation, 1);
        stream.restart();
        let replacement = stream
            .next()
            .await
            .expect("replacement item")
            .expect("replacement ok");
        assert_eq!(replacement.generation, 2);
        stream.dispose().await;
    }
}
