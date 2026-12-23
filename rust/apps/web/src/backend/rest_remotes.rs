//! Strict rc.4 contracts for the optional owner services. The bridge invokes
//! their live Cordis receiver, never a local execution or device substitute.
use super::{
    Arc, InvocationDescriptor, JsRemoteMethod, RemoteFailure, StrictCodec, TypertCodec, Value,
    failure,
};
use dsh_core_agent::LiveAgentRegistry;

// The worker's mirrorAgent(id) can materialize a placeholder. It must not
// turn an arbitrary wire id into a Session authorized to change execution.
pub(super) fn check_session(
    entry: &JsRemoteMethod,
    args: &[Value],
    agents: Option<&LiveAgentRegistry>,
) -> Result<(), RemoteFailure> {
    if entry.namespace != "execHostOption" || entry.parameters.first() != Some(&"@session") {
        return Ok(());
    }
    let id = args
        .first()
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| failure("gateway/input-invalid", "invalid sessionId"))?;
    let agents =
        agents.ok_or_else(|| failure("gateway/service-unavailable", "no Session owner"))?;
    if agents
        .get(&super::CoreSessionId::from(id))
        .is_none_or(|agent| agent.is_disposed())
    {
        return Err(failure(
            "session/not-found",
            "execution target Session is not live",
        ));
    }
    Ok(())
}

/// Oracle `agent` lookup: open the Session the caller names, or refuse an
/// unknown one. An answer to an old question never starts an Agent.
pub(super) async fn open_agent(
    entry: &JsRemoteMethod,
    args: &[Value],
    backend: &Arc<super::BrowserBackend>,
) -> Result<(), RemoteFailure> {
    let answer = (entry.namespace, entry.method) == ("userQuestions", "answer");
    let opens = matches!(
        entry.namespace,
        "fileReferences" | "sessionReferenceResolver" | "actionCards" | "pluginRecommendations"
    );
    if !answer && !opens {
        return Ok(());
    }
    let Some(id) = args.first().and_then(Value::as_str).filter(|id| !id.is_empty()) else {
        return Err(failure("gateway/input-invalid", "invalid agentId"));
    };
    if opens {
        use dsh_api_session_controller::units::u002::commands::CommandAgentResolver as _;
        backend.agent_host.resolve_agent(id).await.map_err(|error| {
            super::failure_with_details(&error.code, error.message, error.details)
        })?;
    }
    let live = backend.agent_host.live_registry().get(&super::CoreSessionId::from(id));
    if live.is_none_or(|agent| agent.is_disposed()) {
        return Err(failure("session/not-found", "the Session is not live"));
    }
    Ok(())
}

