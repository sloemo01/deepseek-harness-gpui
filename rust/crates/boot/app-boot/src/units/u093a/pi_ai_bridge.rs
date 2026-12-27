//! Provider routes that worker plugins add to the native pi-ai adapter.
//!
//! The registrations live here, in the order they were made: a plugin whose
//! row the worker holds outlives a remount of the adapter, which then gets
//! them again.
use std::sync::{Arc, Mutex};

use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_cordis::{Context, WeakServices};
use dsh_llm_llm::units::u085c::{LLM_RUNTIME_SERVICE_KEY, LlmRuntime};
use dsh_llm_llm_pi_ai::units::u084b::plugin::{
    PI_AI_PROVIDERS_SERVICE_KEY, PiAiProviderRow, PiAiProviderRows, RowsError,
};
use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio::runtime::Handle;

type Rows = Arc<Mutex<Vec<(String, PiAiProviderRow)>>>;

pub struct PiAiProvidersBridgeHandler {
    services: WeakServices,
    rows: Rows,
    /// Listeners of a route change spawn tasks; the blocking channel has no runtime.
    runtime: Handle,
}

fn serve(service: &PiAiProviderRows, rows: &[(String, PiAiProviderRow)]) -> Result<(), RowsError> {
    let rows: Vec<_> = rows.iter().map(|(_, row)| row.clone()).collect();
    service.serve(&rows)
}

impl PiAiProvidersBridgeHandler {
    pub fn new(ctx: &Context) -> dsh_prelude::anyhow::Result<Self> {
        let rows = Rows::default();
        let held = rows.clone();
        ctx.on_service::<PiAiProviderRows>(PI_AI_PROVIDERS_SERVICE_KEY, move |service| {
            let rows = held.lock().expect("pi-ai rows poisoned");
            if rows.is_empty() {
                return;
            }
            if let Err(error) = serve(&service, &rows) {
                dsh_prelude::tracing::error!("llm-pi-ai: routes added by plugins could not be applied: {error}");
            }
        })?;
        Ok(Self { services: ctx.weak_services(), rows, runtime: Handle::current() })
    }

