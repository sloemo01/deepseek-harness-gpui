//! Remote calls of rc.4 that plugins may name and that DSH's own window
//! reaches another way: `session/state`, `session/wait` and the three passive
//! session streams, `desktopFiles/*`, `permissionPresets/*` and
//! `productAnalytics/*`.

use std::sync::Arc;

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_gateway::units::u001::gateway::TypertGatewayDispatcher;
use dsh_api_session_controller::units::u002::{lifecycle::CancellationToken, state::StateController};
use dsh_api_session_controller::units::u003::wire::{SessionControlFrame, SessionProjectionFrame};
use async_stream::stream;
use futures::StreamExt;
use serde_json::{Value, json};
use tokio::sync::broadcast;

use super::{
    BrowserBackend, BrowserSessionControllerBackend, OpenWorkspacePathAction,
    SessionOpenWorkspacePathRequest, SessionStateRequest, SessionWaitRequest, bad_request, decode,
    encode, failure, failure_with_details, internal, register_stream, register_unary, require_owner,
};
use crate::present_host::{self, FileAction};
use crate::session_state::BackendStateRuntime;

pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher, backend: &Arc<BrowserBackend>) {
    register_session(dispatcher, backend);
    register_desktop_files(dispatcher);
    register_permission_presets(dispatcher, backend);
    register_product_analytics(dispatcher);
}

/// Oracle `ProductAnalytics` with its policy off: DSH sends no usage data, so a
/// page learns that nothing is collected, and an event it reports is dropped.
fn register_product_analytics(dispatcher: &mut TypertGatewayDispatcher) {
    register_unary(dispatcher, "productAnalytics", "enabled", vec![], Arc::new(|_args, _invocation| {
        Box::pin(async { Ok(json!(false)) })
    }));
    register_unary(dispatcher, "productAnalytics", "report", vec!["event"], Arc::new(|_args, _invocation| {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }));
    register_stream(dispatcher, "productAnalytics", "watchPolicy", vec![], Arc::new(|_args, invocation| {
        Box::pin(async move {
            let policy = futures::stream::iter([Ok(false)]).chain(futures::stream::pending());
            Ok(super::job_frames(policy, invocation.signal.clone()))
        })
    }));
}

fn state_failure(error: dsh_api_session_controller::units::u002::error::RemoteError) -> RemoteFailure {
    failure_with_details(&error.code, error.message, error.details)
}

/// Owner only: DSH has no policy that would show a Session to anyone else.
fn register_session(dispatcher: &mut TypertGatewayDispatcher, backend: &Arc<BrowserBackend>) {
    fn controller(backend: &Arc<BrowserBackend>) -> StateController<BackendStateRuntime<'_>> {
        let changes = backend.state_invalidation_hub().subscribe();
        StateController::new(BackendStateRuntime::new(backend, changes))
    }
    register_unary(dispatcher, "session", "state", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                require_owner(&invocation, "session/state")?;
                let request: SessionStateRequest = decode(&args, 0, "session/state request")?;
                let state = controller(&backend)
                    .state(request.session_id.as_str(), &CancellationToken::new())
                    .await;
                encode(state.map_err(state_failure)?)
            })
        })
    });
    register_unary(dispatcher, "session", "wait", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let backend = backend.clone();
            Box::pin(async move {
                require_owner(&invocation, "session/wait")?;
                let request: SessionWaitRequest = decode(&args, 0, "session/wait request")?;
                let (controller, cancel) = (controller(&backend), CancellationToken::new());
                let waiting = controller.wait(
                    request.session_id.as_str(),
                    request.timeout_ms,
                    request.after_seq,
                    request.max_messages,
                    &cancel,
                );
                tokio::select! {
                    value = waiting => encode(value.map_err(state_failure)?),
                    () = invocation.signal.wait() => Err(failure("gateway/cancelled", "session wait was cancelled")),
                }
            })
        })
    });
    register_stream(dispatcher, "session", "observeProjections", vec!["request"], {
        let backend = backend.clone();
        Arc::new(move |args, invocation| {
            let changes = backend.control_events.subscribe();
            Box::pin(async move {
                require_owner(&invocation, "session/observeProjections")?;
                let request: SessionStateRequest = decode(&args, 0, "session/observeProjections request")?;
                let frames = projection_frames(request.session_id.as_str().to_owned(), changes);
                Ok(frames.take_until(async move { invocation.signal.wait().await }).boxed())
            })
        })
    });
    for method in ["observeState", "observeEvent"] {
        let backend = backend.clone();
        register_stream(dispatcher, "session", method, vec!["request"], Arc::new(move |args, invocation| {
            let controller = BrowserSessionControllerBackend { backend: backend.clone() };
            Box::pin(async move {
                require_owner(&invocation, "session streams")?;
                let request = decode(&args, 0, "session stream request")?;
                controller.frames(method, request).await.map_err(bad_request)
            })
        }));
    }
}

