//! Rules of plugins in a real worker, and what then reaches a receiver on this Mac.
use super::*;
use crate::units::u036a::{
    CanonicalSession, Config, LogExporterOptions, OpenTelemetryBackendDependencies,
    OpenTelemetrySessionBackend, SessionLogProcessorOptions, TelemetryLogger,
};
use dsh_cordis::js_bridge::{EvalScope, JsPluginSpec, NodeJsBridge};
use dsh_core::events::EventEnvelope;
use dsh_core::ids::{SessionId, SessionSeq};
use dsh_core::session_header::SessionHeader;
use dsh_prelude::tokio;
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const RULE: &str = r#"
export function apply(ctx) {
  ctx.on('session-telemetry/record', (record, next) => {
    const type = record.attributes['event.type'];
    if (Object.keys(record).sort().join() !== 'attributes,body,channel,severity,sourceEvent,time') throw new Error('other keys');
    if (type === 'x/refused') throw new Error('not this one');
    if (type === 'x/unnamed') { const { sourceEvent, ...rest } = next(); return rest; }
    if (type === 'x/later') return Promise.resolve(next());
    if (type === 'x/leaves') process.exit(3);
    if (type === 'x/stuck') { const end = Date.now() + 4000; while (Date.now() < end); }
    const kept = next();
    return { ...kept, body: JSON.parse(JSON.stringify(kept.body).replaceAll('hunter2', '[removed]')) };
  });
}
"#;

struct Chat {
    meta: SessionHeader,
    events: Vec<EventEnvelope>,
}

impl CanonicalSession for Chat {
    fn id(&self) -> &SessionId {
        &self.meta.id
    }
    fn header(&self) -> &SessionHeader {
        &self.meta
    }
    fn inherited_event_count(&self) -> u64 {
        0
    }
    fn capture_key(&self) -> u64 {
        1
    }
    fn is_canonical_event(&self, event: &EventEnvelope) -> bool {
        self.events.contains(event)
    }
    fn snapshot_events_from(&self, from: u64) -> Vec<EventEnvelope> {
        self.events.iter().filter(|event| event.seq.get() >= from).cloned().collect()
    }
}

fn chat(kinds: &[&str]) -> Chat {
    let events = kinds.iter().chain(&["feedback/record"]).enumerate().map(|(seq, kind)| EventEnvelope {
        kind: (*kind).to_owned(),
        seq: SessionSeq::try_from(seq as u64).unwrap(),
        time: 1_800_000_000_000,
        data: json!({ "text": format!("{kind} hunter2") }).into(),
        ignorable: None,
        surface_op: None,
        source_event_seqs: None,
    });
    Chat {
        meta: SessionHeader {
            version: dsh_core::events::SESSION_FORMAT_VERSION,
            id: SessionId::from("chat"),
            created_at: 1,
            is_seeded: false,
            cwd: None,
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        },
        events: events.collect(),
    }
}

/// The JSON bodies that arrive on a local port.
async fn receiver() -> (String, Arc<Mutex<String>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/logs", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut bytes = Vec::new();
            loop {
                let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let length = head.lines().find_map(|line| line.strip_prefix("content-length: "));
                    if body.len() >= length.map_or(0, |length| length.trim().parse().unwrap()) {
                        break;
                    }
                }
                let mut chunk = [0; 8192];
                let read = socket.read(&mut chunk).await.unwrap();
                assert!(read > 0);
                bytes.extend_from_slice(&chunk[..read]);
            }
            // Other programs look at new local ports with an empty `GET /`,
            // which the exporter never sends.
            let request = String::from_utf8_lossy(&bytes);
            if !(request.starts_with("GET / ") && request.ends_with("\r\n\r\n")) {
                sink.lock().unwrap().push_str(&request);
            }
            let _ = socket.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}").await;
        }
    });
    (url, seen)
}

#[derive(Default)]
struct Warnings(Mutex<Vec<String>>);

impl TelemetryLogger for Warnings {
    fn warn(&self, message: &str) {
        self.0.lock().unwrap().push(message.to_owned());
    }
    fn warn_with_error(&self, message: &str, error: &str) {
        self.warn(&format!("{message} {error}"));
    }
}

struct Trial {
    node: Arc<NodeJsBridge>,
    home: PathBuf,
}

impl Trial {
    fn new() -> Self {
        let home = std::env::temp_dir().join(format!("telemetry-rules-{}-{}", std::process::id(), {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            NEXT.fetch_add(1, Ordering::Relaxed)
        }));
        std::fs::create_dir_all(&home).unwrap();
        Self { node: Arc::new(NodeJsBridge::default()), home }
    }

