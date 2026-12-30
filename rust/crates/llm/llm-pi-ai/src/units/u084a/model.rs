//! pi-ai provider/model metadata vocabulary and the installed catalog snapshot.
//!
//! The JSON snapshot is extracted mechanically from the exact installed pi-ai
//! release used by the TypeScript oracle. Model fields this crate does not
//! understand remain in `extra`, mirroring the oracle's spread-not-enumerate
//! preservation rule.

use std::sync::OnceLock;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use dsh_llm_llm::units::u085a::ModelModality;

/// One request modality a pi-ai model may accept.
pub type PiAiModality = ModelModality;

/// pi-ai thinking levels in canonical escalation order.
pub const THINKING_LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

/// Reasoning-dispatch wire formats a profile may name, most-reached first.
pub const SUPPORTED_THINKING_FORMATS: [&str; 11] = [
    "openai",
    "deepseek",
    "openrouter",
    "together",
    "baseten",
    "zai",
    "qwen",
    "chat-template",
    "qwen-chat-template",
    "string-thinking",
    "ant-ling",
];

/// Output-cap field spellings pi-ai accepts.
pub const MAX_TOKENS_FIELDS: [&str; 2] = ["max_completion_tokens", "max_tokens"];

/// Reasoning-budget field spellings pi-ai accepts.
pub const THINKING_TOKEN_BUDGET_FIELDS: [&str; 3] = [
    "thinking_token_budget",
    "thinking_budget",
    "thinking_budget_tokens",
];

/// Prompt-cache marker conventions pi-ai accepts.
pub const CACHE_CONTROL_FORMATS: [&str; 1] = ["anthropic"];

/// Request-state placeholders a `chat_template_kwargs` value may name.
pub const CHAT_TEMPLATE_VARS: [&str; 3] =
    ["thinking.enabled", "thinking.effort", "thinking.budget"];

/// A materialized pi-ai model. Core fields are typed; upstream extensions stay verbatim in `extra`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PiAiModel {
    pub id: String,
    pub name: String,
    pub api: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    pub provider: String,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(default)]
    pub input: Vec<PiAiModality>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl PiAiModel {
    pub fn compat(&self) -> Option<&Map<String, Value>> {
        self.extra.get("compat").and_then(Value::as_object)
    }

    pub fn compat_mut(&mut self) -> Option<&mut Map<String, Value>> {
        self.extra.get_mut("compat").and_then(Value::as_object_mut)
    }

    pub fn thinking_level_map(&self) -> Option<&Map<String, Value>> {
        self.extra
            .get("thinkingLevelMap")
            .and_then(Value::as_object)
    }

    pub fn cost(&self) -> Option<&Value> {
        self.extra.get("cost")
    }

    /// Apply the explicit reasoning result, preserving all unrelated upstream fields.
    pub fn set_reasoning_resolution(
        &mut self,
        reasoning: bool,
        map: Option<IndexMap<String, Value>>,
    ) {
        self.reasoning = reasoning;
        if let Some(map) = map {
            self.extra.insert(
                "thinkingLevelMap".into(),
                Value::Object(map.into_iter().collect::<Map<_, _>>()),
            );
        }
    }

    /// Replace the compat block only when configuration actually supplies one.
    pub fn set_compat(&mut self, compat: IndexMap<String, Value>) {
        self.extra.insert(
            "compat".into(),
            Value::Object(compat.into_iter().collect::<Map<_, _>>()),
        );
    }
}

/// Installed catalog provider facts needed by catalog materialization.
/// Provider execution methods remain owned by the pi-ai runtime unit.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PiAiCatalogProvider {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, rename = "hasOAuth")]
    pub has_oauth: bool,
    /// Display name of the provider's api-key auth method, when it offers one.
    /// Extracted mechanically with the rest of the snapshot; `openai-codex` is
    /// the one installed provider offering none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_name: Option<String>,
    /// Display name of the provider's OAuth method when `hasOAuth` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_name: Option<String>,
    #[serde(default)]
    pub all_model_count: usize,
    #[serde(default)]
    pub chat_models: Vec<PiAiModel>,
}

impl PiAiCatalogProvider {
    /// Whether this adapter serves the provider: it has a chat model, or no
    /// cataloged non-chat model that would prove it is exclusively non-chat.
    pub fn serves_chat(&self) -> bool {
        !self.chat_models.is_empty() || self.all_model_count == 0
    }
}

#[derive(Deserialize)]
struct EmbeddedCatalog<T> {
    providers: Vec<T>,
}

