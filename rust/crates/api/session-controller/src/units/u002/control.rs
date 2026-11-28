//! Live Host-wide Session projection control stream with reconnect baselines.

use crate::units::u002::wire::{
    ProjectionChange, SessionControlBaseline, SessionControlFrame, SessionId,
    SessionProjectionBaseline,
};
use dsh_prelude::serde_json::Value;
use dsh_prelude::tokio::sync::mpsc::{
    self, UnboundedReceiver, UnboundedSender, WeakUnboundedSender,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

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

struct StreamRegistration {
    streams: Arc<Mutex<Vec<UnboundedSender<SessionControlFrame>>>>,
    sender: WeakUnboundedSender<SessionControlFrame>,
}

impl Drop for StreamRegistration {
    fn drop(&mut self) {
        let Some(sender) = self.sender.upgrade() else {
            return;
        };
        self.streams
            .lock()
            .expect("control streams poisoned")
            .retain(|candidate| !candidate.same_channel(&sender));
    }
}

/// One client-side control receiver. Dropping it unregisters the server-side
/// sender immediately, matching the oracle generator's `finally` removal even
/// when no later projection broadcast would prune the dead sender.
pub struct SessionControlStream {
    receiver: UnboundedReceiver<SessionControlFrame>,
    _registration: StreamRegistration,
}

impl SessionControlStream {
    /// Receive the next control frame, or `None` after every server sender closes.
    pub async fn recv(&mut self) -> Option<SessionControlFrame> {
        self.receiver.recv().await
    }

    /// Dequeue one already buffered frame without waiting.
    pub fn try_recv(&mut self) -> Result<SessionControlFrame, mpsc::error::TryRecvError> {
        self.receiver.try_recv()
    }
}

/// Owns the Host-wide Session control stream.
pub struct SessionControlController {
    source: Arc<dyn ControlProjectionSource>,
    streams: Arc<Mutex<Vec<UnboundedSender<SessionControlFrame>>>>,
}

impl SessionControlController {
    /// Create a controller over the projection source.
    pub fn new(source: Arc<dyn ControlProjectionSource>) -> Self {
        Self {
            source,
            streams: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Open one generation of Host-wide live control state. The first item is
    /// always exactly one complete baseline.
    pub fn control(&self) -> SessionControlStream {
        let (sender, receiver) = mpsc::unbounded_channel();
        let registration = StreamRegistration {
            streams: self.streams.clone(),
            sender: sender.downgrade(),
        };
        self.streams
            .lock()
            .expect("control streams poisoned")
            .push(sender.clone());
        let _ = sender.send(SessionControlFrame::Baseline {
            value: self.baseline(),
        });
        SessionControlStream {
            receiver,
            _registration: registration,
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
        streams.retain(|stream| stream.send(frame.clone()).is_ok());
    }
}

#[cfg(test)]
mod tests {
    use super::{ControlProjectionSource, SessionControlController, SessionControlFrame};

    struct EmptySource;

    impl ControlProjectionSource for EmptySource {
        fn projection_snapshots(&self) -> Vec<super::SessionProjectionSnapshot> {
            Vec::new()
        }
    }

    #[test]
    fn dropping_control_stream_unregisters_without_waiting_for_broadcast() {
        let controller = SessionControlController::new(std::sync::Arc::new(EmptySource));
        let first = controller.control();
        let second = controller.control();
        assert_eq!(controller.stream_count(), 2);
        drop(first);
        assert_eq!(controller.stream_count(), 1);
        drop(second);
        assert_eq!(controller.stream_count(), 0);
    }

    #[tokio::test]
    async fn close_streams_still_closes_live_receivers() {
        let controller = SessionControlController::new(std::sync::Arc::new(EmptySource));
        let mut stream = controller.control();
        assert!(matches!(
            stream.try_recv(),
            Ok(SessionControlFrame::Baseline { .. })
        ));
        controller.close_streams();
        assert_eq!(stream.recv().await, None);
    }
}
