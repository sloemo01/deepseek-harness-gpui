//! The `token-meter` plugin: the replay-aware token meter service.
//!
//! Ported from `packages/llm/token-meter/src/index.ts`. The plugin owns the
//! oracle's construction-time contract: the configuration is duplicated-free
//! (any key is an error), the meter is published as `tokenMeter`, and the
//! routed image-pricing and file-request projections resolve the `llm` service
//! late, on every measurement, exactly as the oracle's `ctx.get('llm')` does.
//!
//! Session projections (`tokenMeasurement`, `tokenUsage`, `contextPressure`,
//! `contextBreakdown`) are registered by the composition that owns the
//! projection registry: `dsh-session-session-projection` depends on this crate
//! for the fold units, so this crate cannot link the registry back without a
//! package cycle. Registration stays exactly-once in that one place.

use std::sync::{Arc, Mutex};

use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_llm_llm::units::u085a::Message;
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::Value;

use crate::units::u090b::meter::ContextPressureStatus;
use crate::units::u090b::{
    EpochHeader, FileTextResolver, ImagePricingResolver, TokenMeasurement, TokenMeter,
    TokenMeterConfig, image_pricing, usage_tokens, validate_config_keys,
};

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "token-meter";

/// Service keys the oracle injects. The projection-registration dependency is
/// satisfied by the composition (see the module documentation).
pub const INJECT: [&str; 1] = ["sessionProjections"];

/// Service key the meter is published under.
pub const TOKEN_METER_SERVICE_KEY: &str = "tokenMeter";

/// Parse the plugin config.
///
/// The public config type carries no settings: `z.object({})` still preserves
/// unknown loader keys, so the oracle rejects every key explicitly instead of
/// letting defaults hide a typo.
pub fn parse_config(config: &Value) -> Result<TokenMeterConfig> {
    let object = config
        .as_object()
        .ok_or_else(|| anyhow!("token-meter: configuration must be an object"))?;
    let parsed = object.clone();
    validate_config_keys(&parsed).map_err(|error| anyhow!("{error}"))?;
    Ok(parsed)
}

/// One measurement request against the shared meter.
pub struct TokenMeterHandle {
    meter: Mutex<TokenMeter>,
}

impl TokenMeterHandle {
    fn new(meter: TokenMeter) -> Self {
        Self {
            meter: Mutex::new(meter),
        }
    }

    /// Read the latest logged provider prompt size and route capacity.
    pub fn context_pressure(
        &self,
        session_key: &str,
        events: &[crate::units::u090b::TokenMeterEvent],
    ) -> Result<ContextPressureStatus, String> {
        self.meter
            .lock()
            .expect("token meter poisoned")
            .context_pressure(session_key, events)
    }

    /// Measure current request pressure and surface through the durable tail.
    pub fn measure(
        &self,
        session_key: &str,
        events: &[crate::units::u090b::TokenMeterEvent],
        request_header: Option<&EpochHeader>,
    ) -> Result<TokenMeasurement, String> {
        self.meter
            .lock()
            .expect("token meter poisoned")
            .measure(session_key, events, request_header)
    }

    /// Heuristically price one model-visible message.
    pub fn estimate_message(&self, message: &Message) -> u64 {
        self.meter
            .lock()
            .expect("token meter poisoned")
            .estimate_message(message)
    }

    /// Sum disjoint provider usage buckets without double-counting reasoning
    /// output, exactly the oracle's `usageTokens`.
    pub fn usage_tokens(&self, usage: &dsh_llm_llm::units::u085a::TokenUsage) -> f64 {
        usage_tokens(usage)
    }
}

/// Resolve the mounted LLM runtime lazily, so mount order does not matter.
fn llm(services: &WeakServices) -> Option<Arc<LlmRuntime>> {
    services.get::<LlmRuntime>("llm")
}

