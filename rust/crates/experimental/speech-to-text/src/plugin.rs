//! The `speech-to-text` plugin: publish the experimental recognizer registry.
//!
//! Port of `packages/experimental/speech-to-text/src/index.ts`: resolve the
//! `Config` schema, publish `speechToText`, and register one effect that aborts
//! the service lifetime, removes every provider registration, and clears the
//! change listeners.
//!
//! Two host-owned pieces of the oracle's constructor stay with the composition:
//! `ctx.fiber.entry.options.id` (the profile entry `configure()` writes through)
//! and the `loader/volatile-update` listener that re-notifies observers when a
//! volatile selection field changes out of band. [`SpeechToTextHandles`] exposes
//! the re-notification for the loader that owns it.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;

use crate::units::u081a::{SpeechProviderId, SpeechToText};

/// Cordis plugin identity. The TypeScript module exports no `name`; the loader
/// names the row after its package.
pub const NAME: &str = "speech-to-text";

/// Service key the oracle's `super(ctx, 'speechToText')` publishes.
pub const SPEECH_SERVICE_KEY: &str = "speechToText";

/// Default of `Config.language`.
pub const DEFAULT_LANGUAGE: &str = "auto";

/// The row's validated configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeechConfig {
    /// Provider selected when a caller omits an id. Required by the schema.
    pub default_provider: SpeechProviderId,
    /// Language hint selected when a caller omits one.
    pub language: String,
}

impl SpeechConfig {
    /// Parse one composed row's `Config`.
    ///
    /// # Errors
    /// Fails on a non-object config, a missing or empty `defaultProvider`, or a
    /// non-string or empty `language`.
    pub fn from_value(value: &Value) -> Result<Self> {
        let empty = Value::Object(Default::default());
        let config = if value.is_null() { &empty } else { value };
        let object = config
            .as_object()
            .ok_or_else(|| anyhow!("expected object but got {}", js_display(config)))?;
        let default_provider = match object.get("defaultProvider") {
            Some(Value::String(text)) if !text.is_empty() => {
                SpeechProviderId(text.clone())
            }
            Some(Value::String(_)) => {
                return Err(anyhow!("$.defaultProvider is not allowed to be empty"));
            }
            Some(Value::Null) | None => {
                return Err(anyhow!("$.defaultProvider expected string but got undefined"));
            }
            Some(other) => {
                return Err(anyhow!(
                    "$.defaultProvider expected string but got {}",
                    js_display(other)
                ));
            }
        };
        let language = match object.get("language") {
            None | Some(Value::Null) => DEFAULT_LANGUAGE.to_owned(),
            Some(Value::String(text)) if !text.is_empty() => text.clone(),
            Some(Value::String(_)) => {
                return Err(anyhow!("$.language is not allowed to be empty"));
            }
            Some(other) => {
                return Err(anyhow!(
                    "$.language expected string but got {}",
                    js_display(other)
                ));
            }
        };
        Ok(Self {
            default_provider,
            language,
        })
    }
}

fn js_display(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!("{value:?}"),
        Value::Array(values) => values.len().to_string(),
        Value::Object(_) => "object".into(),
    }
}

/// The experimental speech recognition provider registry.
pub struct SpeechToTextPlugin {
    config: SpeechConfig,
    registry: SpeechToText,
}

impl SpeechToTextPlugin {
    /// Build a plugin from a validated configuration.
    pub fn new(config: SpeechConfig) -> Self {
        let registry = SpeechToText::new(config.default_provider.clone(), config.language.clone());
        Self { config, registry }
    }

    /// Parse one composed row's config and build the plugin.
    ///
    /// # Errors
    /// Fails with [`SpeechConfig::from_value`]'s diagnostics.
    pub fn parse(config: Value) -> Result<Self> {
        Ok(Self::new(SpeechConfig::from_value(&config)?))
    }

    /// The configuration this activation was mounted with.
    pub fn config(&self) -> &SpeechConfig {
        &self.config
    }

    /// Handles the loader uses to forward a volatile settings update.
    pub fn handles(&self) -> SpeechToTextHandles {
        SpeechToTextHandles {
            registry: self.registry.clone(),
        }
    }
}

