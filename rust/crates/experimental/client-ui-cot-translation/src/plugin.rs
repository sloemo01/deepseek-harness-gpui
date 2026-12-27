//! The `client-ui-cot-translation` plugin: the `cotTranslation` Remote service.
//!
//! Port of `packages/experimental/client-ui-cot-translation/src/index.ts`: the
//! row provides one `cotTranslation` service whose two `@Remote` methods
//! (`limits`, `translate`) are answered by [`CotTranslationController`], and it
//! registers `{ auto: false }` presentation for its own settings namespace when
//! the `settings` service is composed.
//!
//! The controller, config validation, cancellation, and failure redaction live
//! in [`crate::units::u074a`]. The translator and the ordinary Session
//! activation are cross-lane surfaces, so the composition supplies them through
//! the [`CotTranslationSeams`] it hands to [`CotTranslationPlugin::new`].

use std::sync::Arc;

use dsh_api_gateway::{
    GatewayErrorCode, InvokeRemoteRequest, MethodRegistration, RemoteError, RemoteMethod,
    RemoteReply, TypertGateway,
};
use dsh_cordis::{Context, Plugin};
use dsh_experimental_translator::units::u075b::{TranslationProvider, TranslationRequest};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde::Deserialize;
use dsh_prelude::serde_json::{Map, Value};
use dsh_settings_settings::units::u041a::{PresentationOwner, SettingsForms, SettingsPresentation};

use crate::units::u074a::abort::{AbortController, AbortSignal};
use crate::units::u074a::host::{
    CotTranslationConfig, CotTranslationController, CotTranslationError, CotTranslatorBackend,
    SessionActivator,
};
use crate::units::u074a::types::{
    CotTranslationSnapshot, LANGUAGE_PREFERENCE_PATTERN, PROVIDER_PREFERENCE_NAMES, parse_provider,
    valid_language_preference,
};

/// Cordis plugin identity.
pub const NAME: &str = "client-ui-cot-translation";

/// Service key the controller is published under (`super(ctx, 'cotTranslation')`).
pub const SERVICE_KEY: &str = "cotTranslation";

/// Services the oracle injects, in declaration order. `translator` and
/// `sessionController` are supplied as constructor seams instead of looked up
/// from the context, because their concrete native owners live in other lanes.
pub const INJECT: [&str; 3] = ["translator", "typert", "sessionController"];

/// Remote endpoints this row owns.
pub const REMOTE_ENDPOINTS: [&str; 2] = ["cotTranslation/limits", "cotTranslation/translate"];

/// Cross-lane surfaces one composed row needs.
pub struct CotTranslationSeams {
    /// The `translator` service face.
    pub translator: Arc<dyn CotTranslatorBackend>,
    /// `sessionController.resolveAgent`: ordinary GUI Session activation.
    pub activator: Arc<dyn SessionActivator>,
}

/// Parse one composed row's config exactly as the oracle's schema does:
/// `provider` defaults to `bing`, `targetLanguage` defaults to `auto`, and an
/// unknown key is preserved (schemastery merges it) rather than rejected.
///
/// # Errors
/// Fails on a non-object config, a provider outside the accepted union, a
/// non-string language, or a language outside [`LANGUAGE_PREFERENCE_PATTERN`].
pub fn parse_config(config: Value) -> Result<CotTranslationConfig> {
    // An absent config is schemastery's default `{}`; a non-object is its
    // `expected object` failure.
    let config = match config {
        Value::Null => Value::Object(Map::new()),
        other => other,
    };
    let Some(object) = config.as_object() else {
        return Err(anyhow!("expected object but got {}", js_string(&config)));
    };
    let provider = match object.get("provider") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) => Some(parse_provider(name).ok_or_else(|| {
            anyhow!(
                "$.provider expected {} but got {}",
                provider_union(),
                js_json(object.get("provider").expect("string provider"))
            )
        })?),
        Some(other) => {
            return Err(anyhow!(
                "$.provider expected {} but got {}",
                provider_union(),
                js_json(other)
            ));
        }
    };
    let target_language = match object.get("targetLanguage") {
        None | Some(Value::Null) => None,
        Some(Value::String(language)) if valid_language_preference(language) => {
            Some(language.clone())
        }
        Some(Value::String(_)) => {
            return Err(anyhow!(
                "$.targetLanguage expect string to match regexp /{LANGUAGE_PREFERENCE_PATTERN}/"
            ));
        }
        Some(other) => {
            return Err(anyhow!(
                "$.targetLanguage expected string but got {}",
                js_string(other)
            ));
        }
    };
    CotTranslationConfig::new(provider, target_language).map_err(|error| anyhow!("{error}"))
}