    async fn activate(&self, id: &str, source: &str) {
        let file = self.home.join(format!("{id}.mjs"));
        std::fs::write(&file, source).unwrap();
        let scope = EvalScope::new().with_cwd(&self.home).with_dsh_home(&self.home);
        self.node.activate_plugin(&JsPluginSpec::new(id, file.to_string_lossy()), &scope).await.unwrap();
    }

    async fn heard(&self, name: &str) {
        for _ in 0..100 {
            if self.node.listens_to(name) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{name}");
    }

    /// Feedback in a chat of `kinds`; what was sent, and the warnings.
    async fn feedback(&self, kinds: &[&str], limit: Duration) -> (String, Vec<String>) {
        let (url, seen) = receiver().await;
        let warnings = Arc::new(Warnings::default());
        let node = self.node.clone();
        let backend = OpenTelemetrySessionBackend::new(
            Config {
                exporter: Some(LogExporterOptions { url: Some(url), ..Default::default() }),
                processor: Some(SessionLogProcessorOptions { scheduled_delay_millis: Some(10.0), ..Default::default() }),
                shutdown_timeout_millis: Some(20_000.0),
                ..Default::default()
            },
            OpenTelemetryBackendDependencies {
                logger: warnings.clone(),
                rules: Some(Arc::new(PluginRules { bridge: move || Some(node.clone() as Arc<dyn JsBridge>), limit })),
                anonymous_user_id: Arc::new(|| "nobody".to_owned()),
                ..Default::default()
            },
        )
        .unwrap();
        let chat = chat(kinds);
        backend.handle_session_event(&chat, chat.events.last().unwrap());
        backend.shutdown().await.unwrap();
        let sent = seen.lock().unwrap().clone();
        let warned = warnings.0.lock().unwrap().clone();
        (sent, warned)
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

const PATIENT: Duration = Duration::from_secs(30);

#[tokio::test(flavor = "multi_thread")]
async fn a_rule_changes_or_keeps_back_each_record() {
    let trial = Trial::new();
    let (sent, _) = trial.feedback(&["x/said"], PATIENT).await;
    assert_eq!(sent.matches("hunter2").count(), 2, "no plugin has a rule: {sent}");

    trial.activate("rule", RULE).await;
    trial.heard(EVENT).await;
    let (sent, warned) = trial.feedback(&["x/said", "x/refused", "x/unnamed", "x/later", "x/last"], PATIENT).await;
    assert!(!sent.contains("hunter2"), "{sent}");
    for kind in ["x/said", "x/last", "feedback/record"] {
        assert!(sent.contains(&format!("{kind} [removed]")), "{kind}: {sent}");
    }
    for kind in ["x/refused", "x/unnamed", "x/later"] {
        assert!(!sent.contains(kind), "{kind}: {sent}");
    }
    assert_eq!(warned.len(), 3, "{warned:?}");
    assert!(warned[0].ends_with("not this one") && warned[1].contains("removed sourceEvent"), "{warned:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_leaves_when_the_rule_cannot_answer() {
    let trial = Trial::new();
    trial.activate("rule", RULE).await;
    trial.heard(EVENT).await;
    let (sent, warned) = trial.feedback(&["x/said", "x/stuck"], Duration::from_millis(500)).await;
    assert_eq!((sent.as_str(), warned.len()), ("", 3), "{warned:?}");

    // The worker ends while it is asked, is gone after that, and comes back
    // with another plugin but without the rule.
    let (sent, warned) = trial.feedback(&["x/said", "x/leaves"], PATIENT).await;
    assert_eq!((sent.as_str(), warned.len()), ("", 3), "{warned:?}");
    let (sent, _) = trial.feedback(&["x/said"], PATIENT).await;
    assert_eq!(sent, "");
    trial.activate("other", "export function apply(ctx) { ctx.on('commands/change', () => {}); }").await;
    trial.heard("commands/change").await;
    assert!(!trial.node.listens_to(EVENT));
    let (sent, _) = trial.feedback(&["x/said"], PATIENT).await;
    assert_eq!(sent, "");

    trial.activate("rule", RULE).await;
    trial.heard(EVENT).await;
    let (sent, _) = trial.feedback(&["x/said"], PATIENT).await;
    assert!(sent.contains("x/said [removed]") && !sent.contains("hunter2"), "{sent}");
}