/// The routed image-pricing resolver: the effective envelope's provider and
/// model select the price every node is measured under.
fn image_resolver(services: WeakServices) -> ImagePricingResolver {
    Arc::new(move |header: &EpochHeader| {
        let runtime = llm(&services)?;
        let calculator =
            runtime.image_request_pricing(&header.config.provider, &header.config.model)?;
        Some(image_pricing(move |images| calculator.price_images(images)))
    })
}

/// The request-time file projection resolver.
fn file_resolver(services: WeakServices) -> FileTextResolver {
    Arc::new(move |reference| match llm(&services) {
        Some(runtime) => runtime.file_request_text(reference),
        None => dsh_llm_llm::units::u085a::file_handle_text(reference, None),
    })
}

/// The token-meter service plugin.
pub struct TokenMeterPlugin {
    config: TokenMeterConfig,
}

impl TokenMeterPlugin {
    /// Construct from the already-validated config.
    pub fn new(config: TokenMeterConfig) -> Self {
        Self { config }
    }

    /// Construct from the raw loader config.
    pub fn from_value(config: &Value) -> Result<Self> {
        Ok(Self::new(parse_config(config)?))
    }
}

#[dsh_prelude::async_trait]
impl Plugin for TokenMeterPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let services = ctx.weak_services();
        let meter = TokenMeter::with_resolvers(
            &self.config,
            Some(image_resolver(services.clone())),
            Some(file_resolver(services)),
        )
        .map_err(|error| anyhow!("{error}"))?;
        ctx.provide(TOKEN_METER_SERVICE_KEY, Arc::new(TokenMeterHandle::new(meter)))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;

    use crate::units::u090b::TokenMeterEvent;

    fn user_event(seq: u64, text: &str) -> TokenMeterEvent {
        TokenMeterEvent::new(
            "user/message",
            seq,
            json!({
                "id": format!("u{seq}"),
                "role": "user",
                "content": [{"type":"text","text":text}],
                "source": {"kind":"user"}
            }),
        )
        .surface(crate::units::u090b::SurfaceOp::Append)
    }

    #[dsh_prelude::tokio::test]
    async fn apply_publishes_the_token_meter_service() {
        let mut runtime = Runtime::new();
        runtime
            .mount(&TokenMeterPlugin::new(TokenMeterConfig::new()))
            .await
            .unwrap();
        let meter = runtime
            .get::<TokenMeterHandle>(TOKEN_METER_SERVICE_KEY)
            .expect("tokenMeter is published");
        let events = [user_event(0, "hello world")];
        let measurement = meter.measure("s1", &events, None).unwrap();
        assert!(measurement.total_tokens > 0.0);
        assert_eq!(measurement.log_revision, 1);
        let pressure = meter.context_pressure("s1", &events).unwrap();
        assert_eq!(pressure.pressure_tokens, None);
        runtime.shutdown().await;
    }

    #[test]
    fn config_rejects_every_key_with_the_oracle_message() {
        assert!(parse_config(&json!({})).is_ok());
        let error = parse_config(&json!({"maxTokens": 1})).unwrap_err().to_string();
        assert_eq!(
            error,
            "TokenMeterConfig: unknown key \"maxTokens\" (no settings are supported)"
        );
        assert_eq!(
            parse_config(&json!(null)).unwrap_err().to_string(),
            "token-meter: configuration must be an object"
        );
    }

    #[dsh_prelude::tokio::test]
    async fn measurement_without_a_llm_service_prices_stale_heuristics() {
        // `_routeImagePricing` and `_fileRequestText` return undefined when no
        // `llm` service is mounted; measurement still succeeds.
        let mut runtime = Runtime::new();
        runtime
            .mount(&TokenMeterPlugin::new(TokenMeterConfig::new()))
            .await
            .unwrap();
        let meter = runtime.get::<TokenMeterHandle>(TOKEN_METER_SERVICE_KEY).unwrap();
        let events = [user_event(0, "hello")];
        let measurement = meter.measure("s1", &events, None).unwrap();
        assert_eq!(measurement.nodes.len(), 1);
        assert!(measurement.nodes[0].tokens > 0.0);
        runtime.shutdown().await;
    }
}