// Like the generated object codecs, discard undeclared properties. This also
// applies to direct dispatcher returns, which bypass carrier output encoding.
#[derive(Clone, Copy, Debug)]
enum Shape {
    Text,
    Bool,
    Number,
    NullableText,
    NullableBool,
    NullableSelection,
    Status,
    Object(&'static [(&'static str, Shape)]),
    List(&'static Shape),
}
use Shape::*;
const SESSIONS: Shape = Object(&[("shareId", Text), ("sessionIds", List(&Text))]);
const PRIMARY: Shape = Object(&[("shareId", Text), ("sessionId", Text)]);
const APPS: Shape = List(&Object(&[
    ("appId", Text),
    ("appName", Text),
    ("lastUsedAt", Number),
    ("status", Status),
]));
const SELECTION: Shape = Object(&[("host", Text), ("cwd", Text)]);
const HOSTS: Shape = List(&Object(&[("handle", Text), ("displayName", Text)]));
const DIRECTORIES: Shape = List(&Object(&[("name", Text), ("path", Text), ("hidden", Bool)]));
impl Shape {
    fn filter(self, value: &mut Value) -> bool {
        match self {
            Text => value.is_string(),
            Bool => value.is_boolean(),
            Number => value.is_number(),
            NullableText => value.is_null() || value.is_string(),
            NullableBool => value.is_null() || value.is_boolean(),
            NullableSelection => value.is_null() || SELECTION.filter(value),
            Status => matches!(value.as_str(), Some("running" | "done" | "inactive")),
            List(item) => value
                .as_array_mut()
                .is_some_and(|items| items.iter_mut().all(|v| item.filter(v))),
            Object(fields) => {
                let Some(row) = value.as_object_mut() else {
                    return false;
                };
                row.retain(|name, _| fields.iter().any(|(field, _)| name.as_str() == *field));
                fields.iter().all(|(field, shape)| {
                    row.get_mut(*field).is_some_and(|child| shape.filter(child))
                })
            }
        }
    }
}
impl StrictCodec for Shape {
    fn parse(&self, mut value: Value) -> Result<Value, String> {
        if self.filter(&mut value) {
            Ok(value)
        } else {
            Err("invalid owner service value".into())
        }
    }
    fn encode(&self, value: Value) -> Result<Value, String> {
        self.parse(value)
    }
    fn type_symbol(&self) -> &str {
        match self {
            Text => "string",
            Bool => "boolean",
            _ => "owner-service-value",
        }
    }
}
fn result(entry: &JsRemoteMethod) -> Option<Shape> {
    Some(match (entry.namespace, entry.method) {
        ("liveshareShares", "removeSessions" | "setPrimarySession") => SESSIONS,
        ("cuaAccess", "systemInputConfiguration") => {
            Object(&[("blocked", NullableBool), ("writable", Bool)])
        }
        ("cuaAccess", "animationsAvailable" | "previewAvailable") => Bool,
        ("cuaAccess", "sessionApps") => APPS,
        ("cuaAccess", "sessionAppIcon") => NullableText,
        ("execHostOption", "state") => {
            Object(&[("hosts", HOSTS), ("selection", NullableSelection)])
        }
        ("execHostOption", "setSelection") => SELECTION,
        ("execHostOption", "listDirectories") => Object(&[
            ("path", Text),
            ("root", Text),
            ("home", Text),
            ("crumbs", DIRECTORIES),
            ("directories", DIRECTORIES),
            ("truncated", Bool),
        ]),
        _ => return None,
    })
}
fn void(entry: &JsRemoteMethod) -> bool {
    matches!(
        (entry.namespace, entry.method),
        ("execHostOption", "clearSelection") | ("cuaAccess", "setSystemInputBlocked")
    )
}
pub(super) fn contract(entry: &JsRemoteMethod, desc: &mut InvocationDescriptor) {
    desc.result = match result(entry) {
        Some(shape) => TypertCodec::Strict(Arc::new(shape)),
        None if void(entry) => TypertCodec::Void,
        None => return,
    };
    for field in &mut desc.parameters {
        field.accepts_undefined = field.wire == "path";
        let shape = match (entry.method, field.wire.as_str()) {
            ("removeSessions", "request") => SESSIONS,
            ("setPrimarySession", "request") => PRIMARY,
            (_, "blocked") => Bool,
            _ => Text,
        };
        field.codec = TypertCodec::Strict(Arc::new(shape));
    }
}
pub(super) fn project(entry: &JsRemoteMethod, mut value: Value) -> Result<Value, RemoteFailure> {
    let valid = match result(entry) {
        Some(shape) => shape.filter(&mut value),
        None => !void(entry) || value.is_null(),
    };
    if !valid {
        return Err(failure(
            "gateway/result-invalid",
            format!("invalid {}/{} result", entry.namespace, entry.method),
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::super::{
        JS_REMOTE_METHODS, LiveSession, TypertGatewayDispatcher, register_scoped_js_remotes,
        register_unary,
    };
    use super::*;
    use async_trait::async_trait;
    use dsh_api_gateway::units::u001::{
        gateway::{RemoteAccessDecision, RemoteAccessService},
        types::{
            CancelToken, Interactions, InvokeRemoteRequest, JsonObject, PeerScope, Principal,
            PrincipalKind, RemoteAccessResource,
        },
    };
    use dsh_cordis::js_bridge::{
        EvalScope, EvalValue, JsActivation, JsBridge, JsBridgeError, JsCompatFacade,
        JsDisposeReport, JsPluginMetadata, JsPluginSpec, JsRemoteCall, JsRemoteParameter,
        JsRemoteReply, JsRemoteRequest,
    };
    use futures::StreamExt;
    use serde_json::json;
    use std::sync::Mutex;
    #[derive(Debug)]
    struct Allow;
    impl RemoteAccessService for Allow {
        fn decide(
            &self,
            _: &Principal,
            _: &str,
            _: &[RemoteAccessResource],
            _: Option<&JsonObject>,
        ) -> RemoteAccessDecision {
            RemoteAccessDecision::Allow
        }
    }
    #[derive(Default)]
    struct Probe {
        calls: Mutex<Vec<JsRemoteCall>>,
        closed: tokio::sync::Notify,
        aborted: tokio::sync::Notify,
        entered: tokio::sync::Notify,
    }
    #[async_trait]
    impl JsBridge for Probe {
        fn backend_name(&self) -> &'static str {
            "owner-contract-fixture"
        }
        async fn eval_expression(
            &self,
            _: &str,
            _: &EvalScope,
        ) -> Result<EvalValue, JsBridgeError> {
            unreachable!()
        }
        async fn inspect_plugin(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<JsPluginMetadata, JsBridgeError> {
            unreachable!()
        }
        async fn activate_plugin(
            &self,
            _: &JsPluginSpec,
            _: &EvalScope,
        ) -> Result<JsActivation, JsBridgeError> {
            unreachable!()
        }
        async fn dispose_plugin(&self, _: &str) -> Result<JsDisposeReport, JsBridgeError> {
            unreachable!()
        }
        async fn shutdown(&self) -> Result<(), JsBridgeError> {
            Ok(())
        }
        async fn abort_invocation(&self, _: &str, _: Option<String>) -> Result<(), JsBridgeError> {
            self.aborted.notify_one();
            Ok(())
        }
        async fn invoke_remote(
            &self,
            request: JsRemoteRequest,
        ) -> Result<JsRemoteReply, JsBridgeError> {
            let call = match request {
                JsRemoteRequest::Call(call) => call,
                JsRemoteRequest::StreamStart(call) => {
                    assert!(call.cancellation);
                    assert_eq!(call.parameters, [JsRemoteParameter::Json]);
                    self.calls.lock().unwrap().push(call);
                    return Ok(JsRemoteReply::Opened {
                        stream_id: "stream".into(),
                    });
                }
                JsRemoteRequest::StreamNext { .. } => {
                    return Ok(JsRemoteReply::Ok {
                        value: json!([{"appId":"a","appName":"Fixture","status":"running","lastUsedAt":1,"private":true}]),
                    });
                }
                JsRemoteRequest::StreamClose { .. } => {
                    self.closed.notify_one();
                    return Ok(JsRemoteReply::Done);
                }
            };
            self.calls.lock().unwrap().push(call.clone());
            let value = match call.method.as_str() {
                "removeSessions" | "setPrimarySession" => {
                    json!({"shareId":"r","sessionIds":["b"],"private":true})
                }
                "state" => {
                    assert!(call.cancellation);
                    assert_eq!(call.parameters, [JsRemoteParameter::Session]);
                    json!({"hosts":[],"selection":null})
                }
                "setSelection" => {
                    self.entered.notify_one();
                    return std::future::pending().await;
                }
                "clearSelection" | "setSystemInputBlocked" => Value::Null,
                "systemInputConfiguration" => json!({"blocked":false,"writable":true}),
                "sessionAppIcon" => json!("icon"),
                "animationsAvailable" => json!(true),
                "listDirectories" => {
                    assert!(call.cancellation);
                    assert_eq!(
                        call.args,
                        json!(["unknown", null]).as_array().unwrap().clone()
                    );
                    assert_eq!(
                        call.parameters,
                        [JsRemoteParameter::Json, JsRemoteParameter::Optional]
                    );
                    return Ok(JsRemoteReply::Unavailable {
                        reason: "service".into(),
                        message: "not active".into(),
                    });
                }
                _ => panic!("unexpected dispatch"),
            };
            Ok(JsRemoteReply::Ok { value })
        }
    }
    fn request(namespace: &str, method: &str, args: Value) -> InvokeRemoteRequest {
        InvokeRemoteRequest {
            namespace: namespace.into(),
            method: method.into(),
            args: args.as_object().unwrap().clone(),
            uplink_window: None,
            peer: PeerScope::owner(),
            signal: None,
        }
    }
    #[tokio::test]
    async fn owner_only_routes_do_not_invent_devices_or_execution_hosts() {
        let mut gateway = TypertGatewayDispatcher::new();
        gateway.remote_access = Some(Arc::new(Allow));
        let bridge = Arc::new(Probe::default());
        let agents = LiveAgentRegistry::new();
        let mut header = dsh_core::session_header::SessionHeader::new("s".into(), 1);
        header.cwd = Some("/fixture".into());
        agents
            .activate(
                LiveSession::new(header, vec![]).unwrap(),
                Default::default(),
            )
            .unwrap();
        register_unary(
            &mut gateway,
            "cuaAccess",
            "previewAvailable",
            vec![],
            Arc::new(|_, _| Box::pin(async { Ok(json!(false)) })),
        );
        register_scoped_js_remotes(
            &mut gateway,
            Arc::new(JsCompatFacade::new(bridge.clone())),
            JS_REMOTE_METHODS,
            Some(agents.clone()),
            None,
        );
        let shares = "liveshareShares";
        let cua = "cuaAccess";
        let exec = "execHostOption";
        let session = json!({"sessionId":"s"});
        let cases = [
            (
                shares,
                "removeSessions",
                json!({"request":{"shareId":"r","sessionIds":["a"],"private":true}}),
            ),
            (
                shares,
                "setPrimarySession",
                json!({"request":{"shareId":"r","sessionId":"b"}}),
            ),
            (cua, "systemInputConfiguration", json!({})),
            (cua, "setSystemInputBlocked", json!({"blocked":true})),
            (cua, "sessionApps", session.clone()),
            (cua, "sessionAppIcon", json!({"sessionId":"s","id":"a"})),
            (cua, "animationsAvailable", json!({})),
            (exec, "state", session.clone()),
            (exec, "listDirectories", json!({"handle":"unknown"})),
            (
                exec,
                "setSelection",
                json!({"sessionId":"s","handle":"h","cwd":"/fixture"}),
            ),
            (exec, "clearSelection", session.clone()),
        ];
        for (ns, method, args) in &cases {
            let mut guest = request(ns, method, args.clone());
            guest.peer = PeerScope::with_id(
                "viewer",
                Principal {
                    kind: PrincipalKind::Guest,
                    id: None,
                },
                Interactions::None,
                CancelToken::new(),
            );
            let err = if *method == "sessionApps" {
                gateway.stream(guest, None).await.err().unwrap()
            } else {
                gateway.invoke(guest).await.unwrap_err()
            };
            assert_eq!(err.code, "remote-access/denied");
        }
        for (ns, method, args) in [
            (
                shares,
                "removeSessions",
                json!({"request":{"shareId":"r","sessionIds":[false]}}),
            ),
            (cua, "setSystemInputBlocked", json!({"blocked":1})),
            (exec, "listDirectories", json!({"handle":"h","path":null})),
            (exec, "state", json!({"sessionId":"missing"})),
        ] {
            assert!(gateway.invoke(request(ns, method, args)).await.is_err());
        }
        assert_eq!(
            gateway
                .invoke(request(cua, "previewAvailable", json!({})))
                .await
                .unwrap(),
            false
        );
        assert!(bridge.calls.lock().unwrap().is_empty());
        for (ns, method, args) in cases {
            let mut call = request(ns, method, args);
            match method {
                "sessionApps" => {
                    let mut feed = gateway.stream(call, None).await.unwrap();
                    let rows = feed.next().await.unwrap().unwrap().unwrap();
                    assert!(rows[0].get("private").is_none());
                    drop(feed);
                    tokio::time::timeout(
                        std::time::Duration::from_secs(1),
                        bridge.closed.notified(),
                    )
                    .await
                    .unwrap();
                }
                "listDirectories" => assert_eq!(
                    gateway.invoke(call).await.unwrap_err().code,
                    "gateway/service-unavailable"
                ),
                "setSelection" => {
                    let signal = CancelToken::new();
                    call.signal = Some(signal.clone());
                    let stop = async {
                        bridge.entered.notified().await;
                        signal.cancel("test");
                        bridge.aborted.notified().await;
                    };
                    let (answer, _) =
                        tokio::time::timeout(std::time::Duration::from_secs(1), async {
                            tokio::join!(gateway.invoke(call), stop)
                        })
                        .await
                        .unwrap();
                    assert!(answer.is_err());
                }
                _ => {
                    let value = gateway.invoke(call).await.unwrap();
                    assert!(value.get("private").is_none());
                }
            }
        }
        assert!(
            bridge.calls.lock().unwrap()[0].args[0]
                .get("private")
                .is_none()
        );
        agents.dispose(&"s".into());
        assert_eq!(
            gateway
                .invoke(request(exec, "state", session))
                .await
                .unwrap_err()
                .code,
            "session/not-found"
        );
    }
}