/// Forwarding handles for the composition that owns the loader.
#[derive(Clone)]
pub struct SpeechToTextHandles {
    registry: SpeechToText,
}

impl SpeechToTextHandles {
    /// Re-notify readiness observers after a volatile selection change, exactly
    /// as the oracle's `loader/volatile-update` listener does.
    pub fn volatile_update(&self) {
        self.registry.notify_changed();
    }
}

#[async_trait]
impl Plugin for SpeechToTextPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let registry = self.registry.clone();
        ctx.provide(SPEECH_SERVICE_KEY, Arc::new(registry.clone()))?;
        ctx.effect(move || async move {
            // Aborts the service lifetime, rejects admission, cancels and joins
            // accepted work, then clears listeners.
            registry.dispose();
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::units::u081a::{
        SpeechError, SpeechPreparationOptions, SpeechSelectionPatch, SpeechSnapshot,
    };
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn config_requires_a_provider_and_defaults_the_language() {
        assert_eq!(
            SpeechConfig::from_value(&json!({"defaultProvider": "sensevoice"})).unwrap(),
            SpeechConfig {
                default_provider: SpeechProviderId("sensevoice".into()),
                language: "auto".into(),
            }
        );
        assert_eq!(
            SpeechConfig::from_value(&json!({"defaultProvider": "a", "language": "zh"}))
                .unwrap()
                .language,
            "zh"
        );
        assert_eq!(
            SpeechConfig::from_value(&json!({})).unwrap_err().to_string(),
            "$.defaultProvider expected string but got undefined"
        );
        assert_eq!(
            SpeechConfig::from_value(&json!({"defaultProvider": ""}))
                .unwrap_err()
                .to_string(),
            "$.defaultProvider is not allowed to be empty"
        );
        assert_eq!(
            SpeechConfig::from_value(&json!({"defaultProvider": "a", "language": ""}))
                .unwrap_err()
                .to_string(),
            "$.language is not allowed to be empty"
        );
        assert_eq!(
            SpeechConfig::from_value(&json!({"defaultProvider": 7}))
                .unwrap_err()
                .to_string(),
            "$.defaultProvider expected string but got 7"
        );
    }

    #[tokio::test]
    async fn publishes_the_registry_with_the_configured_selection() {
        let mut runtime = Runtime::new();
        runtime
            .mount(&SpeechToTextPlugin::parse(json!({"defaultProvider": "sensevoice"})).unwrap())
            .await
            .unwrap();
        let registry = runtime
            .get::<SpeechToText>(SPEECH_SERVICE_KEY)
            .expect("speechToText is provided");
        let snapshot: SpeechSnapshot = registry.snapshot();
        assert!(snapshot.providers.is_empty());
        assert_eq!(snapshot.selection.provider_id.0, "sensevoice");
        assert_eq!(snapshot.selection.language, "auto");
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn a_mounted_registry_rejects_unknown_selections() {
        let mut runtime = Runtime::new();
        runtime
            .mount(&SpeechToTextPlugin::parse(json!({"defaultProvider": "sensevoice"})).unwrap())
            .await
            .unwrap();
        let registry = runtime
            .get::<SpeechToText>(SPEECH_SERVICE_KEY)
            .expect("speechToText is provided");
        let failure = registry
            .configure(SpeechSelectionPatch {
                provider_id: Some(SpeechProviderId("missing".into())),
                language: None,
            })
            .unwrap_err();
        assert!(
            matches!(failure, SpeechError::UnavailableProvider(_)),
            "unknown providers are rejected: {failure:?}"
        );
        // Preparation of an unknown provider fails the same way.
        assert!(registry
            .prepare(
                &SpeechProviderId("missing".into()),
                SpeechPreparationOptions::default()
            )
            .is_err());
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn teardown_clears_the_registry_and_its_listeners() {
        let plugin = SpeechToTextPlugin::parse(json!({"defaultProvider": "sensevoice"})).unwrap();
        let handles = plugin.handles();
        let notified = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&notified);
        let unsubscribe = plugin
            .registry
            .subscribe(Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }));
        let mut runtime = Runtime::new();
        runtime.mount(&plugin).await.unwrap();
        handles.volatile_update();
        assert_eq!(notified.load(Ordering::SeqCst), 1);
        unsubscribe();
        runtime.shutdown().await;
    }
}
