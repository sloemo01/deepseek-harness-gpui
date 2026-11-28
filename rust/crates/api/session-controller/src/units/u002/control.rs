//! Live Host-wide Session projection control stream with reconnect baselines.

use crate::units::u002::wire::{
    ProjectionChange, SessionControlBaseline, SessionControlFrame, SessionId,
    SessionProjectionBaseline,
};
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

struct RegisteredStream {
    id: u64,
    sender: UnboundedSender<SessionControlFrame>,
}

type StreamRegistrations = Arc<Mutex<Vec<RegisteredStream>>>;

struct StreamRegistration {
    id: u64,
    streams: StreamRegistrations,
}

impl Drop for StreamRegistration {
    fn drop(&mut self) {
        self.streams
            .lock()
            .expect("control streams poisoned")
            .retain(|stream| stream.id != self.id);
    }
}

/// One live control-stream receiver. Dropping it unregisters the matching
/// sender immediately rather than waiting for an unrelated broadcast.
pub struct SessionControlStream {
    receiver: UnboundedReceiver<SessionControlFrame>,
    registration: Option<StreamRegistration>,
}

impl SessionControlStream {
    /// Receive the next control frame.
    pub async fn recv(&mut self) -> Option<SessionControlFrame> {
        self.receiver.recv().await
    }

    /// Try to receive an already queued control frame.
    pub fn try_recv(&mut self) -> Result<SessionControlFrame, mpsc::error::TryRecvError> {
        self.receiver.try_recv()
    }

    /// Close this receiver and release its sender registration now.
    pub fn close(&mut self) {
        self.receiver.close();
        drop(self.registration.take());
    }
}

impl futures::Stream for SessionControlStream {
    type Item = SessionControlFrame;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.receiver).poll_recv(cx)
    }
}

/// Owns the Host-wide Session control stream.
pub struct SessionControlController {
    source: Arc<dyn ControlProjectionSource>,
    streams: StreamRegistrations,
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
        let id = self.next_stream.fetch_add(1, Ordering::SeqCst);
        self.streams
            .lock()
            .expect("control streams poisoned")
            .push(RegisteredStream {
                id,
                sender: sender.clone(),
            });
        let _ = sender.send(SessionControlFrame::Baseline {
            value: self.baseline(),
        });
        SessionControlStream {
            receiver,
            registration: Some(StreamRegistration {
                id,
                streams: self.streams.clone(),
            }),
        }
    }

    /// Publish one projection update to every open stream. Slow-consumer
    /// backpressure is intentionally unbounded like the oracle's in-process
    /// queue; terminal stream failure removes that stream on the next send.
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
        streams.retain(|stream| stream.sender.send(frame.clone()).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct EmptyProjections;

    impl ControlProjectionSource for EmptyProjections {
        fn projection_snapshots(&self) -> Vec<SessionProjectionSnapshot> {
            Vec::new()
        }
    }

    fn controller() -> SessionControlController {
        SessionControlController::new(Arc::new(EmptyProjections))
    }

    #[test]
    fn dropping_control_stream_unregisters_without_waiting_for_broadcast() {
        let controller = controller();
        {
            let mut stream = controller.control();
            assert!(matches!(
                stream.try_recv(),
                Ok(SessionControlFrame::Baseline { .. })
            ));
            assert_eq!(controller.stream_count(), 1);
        }
        assert_eq!(controller.stream_count(), 0);
    }

    #[test]
    fn close_streams_still_closes_live_receivers() {
        let controller = controller();
        let mut stream = controller.control();
        assert_eq!(controller.stream_count(), 1);
        controller.close_streams();
        assert_eq!(controller.stream_count(), 0);
        assert!(matches!(
            stream.try_recv(),
            Ok(SessionControlFrame::Baseline { .. })
        ));
        assert!(matches!(
            stream.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
    }
}
