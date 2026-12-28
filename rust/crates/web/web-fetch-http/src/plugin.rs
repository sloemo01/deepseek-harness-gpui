//! Cordis plugin half of `packages/web/web-fetch-http`: the anonymous HTTP(S)
//! `WebFetchProvider`.
//!
//! The TypeScript row validates its five defaulted limits and registers one
//! provider into the `web` seam without owning the service. The native host
//! performs the same assertions before constructing the provider, so a
//! misconfigured row fails at mount rather than on the first fetch.

use std::sync::Arc;
use std::time::Duration;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow, bail},
    async_trait,
    serde_json::Value,
};

use crate::units::u112c::{DEFAULT_USER_AGENT, HttpFetch, Limits};
use dsh_web_web::units::u109b::WebRuntime;

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "web-fetch-http";

/// The web seam this provider registers into.
pub const INJECT: [&str; 1] = ["web"];

/// Node coerces larger timer delays to 1 ms, so the configuration-time cap is exactly this.
pub const MAX_NODE_TIMER_DELAY_MS: f64 = 2_147_483_647.0;

/// Plugin config: the provider's transport and size limits plus its `User-Agent` (all defaulted).
#[derive(Clone, Debug, PartialEq)]
pub struct FetchHttpConfig {
    /// Maximum response body size in bytes.
    pub max_response_bytes: f64,
    /// Maximum decoded body length in characters.
    pub max_body_chars: f64,
    /// Default fetch timeout in milliseconds, within Node's timer range.
    pub timeout_ms: f64,
    /// Maximum number of same-origin redirect hops to follow.
    pub max_redirects: f64,
    /// `User-Agent` header sent on every request.
    pub user_agent: String,
}

impl Default for FetchHttpConfig {
    fn default() -> Self {
        Self {
            max_response_bytes: 5_000_000.0,
            max_body_chars: 100_000.0,
            timeout_ms: 30_000.0,
            max_redirects: 5.0,
            user_agent: DEFAULT_USER_AGENT.into(),
        }
    }
}

impl FetchHttpConfig {
    /// Parse one row's `config` object and apply the schema defaults.
    ///
    /// # Errors
    /// The schemastery-shaped field type error when a declared limit is not a number.
    pub fn from_value(value: &Value) -> Result<Self> {
        let default = Self::default();
        Ok(Self {
            max_response_bytes: number_or(value, "maxResponseBytes", default.max_response_bytes)?,
            max_body_chars: number_or(value, "maxBodyChars", default.max_body_chars)?,
            timeout_ms: number_or(value, "timeoutMs", default.timeout_ms)?,
            max_redirects: number_or(value, "maxRedirects", default.max_redirects)?,
            user_agent: string_or(value, "userAgent", &default.user_agent)?,
        })
    }

    /// Assert the resource limits the oracle checks before registering the provider.
    ///
    /// # Errors
    /// `web-fetch-http: <field> must be ...`, message for message with `index.ts`.
    pub fn validate(&self) -> Result<()> {
        assert_positive_finite("maxResponseBytes", self.max_response_bytes)?;
        assert_positive_finite("maxBodyChars", self.max_body_chars)?;
        assert_positive_finite("timeoutMs", self.timeout_ms)?;
        if self.timeout_ms > MAX_NODE_TIMER_DELAY_MS {
            bail!(
                "web-fetch-http: timeoutMs must be no greater than {}",
                MAX_NODE_TIMER_DELAY_MS as u64
            );
        }
        assert_non_negative_integer("maxRedirects", self.max_redirects)?;
        Ok(())
    }

    /// The provider limits after validation. Only call on a validated config.
    pub fn limits(&self) -> Limits {
        Limits {
            max_response_bytes: self.max_response_bytes.max(0.0) as usize,
            max_body_chars: self.max_body_chars.max(0.0) as usize,
            timeout: Duration::from_millis(self.timeout_ms.max(1.0) as u64),
            max_redirects: self.max_redirects.max(0.0) as usize,
            user_agent: self.user_agent.clone(),
        }
    }
}

/// A resource limit (byte/char/length/timeout cap) must be a positive finite number.
fn assert_positive_finite(name: &str, value: f64) -> Result<()> {
    if !value.is_finite() || value <= 0.0 {
        bail!("web-fetch-http: {name} must be a positive finite number");
    }
    Ok(())
}

/// The redirect hop cap must be a non-negative integer (0 follows no redirects).
fn assert_non_negative_integer(name: &str, value: f64) -> Result<()> {
    if value.fract() != 0.0 || value < 0.0 {
        bail!("web-fetch-http: {name} must be a non-negative integer");
    }
    Ok(())
}

fn number_or(value: &Value, field: &str, default: f64) -> Result<f64> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(number)) => number
            .as_f64()
            .ok_or_else(|| anyhow!("$.{field} expected number but got {number}")),
        Some(other) => Err(anyhow!(
            "$.{field} expected number but got {}",
            display_json(other)
        )),
    }
}

