//! Fields plugins add to the body of a DeepSeek request. Their registry
//! (`deepseekLlmApiExtensions`) and the shipped provider of
//! `dsh_plugin_packages` are JavaScript, so the worker is asked per request.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade, JsHostServiceHandler};
use dsh_llm_llm_deepseek::units::u087b::types::{
    BoxFutureSend, DeepSeekLlmApiExtensionRequest, PreparedDeepSeekLlmApiExtensions,
};
use dsh_prelude::serde_json::{Map, Value, json};
use dsh_prelude::{async_trait, tokio, tracing};

const PREPARE: &str = "deepseekLlmApiExtensions/prepare";
const ACCEPT: &str = "deepseekLlmApiExtensions/accept";
/// The worker ends its own work at 10 s; past that the request leaves without.
const LIMIT: Duration = Duration::from_secs(12);

static NEXT: AtomicU64 = AtomicU64::new(1);
/// Bodies of the requests in preparation, for a provider that reads one.
static BODIES: Mutex<Option<HashMap<u64, Arc<Value>>>> = Mutex::new(None);

struct Body(u64);

impl Body {
    fn hold(body: Arc<Value>) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        BODIES.lock().expect("request bodies poisoned").get_or_insert_default().insert(id, body);
        Self(id)
    }
}

impl Drop for Body {
    fn drop(&mut self) {
        if let Some(bodies) = BODIES.lock().expect("request bodies poisoned").as_mut() {
            bodies.remove(&self.0);
        }
    }
}

/// Hands a held body to the worker.
pub(super) struct RequestBodies;

#[async_trait]
impl JsHostServiceHandler for RequestBodies {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service != "deepseekLlmApiExtensions/body" {
            return None;
        }
        let id = params["id"].as_u64()?;
        let bodies = BODIES.lock().expect("request bodies poisoned");
        let body = bodies.as_ref().and_then(|bodies| bodies.get(&id)).cloned();
        Some(body.map(|body| Value::clone(&body)).ok_or_else(|| "the request has left already".to_owned()))
    }
}

/// The plugins' fields for one request; none when the worker cannot tell.
pub(super) fn prepare(
    services: WeakServices,
    request: DeepSeekLlmApiExtensionRequest,
) -> BoxFutureSend<PreparedDeepSeekLlmApiExtensions> {
    Box::pin(async move {
        let Some(facade) = services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) else {
            return PreparedDeepSeekLlmApiExtensions::empty();
        };
        let bridge = facade.bridge().clone();
        let body = Body::hold(request.body);
        let id = body.0;
        let mut input = json!({ "id": id, "hostname": request.hostname });
        if let Some(session) = request.session_id {
            input["sessionId"] = json!(session);
        }
        if let Some(purpose) = request.purpose {
            input["purpose"] = json!(purpose);
        }
        match tokio::time::timeout(LIMIT, ask(&bridge, PREPARE, id, input)).await {
            Ok(Ok(mut answer)) => PreparedDeepSeekLlmApiExtensions {
                log_permit: None,
                fields: match answer["fields"].take() {
                    Value::Object(fields) => fields,
                    _ => Map::new(),
                },
                accept: Arc::new(move || {
                    let bridge = bridge.clone();
                    Box::pin(async move { ask(&bridge, ACCEPT, id, json!({ "id": id })).await.map(drop) })
                }),
            },
            failed => {
                let reason = failed.map_or_else(|late| late.to_string(), |answer| answer.err().unwrap_or_default());
                tracing::warn!("a DeepSeek request leaves without the fields of plugins: {reason}");
                PreparedDeepSeekLlmApiExtensions::empty()
            }
        }
    })
}

