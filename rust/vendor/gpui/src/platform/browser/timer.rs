use crate::Instant;
use futures::channel::oneshot;
use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};
use wasm_bindgen::{JsCast, closure::Closure};

/// A future that resolves after a duration, backed by `setTimeout`.
///
/// This is the wasm32 replacement for `smol::Timer`, which needs an OS
/// reactor. It resolves to the [`Instant`] at which it fired. Dropping the
/// timer before it fires cancels the underlying timeout.
pub struct Timer {
    receiver: Option<oneshot::Receiver<()>>,
    timeout_id: Option<i32>,
}

impl Timer {
    /// Creates a timer that fires after `duration`.
    pub fn after(duration: Duration) -> Self {
        let (sender, receiver) = oneshot::channel();
        let callback = Closure::once_into_js(move || {
            sender.send(()).ok();
        });
        let millis = duration.as_millis().min(i32::MAX as u128) as i32;
        let timeout_id = web_sys::window()
            .and_then(|window| {
                window
                    .set_timeout_with_callback_and_timeout_and_arguments_0(
                        callback.unchecked_ref(),
                        millis,
                    )
                    .ok()
            });
        Self {
            receiver: Some(receiver),
            timeout_id,
        }
    }

    /// Creates a timer that fires at `instant`.
    pub fn at(instant: Instant) -> Self {
        Self::after(instant.saturating_duration_since(Instant::now()))
    }

    /// Creates a timer that never fires.
    pub fn never() -> Self {
        Self {
            receiver: None,
            timeout_id: None,
        }
    }
}

impl Future for Timer {
    type Output = Instant;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Instant> {
        let Some(receiver) = self.receiver.as_mut() else {
            return Poll::Pending;
        };
        match Pin::new(receiver).poll(cx) {
            Poll::Ready(_) => {
                self.receiver = None;
                self.timeout_id = None;
                Poll::Ready(Instant::now())
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        if let (Some(timeout_id), Some(window)) = (self.timeout_id.take(), web_sys::window()) {
            window.clear_timeout_with_handle(timeout_id);
        }
    }
}
