//! Cordis face of `@deepseek-ai/dsh-experimental-translator`.
//!
//! The oracle plugin is a Service class published as `translator`. It reads its
//! routing, bounds and endpoint configuration from the row's config, owns the
//! Session-record admission, and aborts accepted work when the service unloads.
//! The anonymous HTTP protocols, the durable identity recipe and the reviewer of
//! every provider response live in [`crate::units::u075b`].

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::{Map, Value, json},
};

use crate::units::u075b::{
    PaidTranslationRoute, ReqwestTranslationTransport, TranslationProvider, TranslationSessions,
    Translator, TranslatorConfig, validate_endpoint,
};

/// Cordis service key published by the oracle service class.
pub const TRANSLATOR_SERVICE_KEY: &str = "translator";

/// Plugin name used in activation diagnostics.
pub const PLUGIN_NAME: &str = "translator";

/// Parse one composed row's config, applying the oracle schema's defaults.
///
/// Endpoints are validated where the schema's `transform` would reject them, so a
/// malformed route fails at load rather than on the first request.
pub fn config_from_value(value: &Value) -> Result<TranslatorConfig> {
    let defaults = TranslatorConfig::default();
    let object: Map<String, Value> = match value {
        Value::Null => Map::new(),
        Value::Object(object) => object.clone(),
        other => return Err(anyhow!("translator config must be an object, got {other}")),
    };
    let mut config = defaults;
    if let Some(value) = object.get("provider") {
        config.provider = serde_json::from_value(value.clone())
            .map_err(|error| anyhow!("translator config provider: {error}"))?;
    }
    if let Some(value) = object.get("googleEndpoint") {
        config.google_endpoint = string_field(value, "googleEndpoint")?;
    }
    if let Some(value) = object.get("bingEndpoint") {
        config.bing_endpoint = string_field(value, "bingEndpoint")?;
    }
    if let Some(value) = object.get("timeoutMs") {
        config.timeout_ms = unsigned_field(value, "timeoutMs")?;
    }
    if let Some(value) = object.get("maxTextChars") {
        config.max_text_chars = unsigned_field(value, "maxTextChars")? as usize;
    }
    if let Some(value) = object.get("maxResponseBytes") {
        config.max_response_bytes = unsigned_field(value, "maxResponseBytes")? as usize;
    }
    if let Some(value) = object.get("deepseekTimeoutMs") {
        config.deepseek_timeout_ms = unsigned_field(value, "deepseekTimeoutMs")?;
    }
    if let Some(value) = object.get("deepseekMaxOutputTokens") {
        config.deepseek_max_output_tokens =
            u32::try_from(unsigned_field(value, "deepseekMaxOutputTokens")?)
                .map_err(|error| anyhow!("translator config deepseekMaxOutputTokens: {error}"))?;
    }
    // The schema transforms both endpoints even when the row leaves them defaulted.
    validate_endpoint(&config.google_endpoint).map_err(|error| anyhow!(error))?;
    validate_endpoint(&config.bing_endpoint).map_err(|error| anyhow!(error))?;
    config.validate().map_err(|error| anyhow!(error))?;
    Ok(config)
}

fn string_field(value: &Value, key: &str) -> Result<String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        other => Err(anyhow!(
            "translator config {key} must be a string, got {other}"
        )),
    }
}

fn unsigned_field(value: &Value, key: &str) -> Result<u64> {
    match value {
        Value::Number(number) => number
            .as_u64()
            .ok_or_else(|| anyhow!("translator config {key} must be a non-negative integer")),
        other => Err(anyhow!(
            "translator config {key} must be a non-negative integer, got {other}"
        )),
    }
}

/// Publishes [`Translator`] as the `translator` service.
pub struct TranslatorPlugin {
    config: TranslatorConfig,
    paid: Option<Arc<dyn PaidTranslationRoute>>,
    sessions: Option<Arc<dyn TranslationSessions>>,
}

impl TranslatorPlugin {
    /// Build from already parsed configuration.
    pub fn new(config: TranslatorConfig) -> Result<Self> {
        config.validate().map_err(|error| anyhow!(error))?;
        Ok(Self {
            config,
            paid: None,
            sessions: None,
        })
    }