/// The compact union spelling schemastery prints for the provider schema.
fn provider_union() -> String {
    PROVIDER_PREFERENCE_NAMES
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(" | ")
}

/// JavaScript `String(value)` for a JSON value.
fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        Value::Array(items) => items.iter().map(js_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// JavaScript `JSON.stringify(value)` for a JSON value.
fn js_json(value: &Value) -> String {
    serde_json::to_string(value).expect("JSON value serializes")
}

/// The controller published as the `cotTranslation` service.
pub struct CotTranslationService {
    controller: CotTranslationController,
}

impl CotTranslationService {
    /// Live accepted preferences.
    pub fn config(&self) -> &CotTranslationConfig {
        self.controller.config()
    }

    /// Read accepted preferences and the request limit without sending text.
    pub async fn limits(
        &self,
        signal: AbortSignal,
    ) -> Result<CotTranslationSnapshot, CotTranslationError> {
        self.controller.limits(signal).await
    }

    /// Translate one displayed fragment through the reader's selected provider.
    pub async fn translate(
        &self,
        request: TranslationRequest,
        signal: AbortSignal,
    ) -> Result<String, CotTranslationError> {
        self.controller.translate(request, signal).await
    }
}

/// The row's plugin.
pub struct CotTranslationPlugin {
    config: CotTranslationConfig,
    translator: Arc<dyn CotTranslatorBackend>,
    activator: Arc<dyn SessionActivator>,
}

impl CotTranslationPlugin {
    /// Build from already parsed configuration.
    pub fn new(config: CotTranslationConfig, seams: CotTranslationSeams) -> Self {
        Self {
            config,
            translator: seams.translator,
            activator: seams.activator,
        }
    }

    /// Build from one composed row's config value.
    ///
    /// # Errors
    /// See [`parse_config`].
    pub fn parse(config: Value, seams: CotTranslationSeams) -> Result<Self> {
        Ok(Self::new(parse_config(config)?, seams))
    }
}

#[async_trait]
impl Plugin for CotTranslationPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let controller = CotTranslationController::new(
            self.config.clone(),
            Arc::clone(&self.translator),
            Arc::clone(&self.activator),
        );
        let service = Arc::new(CotTranslationService { controller });
        // Remote registration happens before publication so a caller can never
        // resolve the service while its endpoints are still missing.
        let mut registrations: Vec<MethodRegistration> = Vec::new();
        if let Some(gateway) = ctx.get::<TypertGateway>("typertGateway") {
            for (endpoint, method) in remote_methods(&service) {
                match gateway.register(endpoint, method) {
                    Ok(registration) => registrations.push(registration),
                    Err(error) => {
                        return Err(anyhow!("{NAME}: {endpoint}: {}", error.message));
                    }
                }
            }
        }
        ctx.provide(SERVICE_KEY, Arc::clone(&service))?;
        if let Some(settings) = ctx.get::<SettingsForms>("settings") {
            let disposer = settings
                .configure(
                    SettingsPresentation::auto(false),
                    PresentationOwner::new(NAME),
                )
                .map_err(|error| anyhow!("{NAME}: {error}"))?;
            ctx.effect(move || async move {
                drop(disposer);
            })?;
        }
        ctx.effect(move || async move {
            drop(registrations);
        })?;
        Ok(())
    }
}