const CATALOG_JSON: &str = include_str!("catalog-data.json");

// Consume the model array before flattening the other fields into the normal
// provider type. This keeps the descriptor's serde defaults and field names in
// one place, without constructing a JSON tree for every model at startup.
#[derive(Deserialize)]
struct CatalogEntry<'a> {
    #[serde(borrow, rename = "chatModels", default, deserialize_with = "model_array")]
    models: Option<&'a RawValue>,
    #[serde(flatten)]
    descriptor: PiAiCatalogProvider,
    #[serde(skip)]
    loaded: OnceLock<PiAiCatalogProvider>,
}

// A missing or empty array means no chat models. Explicit null and non-array
// values are errors, just as they are for the original Vec field.
fn model_array<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<&'de RawValue>, D::Error> {
    let raw = <&RawValue>::deserialize(deserializer)?;
    let contents = raw
        .get()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| serde::de::Error::custom("expected a chatModels array"))?;
    Ok((!contents.trim().is_empty()).then_some(raw))
}

impl CatalogEntry<'_> {
    fn materialize(&self) -> PiAiCatalogProvider {
        let mut provider = self.descriptor.clone();
        if let Some(models) = self.models {
            provider.chat_models = serde_json::from_str(models.get())
                .expect("embedded pi-ai chat models must parse");
        }
        provider
    }
}

struct Catalog<'a> {
    entries: Vec<CatalogEntry<'a>>,
    full: OnceLock<Vec<PiAiCatalogProvider>>,
}

impl<'a> Catalog<'a> {
    fn parse(json: &'a str) -> serde_json::Result<Self> {
        let mut entries = serde_json::from_str::<EmbeddedCatalog<CatalogEntry<'a>>>(json)?.providers;
        entries.retain(|entry| entry.models.is_some() || entry.descriptor.all_model_count == 0);
        Ok(Self {
            entries,
            full: OnceLock::new(),
        })
    }

    fn descriptor(&self, id: &str) -> Option<&PiAiCatalogProvider> {
        self.entries
            .iter()
            .find(|entry| entry.descriptor.id == id)
            .map(|entry| &entry.descriptor)
    }

    fn provider(&self, id: &str) -> Option<&PiAiCatalogProvider> {
        let (index, entry) = self
            .entries
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.descriptor.id == id)?;
        if let Some(full) = self.full.get() {
            return Some(entry.loaded.get().unwrap_or(&full[index]));
        }
        Some(entry.loaded.get_or_init(|| entry.materialize()))
    }

    // Only the explicit bulk API needs a contiguous slice. Previously returned
    // static references must stay valid, but cold routes need no second cache.
    fn providers(&self) -> &[PiAiCatalogProvider] {
        self.full.get_or_init(|| {
            self.entries
                .iter()
                .map(|entry| entry.loaded.get().cloned().unwrap_or_else(|| entry.materialize()))
                .collect()
        })
    }
}

fn catalog() -> &'static Catalog<'static> {
    static CATALOG: OnceLock<Catalog<'static>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        Catalog::parse(CATALOG_JSON).expect("embedded pi-ai catalog JSON must parse")
    })
}

/// Endpoint and authentication metadata only; chat models are not loaded.
pub(crate) fn catalog_descriptor(provider: &str) -> Option<&'static PiAiCatalogProvider> {
    catalog().descriptor(provider)
}

/// Served installed catalog providers in upstream catalog order.
pub fn catalog_providers() -> &'static [PiAiCatalogProvider] {
    catalog().providers()
}

/// One served installed catalog provider by route id.
pub fn catalog_provider(provider: &str) -> Option<&'static PiAiCatalogProvider> {
    catalog().provider(provider)
}

/// Every served catalog provider id in catalog order.
pub fn catalog_provider_ids() -> Vec<String> {
    catalog()
        .entries
        .iter()
        .map(|entry| entry.descriptor.id.clone())
        .collect()
}

/// Every embedded catalog provider id in catalog order, including providers
/// this adapter does not serve. Generated metadata covers all of them, so the
/// drift check reads this unfiltered list.
pub fn embedded_catalog_provider_ids() -> Vec<String> {
    #[derive(Deserialize)]
    struct ProviderId {
        id: String,
    }
    serde_json::from_str::<EmbeddedCatalog<ProviderId>>(CATALOG_JSON)
        .expect("embedded pi-ai catalog JSON must parse")
        .providers
        .into_iter()
        .map(|provider| provider.id)
        .collect()
}