/// Oracle `observeProjections`: `ready`, then what each event of the Session
/// changed. There is no baseline.
fn projection_frames(
    session: String,
    mut changes: broadcast::Receiver<SessionControlFrame>,
) -> impl futures::Stream<Item = Result<Option<Value>, RemoteFailure>> + Send {
    stream! {
        yield encode(SessionProjectionFrame::Ready).map(Some);
        loop {
            match changes.recv().await {
                Ok(SessionControlFrame::Projection { session_id, seq, changes }) if session_id.as_str() == session => {
                    yield encode(SessionProjectionFrame::Projection { seq, changes }).map(Some);
                }
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    yield Err(failure("gateway/internal", "session projection stream lagged"));
                    return;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    }
}

/// Oracle `DesktopFiles`, owner only.
fn register_desktop_files(dispatcher: &mut TypertGatewayDispatcher) {
    register_unary(dispatcher, "desktopFiles", "canOpen", vec![], Arc::new(|_args, invocation| {
        Box::pin(async move {
            require_owner(&invocation, "desktopFiles/canOpen")?;
            Ok(json!(present_host::available()))
        })
    }));
    register_unary(dispatcher, "desktopFiles", "applications", vec!["request"], Arc::new(|args, invocation| {
        Box::pin(async move {
            require_owner(&invocation, "desktopFiles/applications")?;
            let request: SessionOpenWorkspacePathRequest =
                decode(&args, 0, "desktopFiles/applications request")?;
            if !present_host::available() {
                return Ok(json!([]));
            }
            let path = present_host::host_path(&request.path)?;
            present_host::applications(&path)
                .await
                .map_err(|_| internal("file application query failed"))
        })
    }));
    register_unary(dispatcher, "desktopFiles", "open", vec!["request"], Arc::new(|args, invocation| {
        Box::pin(async move {
            require_owner(&invocation, "desktopFiles/open")?;
            let request: SessionOpenWorkspacePathRequest = decode(&args, 0, "desktopFiles/open request")?;
            let path = present_host::host_path(&request.path)?;
            let action = match request.action {
                Some(OpenWorkspacePathAction::Reveal) => FileAction::Reveal,
                None => FileAction::Open,
            };
            present_host::open(&path, action, request.application.as_deref())
                .await
                .map_err(|_| internal("path open failed"))?;
            Ok(json!({ "opened": true }))
        })
    }));
}

/// The service arrives after this table is built, so each call looks it up.
fn register_permission_presets(dispatcher: &mut TypertGatewayDispatcher, backend: &Arc<BrowserBackend>) {
    if !dispatcher.claims_endpoint("permissionPresets/catalog") {
        let backend = backend.clone();
        register_unary(dispatcher, "permissionPresets", "catalog", vec![], Arc::new(move |_args, invocation| {
            let service = backend.permission_presets();
            Box::pin(async move {
                require_owner(&invocation, "permissionPresets/catalog")?;
                let catalog = service?.catalog().map_err(|error| bad_request(error.to_string()))?;
                encode(catalog)
            })
        }));
    }
    let backend = backend.clone();
    register_unary(dispatcher, "permissionPresets", "set", vec!["request"], Arc::new(move |args, invocation| {
        let service = backend.permission_presets();
        Box::pin(async move {
            require_owner(&invocation, "permissionPresets/set")?;
            let request = decode(&args, 0, "permissionPresets/set request")?;
            let selection = service?
                .set_preset(&request)
                .map_err(|error| failure(&error.code, error.message))?;
            encode(selection)
        })
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_page_hears_what_the_events_of_one_chat_change() {
        let (sender, changes) = broadcast::channel(8);
        for (chat, seq) in [("a", 3), ("b", 4), ("a", 5)] {
            let changes = serde_json::from_value(json!([{ "key": "title", "val": seq }])).unwrap();
            sender.send(SessionControlFrame::Projection { session_id: chat.into(), seq, changes }).unwrap();
        }
        drop(sender);
        let frames: Vec<_> = projection_frames("a".to_owned(), changes).collect().await;
        let changed = |seq: i64| json!({ "type": "projection", "seq": seq, "changes": [{ "key": "title", "val": seq }] });
        let frames: Vec<_> = frames.into_iter().map(|frame| frame.unwrap().unwrap()).collect();
        assert_eq!(frames, [json!({ "type": "ready" }), changed(3), changed(5)]);
    }
}
