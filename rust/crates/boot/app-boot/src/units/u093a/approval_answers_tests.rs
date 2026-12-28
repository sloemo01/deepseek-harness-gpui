use super::*;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::Agent;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_session::units::u023a::LiveSession;
use dsh_cordis::js_bridge::{EvalScope, JsPluginSpec};
use dsh_interaction_user_approval::units::u009c::ApprovalAgent;
use dsh_prelude::serde_json;
use tokio_util::sync::CancellationToken;

/// Its listener does what `__answer` names; `__first` asks it before the card.
const PLUGIN: &str = r#"
export function apply(ctx, config) {
  const seen = globalThis.__seen ??= [];
  ctx.on('approval/request', async (request, next) => {
    seen.push([config.name, request.agent.id, request.toolName, request.reason]);
    switch (globalThis.__answer?.[config.name]) {
      case 'throw': throw new Error('broken plugin');
      case 'hang': return new Promise(() => {});
      case 'next': return next();
      case 'overrule': await next(); return 'rejected';
      case 'next then hang': await next(); return new Promise(() => {});
      case 'leave': process.exit(3);
      default: return globalThis.__answer?.[config.name];
    }
  }, config.first ? { prepend: true } : undefined);
  ctx.on('user-questions/request', () => { seen.push(['question']); return { answers: [] }; }, { prepend: true });
}
"#;

struct Fixture {
    bridge: Arc<NodeJsBridge>,
    approval: Arc<ApprovalService>,
    agent: Arc<Agent>,
    allowed: Arc<Mutex<HashMap<String, String>>>,
    /// How often the person was asked, and what they answer.
    card: Arc<Mutex<(usize, ApprovalOutcome)>>,
    scope: EvalScope,
    _directory: tempfile::TempDir,
}

impl Fixture {
    async fn new(patience: Duration) -> Self {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("probe.mjs"), PLUGIN).unwrap();
        let session = LiveSession::new(SessionHeader::new(SessionId::from("chat"), 1), Vec::new()).unwrap();
        let agent = Agent::compose(session, AgentOptions::default()).unwrap();
        agent.append_event("turn/start", json!({ "turn": 1 })).unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        let approval = Arc::new(ApprovalService::default());
        let card = Arc::new(Mutex::new((0, ApprovalOutcome::Unavailable)));
        let person = card.clone();
        let _keep = approval.answerers().register(None, false, answerer_fn(move |_, next| {
            let person = person.clone();
            async move {
                let answer = {
                    let mut card = person.lock().unwrap();
                    card.0 += 1;
                    card.1
                };
                if answer == ApprovalOutcome::Unavailable { next().await } else { Ok(answer.into()) }
            }
        }));
        let allowed: Arc<Mutex<HashMap<String, String>>> = Arc::default();
        let rows = allowed.clone();
        install(&bridge, &approval, patience, Arc::new(move || rows.lock().unwrap().clone()));
        let scope = EvalScope::new();
        for (row, first) in [("early", true), ("late", false)] {
            let mut spec = JsPluginSpec::new(row, "./probe.mjs")
                .with_base_url(directory.path().to_string_lossy().into_owned());
            spec.config = json!({ "name": row, "first": first });
            bridge.activate_plugin(&spec, &scope).await.unwrap();
        }
        bridge.push_event("agents/snapshot", json!([{ "id": "chat" }])).await;
        for _ in 0..100 {
            if bridge.listens_to(EVENT) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Self { bridge, approval, agent, allowed, card, scope, _directory: directory }
    }

    fn allow(&self, rows: &[&str]) {
        *self.allowed.lock().unwrap() = rows.iter().map(|row| ((*row).to_owned(), format!("dsh-{row}"))).collect();
    }

    fn person(&self, outcome: ApprovalOutcome) {
        *self.card.lock().unwrap() = (0, outcome);
    }

    async fn plugins(&self, answers: Value) {
        self.bridge
            .eval_expression(&format!("(globalThis.__seen = globalThis.__seen ?? []).length = 0, globalThis.__answer = {answers}, 1"), &self.scope)
            .await
            .unwrap();
    }

    async fn seen(&self) -> Value {
        self.bridge.eval_expression("globalThis.__seen", &self.scope).await.unwrap().into_json()
    }

    /// The outcome, the plugin on record and how often the card was shown.
    async fn ask(&self, tool: &str) -> (ApprovalOutcome, Option<String>, usize) {
        let agent: Arc<dyn ApprovalAgent> = self.agent.clone();
        self.request(ApprovalRequest::new(agent, tool).with_reason("why")).await
    }