/// Installed chat models for one route, keyed by model id and preserving catalog order.
pub fn catalog_models(provider: &str) -> IndexMap<String, PiAiModel> {
    let Some(provider) = catalog_provider(provider) else {
        return IndexMap::new();
    };
    provider
        .chat_models
        .iter()
        .map(|model| (model.id.clone(), model.clone()))
        .collect()
}

/// Generated display metadata for one catalog provider: endpoint/environment facts only.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PiAiProviderInfo {
    pub id: String,
    pub env: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "defaultBaseURL"
    )]
    pub default_base_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "baseURLEnv"
    )]
    pub base_url_env: Option<Vec<String>>,
}

fn info(id: &str, env: &[&str], default: Option<&str>, base_env: &[&str]) -> PiAiProviderInfo {
    PiAiProviderInfo {
        id: id.into(),
        env: env.iter().map(|value| (*value).to_owned()).collect(),
        default_base_url: default.map(str::to_owned),
        base_url_env: (!base_env.is_empty())
            .then(|| base_env.iter().map(|value| (*value).to_owned()).collect()),
    }
}

/// Exact generated provider metadata from `provider-data.generated.ts`, in catalog order.
pub fn provider_data() -> Vec<PiAiProviderInfo> {
    vec![
        info(
            "amazon-bedrock",
            &[
                "AWS_BEARER_TOKEN_BEDROCK",
                "AWS_PROFILE",
                "AWS_ACCESS_KEY_ID",
                "AWS_SECRET_ACCESS_KEY",
                "AWS_CONTAINER_CREDENTIALS_RELATIVE_URI",
                "AWS_CONTAINER_CREDENTIALS_FULL_URI",
                "AWS_WEB_IDENTITY_TOKEN_FILE",
            ],
            None,
            &["AWS_REGION", "AWS_DEFAULT_REGION"],
        ),
        info(
            "ant-ling",
            &["ANT_LING_API_KEY"],
            Some("https://api.ant-ling.com/v1"),
            &[],
        ),
        info(
            "anthropic",
            &[
                "ANTHROPIC_AUTH_TOKEN",
                "ANTHROPIC_OAUTH_TOKEN",
                "ANTHROPIC_API_KEY",
                "ANTHROPIC_FEDERATION_RULE_ID",
                "ANTHROPIC_ORGANIZATION_ID",
                "ANTHROPIC_IDENTITY_TOKEN_FILE",
                "ANTHROPIC_SERVICE_ACCOUNT_ID",
                "ANTHROPIC_WORKSPACE_ID",
            ],
            Some("https://api.anthropic.com"),
            &[],
        ),
        info(
            "azure",
            &["AZURE_OPENAI_API_KEY"],
            None,
            &["AZURE_OPENAI_BASE_URL", "AZURE_OPENAI_RESOURCE_NAME"],
        ),
        info(
            "baseten",
            &["BASETEN_API_KEY"],
            Some("https://inference.baseten.co/v1"),
            &[],
        ),
        info(
            "cerebras",
            &["CEREBRAS_API_KEY"],
            Some("https://api.cerebras.ai/v1"),
            &[],
        ),
        info(
            "cloudflare-ai-gateway",
            &[
                "CLOUDFLARE_API_KEY",
                "CLOUDFLARE_ACCOUNT_ID",
                "CLOUDFLARE_GATEWAY_ID",
            ],
            None,
            &["CLOUDFLARE_ACCOUNT_ID", "CLOUDFLARE_GATEWAY_ID"],
        ),
        info(
            "cloudflare-workers-ai",
            &["CLOUDFLARE_API_KEY", "CLOUDFLARE_ACCOUNT_ID"],
            None,
            &["CLOUDFLARE_ACCOUNT_ID"],
        ),
        info(
            "deepseek",
            &["DEEPSEEK_API_KEY"],
            Some("https://api.deepseek.com"),
            &[],
        ),
        info(
            "fireworks",
            &["FIREWORKS_API_KEY"],
            Some("https://api.fireworks.ai/inference"),
            &[],
        ),
        info(
            "github-copilot",
            &["COPILOT_GITHUB_TOKEN"],
            Some("https://api.individual.githubcopilot.com"),
            &[],
        ),
        info(
            "gmi-cloud",
            &["GMI_API_KEY"],
            Some("https://api.gmi-serving.com/v1"),
            &[],
        ),
        info(
            "google",
            &["GEMINI_API_KEY"],
            Some("https://generativelanguage.googleapis.com/v1beta"),
            &[],
        ),
        info(
            "google-vertex",
            &[
                "GOOGLE_CLOUD_API_KEY",
                "GOOGLE_APPLICATION_CREDENTIALS",
                "GOOGLE_CLOUD_PROJECT",
                "GCLOUD_PROJECT",
                "GOOGLE_CLOUD_LOCATION",
            ],
            None,
            &[
                "GOOGLE_CLOUD_PROJECT",
                "GCLOUD_PROJECT",
                "GOOGLE_CLOUD_LOCATION",
            ],
        ),
        info(
            "groq",
            &["GROQ_API_KEY"],
            Some("https://api.groq.com/openai/v1"),
            &[],
        ),
        info(
            "huggingface",
            &["HF_TOKEN"],
            Some("https://router.huggingface.co/v1"),
            &[],
        ),
        info(
            "kimi-coding",
            &["KIMI_API_KEY"],
            Some("https://api.kimi.com/coding/v1"),
            &[],
        ),
        info(
            "meta",
            &["META_API_KEY"],
            Some("https://api.meta.ai/v1"),
            &[],
        ),
        info(
            "minimax",
            &["MINIMAX_API_KEY"],
            Some("https://api.minimax.io/anthropic"),
            &[],
        ),
        info(
            "minimax-cn",
            &["MINIMAX_CN_API_KEY"],
            Some("https://api.minimaxi.com/anthropic"),
            &[],
        ),
        info(
            "mistral",
            &["MISTRAL_API_KEY"],
            Some("https://api.mistral.ai"),
            &[],
        ),
        info(
            "moonshotai",
            &["MOONSHOT_API_KEY"],
            Some("https://api.moonshot.ai/v1"),
            &[],
        ),
        info(
            "moonshotai-cn",
            &["MOONSHOT_API_KEY"],
            Some("https://api.moonshot.cn/v1"),
            &[],
        ),
        info(
            "nvidia",
            &["NVIDIA_API_KEY"],
            Some("https://integrate.api.nvidia.com/v1"),
            &[],
        ),
        info(
            "openai",
            &["OPENAI_API_KEY"],
            Some("https://api.openai.com/v1"),
            &[],
        ),
        info(
            "openai-codex",
            &[],
            Some("https://chatgpt.com/backend-api"),
            &[],
        ),
        info("opencode", &["OPENCODE_API_KEY"], None, &[]),
        info("opencode-go", &["OPENCODE_API_KEY"], None, &[]),
        info(
            "openrouter",
            &["OPENROUTER_API_KEY"],
            Some("https://openrouter.ai/api/v1"),
            &[],
        ),
        info(
            "qwen-token-plan",
            &["QWEN_TOKEN_PLAN_TEAM_API_KEY", "QWEN_TOKEN_PLAN_API_KEY"],
            Some("https://token-plan.maas.qwencloudapi.com/compatible-mode/v1"),
            &[],
        ),
        info(
            "qwen-token-plan-cn",
            &["QWEN_TOKEN_PLAN_TEAM_CN_API_KEY", "QWEN_TOKEN_PLAN_CN_API_KEY"],
            Some("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1"),
            &[],
        ),
        info(
            "qwen-token-plan-individual",
            &["QWEN_TOKEN_PLAN_INDIVIDUAL_API_KEY", "QWEN_TOKEN_PLAN_API_KEY"],
            Some("https://token-plan.maas.qwencloudapi.com/compatible-mode/v1"),
            &[],
        ),
        info(
            "qwen-token-plan-individual-cn",
            &["QWEN_TOKEN_PLAN_INDIVIDUAL_CN_API_KEY", "QWEN_TOKEN_PLAN_CN_API_KEY"],
            Some("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1"),
            &[],
        ),
        info(
            "radius",
            &["RADIUS_API_KEY"],
            Some("https://radius.pi.dev/v1"),
            &[],
        ),
        info(
            "together",
            &["TOGETHER_API_KEY"],
            Some("https://api.together.ai/v1"),
            &[],
        ),
        info("typesafe", &["TYPESAFE_API_KEY"], None, &[]),
        info(
            "vercel-ai-gateway",
            &["AI_GATEWAY_API_KEY"],
            Some("https://ai-gateway.vercel.sh"),
            &[],
        ),
        info("xai", &["XAI_API_KEY"], Some("https://api.x.ai/v1"), &[]),
        info(
            "xiaomi",
            &["XIAOMI_API_KEY"],
            Some("https://api.xiaomimimo.com/v1"),
            &[],
        ),
        info(
            "xiaomi-token-plan-ams",
            &["XIAOMI_TOKEN_PLAN_AMS_API_KEY"],
            Some("https://token-plan-ams.xiaomimimo.com/v1"),
            &[],
        ),
        info(
            "xiaomi-token-plan-cn",
            &["XIAOMI_TOKEN_PLAN_CN_API_KEY"],
            Some("https://token-plan-cn.xiaomimimo.com/v1"),
            &[],
        ),
        info(
            "xiaomi-token-plan-sgp",
            &["XIAOMI_TOKEN_PLAN_SGP_API_KEY"],
            Some("https://token-plan-sgp.xiaomimimo.com/v1"),
            &[],
        ),
        info(
            "zai",
            &["ZAI_API_KEY"],
            Some("https://api.z.ai/api/coding/paas/v4"),
            &[],
        ),
        info(
            "zai-coding-cn",
            &["ZAI_CODING_CN_API_KEY"],
            Some("https://open.bigmodel.cn/api/coding/paas/v4"),
            &[],
        ),
    ]
}