/// The two unary endpoints the oracle declares with `@Remote`.
fn remote_methods(
    service: &Arc<CotTranslationService>,
) -> [(&'static str, Arc<dyn RemoteMethod>); 2] {
    [
        (
            REMOTE_ENDPOINTS[0],
            Arc::new(LimitsHandler(Arc::clone(service))) as Arc<dyn RemoteMethod>,
        ),
        (
            REMOTE_ENDPOINTS[1],
            Arc::new(TranslateHandler(Arc::clone(service))) as Arc<dyn RemoteMethod>,
        ),
    ]
}

/// `@Remote limits(signal)`.
struct LimitsHandler(Arc<CotTranslationService>);

#[async_trait]
impl RemoteMethod for LimitsHandler {
    async fn invoke(&self, request: InvokeRemoteRequest) -> Result<RemoteReply, RemoteError> {
        let endpoint = request.endpoint();
        let bridge = CancelBridge::new(&request.signal);
        if request.signal.is_aborted() {
            return Err(RemoteError::cancelled(&endpoint));
        }
        match self.0.limits(bridge.signal()).await {
            Ok(snapshot) => Ok(RemoteReply::Value(Some(
                serde_json::to_value(snapshot)
                    .map_err(|error| RemoteError::internal(error.to_string()))?,
            ))),
            Err(error) => Err(remote_error(error, &endpoint)),
        }
    }
}

/// `@Remote translate(request, signal)`.
struct TranslateHandler(Arc<CotTranslationService>);

#[async_trait]
impl RemoteMethod for TranslateHandler {
    async fn invoke(&self, request: InvokeRemoteRequest) -> Result<RemoteReply, RemoteError> {
        let endpoint = request.endpoint();
        let wire = request.args.get("request").cloned().ok_or_else(|| {
            RemoteError::gateway(
                GatewayErrorCode::InputInvalid,
                &endpoint,
                "a translation request object is required",
                Some("request"),
            )
        })?;
        let wire: TranslationRequestWire = serde_json::from_value(wire).map_err(|error| {
            RemoteError::gateway(
                GatewayErrorCode::InputInvalid,
                &endpoint,
                &error.to_string(),
                Some("request"),
            )
        })?;
        let bridge = CancelBridge::new(&request.signal);
        if request.signal.is_aborted() {
            return Err(RemoteError::cancelled(&endpoint));
        }
        match self.0.translate(wire.into_request(), bridge.signal()).await {
            Ok(text) => Ok(RemoteReply::Value(Some(Value::String(text)))),
            Err(error) => Err(remote_error(error, &endpoint)),
        }
    }
}

/// Wire form of `TranslationRequest`: the browser sends camelCase fields.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranslationRequestWire {
    text: String,
    target_language: String,
    #[serde(default)]
    source_language: Option<String>,
    #[serde(default)]
    provider: Option<TranslationProvider>,
    #[serde(default)]
    session_id: Option<String>,
}

impl TranslationRequestWire {
    fn into_request(self) -> TranslationRequest {
        TranslationRequest {
            text: self.text,
            target_language: self.target_language,
            source_language: self.source_language,
            provider: self.provider,
            session_id: self.session_id,
        }
    }
}

/// Redact provider, routing, and activation failures exactly like the oracle:
/// only the caller's own cancellation keeps its reason.
fn remote_error(error: CotTranslationError, endpoint: &str) -> RemoteError {
    match error {
        CotTranslationError::Aborted(_) => RemoteError::cancelled(endpoint),
        CotTranslationError::Remote(remote) => {
            RemoteError::new(remote.code, remote.message, remote.details)
        }
        CotTranslationError::Backend(message) => RemoteError::internal(message),
    }
}

/// Bridge one Gateway cancellation into the controller's `AbortSignal`.
///
/// The watcher ends when the call finishes, so a completed invocation leaves no
/// task behind.
struct CancelBridge {
    controller: AbortController,
    finished: Option<dsh_prelude::tokio::sync::oneshot::Sender<()>>,
}

impl CancelBridge {
    fn new(signal: &dsh_api_gateway::AbortSignal) -> Self {
        let controller = AbortController::new();
        let (finished, receiver) = dsh_prelude::tokio::sync::oneshot::channel();
        let watcher = controller.clone();
        let gateway = signal.clone();
        dsh_prelude::tokio::spawn(async move {
            dsh_prelude::tokio::select! {
                () = gateway.aborted() => {
                    let reason = gateway
                        .reason()
                        .map(|error| error.message)
                        .unwrap_or_else(|| "aborted".to_owned());
                    watcher.abort(reason);
                }
                _ = receiver => {}
            }
        });
        Self {
            controller,
            finished: Some(finished),
        }
    }

    fn signal(&self) -> AbortSignal {
        self.controller.signal()
    }
}