    fn apply(&self, method: &str, params: &Value) -> Result<Value, String> {
        let _runtime = self.runtime.enter();
        let text = |key: &str| params.get(key).and_then(Value::as_str);
        let id = text("id").ok_or("missing registration id")?;
        let mut rows = self.rows.lock().expect("pi-ai rows poisoned");
        let mut next = rows.clone();
        let place = next.iter().position(|(held, _)| held == id);
        if method == "withdraw" {
            let Some(place) = place else {
                return Ok(Value::Null);
            };
            next.remove(place);
        } else {
            let row = PiAiProviderRow {
                provider: text("provider").filter(|name| !name.is_empty()).ok_or("missing provider name")?.to_owned(),
                profile: serde_json::from_value(params.get("profile").cloned().unwrap_or_else(|| json!({})))
                    .map_err(|error| format!("llm-pi-ai: invalid provider profile: {error}"))?,
                entry: text("entry").map(str::to_owned),
            };
            match (method, place) {
                ("register", None) => next.push((id.to_owned(), row)),
                ("replace", Some(place)) => next[place].1 = row,
                _ => return Err(format!("unknown provider registration {id}")),
            }
        }
        let served = match self.services.get::<PiAiProviderRows>(PI_AI_PROVIDERS_SERVICE_KEY) {
            Some(service) => serve(&service, &next),
            None if method == "withdraw" => Ok(()),
            None => return Err("llm-pi-ai: the adapter is not mounted".to_owned()),
        };
        // A withdrawn plugin is gone, whatever the adapter can serve now.
        if served.is_ok() || method == "withdraw" {
            *rows = next;
        }
        match served {
            Ok(()) => {}
            Err(RowsError::Route(error)) => return Ok(json!({ "failure": error.failure })),
            Err(RowsError::Profile(message)) => return Err(message),
        }
        // The plugin may list or ask its route right after this call, ahead of
        // the notice that reaches the worker's model service.
        let llm = self.services.get::<LlmRuntime>(LLM_RUNTIME_SERVICE_KEY);
        Ok(json!({ "routes": llm.map(|llm| super::llm_bridge::routes(&llm)) }))
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for PiAiProvidersBridgeHandler {
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        Some(self.apply(service.strip_prefix("piAiProviders/")?, params))
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match service.strip_prefix("piAiProviders/") {
            Some(method) => self.apply(method, &params).map(Some),
            None => Ok(None),
        }
    }

    fn worker_exited(&self) {
        let _runtime = self.runtime.enter();
        let mut rows = self.rows.lock().expect("pi-ai rows poisoned");
        if std::mem::take(&mut *rows).is_empty() {
            return;
        }
        if let Some(service) = self.services.get::<PiAiProviderRows>(PI_AI_PROVIDERS_SERVICE_KEY)
            && let Err(error) = service.serve(&[])
        {
            dsh_prelude::tracing::error!("llm-pi-ai: routes of a stopped worker could not be withdrawn: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, response::IntoResponse, routing::post};
    use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsBridgeProvider, JsPluginSpec, NodeJsBridge};
    use dsh_cordis::{Plugin, Runtime};
    use dsh_llm_llm::units::u085b::types::{GenerateOptions, StreamChunk};
    use dsh_llm_llm::units::u085c::{LlmAdapter, LlmServicePlugin, LlmStream};
    use dsh_llm_llm_pi_ai::units::u084b::plugin::PiAiPlugin;
    use dsh_prelude::futures::StreamExt;
    use dsh_prelude::tokio;

    /// Leaves two runtimes over its services, each to hold one mount of the adapter.
    struct Mount(LlmRuntime, Arc<NodeJsBridge>, Mutex<Vec<Runtime>>);

    #[dsh_prelude::async_trait]
    impl Plugin for Mount {
        fn name(&self) -> &'static str {
            "mount-pi-ai-bridge"
        }
        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            LlmServicePlugin::new(self.0.clone()).apply(ctx).await?;
            self.1.add_host_service_handler(Arc::new(PiAiProvidersBridgeHandler::new(ctx)?));
            self.1.add_host_service_handler(Arc::new(super::super::llm_bridge::LlmBridgeHandler::new(
                ctx.weak_services(),
                Arc::downgrade(&self.1),
            )));
            self.2.lock().unwrap().extend([ctx.child_runtime(), ctx.child_runtime()]);
            Ok(())
        }
    }

    /// Owns a route that no plugin may take.
    struct Other;

    #[dsh_prelude::async_trait]
    impl LlmAdapter for Other {
        fn stream(&self, _options: GenerateOptions) -> LlmStream {
            dsh_prelude::futures::stream::empty().boxed()
        }
    }

    /// Answers any chat request with the model it was asked for.
    async fn gateway() -> String {
        let answer = |body: String| async move {
            let request: Value = serde_json::from_str(&body).unwrap();
            let chunk = |delta: Value, finish: Value| {
                format!(
                    "data: {}\n\n",
                    json!({ "id": "c", "object": "chat.completion.chunk", "created": 1, "model": request["model"],
                        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] })
                )
            };
            let text = format!("from {}", request["model"].as_str().unwrap());
            let body = chunk(json!({ "role": "assistant", "content": text }), Value::Null)
                + &chunk(json!({}), json!("stop"))
                + "data: [DONE]\n\n";
            ([("content-type", "text/event-stream")], body).into_response()
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, Router::new().route("/v1/chat/completions", post(answer))).await.unwrap();
        });
        format!("http://{address}/v1")
    }

    fn profile(base: &str, name: &str, model: &str) -> Value {
        json!({ "displayName": name, "api": "openai-completions", "baseURL": base, "apiKeyEnv": "CARGO_PKG_VERSION_MAJOR",
            "models": [{ "id": model, "contextWindow": 1024, "maxTokens": 128 }] })
    }

    async fn ask(llm: &LlmRuntime, provider: &str, model: &str) -> Result<String, String> {
        let options: GenerateOptions = serde_json::from_value(json!({
            "provider": provider, "model": model,
            "messages": [{ "id": "m", "role": "user", "content": [{ "type": "text", "text": "hi" }] }],
        }))
        .unwrap();
        let mut stream = llm.stream(options);
        let mut said = String::new();
        while let Some(chunk) = stream.next().await {
            match chunk.map_err(|error| error.to_string())? {
                StreamChunk::TextDelta { text, .. } => said.push_str(&text),
                StreamChunk::Finish { reason, .. } if said.is_empty() => return Err(format!("{reason:?}")),
                _ => {}
            }
        }
        Ok(said)
    }

    /// A plugin's route serves requests of the native adapter, is listed under
    /// its row, can be replaced, and leaves with the plugin. A route that
    /// cannot be served is refused within the call and changes nothing.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_plugin_adds_a_provider_route_to_the_native_adapter() {
        let base = gateway().await;
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("routes.mjs"),
            r#"