    async fn request(&self, request: ApprovalRequest) -> (ApprovalOutcome, Option<String>, usize) {
        let outcome = self.approval.request(request).await.unwrap();
        let record = self.agent.session().events().last().unwrap().clone();
        assert_eq!((record.kind.as_str(), &record.data["outcome"]), ("approval/decided", &json!(outcome.as_str())));
        (outcome, record.data["answeredBy"].as_str().map(str::to_owned), self.card.lock().unwrap().0)
    }
}

use ApprovalOutcome::{AllowedOnce, Rejected, Unavailable};

#[tokio::test]
async fn only_allowed_plugins_answer_around_the_card() {
    let f = Fixture::new(PATIENCE).await;
    f.plugins(json!({ "early": "allowed-once", "late": "allowed-once" })).await;

    // Nobody is allowed: no listener hears of the request.
    f.person(Rejected);
    assert_eq!(f.ask("write").await, (Rejected, None, 1));
    assert_eq!(f.seen().await, json!([]));

    // A plugin that asked to come first decides without the card.
    f.allow(&["early"]);
    f.person(Rejected);
    assert_eq!(f.ask("write").await, (AllowedOnce, Some("dsh-early".into()), 0));
    assert_eq!(f.seen().await, json!([["early", "chat", "write", "why"]]));

    // The other comes after the card: only if nobody decided there.
    f.allow(&["late"]);
    f.plugins(json!({ "late": "allowed-once", "early": "allowed-once" })).await;
    f.person(Rejected);
    assert_eq!(f.ask("write").await, (Rejected, None, 1));
    assert_eq!(f.seen().await, json!([]));
    f.person(Unavailable);
    assert_eq!(f.ask("write").await, (AllowedOnce, Some("dsh-late".into()), 1));

    // Handing on what `next()` gave is no decision of the plugin's own.
    f.allow(&["early", "late"]);
    f.plugins(json!({ "early": "next", "late": "allowed-once" })).await;
    f.person(Unavailable);
    assert_eq!(f.ask("write").await, (AllowedOnce, Some("dsh-late".into()), 1));
    f.person(AllowedOnce);
    assert_eq!(f.ask("write").await, (AllowedOnce, None, 1));
    f.plugins(json!({ "early": "overrule" })).await;
    f.person(AllowedOnce);
    assert_eq!(f.ask("write").await, (Rejected, Some("dsh-early".into()), 1));
    f.bridge.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_plugin_that_gives_no_decision_leaves_the_card_to_the_person() {
    let f = Fixture::new(Duration::from_millis(400)).await;
    f.allow(&["early"]);
    for answer in ["yes", "unavailable", "throw", "hang", "next then hang"] {
        f.plugins(json!({ "early": answer })).await;
        f.person(Rejected);
        assert_eq!(f.ask("write").await, (Rejected, None, 1), "{answer}");
    }

    // A withdrawn request ends the wait at once.
    f.plugins(json!({ "early": "hang" })).await;
    f.person(AllowedOnce);
    let withdrawn = CancellationToken::new();
    withdrawn.cancel();
    let agent: Arc<dyn ApprovalAgent> = f.agent.clone();
    let request = ApprovalRequest::new(agent, "write").with_signal(withdrawn);
    assert_eq!(f.request(request).await, (ApprovalOutcome::Cancelled, None, 0));

    // The worker dies while it is asked.
    f.plugins(json!({ "early": "leave" })).await;
    f.person(Rejected);
    assert_eq!(f.ask("write").await, (Rejected, None, 1));
    f.bridge.shutdown().await.unwrap();
}

#[tokio::test]
async fn control_of_the_mac_is_never_offered_to_plugins() {
    let f = Fixture::new(PATIENCE).await;
    f.allow(&["early", "late"]);
    f.plugins(json!({ "early": "allowed-once", "late": "allowed-once" })).await;
    f.person(Rejected);
    assert_eq!(f.ask("cua_driver_native__click").await, (Rejected, None, 1));
    // The cards for one app and for full control are questions, which stay in
    // the Host: no plugin is told of them.
    assert!(!f.bridge.listens_to("user-questions/request"));
    assert_eq!(f.seen().await, json!([]));
    assert_eq!(serde_json::to_value(f.bridge.listens_to(EVENT)).unwrap(), json!(true));
    f.bridge.shutdown().await.unwrap();
}