/// Generated defaults for configuration surfaces, including whether the provider owns OAuth.
pub fn provider_defaults_of(provider: &PiAiCatalogProvider) -> Value {
    if let Some(data) = provider_data()
        .into_iter()
        .find(|data| data.id == provider.id)
    {
        let mut object = Map::new();
        if let Some(url) = data.default_base_url {
            object.insert("defaultBaseURL".into(), Value::String(url));
        }
        if let Some(base_url_env) = data.base_url_env {
            object.insert(
                "baseURLEnv".into(),
                Value::Array(base_url_env.into_iter().map(Value::String).collect()),
            );
        }
        object.insert(
            "nativeAuth".into(),
            serde_json::json!({ "env": data.env, "oauth": provider.has_oauth }),
        );
        return Value::Object(object);
    }
    match &provider.base_url {
        Some(base_url) if !base_url.contains('{') => {
            serde_json::json!({"defaultBaseURL": base_url})
        }
        _ => serde_json::json!({}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// pi-ai 1.11.0's chat models per route, and DSH's own GMI Cloud.
    #[test]
    fn every_route_lists_the_shipped_number_of_models() {
        let listed: Vec<(&str, usize)> = catalog_providers()
            .iter()
            .map(|provider| (provider.id.as_str(), provider.chat_models.len()))
            .collect();
        let mut expected = vec![
            ("amazon-bedrock", 215), ("ant-ling", 5), ("anthropic", 18), ("azure", 40), ("baseten", 16),
            ("cerebras", 3), ("cloudflare-ai-gateway", 50), ("cloudflare-workers-ai", 14), ("deepseek", 2),
            ("fireworks", 73), ("github-copilot", 30), ("gmi-cloud", 87), ("google", 25),
            ("google-vertex", 14), ("groq", 4), ("huggingface", 94), ("kimi-coding", 6), ("meta", 6),
            ("minimax", 7), ("minimax-cn", 7), ("mistral", 24), ("moonshotai", 6), ("moonshotai-cn", 6),
            ("nvidia", 13), ("openai", 39), ("openai-codex", 11), ("opencode", 94), ("opencode-go", 32),
            ("openrouter", 432), ("qwen-token-plan", 20), ("qwen-token-plan-cn", 20),
            ("qwen-token-plan-individual", 13), ("qwen-token-plan-individual-cn", 13), ("radius", 41),
            ("together", 22), ("typesafe", 0), ("vercel-ai-gateway", 310), ("xai", 4), ("xiaomi", 3),
            ("xiaomi-token-plan-ams", 3), ("xiaomi-token-plan-cn", 3), ("xiaomi-token-plan-sgp", 3),
            ("zai", 3), ("zai-coding-cn", 3),
        ];
        // A route without a chat model is not served.
        expected.retain(|(_, count)| *count > 0);
        assert_eq!(listed, expected);
    }

    #[test]
    fn served_catalog_preserves_chat_providers_and_their_metadata() {
        let catalog =
            serde_json::from_str::<EmbeddedCatalog<PiAiCatalogProvider>>(CATALOG_JSON).unwrap();
        let all_ids = catalog
            .providers
            .iter()
            .map(|provider| provider.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(embedded_catalog_provider_ids(), all_ids);

        let expected: Vec<_> = catalog
            .providers
            .into_iter()
            .filter(PiAiCatalogProvider::serves_chat)
            .collect();
        assert_eq!(catalog_providers(), expected.as_slice());
    }
}

#[cfg(test)]
#[path = "model_catalog_tests.rs"]
mod catalog_tests;