fn string_or(value: &Value, field: &str, default: &str) -> Result<String> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(default.to_owned()),
        Some(Value::String(text)) => Ok(text.clone()),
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

/// The anonymous HTTP(S) fetch-provider row.
pub struct FetchHttpPlugin {
    config: FetchHttpConfig,
}

impl FetchHttpPlugin {
    pub fn new(config: FetchHttpConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl Plugin for FetchHttpPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        if !ctx.has("web") {
            bail!("web-fetch-http requires the web service");
        }
        self.config.validate()?;
        let web = ctx
            .get::<WebRuntime>("web")
            .ok_or_else(|| anyhow!("web-fetch-http requires the web service"))?;
        let provider = HttpFetch::new(self.config.limits())
            .map_err(|error| anyhow!("{error}"))?;
        let registration = web
            .register_fetch_provider(Arc::new(provider))
            .map_err(|error| anyhow!("{error}"))?;
        ctx.effect(move || async move { drop(registration) })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use dsh_web_web::units::u109b::{Volatile, WebRuntimeConfig};

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    struct WebSeam;

    #[async_trait]
    impl Plugin for WebSeam {
        fn name(&self) -> &'static str {
            "test-web-seam"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(
                "web",
                Arc::new(WebRuntime::new(WebRuntimeConfig {
                    search_provider: Volatile::new(None),
                    fetch_provider: Volatile::new(None),
                })),
            )?;
            Ok(())
        }
    }

    #[test]
    fn config_fills_every_defaulted_field() {
        let config = FetchHttpConfig::from_value(&json!({})).unwrap();
        assert_eq!(config, FetchHttpConfig::default());
        let limits = config.limits();
        assert_eq!(limits.max_response_bytes, 5_000_000);
        assert_eq!(limits.max_body_chars, 100_000);
        assert_eq!(limits.timeout, Duration::from_secs(30));
        assert_eq!(limits.max_redirects, 5);
        assert_eq!(limits.user_agent, DEFAULT_USER_AGENT);
        assert_eq!(
            FetchHttpConfig::from_value(&json!({"userAgent": "probe/1", "maxRedirects": 0}))
                .unwrap()
                .limits()
                .user_agent,
            "probe/1"
        );
    }

    #[test]
    fn config_rejects_non_numeric_limits() {
        assert_eq!(
            FetchHttpConfig::from_value(&json!({"maxResponseBytes": "1"}))
                .unwrap_err()
                .to_string(),
            "$.maxResponseBytes expected number but got \"1\""
        );
    }

    #[test]
    fn resource_limits_fail_loud_with_the_oracle_text() {
        let cases = [
            (
                json!({"maxResponseBytes": 0}),
                "web-fetch-http: maxResponseBytes must be a positive finite number",
            ),
            (
                json!({"maxBodyChars": -1}),
                "web-fetch-http: maxBodyChars must be a positive finite number",
            ),
            (
                json!({"timeoutMs": 0}),
                "web-fetch-http: timeoutMs must be a positive finite number",
            ),
            (
                json!({"timeoutMs": 2_147_483_648.0}),
                "web-fetch-http: timeoutMs must be no greater than 2147483647",
            ),
            (
                json!({"maxRedirects": -1}),
                "web-fetch-http: maxRedirects must be a non-negative integer",
            ),
            (
                json!({"maxRedirects": 1.5}),
                "web-fetch-http: maxRedirects must be a non-negative integer",
            ),
        ];
        for (config, expected) in cases {
            let config = FetchHttpConfig::from_value(&config).unwrap();
            assert_eq!(config.validate().unwrap_err().to_string(), expected);
        }
        assert!(
            FetchHttpConfig::from_value(&json!({"maxRedirects": 0}))
                .unwrap()
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn plugin_registers_the_http_provider_into_the_web_seam() {
        block_on(async {
            let mut runtime = Runtime::new();
            runtime.mount(&WebSeam).await.unwrap();
            runtime
                .mount(&FetchHttpPlugin::new(FetchHttpConfig::default()))
                .await
                .unwrap();
            let web = runtime.get::<WebRuntime>("web").unwrap();
            let listed = web.list_providers();
            assert_eq!(listed.fetch.len(), 1);
            assert_eq!(listed.fetch[0].id, "http");
            assert_eq!(listed.fetch[0].title, None);
            assert_eq!(listed.fetch[0].description, None);
            runtime.shutdown().await;
            // The registration is an effect: shutdown removes the provider.
        });
    }

    #[test]
    fn plugin_requires_the_web_seam() {
        block_on(async {
            let mut runtime = Runtime::new();
            let error = runtime
                .mount(&FetchHttpPlugin::new(FetchHttpConfig::default()))
                .await
                .expect_err("mounting without the web service fails");
            let chain = format!("{error:#}");
            assert!(
                chain.contains("web-fetch-http requires the web service"),
                "{chain}"
            );
        });
    }
}