export const inject = ['piAiProviders', 'llm'];
export function apply(ctx, { base }) {
  const profile = (name, model) => ({ displayName: name, api: 'openai-completions', baseURL: base, apiKeyEnv: "CARGO_PKG_VERSION_MAJOR",
    models: [{ id: model, contextWindow: 1024, maxTokens: 128 }] });
  const refused = (run) => { try { run(); return 'accepted'; } catch (error) { return [error.code, error.message].filter(Boolean).join(' '); } };
  const team = ctx.piAiProviders.register('team', profile('Team', 'large'));
  const spare = ctx.piAiProviders.register('spare', profile('Spare', 'tiny'));
  spare();
  globalThis.__routes = {
    team, profile,
    listed: ctx.llm.listProviders().map((provider) => provider.id).sort().join(),
    invalid: refused(() => ctx.piAiProviders.register('broken', { ...profile('Broken', 'b'), baseURL: '' })),
    taken: refused(() => ctx.piAiProviders.register('other', profile('Taken', 'b'))),
    withdrawn: refused(() => spare.replace(profile('Spare', 'tiny'))),
  };
}
"#,
        )
        .unwrap();
        let llm = LlmRuntime::new();
        let bridge = Arc::new(NodeJsBridge::default());
        let mut cordis = Runtime::new();
        cordis.mount(&JsBridgeProvider::shared(bridge.clone())).await.unwrap();
        let mount = Mount(llm.clone(), bridge.clone(), Mutex::default());
        cordis.mount(&mount).await.unwrap();
        let mut rows = mount.2.into_inner().unwrap().into_iter();
        let (mut before, mut after) = (rows.next().unwrap(), rows.next().unwrap());
        let own = |name: &str| {
            PiAiPlugin::new(serde_json::from_value(json!({ "providers": { "own": profile(&base, name, "mine") } })).unwrap()).unwrap()
        };
        let _other = llm.register_adapter(&["other".to_owned()], Arc::new(Other)).unwrap();
        before.mount(&own("Own")).await.unwrap();

        let mut scope = EvalScope::new();
        scope.service_names.extend([PI_AI_PROVIDERS_SERVICE_KEY.into(), "llm".into()]);
        let mut spec = JsPluginSpec::new("routes", "./routes.mjs")
            .with_base_url(directory.path().to_string_lossy().into_owned());
        spec.config = json!({ "base": base });
        let plugin = bridge.activate_plugin(&spec, &scope).await.unwrap().activation_id;

        let served = || {
            let mut ids: Vec<_> = llm.list_providers().into_iter().map(|provider| provider.id).collect();
            ids.sort();
            ids.join(",")
        };
        assert_eq!(served(), "other,own,team");
        assert_eq!(ask(&llm, "team", "large").await.unwrap(), "from large");
        assert_eq!(ask(&llm, "own", "mine").await.unwrap(), "from mine");
        let refused = bridge.eval_expression("[__routes.invalid, __routes.withdrawn, __routes.taken, __routes.listed]", &scope).await.unwrap().into_json();
        assert!(refused[0].as_str().unwrap().contains("empty baseURL"), "{refused}");
        assert!(refused[1].as_str().unwrap().contains("withdrawn"), "{refused}");
        assert_eq!(refused[2], json!("DUPLICATE_ADAPTER an adapter for provider \"other\" is already registered"));
        // The plugin sees its routes right after it registered them.
        assert_eq!(refused[3], json!("other,own,team"));
        let listed = |provider: &str| {
            let entry = llm.list_configurable_providers().into_iter().find(|entry| entry.provider == provider);
            entry.map(|entry| (entry.display_name, entry.settings_ns, entry.settings_path))
        };
        assert_eq!(listed("own"), Some(("Own".into(), "llm-pi-ai".into(), vec!["providers".into(), "own".into()])));
        assert_eq!(listed("team"), Some(("Team".into(), "routes".into(), vec![])));

        bridge.eval_expression("void __routes.team.replace(__routes.profile('Team 2', 'huge'))", &scope).await.unwrap();
        assert_eq!(ask(&llm, "team", "huge").await.unwrap(), "from huge");
        assert_eq!(listed("team").unwrap().0, "Team 2");

        // A changed configuration mounts the adapter anew, with the plugin's route.
        before.shutdown().await;
        assert_eq!(served(), "other");
        after.mount(&own("Own 2")).await.unwrap();
        assert_eq!(served(), "other,own,team");
        assert_eq!(ask(&llm, "team", "huge").await.unwrap(), "from huge");

        bridge.dispose_plugin(&plugin).await.unwrap();
        assert_eq!(served(), "other,own");
        assert_eq!(listed("team"), None);
        after.shutdown().await;
        cordis.shutdown().await;
    }
}
