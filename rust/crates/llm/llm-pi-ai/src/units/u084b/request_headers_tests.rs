//! Request headers through a plugin of a real worker.
use super::*;
use dsh_cordis::js_bridge::{EvalScope, JsPluginSpec, NodeJsBridge};
use dsh_cordis::{Plugin, Runtime};
use std::sync::Mutex;

struct Capture(Mutex<Option<Context>>);

#[async_trait::async_trait]
impl Plugin for Capture {
    fn name(&self) -> &'static str {
        "capture"
    }
    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        *self.0.lock().unwrap() = Some(ctx.clone());
        Ok(())
    }
}

const PLUGIN: &str = r#"
export function apply(ctx) {
  ctx.on('llm-pi-ai/request-headers', (request, headers, next) => {
    if (request.model === 'throws') throw new Error('no key');
    if (request.model === 'nothing') return undefined;
    if (request.model === 'leaves') process.exit(3);
    const result = next();
    result.set('X-Purpose', [request.provider, request.baseURL, request.sessionId, request.purpose].join(' '));
    return result;
  });
}
"#;

#[tokio::test]
async fn a_plugin_adds_headers_and_a_failure_ends_the_call() {
    let mut runtime = Runtime::new();
    let capture = Capture(Mutex::default());
    runtime.mount(&capture).await.unwrap();
    let ctx = capture.0.lock().unwrap().clone().unwrap();
    let node = Arc::new(NodeJsBridge::default());
    ctx.provide(JS_BRIDGE_SERVICE_KEY, Arc::new(JsCompatFacade::new(node.clone()))).unwrap();
    let prepare = from_plugins(&ctx);
    let ask = |model: &str| {
        let request = PiAiRequestHeaderContext {
            provider: "acme".into(),
            model: model.into(),
            base_url: "http://acme.test".into(),
            session_id: Some("chat".into()),
            purpose: Some("compaction".into()),
        };
        prepare(request, BTreeMap::from([("x-kept".to_owned(), "yes".to_owned())]))
    };
    assert_eq!(ask("m").await.unwrap().len(), 1, "nobody listens");

    let home = std::env::temp_dir().join(format!("pi-ai-headers-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&home).unwrap();
    let file = home.join("probe.mjs");
    std::fs::write(&file, PLUGIN).unwrap();
    let scope = EvalScope::new().with_cwd(&home).with_dsh_home(&home);
    node.activate_plugin(&JsPluginSpec::new("probe", file.to_string_lossy()), &scope).await.unwrap();
    for _ in 0..100 {
        if node.listens_to(EVENT) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let headers = ask("m").await.unwrap();
    assert_eq!(headers["x-purpose"], "acme http://acme.test chat compaction");
    assert_eq!(headers["x-kept"], "yes");
    assert_eq!(ask("throws").await.unwrap_err(), (HeaderErrorKind::Other, "no key".to_owned()));
    assert_eq!(ask("nothing").await.unwrap_err().0, HeaderErrorKind::TypeError);
    // The worker ends meanwhile: no request goes out without the headers.
    assert!(ask("leaves").await.is_err());
    let _ = std::fs::remove_dir_all(&home);
}
