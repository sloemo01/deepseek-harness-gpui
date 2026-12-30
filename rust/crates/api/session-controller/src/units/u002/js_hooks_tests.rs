use super::*;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_session::units::u023a::LiveSession;
use dsh_cordis::js_bridge::{EvalScope, JsPluginSpec, NodeJsBridge};
use std::sync::atomic::{AtomicBool, Ordering};

const PLUGIN: &str = r#"
class HarnessError extends Error { constructor(message, code) { super(message); this.code = code; } }
const thrown = new HarnessError('refused', 'PROBE');
export function apply(ctx) {
  ctx.on('llm/stream', () => { throw thrown; });
  ctx.on('compaction/summary-error', async (failed, next) => {
    const agent = ctx.agents.get('chat');
    if (failed.session !== agent.session || failed.sourceEventSeqs.join() !== '1,2') throw new Error('other input');
    if (failed.error === thrown) return true;
    if (failed.error.code === 'THROW') throw new HarnessError('the plugin failed', 'MINE');
    return failed.error.message === 'too long' ? true : next();
  });
}
export const inject = ['agents'];
"#;

#[test]
fn stalled_session_wakes_share_a_read_and_leave_plain_events_in_order() {
    let (queue, mut events) = AgentEventQueue::channel();
    for _ in 0..10_000 {
        queue.send(SESSION_EVENT, Value::Null);
    }
    queue.send("agent/inbox/claimed", json!({ "message": "one" }));
    queue.send("agent/inbox/claimed", json!({ "message": "two" }));
    for _ in 0..10_000 {
        queue.send(SESSION_EVENT, Value::Null);
    }
    assert_eq!(events.len(), 4);
    assert_eq!(events.try_recv().unwrap().name, SESSION_EVENT);
    for message in ["one", "two"] {
        let event = events.try_recv().unwrap();
        assert_eq!(event.name, "agent/inbox/claimed");
        assert_eq!(event.payload, json!({ "message": message }));
    }
    let pending_read = events.try_recv().unwrap();
    queue.send(SESSION_EVENT, Value::Null);
    assert_eq!(events.len(), 0, "the next read already covers this commit");
    drop(pending_read);
    queue.send(SESSION_EVENT, Value::Null);
    assert_eq!(events.try_recv().unwrap().name, SESSION_EVENT);
}

/// The Host's own recovery, which runs before any plugin.
struct Own(Arc<AtomicBool>);

#[async_trait]
impl SummaryRecovery for Own {
    async fn recover(&self, _: &HarnessError, _: &Session, _: &[i64], _: Option<&CompactToken>) -> Result<bool, HarnessError> {
        Ok(self.0.load(Ordering::Relaxed))
    }
}

#[tokio::test]
async fn a_plugin_may_recover_a_failed_summary() {
    let home = std::env::temp_dir().join(format!("summary-error-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("probe.mjs"), PLUGIN).unwrap();
    let bridge = Arc::new(NodeJsBridge::default());
    let agent = Agent::compose(
        LiveSession::new(SessionHeader::new("chat".into(), 1), Vec::new()).unwrap(),
        AgentOptions::default(),
    )
    .unwrap();
    let own = Arc::new(AtomicBool::new(false));
    let hook = SummaryErrorHook {
        first: Arc::new(Own(own.clone())),
        hooks: JsLoopHooks::new(bridge.clone(), agent, Arc::default()),
        signal: SignalSlot::default(),
    };
    let session = Session::new("chat");
    let recover = async |message: &str, code: &str| {
        hook.recover(&HarnessError::new(message, code), &session, &[1, 2], None).await
    };
    assert!(!recover("too long", "BAD_REQUEST").await.unwrap(), "nobody listens");

    let mut scope = EvalScope::new().with_cwd(&home).with_dsh_home(&home);
    scope.service_names.push("agents".into());
    bridge.activate_plugin(&JsPluginSpec::new("probe", home.join("probe.mjs").to_string_lossy()), &scope).await.unwrap();
    bridge.push_event("agents/snapshot", json!([{ "id": "chat" }])).await;
    for _ in 0..100 {
        if bridge.listens_to(SUMMARY_ERROR) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(recover("too long", "BAD_REQUEST").await.unwrap());
    assert!(!recover("down", "UNAVAILABLE").await.unwrap());
    let failed = recover("x", "THROW").await.unwrap_err();
    assert_eq!((failed.message.as_str(), failed.code.as_deref()), ("the plugin failed", Some("MINE")));
    // What a listener of the model call threw comes back as that very error.
    let answer = bridge.invoke_model_fetch("begin", json!({ "options": { "messages": [] } })).await.unwrap();
    let mut error = HarnessError::new("refused", "PROBE");
    assert!(!hook.recover(&error, &session, &[1, 2], None).await.unwrap());
    error.thrown = answer["thrown"].as_str().map(str::to_owned);
    assert!(hook.recover(&error, &session, &[1, 2], None).await.unwrap());
    own.store(true, Ordering::Relaxed);
    assert!(recover("x", "THROW").await.unwrap(), "the Host's own recovery comes first");
    bridge.shutdown().await.unwrap();
    let _ = std::fs::remove_dir_all(&home);
}
