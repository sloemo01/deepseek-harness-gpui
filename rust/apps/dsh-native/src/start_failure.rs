//! What the window learns about the backend: where it listens, and why it
//! failed, whether that happens before or after it announced its address.

use std::{future::Future, sync::Arc, time::Duration};

use dsh_host::supervisor::{BackendController, BackendState};
use tokio::sync::{mpsc, oneshot};

use crate::launch::DesktopBackend;

/// The reason of the first failed state; pends while there is none.
async fn failure(states: &mut mpsc::UnboundedReceiver<BackendState>) -> String {
    while let Some(state) = states.recv().await {
        if let BackendState::Error { message } = state {
            return message;
        }
    }
    std::future::pending().await
}

/// The first future gives the backend's address and cookie, or why there is
/// none; the second one why a backend with an address failed later.
pub fn watch(
    backend: Arc<BackendController<DesktopBackend>>,
    mut states: mpsc::UnboundedReceiver<BackendState>,
) -> (
    impl Future<Output = Result<(String, String), String>> + Send + 'static,
    impl Future<Output = String> + Send + 'static,
) {
    let (hand_over, handed) = oneshot::channel();
    let first = async move {
        let found = async {
            loop {
                if let Some(host) = backend.host() {
                    break Ok(host);
                }
                match states.recv().await {
                    Some(BackendState::Error { message }) => break Err(message),
                    Some(_) => {}
                    None => std::future::pending().await,
                }
            }
        };
        let (_, host) = tokio::time::timeout(Duration::from_secs(600), found)
            .await
            .map_err(|_| "desktop backend did not start".to_owned())??;
        let ready = host.ready().await.map_err(|error| error.to_string())?;
        eprintln!("dsh-native: host ready at {}", ready.url);
        let _ = hand_over.send(states);
        Ok::<_, String>((ready.url, ready.authentication_cookie))
    };
    let later = async move {
        match handed.await {
            Ok(mut states) => failure(&mut states).await,
            Err(_) => std::future::pending().await,
        }
    };
    (first, later)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_failure_after_the_ready_state_is_still_reported() {
        let (send, mut states) = mpsc::unbounded_channel();
        for state in [
            BackendState::Starting,
            BackendState::Ready,
            BackendState::Error {
                message: "made-up reason".into(),
            },
        ] {
            send.send(state).unwrap();
        }
        assert_eq!(failure(&mut states).await, "made-up reason");
    }
}
