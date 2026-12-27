//! Synthetic state only. Never open the recovery domain, scan Sessions, or
//! construct the production service: even an empty real decision pumps its queue.
use super::*;
use dsh_boot_app_boot::units::u093a::remote_service_bridge::{
    RemoteServiceBridge, RemoteServiceBridgeProvider,
};
use dsh_cordis::{
    Runtime,
    js_bridge::{JsBridgePlugin, JsBridgeProvider, JsPluginSpec, NodeJsBridge},
};
use serde_json::Value;
use std::{path::Path, time::Duration};
use tokio::sync::watch;

struct Synthetic {
    decisions: Mutex<Vec<Decision>>,
    view: watch::Sender<Value>,
}
impl Owner for Synthetic {
    fn live(&self) -> bool {
        true
    }
    fn watch_view(&self) -> BoxStream<'static, Value> {
        let mut rx = self.view.subscribe();
        async_stream::stream! {
            loop {
                let view = rx.borrow_and_update().clone();
                yield view;
                if rx.changed().await.is_err() { return; }
            }
        }
        .boxed()
    }
    fn apply_decision(self: Arc<Self>, decision: Decision) {
        assert!(decision.resume.is_empty());
        self.decisions.lock().unwrap().push(decision);
        self.view.send_modify(|view| view["items"] = json!([]));
    }
}

// Limit isolation to this test: the bridge consults the process home for its
// script cache before it sees the EvalScope. A successful zero-test child is
// not sufficient: the last native assertions must also have run.
#[tokio::test]
async fn isolated_worker_watches_and_dismisses_only_synthetic_recovery_items() {
    const CHILD: &str = "DSH_RECOVERY_PROBE";
    let name = format!(
        "{}::isolated_worker_watches_and_dismisses_only_synthetic_recovery_items",
        module_path!().split_once("::").unwrap().1
    );
    if std::env::var(CHILD).as_deref() == Ok(name.as_str()) {
        let root = std::env::current_dir().unwrap();
        assert_eq!(
            std::fs::canonicalize(std::env::var_os("DSH_HOME").unwrap()).unwrap(),
            root
        );
        tokio::time::timeout(Duration::from_secs(35), worker(&root))
            .await
            .expect("worker probe stalled");
        std::fs::write(root.join("completed"), name).unwrap();
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", &name])
        .current_dir(temp.path())
        .env_clear()
        .env(CHILD, &name)
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", temp.path())
        .env("DSH_HOME", temp.path())
        .env("TMPDIR", temp.path())
        .env("NODE_COMPILE_CACHE", temp.path().join("cache"))
        .kill_on_drop(true);
    let status = tokio::time::timeout(Duration::from_secs(50), child.status())
        .await
        .unwrap()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        std::fs::read_to_string(temp.path().join("completed")).unwrap(),
        name
    );
}

async fn worker(root: &Path) {
    let source = root.join("recovery-observer.mjs");
    std::fs::write(
        &source,
        r#"
export const inject = ['sessionAutoResume'];
export async function apply(ctx) {
  const service = ctx.sessionAutoResume;
  const control = new AbortController();
  const frames = service.watch(control.signal);
  const first = await frames.next();
  if (first.done || first.value.items[0].sessionId !== 'fixture') throw Error('wrong baseline');
  const result = service.decide({ resume: [], dismiss: ['fixture'] });
  if (result !== undefined) throw Error('decide must be synchronous void');
  const second = await frames.next();
  if (second.done || second.value.items.length !== 0) throw Error('not dismissed');
  const pending = frames.next();
  control.abort();
  try {
    if (!(await pending).done) throw Error('unexpected frame after abort');
  } catch (error) {
    if (error?.name !== 'AbortError' && error !== control.signal.reason) throw error;
  }
  const another = service.watch(new AbortController().signal);
  if ((await another.next()).done) throw Error('missing reopened stream');
  await another.return();
  ctx.provide('observedRecovery', { dismissed: true });
}
"#,
    )
    .unwrap();
    let mut app = Runtime::new();
    let node = Arc::new(NodeJsBridge::default());
    app.mount(&JsBridgeProvider::new(node.clone()))
        .await
        .unwrap();
    // No gateway is installed: neither call may park waiting for one.
    app.mount(&RemoteServiceBridgeProvider {
        bridge: node,
        service: Arc::new(RemoteServiceBridge::default()),
    })
    .await
    .unwrap();
    let owner = Arc::new(Synthetic {
        decisions: Mutex::new(Vec::new()),
        view: watch::channel(json!({
            "previousRun":"settled", "selectionLimit":10, "earlierRuns":[],
            "items":[{"sessionId":"fixture", "status":"awaiting-decision"}]
        }))
        .0,
    });
    let services = app.weak_services();
    connect(&services, owner.clone()).await.unwrap();
    assert!(app.get::<JsServiceValue>(SERVICE).is_none());
    app.mount(&Row(Link::default())).await.unwrap();
    assert!(app.get::<JsServiceValue>(SERVICE).is_none());
    connect(&services, owner.clone()).await.unwrap();
    let binding = services.get::<Binding>(BINDING).unwrap();
    assert!((binding.decide)(json!({"dismiss":["fixture"]})).is_err());
    assert!(owner.decisions.lock().unwrap().is_empty());
    let consumer = JsBridgePlugin::new(JsPluginSpec::new(
        "observe-recovery",
        source.to_string_lossy(),
    ));
    app.mount(&consumer).await.unwrap();
    assert_eq!(
        app.get::<JsServiceValue>("observedRecovery").unwrap().0,
        json!({"dismissed":true})
    );
    // Both iterator cancellation and explicit return release their subscriptions.
    tokio::time::timeout(Duration::from_secs(5), owner.view.closed())
        .await
        .unwrap();
    assert_eq!(
        *owner.decisions.lock().unwrap(),
        [Decision {
            resume: vec![],
            dismiss: vec!["fixture".into()],
            acknowledge: None,
        }]
    );
    app.shutdown().await;
    assert!(binding.lifetime.is_cancelled());
    assert!(services.get::<Binding>(BINDING).is_none());
}