impl Drop for CancelBridge {
    fn drop(&mut self) {
        if let Some(finished) = self.finished.take() {
            let _ = finished.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use dsh_api_gateway::admission::{Interactions, OwnerOnlyAccess, PeerScope};
    use dsh_api_gateway::{AbortSignal as GatewaySignal, GatewayConfig};
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    use crate::units::u074a::host::CotBackendError;
    use dsh_experimental_translator::units::u075b::TranslationSpec;

    #[derive(Default)]
    struct Backend {
        resolve_calls: Mutex<Vec<TranslationRequest>>,
        translate_calls: Mutex<Vec<TranslationSpec>>,
    }

    #[async_trait]
    impl CotTranslatorBackend for Backend {
        fn max_text_chars(&self) -> usize {
            32
        }

        async fn available_providers(
            &self,
            _signal: AbortSignal,
        ) -> Result<Vec<TranslationProvider>, CotBackendError> {
            Ok(vec![TranslationProvider::Bing, TranslationProvider::Google])
        }

        fn resolve(&self, request: TranslationRequest) -> Result<TranslationSpec, CotBackendError> {
            self.resolve_calls.lock().unwrap().push(request.clone());
            Ok(TranslationSpec {
                text: request.text,
                target_language: request.target_language,
                source_language: request.source_language.unwrap_or_else(|| "auto".into()),
                provider: request.provider.unwrap_or(TranslationProvider::Bing),
                session_id: request.session_id,
            })
        }

        async fn translate(
            &self,
            spec: TranslationSpec,
            _signal: AbortSignal,
        ) -> Result<String, CotBackendError> {
            self.translate_calls.lock().unwrap().push(spec);
            Ok("translated".to_owned())
        }
    }

    struct Activator;

    #[async_trait]
    impl SessionActivator for Activator {
        async fn resolve_agent(&self, _session_id: &str) -> Result<(), String> {
            Ok(())
        }
    }

    fn seams() -> CotTranslationSeams {
        CotTranslationSeams {
            translator: Arc::new(Backend::default()),
            activator: Arc::new(Activator),
        }
    }

    fn run<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    struct GatewayProvider(Arc<TypertGateway>);

    #[async_trait]
    impl Plugin for GatewayProvider {
        fn name(&self) -> &'static str {
            "api-gateway"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("typertGateway", Arc::clone(&self.0))?;
            Ok(())
        }
    }

    fn gateway() -> Arc<TypertGateway> {
        Arc::new(TypertGateway::new(
            GatewayConfig::resolve(None).expect("gateway config"),
            Arc::new(OwnerOnlyAccess),
        ))
    }

    async fn invoke(
        gateway: &TypertGateway,
        endpoint: &str,
        args: Value,
    ) -> Result<RemoteReply, RemoteError> {
        let method = endpoint
            .strip_prefix("cotTranslation/")
            .expect("endpoint namespace")
            .to_owned();
        gateway
            .invoke(InvokeRemoteRequest {
                namespace: "cotTranslation".to_owned(),
                method,
                args: args.as_object().cloned().unwrap_or_default(),
                peer: PeerScope::owner(Interactions::Answer),
                signal: GatewaySignal::new(),
                uplink: None,
                uplink_window: None,
            })
            .await
    }

    #[test]
    fn config_defaults_to_bing_and_auto() {
        let config = parse_config(Value::Null).expect("absent config");
        assert_eq!(config.provider(), TranslationProvider::Bing);
        assert_eq!(config.target_language(), "auto");

        let config = parse_config(json!({
            "provider": "google",
            "targetLanguage": "zh-Hant",
            "extra": true
        }))
        .expect("explicit config");
        assert_eq!(config.provider(), TranslationProvider::Google);
        assert_eq!(config.target_language(), "zh-Hant");

        let nulls = parse_config(json!({"provider": null, "targetLanguage": null}))
            .expect("null fields default");
        assert_eq!(nulls.provider(), TranslationProvider::Bing);
        assert_eq!(nulls.target_language(), "auto");
    }

    #[test]
    fn config_error_text_matches_the_oracle_schema() {
        assert_eq!(
            parse_config(json!({"provider": "deepl"}))
                .err()
                .unwrap()
                .to_string(),
            "$.provider expected \"bing\" | \"google\" | \"deepseek-account\" | \
             \"deepseek-official\" but got \"deepl\""
        );
        assert_eq!(
            parse_config(json!({"provider": 3}))
                .err()
                .unwrap()
                .to_string(),
            "$.provider expected \"bing\" | \"google\" | \"deepseek-account\" | \
             \"deepseek-official\" but got 3"
        );
        assert_eq!(
            parse_config(json!({"targetLanguage": "zh_CN"}))
                .err()
                .unwrap()
                .to_string(),
            format!(
                "$.targetLanguage expect string to match regexp /{LANGUAGE_PREFERENCE_PATTERN}/"
            )
        );
        assert_eq!(
            parse_config(json!({"targetLanguage": 7}))
                .err()
                .unwrap()
                .to_string(),
            "$.targetLanguage expected string but got 7"
        );
        assert_eq!(
            parse_config(json!(["bing"])).err().unwrap().to_string(),
            "expected object but got bing"
        );
    }

    #[test]
    fn apply_registers_one_service_and_both_remote_endpoints() {
        run(async {
            let gateway = gateway();
            let mut runtime = dsh_cordis::Runtime::new();
            runtime
                .mount(&GatewayProvider(Arc::clone(&gateway)))
                .await
                .unwrap();
            let plugin = CotTranslationPlugin::parse(Value::Null, seams()).expect("config");
            runtime.mount(&plugin).await.unwrap();
            assert!(runtime.get::<CotTranslationService>(SERVICE_KEY).is_some());

            let limits = invoke(&gateway, "cotTranslation/limits", json!({}))
                .await
                .expect("limits");
            let RemoteReply::Value(Some(limits)) = limits else {
                panic!("limits returns one value");
            };
            assert_eq!(
                limits,
                json!({
                    "maxTextChars": 32,
                    "preferences": {"provider": "bing", "targetLanguage": "auto"},
                    "availableProviders": ["bing", "google"]
                })
            );

            let translate = invoke(
                &gateway,
                "cotTranslation/translate",
                json!({"request": {"text": "original", "targetLanguage": "zh", "sessionId": "s"}}),
            )
            .await;
            let RemoteReply::Value(Some(translate)) = translate.expect("translate") else {
                panic!("translate returns one value");
            };
            assert_eq!(translate, json!("translated"));

            let rejected = invoke(
                &gateway,
                "cotTranslation/translate",
                json!({"request": {"text": "original", "targetLanguage": "zh", "provider": "google"}}),
            )
            .await
            .err()
            .expect("unselected provider is refused");
            assert_eq!(rejected.code, "cotTranslation/failed");
            assert_eq!(rejected.message, "Translation failed");
            assert!(rejected.details.is_empty());

            runtime.shutdown().await;
            assert!(
                invoke(&gateway, "cotTranslation/limits", json!({}))
                    .await
                    .is_err(),
                "unload withdraws both endpoints"
            );
        });
    }

    #[test]
    fn apply_without_a_gateway_or_settings_still_provides_the_service() {
        run(async {
            let mut runtime = dsh_cordis::Runtime::new();
            let plugin =
                CotTranslationPlugin::parse(json!({"provider": "bing"}), seams()).expect("config");
            runtime.mount(&plugin).await.unwrap();
            let service = runtime
                .get::<CotTranslationService>(SERVICE_KEY)
                .expect("service");
            assert_eq!(service.config().provider(), TranslationProvider::Bing);
            let error = service
                .limits(AbortSignal::aborted("cancelled"))
                .await
                .expect_err("pre-cancelled");
            assert!(matches!(error, CotTranslationError::Aborted(_)));
        });
    }

    #[test]
    fn a_pre_cancelled_remote_call_is_cancelled_without_translating() {
        run(async {
            let gateway = gateway();
            let mut runtime = dsh_cordis::Runtime::new();
            runtime
                .mount(&GatewayProvider(Arc::clone(&gateway)))
                .await
                .unwrap();
            let plugin = CotTranslationPlugin::parse(Value::Null, seams()).expect("config");
            runtime.mount(&plugin).await.unwrap();
            let signal = GatewaySignal::new();
            signal.abort(None);
            let error = gateway
                .invoke(InvokeRemoteRequest {
                    namespace: "cotTranslation".to_owned(),
                    method: "limits".to_owned(),
                    args: Map::new(),
                    peer: PeerScope::owner(Interactions::Answer),
                    signal,
                    uplink: None,
                    uplink_window: None,
                })
                .await
                .err()
                .expect("cancelled");
            assert_eq!(error.code, "gateway/cancelled");
            runtime.shutdown().await;
        });
    }

    #[test]
    fn untyped_translator_failures_are_redacted() {
        let error = remote_error(
            CotTranslationError::Backend("provider responded with private text".to_owned()),
            "cotTranslation/limits",
        );
        assert_eq!(error.code, "gateway/internal");
        assert_eq!(error.message, "provider responded with private text");
        let error = remote_error(
            CotTranslationError::Remote(
                crate::units::u074a::host::CotTranslationRemoteError::failed(),
            ),
            "cotTranslation/translate",
        );
        assert_eq!(error.code, "cotTranslation/failed");
        assert_eq!(error.message, "Translation failed");
        assert!(error.details.is_empty());
    }
}