    /// Build from one composed row's config value.
    pub fn parse(config: Value) -> Result<Self> {
        Self::new(config_from_value(&config)?)
    }

    /// Attach the host's native DeepSeek Flash route.
    pub fn with_paid(mut self, paid: Arc<dyn PaidTranslationRoute>) -> Self {
        self.paid = Some(paid);
        self
    }

    /// Attach the host's Session writer lookup.
    pub fn with_sessions(mut self, sessions: Arc<dyn TranslationSessions>) -> Self {
        self.sessions = Some(sessions);
        self
    }

    /// Registered provider order for one row, for composition diagnostics.
    pub fn registered_providers(&self) -> Vec<&'static str> {
        let mut providers = vec!["bing", "google"];
        if let Some(paid) = &self.paid {
            if paid.available(crate::units::u075b::PaidTranslationProvider::DeepseekAccount) {
                providers.push("deepseek-account");
            }
            if paid.available(crate::units::u075b::PaidTranslationProvider::DeepseekOfficial) {
                providers.push("deepseek-official");
            }
        }
        providers
    }
}

#[async_trait]
impl Plugin for TranslatorPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let mut translator = Translator::new(
            self.config.clone(),
            Arc::new(ReqwestTranslationTransport::default()),
        )
        .map_err(|error| anyhow!("translator: {error}"))?;
        if let Some(paid) = &self.paid {
            translator = translator.with_paid(Arc::clone(paid));
        }
        if let Some(sessions) = &self.sessions {
            translator = translator.with_sessions(Arc::clone(sessions));
        }
        let translator = Arc::new(translator);
        let lifetime = Arc::clone(&translator);
        ctx.provide(TRANSLATOR_SERVICE_KEY, translator)?;
        // Disposal is the oracle's aborted lifetime: a consumer that still holds
        // the service sees the same rejection instead of a silent stale route.
        ctx.effect(move || async move {
            lifetime.dispose();
        })?;
        Ok(())
    }
}

/// One row's default registration payload, used by the native factory.
pub fn default_config() -> Value {
    json!({})
}