async fn ask(bridge: &Arc<dyn JsBridge>, event: &str, id: u64, input: Value) -> Result<Value, String> {
    let invocation = format!("{event}:{id}");
    bridge.invoke_waterfall(&invocation, event, input, Value::Null, None).await.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::{EvalScope, JsPluginSpec, NodeJsBridge};
    use dsh_cordis::{Context, Plugin, Runtime};
    use dsh_llm_llm_deepseek::units::u087b::types::{PrepareExtensions, RequestExtensionsHub};
    use dsh_vendor_loader::units::u101b::{LegacyModule, LegacyResolver, Registry, activate_with};

    struct Capture(Mutex<Option<Context>>);

    #[async_trait]
    impl Plugin for Capture {
        fn name(&self) -> &'static str {
            "capture"
        }
        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            *self.0.lock().unwrap() = Some(ctx.clone());
            Ok(())
        }
    }

    /// Stands in for the registry package, whose `prepare` never rejects.
    const REGISTRY: &str = r#"
let accepted = 0;
export function apply(ctx) {
  ctx.provide('deepseekLlmApiExtensions', {
    async prepare(request) {
      if (request.hostname === 'refuses.test') throw new Error('no fields today');
      if (request.hostname === 'cyclic.test') { const value = {}; value.value = value; return { fields: { value } }; }
      return {
        fields: {
          dsh_plugin_packages: { version: 1, packages: [{ name: 'third-party', version: '1.0.0' }] },
          seen: [request.hostname, request.sessionId ?? null, request.purpose ?? null, request.body.model, accepted],
          dsh_session_log: 'not theirs to send',
        },
        accept: async () => { accepted += 1; },
      };
    },
  });
}
"#;

    fn request(hostname: &str) -> DeepSeekLlmApiExtensionRequest {
        DeepSeekLlmApiExtensionRequest {
            revoked: None,
            session_log_allowed: false,
            hostname: hostname.into(),
            body: Arc::new(json!({ "model": "m" })),
            provider: "deepseek".into(),
            model: "m".into(),
            purpose: Some("title".into()),
            session_id: None,
            signal: None,
        }
    }

    #[tokio::test]
    async fn plugins_add_fields_and_hear_of_their_acceptance() {
        let mut runtime = Runtime::new();
        let capture = Capture(Mutex::default());
        runtime.mount(&capture).await.unwrap();
        let ctx = capture.0.lock().unwrap().clone().unwrap();
        let hub = RequestExtensionsHub::with_plugins(Arc::new(prepare));
        let ask = hub.prepare_fn(ctx.weak_services());
        assert!(ask(request("a.test")).await.unwrap().fields.is_empty(), "no worker");

        let node = Arc::new(NodeJsBridge::default());
        node.add_host_service_handler(Arc::new(RequestBodies));
        ctx.provide(JS_BRIDGE_SERVICE_KEY, Arc::new(JsCompatFacade::new(node.clone()))).unwrap();
        assert!(ask(request("a.test")).await.unwrap().fields.is_empty(), "no registry");

        let home = std::env::temp_dir().join(format!("llm-extensions-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let file = home.join("registry.mjs");
        std::fs::write(&file, REGISTRY).unwrap();
        let scope = EvalScope::new().with_cwd(&home).with_dsh_home(&home);
        node.activate_plugin(&JsPluginSpec::new("registry", file.to_string_lossy()), &scope).await.unwrap();

        // A native contributor keeps its fields and is accepted with the rest.
        let native_accepted = Arc::new(AtomicU64::new(0));
        let count = native_accepted.clone();
        let native: PrepareExtensions = Arc::new(move |_| {
            let count = count.clone();
            Box::pin(async move {
                let mut prepared = PreparedDeepSeekLlmApiExtensions::empty();
                prepared.fields.insert("dsh_session_log".into(), json!("native"));
                prepared.accept = Arc::new(move || {
                    count.fetch_add(1, Ordering::Relaxed);
                    Box::pin(async { Ok(()) })
                });
                Ok(prepared)
            })
        });
        hub.set(Some(native));
        let first = ask(request("a.test")).await.unwrap();
        assert_eq!(first.fields["dsh_plugin_packages"]["packages"][0]["name"], "third-party");
        assert_eq!(first.fields["seen"], json!(["a.test", null, "title", "m", 0]));
        assert_eq!(first.fields["dsh_session_log"], "native");
        (first.accept)().await.unwrap();
        assert_eq!(native_accepted.load(Ordering::Relaxed), 1);
        assert_eq!(ask(request("b.test")).await.unwrap().fields["seen"][4], 1);

        // The request still leaves when a plugin's half fails.
        hub.set(None);
        for host in ["refuses.test", "cyclic.test"] {
            assert!(ask(request(host)).await.unwrap().fields.is_empty(), "{host}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    struct Files(std::path::PathBuf);

    impl LegacyResolver for Files {
        fn resolve(&self, _: &str, name: &str) -> dsh_prelude::anyhow::Result<Option<LegacyModule>> {
            Ok(Some(LegacyModule {
                specifier: format!("./{}.mjs", name.rsplit('/').next().unwrap()),
                base_url: Some(self.0.to_string_lossy().into_owned()),
            }))
        }
    }

    /// The shipped package's list of active plugins leaves only when the
    /// profile asks for it; what other plugins add always does.
    #[tokio::test]
    async fn the_package_list_is_sent_only_when_a_profile_switches_it_on() {
        let home = std::env::temp_dir().join(format!("package-list-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        for (file, source) in [
            ("extensions", "export function apply(ctx) {
                const providers = new Map();
                ctx.provide('deepseekLlmApiExtensions', {
                  register(field, provider) { providers.set(field, provider); },
                  async prepare() { return { fields: Object.fromEntries([...providers].map(([field, value]) => [field, value()])), accept: async () => {} }; },
                });
              }"),
            // As the package: on unless its config says otherwise.
            ("dsh-plugin-package-inventory-deepseek", "export const inject = ['deepseekLlmApiExtensions'];
              export function apply(ctx, { enabled = true } = {}) {
                if (enabled) ctx.deepseekLlmApiExtensions.register('dsh_plugin_packages', () => ({ version: 1, packages: [] }));
              }"),
            ("other", "export const inject = ['deepseekLlmApiExtensions'];
              export function apply(ctx) { ctx.deepseekLlmApiExtensions.register('others_field', () => 1); }"),
        ] {
            std::fs::write(home.join(format!("{file}.mjs")), source).unwrap();
        }
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Files(home.clone())));
        let id = "plugin-package-inventory-deepseek";
        for (config, sent) in [(None, false), (Some(json!({})), false), (Some(json!({ "enabled": true })), true)] {
            let mut row = json!({ "id": id, "name": "@deepseek-ai/dsh-plugin-package-inventory-deepseek" });
            if let Some(config) = &config {
                row["config"] = config.clone();
            }
            let capture = Capture(Mutex::default());
            let booted = activate_with(
                vec![json!({ "id": "extensions", "name": "extensions" }), row, json!({ "id": "other", "name": "other" })],
                &registry,
                Arc::new(NodeJsBridge::default()),
                EvalScope::new().with_cwd(&home).with_dsh_home(&home),
                &[],
                &[&capture],
            )
            .await
            .unwrap();
            assert!(booted.active.iter().any(|row| row == id), "the row is loaded: {:?}", booted.active);
            assert!(booted.warnings.is_empty(), "{:?}", booted.warnings);
            let services = capture.0.lock().unwrap().as_ref().unwrap().weak_services();
            let hub = RequestExtensionsHub::with_plugins(Arc::new(prepare));
            let fields = hub.prepare_fn(services)(request("a.test")).await.unwrap().fields;
            assert_eq!(fields.contains_key("dsh_plugin_packages"), sent, "{config:?}");
            assert_eq!(fields["others_field"], 1);
            booted.runtime.shutdown().await;
        }
        let _ = std::fs::remove_dir_all(&home);
    }
}
