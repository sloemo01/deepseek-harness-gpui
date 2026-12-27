//! Cordis plugin half of `packages/web/web`: the `web` service seam.
//!
//! The TypeScript row registers `WebRuntime` as `ctx.web` and emits
//! `web/providers-changed` through `ctx.events` on every registry mutation.
//! The native host provides the runtime under the same service key and forwards
//! the runtime's own notification to the Cordis event plane.

use std::sync::Arc;

use dsh_cordis::events::{EVENT_PLANE_SERVICE_KEY, EventPlane};
use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};

use super::units::u109b::{Volatile, WebRuntime, WebRuntimeConfig};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "web";

/// Service key the oracle's `super(ctx, 'web')` publishes.
pub const WEB_SERVICE_KEY: &str = "web";

/// Payload-free registry mutation notification.
pub const PROVIDERS_CHANGED_EVENT: &str = "web/providers-changed";

/// Config for the web seam.
///
/// `searchProvider` / `fetchProvider` pin which provider wins for each
/// capability; both are optional (a single registered usable provider
/// auto-selects). Each operation reads the current value, so a settings change
/// applies to the next search or fetch without remounting the service.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebConfig {
    /// Explicit search provider id.
    pub search_provider: Option<String>,
    /// Explicit fetch provider id.
    pub fetch_provider: Option<String>,
}

impl WebConfig {
    /// Parse one row's `config` object, the settings surface `WebRuntime.Config` declares.
    ///
    /// # Errors
    /// The schemastery-shaped field type error when a declared id is not a string.
    pub fn from_value(value: &Value) -> Result<Self> {
        Ok(Self {
            search_provider: optional_string(value, "searchProvider")?,
            fetch_provider: optional_string(value, "fetchProvider")?,
        })
    }
}

fn optional_string(value: &Value, field: &str) -> Result<Option<String>> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(other) => Err(anyhow!(
            "$.{field} expected string but got {}",
            display_json(other)
        )),
    }
}

fn display_json(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!("{value:?}"),
        Value::Array(values) => values.len().to_string(),
        Value::Object(_) => "object".into(),
    }
}

/// The `web` service row.
pub struct WebPlugin {
    config: WebConfig,
}

impl WebPlugin {
    pub fn new(config: WebConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl Plugin for WebPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let runtime = Arc::new(WebRuntime::new(WebRuntimeConfig {
            search_provider: Volatile::new(self.config.search_provider.clone()),
            fetch_provider: Volatile::new(self.config.fetch_provider.clone()),
        }));
        // The oracle dispatches `web/providers-changed` on `ctx.events` with no
        // arguments and logs each listener failure without vetoing the mutation.
        // The Remote forwarder resolves every forwarded event as `Vec<Value>`, so
        // the payload type must match or the shared event plane panics.
        if let Some(plane) = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
            let event = plane.event::<Vec<Value>>(PROVIDERS_CHANGED_EVENT);
            let unsubscribe = runtime.on_providers_changed(Arc::new(move || {
                if let Err(error) = event.emit(&Vec::new()) {
                    dsh_prelude::tracing::warn!("web: a web/providers-changed listener failed: {error}");
                }
            }));
            ctx.effect(move || async move { unsubscribe() })?;
        }
        ctx.provide(WEB_SERVICE_KEY, runtime)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_cordis::events::EventError;
    use dsh_prelude::serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::units::u109b::{
        CancellationToken, FetchProvider, FetchResult, SearchProvider, SearchRequest, SearchResult,
        WebBody, WebError,
    };

    struct TestSearch;

    #[async_trait]
    impl SearchProvider for TestSearch {
        fn id(&self) -> &str {
            "configured-search"
        }

        async fn search(
            &self,
            _request: SearchRequest<'_>,
            _cancellation: &CancellationToken,
        ) -> Result<SearchResult, WebError> {
            Ok(SearchResult {
                content: None,
                sources: Vec::new(),
                truncated: false,
            })
        }
    }

    struct TestFetch;

    #[async_trait]
    impl FetchProvider for TestFetch {
        fn id(&self) -> &str {
            "auto-fetch"
        }

