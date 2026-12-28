//! Subscription web search and page reading for DSH's own `web_search` and
//! `web_fetch` tools. The plugin worker's `web` service picks the source
//! (`cordis/src/js_bridge/web_router.js`); this owner answers its `codexWeb/*`
//! calls, so settings, credentials and requests stay in the host
//! (plugin-web-wiring.js:88–341).
use super::*;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_experimental_codex_subscription::{Subscription, WebFailure};

/// Move an older choice of web sources to DSH's `web` settings.
pub(super) fn migrate(rows: &mut Value) {
    use dsh_experimental_codex_subscription::{preferences::NS, web_settings::{WEB, migrate}};
    let (mut plugin, mut web) = (rows[NS]["value"].clone(), rows[WEB]["value"].clone());
    if !migrate(&mut plugin, &mut web) {
        return;
    }
    for (ns, value) in [(NS, plugin), (WEB, web)] {
        if rows[ns]["value"] != value {
            let revision = rows[ns]["revision"].as_u64().unwrap_or(0);
            rows[ns] = json!({"value": value, "revision": advanced_revision(revision)});
        }
    }
}

/// Keep DSH's own sources that a change to its `web` settings replaces.
pub(super) fn remember(rows: &mut Value, before: &Value) {
    use dsh_experimental_codex_subscription::{preferences::NS, web_settings::remember};
    if let Some(plugin) = rows.get_mut(NS).and_then(|row| row.get_mut("value")).filter(|v| v.is_object()) {
        remember(plugin, before);
    }
}

struct Handler(Arc<Subscription>);

/// Answer the plugin worker's `codexWeb/*` calls. A profile without a worker
/// has no web tools to route.
pub(super) fn install(services: &dsh_cordis::WeakServices, host: Arc<Subscription>) {
    use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade};
    if let Some(bridge) = services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY) {
        bridge.bridge().add_host_service_handler(Arc::new(Handler(host)));
    }
}

impl Handler {
    async fn route(&self) -> Value {
        let prefs = self.0.tool_settings();
        let signed_in = self.0.signed_in().await;
        json!({
            "search": prefs["searchProvider"], "fetch": prefs["fetchProvider"],
            "nativeSearch": prefs["nativeSearch"], "nativeFetch": prefs["nativeFetch"],
            "order": prefs["fetchProviderOrder"], "otherModels": prefs["otherModels"] != "off",
            "searchReady": signed_in && prefs["searchMode"] != "disabled", "fetchReady": signed_in,
        })
    }
    async fn request(&self, search: bool, input: &Value) -> Result<Value, WebFailure> {
        let model = self
            .0
            .web_model(input["provider"].as_str(), input["model"].as_str())
            .await;
        let session = match input["sessionId"].as_str() {
            Some(id) => id.to_owned(),
            None => uuid::Uuid::new_v4().to_string(),
        };
        let text = |key: &str| input[key].as_str().unwrap_or_default();
        if search {
            self.0.web_search(text("query"), &session, &model).await
        } else {
            self.0.web_fetch(text("url"), &session, &model).await
        }
    }
}

#[async_trait]
impl JsHostServiceHandler for Handler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let search = match service {
            "codexWeb/route" => return Ok(Some(self.route().await)),
            "codexWeb/search" => true,
            "codexWeb/fetch" => false,
            _ => return Ok(None),
        };
        // The worker rebuilds a coded `WebError` from this envelope.
        self.request(search, &params).await.map(Some).map_err(
            |WebFailure { code, message }| json!({"code":code,"message":message}).to_string(),
        )
    }
}
