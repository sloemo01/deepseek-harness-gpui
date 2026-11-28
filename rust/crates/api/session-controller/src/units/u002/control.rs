//! Live Host-wide Session projection control stream with reconnect baselines.

use crate::units::u002::wire::{
    ProjectionChange, SessionControlBaseline, SessionControlFrame, SessionId,
    SessionProjectionBaseline,
};
use dsh_prelude::futures::Stream;
use dsh_prelude::serde_json::Value;
use dsh_prelude::tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

/// One attached Session's exact projection snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionProjectionSnapshot {
    pub session_id: SessionId,
    pub as_of_seq: i64,
    pub values: BTreeMap<String, Value>,
}

/// Narrow projection-registry seam used by the control controller.
///
/// Integration point: the Session Projection Rust unit supplies snapshots in
/// registration order after validating every value. This controller only
/// republishes complete values; it never folds domain state locally.
pub trait ControlProjectionSource: Send + Sync {
    fn projection_snapshots(&self) -> Vec<SessionProjectionSnapshot>;
}

type ControlStreams = Arc<Mutex<Vec<(u64, UnboundedSender<SessionControlFrame>)>>>;

/// One open control-stream generation.
///
/// Dropping this receiver removes the controller registration immediately,
/// matching the oracle generator's `finally` unsubscribe when remote iteration
/// ends. The controller therefore does not need a later projection broadcast
/// to reclaim abandoned streams.
pub struct SessionControlStream {
    id: u64,
    receiver: UnboundedReceiver<SessionControlFrame>,
    streams: ControlStreams,
}

impl SessionControlStream {
    /// Receive the next frame.
    pub async fn recv(&mut self) -> Option<SessionControlFrame> {
        self.receiver.recv().await
    }

    /// Try to receive one already queued frame.
    pub fn try_recv(&mut self) -> Result<SessionControlFrame, mpsc::error::TryRecvError> {
        self.receiver.try_recv()
    }
}

impl Stream for SessionControlStream {
    type Item = SessionControlFrame;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.receiver.poll_recv(cx)
    }
}

impl Drop for SessionControlStream {
    fn drop(&mut self) {
        self.streams
            .lock()
            .expect("control streams poisoned")
            .retain(|(id, _)| *id != self.id);
    }
}

/// Owns the Host-wide Session control stream.
pub struct SessionControlController {
    source: Arc<dyn ControlProjectionSource>,
    streams: ControlStreams,
    next_stream: AtomicU64,
}

impl SessionControlController {
    /// Create a controller over the projection source.
    pub fn new(source: Arc<dyn ControlProjectionSource>) -> Self {
        Self {
            source,
            streams: Arc::new(Mutex::new(Vec::new())),
            next_stream: AtomicU64::new(1),
        }
    }

    /// Open one generation of Host-wide live control state. The first item is
    /// always exactly one complete baseline.
    pub fn control(&self) -> SessionControlStream {
        let (sender, receiver) = mpsc::unbounded_channel();
        let id = self.next_stream.fetch_add(1, Ordering::Relaxed);
        self.streams
            .lock()
            .expect("control streams poisoned")
            .push((id, sender.clone()));
        let _ = sender.send(SessionControlFrame::Baseline {
            value: self.baseline(),
        });
        SessionControlStream {
            id,
            receiver,
            streams: Arc::clone(&self.streams),
        }
    }

    /// Publish one projection update to every open stream. Slow-consumer
    /// backpressure is intentionally unbounded like the oracle's in-process
    /// queue; receiver drop normally unregisters immediately, with send-time
    /// retention as the terminal-failure backstop.
    pub fn broadcast_projection(
        &self,
        session_id: SessionId,
        seq: i64,
        changes: Vec<ProjectionChange>,
    ) {
        self.broadcast(SessionControlFrame::Projection {
            session_id,
            seq,
            changes,
        });
    }

    /// End every stream; new baselines can still be opened afterwards.
    pub fn close_streams(&self) {
        self.streams
            .lock()
            .expect("control streams poisoned")
            .clear();
    }

    /// Number of currently registered streams, exposed for lifecycle tests and
    /// integration diagnostics.
    pub fn stream_count(&self) -> usize {
        self.streams.lock().expect("control streams poisoned").len()
    }

    fn baseline(&self) -> SessionControlBaseline {
        let projections = self
            .source
            .projection_snapshots()
            .into_iter()
            .map(|snapshot| {
                (
                    snapshot.session_id,
                    SessionProjectionBaseline {
                        as_of_seq: snapshot.as_of_seq,
                        values: snapshot.values,
                    },
                )
            })
            .collect();
        SessionControlBaseline { projections }
    }

    fn broadcast(&self, frame: SessionControlFrame) {
        let mut streams = self.streams.lock().expect("control streams poisoned");
        streams.retain(|(_, stream)| !stream.is_closed() && stream.send(frame.clone()).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct EmptySource;

    impl ControlProjectionSource for EmptySource {
        fn projection_snapshots(&self) -> Vec<SessionProjectionSnapshot> {
            Vec::new()
        }
    }

    fn controller() -> SessionControlController {
        SessionControlController::new(Arc::new(EmptySource))
    }

    #[test]
    fn dropping_control_stream_unregisters_without_waiting_for_broadcast() {
        let controller = controller();
        let stream = controller.control();
        assert_eq!(controller.stream_count(), 1);

        drop(stream);

        assert_eq!(controller.stream_count(), 0);
    }

    #[test]
    fn dropping_one_control_stream_leaves_other_generations_registered() {
        let controller = controller();
        let first = controller.control();
        let second = controller.control();
        assert_eq!(controller.stream_count(), 2);

        drop(first);

        assert_eq!(controller.stream_count(), 1);
        drop(second);
        assert_eq!(controller.stream_count(), 0);
    }

    #[test]
    fn control_stream_still_opens_with_exactly_one_baseline() {
        let controller = controller();
        let mut stream = controller.control();

        let frame = stream.try_recv().expect("opening baseline");
        assert!(matches!(frame, SessionControlFrame::Baseline { .. }));
        assert!(stream.try_recv().is_err());
    }
}
