//! `toolResults/watch` (oracle `client/ui-trajectory/src/index.ts`): the value a
//! tool returned in this run, by the sequence of its result event.
//!
//! Only pages of the original show these values; DSH's own window reads the
//! log. So nothing is kept until the first such page has connected.
use super::*;
use dsh_client_ui_trajectory::units::u132a::{SessionToolResultRequest, SessionToolResultValue};
use dsh_client_ui_trajectory::units::u140b::{
    LiveResultKey, LiveSessionHandle, SessionToolResults, SessionToolResultsConfig,
};
use dsh_core_agent::Agent;
use dsh_core_tools::units::u022b::{
    BoxFuture, HarnessError, ToolExecutionResult, ToolResultObserver, ToolRunContext,
};
use std::sync::{OnceLock, Weak};

/// Larger values, such as pictures, push out the oldest ones of their chat.
const MOST_BYTES: usize = 16 << 20;

struct Results {
    backend: Weak<BrowserBackend>,
    store: Arc<SessionToolResults>,
    /// The live object of each chat the store knows.
    chats: SyncMutex<HashMap<String, (u64, LiveSessionHandle)>>,
}

impl Results {
    fn new(backend: &Arc<BrowserBackend>) -> Arc<Self> {
        let limits = SessionToolResultsConfig { max_bytes_per_session: MOST_BYTES, ..Default::default() };
        Arc::new(Self {
            backend: Arc::downgrade(backend),
            store: SessionToolResults::new(limits),
            chats: SyncMutex::default(),
        })
    }

    fn agent(&self, chat: &str) -> Option<Arc<Agent>> {
        self.backend.upgrade()?.runtime.agents().get(&CoreSessionId::from(chat))
    }

    fn chat(&self, agent: &Agent) -> LiveSessionHandle {
        let (id, object) = (agent.id().to_string(), agent.session().object_id());
        let mut chats = self.chats.lock().expect("poisoned");
        if let Some((known, handle)) = chats.get(&id)
            && *known == object
        {
            return handle.clone();
        }
        // The values of a chat go with its live object.
        chats.retain(|id, (object, handle)| {
            let live = self.agent(id).is_some_and(|agent| agent.session().object_id() == *object);
            live || !self.store.dispose_session(handle)
        });
        let handle = self.store.register_session(id.clone());
        chats.insert(id, (object, handle.clone()));
        handle
    }

    /// The result of `call` is in the log as event `seq`.
    fn logged(&self, chat: &str, call: &str, seq: i64) {
        let handle = self.chats.lock().expect("poisoned").get(chat).map(|(_, handle)| handle.clone());
        if let (Some(handle), Ok(seq)) = (handle, u64::try_from(seq)) {
            self.store.apply_result_event(&handle, LiveResultKey::Call(call.to_owned()), seq);
        }
    }

    async fn follow_log(self: Arc<Self>, mut events: broadcast::Receiver<(String, SessionWireEvent)>) {
        loop {
            let (chat, event) = match events.recv().await {
                Ok(event) => event,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return,
            };
            let call = match event.event_type.as_str() {
                "tool/result" => &event.data["message"]["toolCallId"],
                "tool/ptc-dispatch" => &event.data["subCallId"],
                _ => continue,
            };
            if let Some(call) = call.as_str() {
                self.logged(&chat, call, event.seq);
            }
        }
    }

    fn watch(&self, chat: String, seq: u64) -> impl futures::Stream<Item = Value> + Send + use<> {
        if let Some(agent) = self.agent(&chat) {
            self.chat(&agent);
        }
        self.store.watch(SessionToolResultRequest { session_id: chat, seq }).map(|value| match value {
            SessionToolResultValue::Unavailable => json!({ "available": false }),
            SessionToolResultValue::Available(value) => json!({ "available": true, "value": value }),
        })
    }
}

impl ToolResultObserver for Results {
    fn observe(
        &self,
        exec: &ToolRunContext,
        result: &ToolExecutionResult,
    ) -> BoxFuture<'static, Result<(), HarnessError>> {
        if let (false, Some(agent), Some(value)) = (result.is_error, &exec.agent, &result.value) {
            self.store.record_tool_result(&self.chat(agent), exec.call_id.clone(), value.clone(), false);
        }
        Box::pin(async { Ok(()) })
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    session_id: String,
    seq: u64,
}

/// Returns what to call when a page of the original has connected.
pub(super) fn register(
    dispatcher: &mut TypertGatewayDispatcher,
    backend: &Arc<BrowserBackend>,
    services: dsh_cordis::WeakServices,
) -> Arc<dyn Fn() + Send + Sync> {
    let started = Arc::new(OnceLock::new());
    let start = {
        let backend = Arc::downgrade(backend);
        move || -> Option<Arc<Results>> {
            let backend = backend.upgrade()?;
            let tools = services.get::<ToolRegistry>("tools")?;
            let results = started.get_or_init(|| {
                let results = Results::new(&backend);
                tools.add_result_observer(results.clone());
                tokio::spawn(results.clone().follow_log(backend.session_events.subscribe()));
                results
            });
            Some(results.clone())
        }
    };
    register_stream(dispatcher, "toolResults", "watch", vec!["request"], {
        let start = start.clone();
        Arc::new(move |args, invocation| {
            let results = start();
            Box::pin(async move {
                require_owner(&invocation, "toolResults/watch")?;
                let Request { session_id, seq } = decode(&args, 0, "toolResults/watch request")?;
                let results = results
                    .ok_or_else(|| failure("gateway/service-unavailable", "sessionToolResults is not active"))?;
                Ok(results
                    .watch(session_id, seq)
                    .take_until(async move { invocation.signal.wait().await })
                    .map(|value| Ok(Some(value)))
                    .boxed())
            })
        })
    });
    Arc::new(move || drop(start()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::tests::backend_with_session;

    #[tokio::test]
    async fn a_page_sees_a_value_from_its_result_event_until_the_chat_ends() {
        let (backend, chat, root) = backend_with_session().await;
        let results = Results::new(&backend);
        let agent = results.agent(&chat).expect("a live chat");
        let mut frames = results.watch(chat.clone(), 7).boxed();
        assert_eq!(frames.next().await, Some(json!({ "available": false })));

        results.store.record_tool_result(&results.chat(&agent), "call", json!({ "exitCode": 0 }), false);
        results.logged(&chat, "another call", 7);
        results.logged(&chat, "call", 7);
        assert_eq!(frames.next().await, Some(json!({ "available": true, "value": { "exitCode": 0 } })));

        assert!(results.store.dispose_session(&results.chat(&agent)));
        assert_eq!(frames.next().await, Some(json!({ "available": false })));
        drop(std::fs::remove_dir_all(root));
    }
}