        async fn fetch(
            &self,
            url: &str,
            _cancellation: &CancellationToken,
        ) -> Result<FetchResult, WebError> {
            Ok(FetchResult {
                url: url.into(),
                status_code: 200,
                body: WebBody::Text {
                    content: String::new(),
                },
                truncated: false,
            })
        }
    }

    struct ProvidersChangedProbe {
        // Typed exactly as the Remote forwarder resolves forwarded events, so a
        // payload-type mismatch with the plugin panics here instead of at app boot.
        event: Arc<dsh_cordis::events::Event<Vec<Value>>>,
        count: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl Plugin for ProvidersChangedProbe {
        fn name(&self) -> &'static str {
            "web-providers-changed-probe"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            let count = self.count.clone();
            self.event.on(ctx, false, move |input: &Vec<Value>| {
                assert!(input.is_empty(), "web/providers-changed carries no arguments");
                count.fetch_add(1, Ordering::SeqCst);
                Ok::<(), EventError>(())
            })?;
            Ok(())
        }
    }

    #[test]
    fn config_parses_optional_provider_ids() {
        assert_eq!(
            WebConfig::from_value(&json!({})).unwrap(),
            WebConfig::default()
        );
        assert_eq!(
            WebConfig::from_value(&json!({"searchProvider": "a", "fetchProvider": null})).unwrap(),
            WebConfig {
                search_provider: Some("a".into()),
                fetch_provider: None,
            }
        );
        assert_eq!(
            WebConfig::from_value(&json!({"fetchProvider": 7}))
                .unwrap_err()
                .to_string(),
            "$.fetchProvider expected string but got 7"
        );
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[test]
    fn plugin_publishes_the_web_service_with_the_configured_selection() {
        block_on(async {
        let mut runtime = Runtime::new();
        runtime
            .mount(&WebPlugin::new(WebConfig {
                search_provider: Some("configured-search".into()),
                fetch_provider: None,
            }))
            .await
            .unwrap();
        let web = runtime
            .get::<WebRuntime>(WEB_SERVICE_KEY)
            .expect("web service is published");
        // The configured id wins only once a provider with that id is registered.
        assert_eq!(
            web.select_search_provider(None)
                .err()
                .expect("no configured provider is registered")
                .code,
            "WEB_PROVIDER_CONFIGURED_MISSING"
        );
        let registration = web
            .register_search_provider(Arc::new(TestSearch))
            .expect("first registration succeeds");
        assert_eq!(
            web.select_search_provider(Some("deepseek-official"))
                .expect("configured provider wins regardless of route")
                .id(),
            "configured-search"
        );
        drop(registration);
        assert_eq!(
            web.select_fetch_provider()
                .err()
                .expect("no fetch provider is registered")
                .code,
            "WEB_PROVIDER_UNAVAILABLE"
        );
        let fetch = web
            .register_fetch_provider(Arc::new(TestFetch))
            .expect("first fetch registration succeeds");
        assert_eq!(
            web.select_fetch_provider()
                .expect("the single usable fetch provider auto-selects")
                .id(),
            "auto-fetch"
        );
        drop(fetch);
        runtime.shutdown().await;
        });
    }

    #[test]
    fn registry_mutations_reach_the_cordis_event_plane() {
        block_on(async {
        let plane = Arc::new(EventPlane::new());
        let count = Arc::new(AtomicUsize::new(0));
        let mut runtime = Runtime::new();
        runtime
            .mount(&dsh_cordis::events::EventPlaneProvider::new(plane.clone()))
            .await
            .unwrap();
        runtime
            .mount(&ProvidersChangedProbe {
                event: plane.event::<Vec<Value>>(PROVIDERS_CHANGED_EVENT),
                count: count.clone(),
            })
            .await
            .unwrap();
        runtime.mount(&WebPlugin::new(WebConfig::default())).await.unwrap();
        let web = runtime.get::<WebRuntime>(WEB_SERVICE_KEY).unwrap();
        let registration = web
            .register_search_provider(Arc::new(TestSearch))
            .expect("first registration succeeds");
        assert_eq!(count.load(Ordering::SeqCst), 1);
        drop(registration);
        assert_eq!(count.load(Ordering::SeqCst), 2);
        assert!(web.list_providers().search.is_empty());
        runtime.shutdown().await;
        });
    }
}