/// Provider names of one [`TranslationProvider`], for diagnostics and tests.
pub fn provider_name(provider: TranslationProvider) -> &'static str {
    provider.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u075b::{
        AnonymousHttpRequest, PaidTranslationCall, TranslationError, TranslationErrorCode,
        TranslationIdentity, TranslationLog, TranslationRequest, TranslationRequestRecord,
        TranslationResult, TranslationTransport,
    };
    use dsh_cordis::Runtime;
    use dsh_prelude::tokio::time::Duration;

    struct NoopTransport;

    #[async_trait]
    impl TranslationTransport for NoopTransport {
        async fn post(
            &self,
            _request: AnonymousHttpRequest,
            _timeout: Duration,
            _max_response_bytes: usize,
        ) -> Result<Vec<u8>, String> {
            Ok(br#"[{"translations":[{"text":"hello"}]}]"#.to_vec())
        }
    }

    fn plugin(value: Value) -> TranslatorPlugin {
        TranslatorPlugin::parse(value).expect("config parses")
    }

    #[test]
    fn defaults_match_the_oracle_schema() {
        let config = config_from_value(&Value::Null).expect("defaults");
        assert_eq!(config.provider, TranslationProvider::Bing);
        assert_eq!(config.timeout_ms, 10_000);
        assert_eq!(config.max_text_chars, 4_000);
        assert_eq!(config.max_response_bytes, 1024 * 1024);
        assert_eq!(config.deepseek_timeout_ms, 60_000);
        assert_eq!(config.deepseek_max_output_tokens, 8192);
    }

    #[test]
    fn endpoints_reject_credentials_and_fragments() {
        for endpoint in [
            "https://user:pass@example.com/x",
            "https://example.com/x#frag",
        ] {
            let error = config_from_value(&json!({ "googleEndpoint": endpoint }))
                .expect_err("endpoint rejected");
            assert!(
                format!("{error:#}").contains("without credentials or a fragment"),
                "{error:#}"
            );
        }
        assert!(config_from_value(&json!({ "bingEndpoint": "ftp://example.com" })).is_err());
    }

    #[test]
    fn bounds_are_validated_at_load() {
        assert!(config_from_value(&json!({ "maxTextChars": 1 })).is_err());
        assert!(config_from_value(&json!({ "maxResponseBytes": 0 })).is_err());
        assert!(config_from_value(&json!({ "timeoutMs": 2_147_483_648_u64 })).is_err());
        assert!(config_from_value(&json!({ "deepseekMaxOutputTokens": 0 })).is_err());
        assert!(config_from_value(&json!({ "timeoutMs": "10" })).is_err());
    }

    #[test]
    fn camel_case_fields_override_defaults() {
        let config = config_from_value(&json!({
            "provider": "google",
            "timeoutMs": 25,
            "maxTextChars": 10,
        }))
        .expect("config parses");
        assert_eq!(config.provider, TranslationProvider::Google);
        assert_eq!(config.timeout_ms, 25);
        assert_eq!(config.max_text_chars, 10);
    }

    #[test]
    fn the_plugin_publishes_the_translator_service() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let mut runtime = Runtime::new();
                runtime
                    .mount(&plugin(json!({ "provider": "google" })))
                    .await
                    .unwrap();
                let translator = runtime
                    .get::<Translator>(TRANSLATOR_SERVICE_KEY)
                    .expect("translator service is published");
                assert_eq!(translator.max_text_chars(), 4_000);
                assert_eq!(
                    translator.available_providers(),
                    vec![TranslationProvider::Bing, TranslationProvider::Google]
                );
                runtime.shutdown().await;
                assert_eq!(
                    translator.max_text_chars(),
                    TranslatorConfig::default().max_text_chars
                );
                let error = translator
                    .resolve(TranslationRequest {
                        text: "hello".into(),
                        target_language: "de".into(),
                        source_language: None,
                        provider: None,
                        session_id: None,
                    })
                    .expect_err("disposed");
                assert_eq!(error.code, TranslationErrorCode::Unavailable);
                assert_eq!(error.message, "Translator service disposed");
            });
    }

    #[test]
    fn paid_routes_require_a_durable_session() {
        let translator = Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
            .expect("service builds");
        let error = translator
            .resolve(TranslationRequest {
                text: "hello".into(),
                target_language: "de".into(),
                source_language: None,
                provider: Some(TranslationProvider::DeepseekAccount),
                session_id: None,
            })
            .expect_err("paid without session is rejected");
        assert_eq!(error.code, TranslationErrorCode::SessionRequired);
        assert_eq!(error.message, "Paid translation requires a durable Session");
    }

    #[test]
    fn paid_translation_without_a_session_provider_is_required() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let translator =
                    Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
                        .expect("service builds");
                let error = translator
                    .translate(&crate::units::u075b::TranslationSpec {
                        text: "hello".into(),
                        target_language: "de".into(),
                        source_language: "auto".into(),
                        provider: TranslationProvider::DeepseekOfficial,
                        session_id: Some("session".into()),
                    })
                    .await
                    .expect_err("no session records");
                assert_eq!(error.code, TranslationErrorCode::SessionRequired);
            });
    }

    #[test]
    fn an_unwired_paid_route_is_unavailable() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let translator =
                    Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
                        .expect("service builds")
                        .with_sessions(Arc::new(FixedSessions {
                            log: sessions_log(None),
                        }));
                let error = translator
                    .translate(&crate::units::u075b::TranslationSpec {
                        text: "hello".into(),
                        target_language: "de".into(),
                        source_language: "auto".into(),
                        provider: TranslationProvider::DeepseekOfficial,
                        session_id: Some("live".into()),
                    })
                    .await
                    .expect_err("no route");
                assert_eq!(error.code, TranslationErrorCode::Unavailable);
                assert_eq!(
                    error.message,
                    "Selected native Flash translation provider is unavailable"
                );
            });
    }

    struct FixedLogged {
        cached: Option<String>,
        requests: std::sync::Mutex<Vec<TranslationRequestRecord>>,
        results: std::sync::Mutex<Vec<(u64, String)>>,
    }

    #[async_trait]
    impl TranslationLog for FixedLogged {
        async fn cached(
            &self,
            _identity: &TranslationIdentity,
        ) -> TranslationResult<Option<String>> {
            Ok(self.cached.clone())
        }

        async fn request(&self, data: TranslationRequestRecord) -> TranslationResult<u64> {
            self.requests.lock().unwrap().push(data);
            Ok(7)
        }

        async fn result(&self, request_seq: u64, text: String) -> TranslationResult<()> {
            self.results.lock().unwrap().push((request_seq, text));
            Ok(())
        }
    }

    struct FixedSessions {
        log: Arc<FixedLogged>,
    }

    impl TranslationSessions for FixedSessions {
        fn log_for(&self, session_id: &str) -> Option<Arc<dyn TranslationLog>> {
            (session_id == "live").then(|| self.log.clone() as Arc<dyn TranslationLog>)
        }
    }

    fn sessions_log(cached: Option<&str>) -> Arc<FixedLogged> {
        Arc::new(FixedLogged {
            cached: cached.map(str::to_owned),
            requests: std::sync::Mutex::new(Vec::new()),
            results: std::sync::Mutex::new(Vec::new()),
        })
    }

    #[test]
    fn an_inactive_session_rejects_before_dispatch() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let log = sessions_log(None);
                let translator =
                    Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
                        .expect("service builds")
                        .with_sessions(Arc::new(FixedSessions { log }));
                let error = translator
                    .translate(&crate::units::u075b::TranslationSpec {
                        text: "hello".into(),
                        target_language: "de".into(),
                        source_language: "auto".into(),
                        provider: TranslationProvider::Bing,
                        session_id: Some("archived".into()),
                    })
                    .await
                    .expect_err("inactive session");
                assert_eq!(error.code, TranslationErrorCode::SessionInactive);
            });
    }

    #[test]
    fn a_retained_result_is_reused_without_dispatch() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let log = sessions_log(Some("bonjour"));
                let translator =
                    Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
                        .expect("service builds")
                        .with_sessions(Arc::new(FixedSessions { log: log.clone() }));
                let text = translator
                    .translate(&crate::units::u075b::TranslationSpec {
                        text: "hello".into(),
                        target_language: "fr".into(),
                        source_language: "auto".into(),
                        provider: TranslationProvider::Bing,
                        session_id: Some("live".into()),
                    })
                    .await
                    .expect("cached");
                assert_eq!(text, "bonjour");
                assert!(log.requests.lock().unwrap().is_empty());
            });
    }

    #[test]
    fn a_cache_miss_records_the_request_before_the_result() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let log = sessions_log(None);
                let translator =
                    Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
                        .expect("service builds")
                        .with_sessions(Arc::new(FixedSessions { log: log.clone() }));
                let text = translator
                    .translate(&crate::units::u075b::TranslationSpec {
                        text: "hello".into(),
                        target_language: "fr".into(),
                        source_language: "auto".into(),
                        provider: TranslationProvider::Bing,
                        session_id: Some("live".into()),
                    })
                    .await
                    .expect("translated");
                assert_eq!(text, "hello");
                let requests = log.requests.lock().unwrap();
                assert_eq!(requests.len(), 1);
                assert_eq!(requests[0].identity.text, "hello");
                assert_eq!(requests[0].identity.provider, "bing");
                assert!(requests[0].metadata.is_none());
                let results = log.results.lock().unwrap();
                assert_eq!(results.as_slice(), &[(7, "hello".to_owned())]);
            });
    }

    struct FixedPaid {
        text: TranslationResult<String>,
    }

    #[async_trait]
    impl PaidTranslationRoute for FixedPaid {
        fn available(&self, provider: crate::units::u075b::PaidTranslationProvider) -> bool {
            provider == crate::units::u075b::PaidTranslationProvider::DeepseekOfficial
        }

        async fn translate(&self, call: PaidTranslationCall) -> TranslationResult<String> {
            assert_ne!(call.text, "");
            self.text.clone()
        }
    }

    #[test]
    fn an_eligible_paid_route_is_advertised_and_recorded_with_its_model_request() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let log = sessions_log(None);
                let translator =
                    Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
                        .expect("service builds")
                        .with_paid(Arc::new(FixedPaid {
                            text: Ok("hallo".into()),
                        }))
                        .with_sessions(Arc::new(FixedSessions { log: log.clone() }));
                assert_eq!(
                    translator.available_providers(),
                    vec![
                        TranslationProvider::Bing,
                        TranslationProvider::Google,
                        TranslationProvider::DeepseekOfficial
                    ]
                );
                let text = translator
                    .translate(&crate::units::u075b::TranslationSpec {
                        text: "hello".into(),
                        target_language: "de".into(),
                        source_language: "en".into(),
                        provider: TranslationProvider::DeepseekOfficial,
                        session_id: Some("live".into()),
                    })
                    .await
                    .expect("translated");
                assert_eq!(text, "hallo");
                let requests = log.requests.lock().unwrap();
                let metadata = requests[0].metadata.as_ref().expect("metadata");
                assert_eq!(
                    metadata["modelRequest"]["config"]["model"],
                    json!("deepseek-flash")
                );
                assert_eq!(
                    metadata["modelRequest"]["messages"][0]["content"][0]["text"],
                    json!("hello")
                );
                assert_eq!(
                    log.results.lock().unwrap().as_slice(),
                    &[(7, "hallo".to_owned())]
                );
            });
    }

    #[test]
    fn an_empty_paid_output_is_an_invalid_response() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let log = sessions_log(None);
                let translator =
                    Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
                        .expect("service builds")
                        .with_paid(Arc::new(FixedPaid {
                            text: Ok("   ".into()),
                        }))
                        .with_sessions(Arc::new(FixedSessions { log }));
                let error = translator
                    .translate(&crate::units::u075b::TranslationSpec {
                        text: "hello".into(),
                        target_language: "de".into(),
                        source_language: "auto".into(),
                        provider: TranslationProvider::DeepseekOfficial,
                        session_id: Some("live".into()),
                    })
                    .await
                    .expect_err("empty output");
                assert_eq!(error.code, TranslationErrorCode::InvalidResponse);
                assert_eq!(
                    error.message,
                    "Native Flash translation returned empty output"
                );
            });
    }

    #[test]
    fn a_failed_paid_route_keeps_its_typed_error() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let log = sessions_log(None);
                let translator =
                    Translator::new(TranslatorConfig::default(), Arc::new(NoopTransport))
                        .expect("service builds")
                        .with_paid(Arc::new(FixedPaid {
                            text: Err(TranslationError::new(
                                TranslationErrorCode::Timeout,
                                "Native Flash translation timed out",
                            )),
                        }))
                        .with_sessions(Arc::new(FixedSessions { log }));
                let error = translator
                    .translate(&crate::units::u075b::TranslationSpec {
                        text: "hello".into(),
                        target_language: "de".into(),
                        source_language: "auto".into(),
                        provider: TranslationProvider::DeepseekOfficial,
                        session_id: Some("live".into()),
                    })
                    .await
                    .expect_err("timeout");
                assert_eq!(error.code, TranslationErrorCode::Timeout);
            });
    }

    fn spec(provider: TranslationProvider, text: &str) -> crate::units::u075b::TranslationSpec {
        crate::units::u075b::TranslationSpec {
            text: text.into(),
            target_language: "zh-cn".into(),
            source_language: "auto".into(),
            provider,
            session_id: None,
        }
    }

    #[test]
    fn the_google_request_strips_owned_query_parameters_and_form_encodes() {
        let config = TranslatorConfig {
            google_endpoint: "https://example.test/translate?client=old&keep=1".into(),
            ..TranslatorConfig::default()
        };
        let request = crate::units::u075b::anonymous_request(
            &spec(TranslationProvider::Google, "a b"),
            &config,
        )
        .expect("request builds");
        assert_eq!(request.url, "https://example.test/translate?keep=1");
        assert_eq!(request.content_type, "application/x-www-form-urlencoded");
        assert_eq!(request.body, "client=gtx&sl=auto&tl=zh-CN&dt=t&q=a+b");
    }

    #[test]
    fn the_bing_request_sets_the_frame_and_omits_auto_source() {
        let config = TranslatorConfig {
            bing_endpoint: "https://example.test/translate?from=stale".into(),
            ..TranslatorConfig::default()
        };
        let request = crate::units::u075b::anonymous_request(
            &spec(TranslationProvider::Bing, "a b"),
            &config,
        )
        .expect("request builds");
        assert_eq!(
            request.url,
            "https://example.test/translate?to=zh-Hans&isEnterpriseClient=false"
        );
        assert_eq!(request.content_type, "application/json");
        assert_eq!(request.body, r#"["a b"]"#);
        let explicit = crate::units::u075b::anonymous_request(
            &crate::units::u075b::TranslationSpec {
                source_language: "en".into(),
                ..spec(TranslationProvider::Bing, "a b")
            },
            &config,
        )
        .expect("request builds");
        assert_eq!(
            explicit.url,
            "https://example.test/translate?from=en&to=zh-Hans&isEnterpriseClient=false"
        );
    }

    #[test]
    fn the_recipe_fingerprints_the_endpoint_without_the_owned_parameters() {
        let left = TranslatorConfig::default();
        let mut right = left.clone();
        right.bing_endpoint =
            "https://edge.microsoft.com/translate/translatetext?to=ignored".into();
        assert_eq!(
            crate::units::u075b::anonymous_recipe(
                crate::units::u075b::AnonymousTranslationProvider::Bing,
                &left
            ),
            crate::units::u075b::anonymous_recipe(
                crate::units::u075b::AnonymousTranslationProvider::Bing,
                &right
            )
        );
        let mut changed = left.clone();
        changed.bing_endpoint = "https://edge.example.test/translatetext".into();
        assert_ne!(
            crate::units::u075b::anonymous_recipe(
                crate::units::u075b::AnonymousTranslationProvider::Bing,
                &left
            ),
            crate::units::u075b::anonymous_recipe(
                crate::units::u075b::AnonymousTranslationProvider::Bing,
                &changed
            )
        );
        assert!(crate::units::u075b::deepseek_recipe(&left).contains("literal-fragment-v1"));
    }

    struct FailingTransport(&'static str);

    #[async_trait]
    impl TranslationTransport for FailingTransport {
        async fn post(
            &self,
            _request: AnonymousHttpRequest,
            _timeout: Duration,
            _max_response_bytes: usize,
        ) -> Result<Vec<u8>, String> {
            Err(self.0.to_owned())
        }
    }

    #[test]
    fn transport_failures_map_to_the_oracle_codes() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let cases = [
                    ("HTTP 502", TranslationErrorCode::HttpError),
                    ("response-limit", TranslationErrorCode::ResponseLimit),
                    ("connection refused", TranslationErrorCode::RequestFailed),
                ];
                for (error, code) in cases {
                    let config = TranslatorConfig::default();
                    let outcome = crate::units::u075b::translate_text(
                        &spec(TranslationProvider::Bing, "hello"),
                        &config,
                        &FailingTransport(error),
                    )
                    .await
                    .expect_err("transport failure");
                    assert_eq!(outcome.code, code, "{error}");
                }
            });
    }

    #[test]
    fn an_empty_source_short_circuits_without_transport() {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(async {
                let text = crate::units::u075b::translate_text(
                    &spec(TranslationProvider::Google, ""),
                    &TranslatorConfig::default(),
                    &FailingTransport("must not run"),
                )
                .await
                .expect("empty text");
                assert_eq!(text, "");
            });
    }

    #[test]
    fn the_default_row_registers_no_paid_route() {
        let row = plugin(default_config());
        assert_eq!(row.registered_providers(), vec!["bing", "google"]);
    }
}
