//! Account-advertised subscription models only. Reference: dsh-codex-subscription
//! 04bc028, src/model-catalog.js:58–151,181–196,338–383.
use crate::accounts::Access;
use dsh_llm_llm::units::u085b::types::{
    LlmModelContext, LlmModelInfo, LlmModelReasoningInfo, LlmReasoningEffortInfo,
    LlmResolvedModelInfo, ModelModality,
};
use reqwest::{
    Client, StatusCode,
    header::{ETAG, HeaderValue, IF_NONE_MATCH},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    fs,
    io::{AsyncReadExt, AsyncWriteExt},
    sync::Mutex,
};

const URL: &str = "https://chatgpt.com/backend-api/codex/models?client_version=3.3.0";
const LEVELS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
const MAX_BYTES: usize = 4 * 1024 * 1024;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.key())]
pub enum CatalogError {
    SignedOut,
    Unauthorized,
    AccessDenied,
    Blocked,
    Timeout,
    Network,
    Malformed,
    Empty,
    MissingCache,
}

impl CatalogError {
    // src/locales/en.js:44,441–443,496,504; src/http-failure.js:75–82.
    pub fn key(&self) -> &'static str {
        match self {
            Self::SignedOut => "catalogSignedOut",
            Self::Unauthorized => "accountRenewSignIn",
            Self::AccessDenied => "accessDenied",
            Self::Blocked => "resetBlocked",
            Self::Timeout => "catalogTimeout",
            _ => "catalogFailed",
        }
    }
}

impl From<reqwest::Error> for CatalogError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else {
            Self::Network
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ServiceTier {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(skip)]
    fallback_label: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub input: Vec<ModelModality>,
    pub context_window: Option<u64>,
    pub max_context_window: Option<u64>,
    pub effective_context_window_percent: u64,
    pub efforts: Vec<String>,
    pub default_effort: Option<String>,
    pub supports_reasoning_effort_updates: bool,
    pub ultra_effective_effort: Option<String>,
    #[serde(skip)]
    pub persistent: Option<Persistent>,
    pub service_tiers: Vec<ServiceTier>,
    pub supports_fast: bool,
    pub supports_ultrafast: bool,
    pub support_verbosity: bool,
    pub default_verbosity: Option<String>,
    pub retirement_at: Option<i64>,
    pub upgrade_to: Option<String>,
}

/// What a model is told while it works in persistent mode.
#[derive(Clone, Debug, PartialEq)]
pub struct Persistent {
    pub instructions: String,
    pub budget: Option<Budget>,
}
/// The time a persistent turn has, and how often it gets all of it again.
#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    pub instructions: String,
    deadline: String,
    seconds: i64,
    renewal: Option<i64>,
}
impl Budget {
    /// When the time of a turn that began at `start` began, as seen at `now`.
    pub fn renewed(&self, start: DateTime<Utc>, now: DateTime<Utc>) -> DateTime<Utc> {
        let due = self.renewal.is_some_and(|after| (now - start).num_seconds() >= after);
        if due { now } else { start }
    }
    /// The sentence that names the end of the time that began at `start`.
    pub fn deadline(&self, start: DateTime<Utc>) -> String {
        let end = start + chrono::Duration::seconds(self.seconds);
        self.deadline.replace("{{ deadline }}", &end.format("%Y-%m-%d %H:%M:%S UTC").to_string())
    }
}
/// Codex protocol/src/openai_models.rs `ModelMessages`: a model that does not
/// word the mode itself gets DSH's words, and an empty text stands for none.
fn persistent(row: &Value) -> Persistent {
    let messages = &row["model_messages"];
    let budget = &messages["persistent_turn_budget"];
    let instructions = messages["persistent_instructions"].as_str().unwrap_or(
        "You are in persistent mode. The user wants thorough, finished work: keep going until the goal is met and verified, look for useful follow-up within its scope, and end the turn only when more work would not improve the result. Respect every limit the user sets.",
    );
    Persistent {
        instructions: instructions
            .trim()
            .replace("{{ approval_request_channel }}", "")
            .replace("{{ async_message_tool }}", "commentary"),
        budget: positive(&budget["budget_seconds"])
            .filter(|seconds| *seconds <= u64::from(u32::MAX))
            .zip(budget["deadline_template"].as_str())
            .map(|(seconds, deadline)| Budget {
                instructions: budget["instructions"].as_str().unwrap_or_default().trim().into(),
                deadline: deadline.into(),
                seconds: seconds as i64,
                renewal: positive(&budget["refresh_interval_seconds"]).map(|seconds| seconds as i64),
            }),
    }
}

// settings-contract.js:80–111,176–213; pi-ai-runtime.js:217–228.
impl Model {
    fn budget_key(&self) -> &str {
        if self.id.starts_with("gpt-5.6-") {
            "gpt-5.6"
        } else {
            &self.id
        }
    }
    fn budget_bounds(&self) -> (u64, u64) {
        let cap = match self.budget_key() {
            "gpt-5.4" => Some(1_000_000),
            "gpt-5.4-mini" => Some(400_000),
            "gpt-5.5" => Some(272_000),
            "gpt-5.6" | "gpt-6-astra" => Some(872_000),
            _ => None,
        };
        let max = self
            .max_context_window
            .or(cap)
            .or(self.context_window)
            .unwrap_or(272_000)
            .min(16_000_000);
        let default = if cap.is_some() {
            272_000
        } else {
            self.context_window.unwrap_or(272_000)
        };
        (max, default.clamp(max.min(128_000), max))
    }
    pub(crate) fn apply_budget(&mut self, prefs: &Value) {
        if self.id == "gpt-5.3-codex-spark" {
            return;
        }
        let (max, default) = self.budget_bounds();
        self.context_window = match prefs["contextMode"].as_str() {
            Some("extended") => Some(max),
            Some("custom") => Some(
                prefs["customContextModels"][self.budget_key()]
                    .as_u64()
                    .unwrap_or(default)
                    .clamp(max.min(128_000), max),
            ),
            _ => self.context_window,
        };
    }
    /// The name without its family, for a list of one family's models.
    fn variant(&self) -> &str {
        match self.name.get(..7) {
            Some(family) if family.eq_ignore_ascii_case("GPT-5.6") => {
                self.name[7..].strip_prefix([' ', '-']).unwrap_or(&self.name)
            }
            _ => &self.name,
        }
    }
    pub(crate) fn budget_groups(models: &[Model]) -> Vec<Value> {
        let mut groups = Vec::<Value>::new();
        for m in models {
            let key = m.budget_key();
            if !crate::preferences::valid_key(key) {
                continue;
            }
            let (max, default) = m.budget_bounds();
            let fixed = key == "gpt-5.3-codex-spark";
            if let Some(g) = groups.iter_mut().find(|g| g["key"] == key) {
                g["maximum"] = Value::from(max.min(g["maximum"].as_u64().unwrap_or(max)));
                if let Some(label) = g["label"].as_str() {
                    g["label"] = format!("{label} / {}", m.variant()).into();
                }
                continue;
            }
            groups.push(serde_json::json!({"key":key,"label":if key=="gpt-5.6"{format!("GPT-5.6 {}",m.variant())}else{m.name.clone()},"maximum":if fixed{128_000}else{max},"default":default,"fixed":fixed}));
        }
        groups
    }
}
impl Model {
    /// Only generated labels are localized; preserve upstream names verbatim.
    pub fn localize(&mut self, lang: &str) {
        if self.id == "gpt-reserve" {
            self.name = format!(
                "GPT-Reserve ({})",
                crate::locale::text(lang, "imageExperimental")
            );
            if let Some(date) = self
                .retirement_at
                .and_then(chrono::DateTime::from_timestamp_millis)
            {
                self.name
                    .push_str(&format!(" (retires {})", date.date_naive()));
            }
        }
        for tier in &mut self.service_tiers {
            if let Some(key) = tier.fallback_label {
                tier.name = crate::locale::text(lang, key).to_owned();
            }
        }
    }

    /// The model's own effort behind `level`, or nothing when it has no such level.
    pub fn own_effort<'a>(&'a self, level: &'a str) -> Option<&'a str> {
        if !self.efforts.iter().any(|id| id == level) {
            None
        } else if level == ULTRA {
            let effort = self.ultra_effective_effort.as_deref()?;
            Some(if effort == "none" { "off" } else { effort })
        } else {
            Some(level)
        }
    }

    pub fn info(&self) -> LlmModelInfo {
        LlmModelInfo {
            provider: "openai-codex".into(),
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            input_modalities: Some(self.input.clone()),
            badge: None,
        }
    }

    pub fn resolved(&self) -> LlmResolvedModelInfo {
        let info = self.info();
        // src/context-budget.js:1–9. Never mutate raw catalog/settings capacity.
        let context = self.context_window.map(|raw| LlmModelContext {
            context_window: (raw * self.effective_context_window_percent / 100) as f64,
        });
        let reasoning = (!self.efforts.is_empty()).then(|| LlmModelReasoningInfo {
            efforts: self
                .efforts
                .iter()
                .map(|id| LlmReasoningEffortInfo {
                    id: id.clone(),
                    // ultra-execution.js describe: the preset names the effort it uses.
                    name: match &self.ultra_effective_effort {
                        Some(effort) if id == ULTRA => format!("Ultra (DSH parallel · {effort})"),
                        _ => id.clone(),
                    },
                    description: None,
                })
                .collect(),
            default_effort: self.default_effort.clone(),
        });
        LlmResolvedModelInfo {
            provider: info.provider,
            id: info.id,
            name: info.name,
            description: info.description,
            input_modalities: info.input_modalities,
            badge: None,
            context,
            default_max_tokens: None,
            reasoning,
            system_prompt_update: None,
            tool_update: None,
        }
    }
}

fn nonempty(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}
fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
fn positive(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .filter(|n| (1..=9_007_199_254_740_991).contains(n))
}

/// A host preset that delegates proactively; requests carry the model's own effort.
pub const ULTRA: &str = "ultra";
/// The effort with which a model keeps working on a task by itself for hours.
pub const PERSISTENT: &str = "persistent";
// src/ultra-effort.js:5–13. Preserve the catalog order for the last-effort fallback.
fn ultra(levels: &[&str], requested: Option<&str>) -> Option<String> {
    if !levels.contains(&"ultra") {
        return None;
    }
    let effective = requested
        .filter(|s| *s != "ultra" && levels.contains(s))
        .or_else(|| levels.contains(&"max").then_some("max"))
        .or_else(|| levels.iter().rev().copied().find(|s| *s != "ultra"))
        .unwrap_or("medium");
    LEVELS.contains(&effective).then(|| effective.into())
}

fn tiers(row: &Value) -> Vec<ServiceTier> {
    let known = |id: &&str| matches!(*id, "fast" | "priority" | "ultrafast");
    let mut result: Vec<_> = items(&row["service_tiers"])
        .iter()
        .filter_map(|item| {
            let id = item["id"].as_str().filter(known)?;
            Some(ServiceTier {
                id: id.into(),
                name: nonempty(&item["name"]).unwrap_or(id).into(),
                description: nonempty(&item["description"]).unwrap_or_default().into(),
                fallback_label: None,
            })
        })
        .collect();
    for id in items(&row["additional_speed_tiers"])
        .iter()
        .filter_map(Value::as_str)
        .filter(known)
    {
        if !result.iter().any(|tier| tier.id == id) {
            result.push(ServiceTier {
                id: id.into(),
                name: String::new(),
                fallback_label: Some(if id == "ultrafast" {
                    "speedUltrafast"
                } else {
                    "speedFast"
                }),
                description: String::new(),
            });
        }
    }
    result
}

// src/model-catalog.js:17–55. Keep the date locale-neutral and the route unchanged.
fn retirement(row: &Value, now: i64) -> (Option<i64>, Option<String>) {
    let sources = [&row["upgrade"], &row["upgrade_info"], &row["upgradeInfo"]];
    let upgrade = nonempty(sources[0])
        .into_iter()
        .chain(sources.iter().filter_map(|s| nonempty(&s["model"])))
        .find(|id| {
            id.len() <= 80
                && id.as_bytes()[0].is_ascii_lowercase()
                && id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        })
        .map(str::to_owned);
    let date = std::iter::once(row)
        .chain(sources)
        .flat_map(|s| [&s["retirement_at"], &s["retirementAt"]])
        .find_map(|v| {
            if let Some(seconds) = positive(v) {
                return chrono::DateTime::from_timestamp(seconds as i64, 0)
                    .map(|t| t.timestamp_millis());
            }
            chrono::DateTime::parse_from_rfc3339(v.as_str()?)
                .ok()
                .map(|t| t.timestamp_millis())
                .filter(|t| *t > 0)
        })
        .filter(|t| *t > now);
    (date, upgrade)
}

/// The highest-numbered `gpt-<version>-luna` model (model-catalog.js:158–161).
pub(crate) fn latest_luna(models: &[Model]) -> Option<&str> {
    models
        .iter()
        .filter_map(|model| {
            let version = model.id.strip_prefix("gpt-")?.strip_suffix("-luna")?;
            let parts: Option<Vec<u32>> = version.split('.').map(|n| n.parse().ok()).collect();
            Some((parts?, model.id.as_str()))
        })
        .max()
        .map(|(_, id)| id)
}
pub fn parse_catalog(raw: &Value) -> Result<Vec<Model>, CatalogError> {
    let rows = raw["models"].as_array().ok_or(CatalogError::Malformed)?;
    let now = chrono::Utc::now().timestamp_millis();
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for row in rows {
        let Some(id) = nonempty(&row["slug"]) else {
            continue;
        };
        let reserve = id == "gpt-reserve";
        if !(row["visibility"] == "list" || reserve && row["visibility"] == "hide")
            || !seen.insert(id)
        {
            continue;
        }
        let levels: Vec<_> = items(&row["supported_reasoning_levels"])
            .iter()
            .filter_map(|v| v["effort"].as_str())
            .collect();
        let supported: HashSet<_> = levels.iter().map(|s| s.trim()).collect();
        let ultra_effective_effort = ultra(&levels, row["multi_agent_reasoning_effort"].as_str());
        let mut efforts: Vec<String> = LEVELS
            .into_iter()
            .filter(|s| supported.contains(s))
            .map(|s| if s == "none" { "off" } else { s }.to_owned())
            .collect();
        if ultra_effective_effort.is_some() && !efforts.is_empty() {
            efforts.push(ULTRA.into());
        }
        let persistent = supported.contains(PERSISTENT).then(|| persistent(row));
        if persistent.is_some() && !efforts.is_empty() {
            efforts.push(PERSISTENT.into());
        }
        let default_effort = row["default_reasoning_level"]
            .as_str()
            .map(|s| if s == "none" { "off" } else { s })
            // A mode that works for hours is never chosen for the user.
            .filter(|s| *s != PERSISTENT && efforts.iter().any(|e| e == s))
            .map(str::to_owned);
        let mut input = match row["input_modalities"].as_array() {
            None => vec![ModelModality::Text, ModelModality::Image],
            Some(values) => values
                .iter()
                .filter_map(|v| match v.as_str()? {
                    "text" => Some(ModelModality::Text),
                    "image" => Some(ModelModality::Image),
                    _ => None,
                })
                .collect(),
        };
        if input.is_empty() {
            input.push(ModelModality::Text);
        }
        let service_tiers = tiers(row);
        let max_context_window = positive(&row["max_context_window"]);
        let (retirement_at, upgrade_to) = retirement(row, now);
        let mut name = nonempty(&row["display_name"]).unwrap_or(id).to_owned();
        let mut description = nonempty(&row["description"]).map(str::to_owned);
        if let Some(date) = retirement_at.and_then(chrono::DateTime::from_timestamp_millis) {
            let date = date.date_naive();
            name.push_str(&format!(" (retires {date})"));
            // model-catalog.js:44-56: the menu shows names, the card the whole notice.
            let target = upgrade_to
                .as_deref()
                .map(|target| {
                    let name = rows
                        .iter()
                        .find(|row| nonempty(&row["slug"]) == Some(target))
                        .and_then(|row| nonempty(&row["display_name"]))
                        .unwrap_or(target);
                    format!(" Switch to {name} to keep working.")
                })
                .unwrap_or_default();
            let notice = format!("Retires on {date} (UTC).{target}");
            description = Some(match description {
                Some(text) => format!("{text}\n{notice}"),
                None => notice,
            });
        }
        let mut model = Model {
            id: id.into(),
            name,
            description,
            input,
            context_window: positive(&row["context_window"]).or(max_context_window).or(Some(BASE_WINDOW)),
            max_context_window,
            effective_context_window_percent: positive(&row["effective_context_window_percent"])
                .filter(|n| *n <= 100)
                .unwrap_or(95),
            efforts,
            default_effort,
            supports_reasoning_effort_updates: row["supports_reasoning_effort_updates"] == true,
            ultra_effective_effort,
            persistent,
            supports_fast: service_tiers
                .iter()
                .any(|s| matches!(s.id.as_str(), "priority" | "fast")),
            supports_ultrafast: service_tiers.iter().any(|s| s.id == "ultrafast"),
            service_tiers,
            support_verbosity: row["support_verbosity"] == true,
            default_verbosity: row["default_verbosity"]
                .as_str()
                .filter(|s| matches!(*s, "low" | "medium" | "high"))
                .map(str::to_owned),
            retirement_at,
            upgrade_to,
        };
        model.localize("en");
        result.push((reserve, row["priority"].as_f64().unwrap_or_default(), model));
    }
    result.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    Ok(result.into_iter().map(|(_, _, model)| model).collect())
}

fn reviewer(catalog: &Value, parent: &str) -> Option<(String, Option<String>)> {
    let row = |id: &str| {
        catalog["models"].as_array()?.iter().find(|row| row["slug"].as_str() == Some(id))
    };
    let id = row(parent)
        .and_then(|row| nonempty(&row["auto_review_model_override"]))
        .unwrap_or("codex-auto-review");
    let model = row(id)?;
    let low = model["supported_reasoning_levels"].as_array().into_iter().flatten().any(|level| {
        level.as_str().or_else(|| level["effort"].as_str()) == Some("low")
    });
    let effort = if low { Some("low") } else { nonempty(&model["default_reasoning_level"]) };
    Some((id.to_owned(), effort.map(str::to_owned)))
}

/// The window of the models this service started with, for a row without one
/// (model-catalog.js:198-218). Compaction needs a limit to work with.
const BASE_WINDOW: u64 = 272_000;

// src/model-catalog-cache.js:6–37,47–80,100–104. Cache only the raw directory
// and its validator; credentials are never stored here, including in error paths.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    schema_version: u8,
    account_key: String,
    saved_at: i64,
    etag: Option<String>,
    raw_catalog: Value,
}

fn account_key(id: &str) -> String {
    format!("{:x}", Sha256::digest(id.as_bytes()))
}

impl Entry {
    fn valid(&self, key: &str, now: i64) -> bool {
        self.schema_version == 1
            && self.account_key == key
            && self.saved_at > 0
            && self.saved_at <= now
            && now - self.saved_at <= DAY_MS
            && self
                .etag
                .as_deref()
                .is_none_or(|tag| HeaderValue::from_str(tag).is_ok())
    }

    fn models(&self) -> Result<Vec<Model>, CatalogError> {
        let models = parse_catalog(&self.raw_catalog)?;
        if models.is_empty() {
            return Err(CatalogError::Empty);
        }
        Ok(models)
    }

    async fn load(dir: &Path, key: &str, now: i64) -> Option<Self> {
        let file = fs::File::open(dir.join(format!("{key}.json"))).await.ok()?;
        let mut data = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut data)
            .await
            .ok()?;
        if data.len() > MAX_BYTES {
            return None;
        }
        let entry: Self = serde_json::from_slice(&data).ok()?;
        if !entry.valid(key, now) {
            return None;
        }
        Some(entry)
    }

    async fn save(&self, dir: &Path) -> std::io::Result<()> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let data = serde_json::to_vec(self)?;
        if data.len() > MAX_BYTES {
            return Ok(());
        }
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        builder.recursive(true).create(dir).await?;
        let path = dir.join(format!("{}.json", self.account_key));
        let tmp = dir.join(format!(
            "{}.{}.{}.{}.tmp",
            self.account_key,
            self.saved_at,
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        opts.mode(0o600);
        let mut file = opts.create_new(true).write(true).open(&tmp).await?;
        let saved = async {
            file.write_all(&data).await?;
            file.sync_all().await?;
            drop(file);
            fs::rename(&tmp, path).await
        }
        .await;
        if saved.is_err() {
            let _ = fs::remove_file(tmp).await;
        }
        saved
    }
}

struct Snapshot {
    entry: Entry,
    models: Vec<Model>,
    refreshed: Option<Instant>,
}

impl Snapshot {
    fn cached(&self, key: &str, now: i64, force: bool, started: Instant) -> Option<Vec<Model>> {
        if !self.entry.valid(key, now) || (force && !self.refreshed.is_some_and(|at| at >= started))
        {
            return None;
        }
        if self
            .models
            .iter()
            .any(|m| m.retirement_at.is_some_and(|at| at <= now))
        {
            return self.entry.models().ok();
        }
        Some(self.models.clone())
    }
}

// tests/model-catalog.test.mjs:388–442: a pending refresh never blocks a
// normal read of the current directory. Only writers hold the flight lock.
#[derive(Default)]
struct AccountCache {
    flight: Mutex<()>,
    published: Mutex<Option<Arc<Snapshot>>>,
}

/// Each account has its own flight lock. An old account's late response cannot
/// change another account's entries, including when persisted to disk.
#[derive(Default)]
pub struct Catalog {
    directory: Option<PathBuf>,
    accounts: Mutex<HashMap<String, Arc<AccountCache>>>,
}

impl Catalog {
    pub fn with_cache_dir(directory: PathBuf) -> Self {
        Self {
            directory: Some(directory),
            ..Self::default()
        }
    }

    async fn slot(&self, key: &str) -> Arc<AccountCache> {
        self.accounts
            .lock()
            .await
            .entry(key.to_owned())
            .or_default()
            .clone()
    }

    /// Whether this account's models came from disk and were never refreshed.
    pub(crate) async fn restored(&self, access: &Access) -> bool {
        let key = account_key(&format!("{}:{}", access.id, access.account_id));
        let slot = self.slot(&key).await;
        let published = slot.published.lock().await;
        published.as_ref().is_some_and(|s| s.refreshed.is_none())
    }

    /// The model Codex reviews approvals with for a chat on `parent`, and its
    /// effort, when this account's directory lists one at any visibility
    /// (model-catalog.js:165-179).
    pub(crate) async fn reviewer(
        &self,
        access: &Access,
        parent: &str,
    ) -> Option<(String, Option<String>)> {
        let key = account_key(&format!("{}:{}", access.id, access.account_id));
        let slot = self.slot(&key).await;
        let published = slot.published.lock().await;
        reviewer(&published.as_ref()?.entry.raw_catalog, parent)
    }

    /// The models already loaded for this account, and whether the service sent
    /// them during this run. Makes no request.
    pub(crate) async fn known(&self, access: &Access) -> Option<(Vec<Model>, bool)> {
        let key = account_key(&format!("{}:{}", access.id, access.account_id));
        let slot = self.slot(&key).await;
        let published = slot.published.lock().await;
        published.as_ref().map(|s| (s.models.clone(), s.refreshed.is_some()))
    }

    /// Models this run already loaded stay usable when a refresh fails, however
    /// old they are. A forced refresh reports its failure.
    pub async fn models(
        &self,
        client: &Client,
        access: &Access,
        force: bool,
    ) -> Result<Vec<Model>, CatalogError> {
        let result = self.fetch(client, access, force).await;
        if result.is_err() && !force {
            let key = account_key(&format!("{}:{}", access.id, access.account_id));
            let slot = self.slot(&key).await;
            if let Some(snapshot) = slot.published.lock().await.as_ref() {
                return Ok(snapshot.models.clone());
            }
        }
        result
    }

    /// The supplied client must disable redirects (src/model-catalog.js:358–360).
    /// A failed forced refresh leaves the last good entry available to readers.
    async fn fetch(
        &self,
        client: &Client,
        access: &Access,
        force: bool,
    ) -> Result<Vec<Model>, CatalogError> {
        if access.account_id.trim().is_empty() || access.token.trim().is_empty() {
            return Err(CatalogError::SignedOut);
        }
        let key = account_key(&format!("{}:{}", access.id, access.account_id));
        let started = Instant::now();
        let slot = self.slot(&key).await;
        let read =
            |s: &Snapshot| s.cached(&key, chrono::Utc::now().timestamp_millis(), force, started);
        if let Some(models) = slot.published.lock().await.as_deref().and_then(read) {
            return Ok(models);
        }
        let _flight = slot.flight.lock().await;
        let mut snapshot = slot.published.lock().await.clone();
        if snapshot.is_none()
            && let Some(dir) = &self.directory
        {
            let now = chrono::Utc::now().timestamp_millis();
            if let Ok(Some(entry)) =
                tokio::time::timeout(Duration::from_secs(10), Entry::load(dir, &key, now)).await
                && let Ok(models) = entry.models()
            {
                snapshot = Some(Arc::new(Snapshot {
                    entry,
                    models,
                    refreshed: None,
                }));
                *slot.published.lock().await = snapshot.clone();
            }
        }
        if let Some(models) = snapshot.as_deref().and_then(read) {
            return Ok(models);
        }
        let current = snapshot.as_deref().map(|s| &s.entry);
        let mut request = client
            .get(URL)
            .timeout(Duration::from_secs(60))
            .bearer_auth(&access.token)
            .header("chatgpt-account-id", &access.account_id)
            .header("accept", "application/json")
            .header("originator", "pi")
            .header("user-agent", crate::provider::USER_AGENT);
        if let Some(tag) = current.and_then(|e| e.etag.as_deref()) {
            request = request.header(IF_NONE_MATCH, tag);
        }
        let mut response = request.send().await?;
        if response.url().as_str() != URL {
            return Err(CatalogError::Network);
        }
        let etag = response
            .headers()
            .get(ETAG)
            .and_then(|s| s.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let raw_catalog = match response.status() {
            StatusCode::NOT_MODIFIED => current
                .ok_or(CatalogError::MissingCache)?
                .raw_catalog
                .clone(),
            StatusCode::UNAUTHORIZED => return Err(CatalogError::Unauthorized),
            StatusCode::FORBIDDEN => {
                let headers = response.headers().clone();
                let mut body = Vec::new();
                while body.len() < 8192
                    && let Ok(Some(chunk)) = response.chunk().await
                {
                    body.extend_from_slice(&chunk);
                }
                return Err(
                    if crate::failure::blocked(&headers, &String::from_utf8_lossy(&body)) {
                        CatalogError::Blocked
                    } else {
                        CatalogError::AccessDenied
                    },
                );
            }
            status if status.is_success() => {
                let mut body = Vec::new();
                while let Some(chunk) = response.chunk().await? {
                    if chunk.len() > MAX_BYTES - body.len() {
                        return Err(CatalogError::Malformed);
                    }
                    body.extend_from_slice(&chunk);
                }
                serde_json::from_slice(&body).map_err(|_| CatalogError::Malformed)?
            }
            _ => return Err(CatalogError::Network),
        };
        let entry = Entry {
            schema_version: 1,
            account_key: key,
            saved_at: chrono::Utc::now().timestamp_millis(),
            etag: etag.or_else(|| current.and_then(|e| e.etag.clone())),
            raw_catalog,
        };
        let models = entry.models()?;
        let published = Arc::new(Snapshot {
            entry,
            models: models.clone(),
            refreshed: Some(Instant::now()),
        });
        *slot.published.lock().await = Some(published.clone());
        if let Some(dir) = &self.directory {
            // Persistence is best-effort: cache failure cannot discard a good directory.
            let _ = tokio::time::timeout(Duration::from_secs(10), published.entry.save(dir)).await;
        }
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Handwritten fixtures after tests/model-catalog.test.mjs:248–308,948–964.
    #[test]
    fn filters_by_account_and_keeps_reserve_last() -> Result<(), CatalogError> {
        let models = parse_catalog(&json!({"models":[null,
            {"slug":"gpt-reserve","visibility":"hide","priority":-5},
            {"slug":"hidden","visibility":"hide"},
            {"slug":"gpt-next","visibility":"list","priority":10,"display_name":" GPT Next ","supported_in_api":false},
            {"slug":"gpt-next","visibility":"list","priority":-1},
            {"slug":"gpt-other","visibility":"list","input_modalities":["audio"]}
        ]}))?;
        assert_eq!(
            models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["gpt-other", "gpt-next", "gpt-reserve"]
        );
        assert_eq!(models[0].input, [ModelModality::Text]);
        assert_eq!(models[1].info().name, "GPT Next");
        assert_eq!(models[1].info().provider, "openai-codex");
        assert_eq!(models[1].input, [ModelModality::Text, ModelModality::Image]);
        assert!(models[1].resolved().reasoning.is_none());
        assert!(
            parse_catalog(&json!({"models":[{"slug":"gpt-reserve","visibility":"disabled"}]}))?
                .is_empty()
        );
        assert!(matches!(
            parse_catalog(&json!({"models":{}})),
            Err(CatalogError::Malformed)
        ));
        Ok(())
    }

    // model-catalog.js:44-56,131-132.
    #[test]
    fn a_retiring_model_says_when_and_what_to_use_instead() -> Result<(), CatalogError> {
        let models = parse_catalog(&json!({"models":[
            {"slug":"gpt-old","visibility":"list","display_name":"GPT Old","description":"Steady",
                "upgrade":{"model":"gpt-new","retirement_at":"2999-12-31T00:00:00Z"}},
            {"slug":"gpt-new","visibility":"list","display_name":"GPT New"}
        ]}))?;
        if models[0].retirement_at.is_some() {
            assert_eq!(models[0].name, "GPT Old (retires 2999-12-31)");
            assert_eq!(
                models[0].description.as_deref(),
                Some("Steady\nRetires on 2999-12-31 (UTC). Switch to GPT New to keep working.")
            );
        } else {
            panic!("the fixture names no retirement date");
        }
        Ok(())
    }

    // model-catalog.js:271-278: an offline morning keeps yesterday's models.
    #[tokio::test]
    async fn loaded_models_outlive_a_failed_refresh() {
        let client = Client::builder()
            .proxy(reqwest::Proxy::all("http://127.0.0.1:1").unwrap())
            .build()
            .unwrap();
        let access = Access {
            id: "slot".into(),
            token: "fixture".into(),
            account_id: "account".into(),
        };
        let catalog = Catalog::default();
        assert!(catalog.models(&client, &access, false).await.is_err());
        let entry = Entry {
            schema_version: 1,
            account_key: account_key("slot:account"),
            saved_at: chrono::Utc::now().timestamp_millis() - 2 * DAY_MS,
            etag: None,
            raw_catalog: json!({"models":[{"slug":"gpt-next","visibility":"list"}]}),
        };
        let models = entry.models().unwrap();
        let slot = catalog.slot(&entry.account_key).await;
        *slot.published.lock().await = Some(Arc::new(Snapshot {
            entry,
            models,
            refreshed: None,
        }));
        assert!(catalog.restored(&access).await);
        assert_eq!(
            catalog.models(&client, &access, false).await.unwrap()[0].id,
            "gpt-next"
        );
        assert!(catalog.models(&client, &access, true).await.is_err());
    }

    #[test]
    fn grouped_context_overrides_are_raw_and_spark_is_fixed() -> Result<(), CatalogError> {
        let mut rows = parse_catalog(
            &json!({"models":[{"slug":"gpt-5.6-fast","visibility":"list","context_window":272000,"max_context_window":872000},{"slug":"gpt-5.6-plus","display_name":"GPT-5.6 Plus","visibility":"list","context_window":272000,"max_context_window":500000},{"slug":"gpt-5.3-codex-spark","visibility":"list","context_window":128000}]}),
        )?;
        let groups = Model::budget_groups(&rows);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0]["maximum"], 500000);
        assert_eq!(groups[0]["label"], "GPT-5.6 fast / Plus");
        for m in &mut rows {
            m.apply_budget(&json!({"contextMode":"extended"}));
        }
        assert_eq!(rows[0].context_window, Some(872000));
        assert_eq!(rows[2].context_window, Some(128000));
        rows[0].apply_budget(
            &json!({"contextMode":"custom","customContextModels":{"gpt-5.6":400000}}),
        );
        assert_eq!(
            rows[0].resolved().context.map(|c| c.context_window),
            Some(380000.)
        );
        rows[1].apply_budget(&json!({"contextMode":"custom","customContextModels":{"gpt-5.6":1}}));
        assert_eq!(rows[1].context_window, Some(128000));
        Ok(())
    }
    #[test]
    fn capabilities_and_context_survive_adapter_conversion() -> Result<(), CatalogError> {
        let models = parse_catalog(&json!({"models":[{
            "slug":"gpt-next","visibility":"list","context_window":272000,"max_context_window":872000,
            "supported_reasoning_levels":[{"effort":"max"},{"effort":"low"},{"effort":"none"},{"effort":"low"},{"effort":"future"}],
            "default_reasoning_level":"none","supports_reasoning_effort_updates":true,
            "support_verbosity":true,"default_verbosity":"medium",
            "service_tiers":[{"id":"priority","name":"Fast","description":"Priority"},{"id":"unknown"}],
            "additional_speed_tiers":["priority","ultrafast"]
        },{"slug":"gpt-alt","visibility":"list","context_window":-1,"max_context_window":12345,
            "default_reasoning_level":"high","supported_reasoning_levels":[{"effort":"low"}],
            "support_verbosity":"true","default_verbosity":"future","effective_context_window_percent":82,
            "service_tiers":[{"id":"ultrafast"}]}]}))?;
        let m = &models[0];
        assert!(
            m.supports_fast
                && m.supports_ultrafast
                && m.support_verbosity
                && m.supports_reasoning_effort_updates
        );
        assert_eq!(m.default_verbosity.as_deref(), Some("medium"));
        assert_eq!(m.service_tiers.len(), 2);
        assert_eq!(m.service_tiers[0].description, "Priority");
        assert_eq!(m.efforts, ["off", "low", "max"]);
        assert_eq!(
            m.resolved()
                .reasoning
                .and_then(|r| r.default_effort)
                .as_deref(),
            Some("off")
        );
        for _ in 0..2 {
            assert_eq!(
                m.resolved().context.map(|c| c.context_window),
                Some(258400.)
            );
        }
        assert_eq!(m.context_window, Some(272000));
        assert_eq!(m.max_context_window, Some(872000));
        let other = &models[1];
        assert!(!other.supports_fast && other.supports_ultrafast && !other.support_verbosity);
        assert_eq!(other.default_effort, None);
        assert_eq!(other.default_verbosity, None);
        assert_eq!(
            other.resolved().context.map(|c| c.context_window),
            Some(10122.)
        );
        Ok(())
    }

    #[test]
    fn a_model_says_how_it_works_in_persistent_mode() -> Result<(), CatalogError> {
        let models = parse_catalog(&json!({"models":[
            {"slug":"gpt-6.3-astra","visibility":"list","default_reasoning_level":"persistent",
             "supported_reasoning_levels":[{"effort":"persistent"},{"effort":"low"},{"effort":"ultra"}],
             "model_messages":{"persistent_instructions":" Go on{{ approval_request_channel }}; use {{ async_message_tool }}. ",
                "persistent_turn_budget":{"instructions":"Take a day.","deadline_template":"Until {{ deadline }}.",
                    "budget_seconds":86400,"refresh_interval_seconds":43200}}},
            {"slug":"gpt-6.2-astra","visibility":"list","supported_reasoning_levels":[{"effort":"low"}],
             "model_messages":{"persistent_instructions":"not for it"}}]}))?;
        let (model, other) = (&models[0], &models[1]);
        assert_eq!(model.efforts, ["low", "ultra", "persistent"]);
        assert_eq!((model.default_effort.as_deref(), model.own_effort("persistent")), (None, Some("persistent")));
        assert_eq!((&other.persistent, other.own_effort("persistent")), (&None, None));
        let mode = model.persistent.as_ref().expect("the mode");
        assert_eq!(mode.instructions, "Go on; use commentary.");
        let budget = mode.budget.as_ref().expect("a budget");
        let start = DateTime::from_timestamp(1_700_000_000, 0).expect("a time");
        let after = |hours| start + chrono::Duration::hours(hours);
        assert_eq!(budget.deadline(start), "Until 2023-11-15 22:13:20 UTC.");
        assert_eq!((budget.renewed(start, after(11)), budget.renewed(start, after(13))), (start, after(13)));
        Ok(())
    }

    #[test]
    fn ultra_is_a_host_preset_not_a_wire_level() -> Result<(), CatalogError> {
        let models = parse_catalog(&json!({"models":[{"slug":"gpt-next","visibility":"list",
            "supported_reasoning_levels":[{"effort":"xhigh"},{"effort":"max"},{"effort":"ultra"}],
            "multi_agent_reasoning_effort":"xhigh"}]}))?;
        let model = &models[0];
        assert_eq!(model.ultra_effective_effort.as_deref(), Some("xhigh"));
        assert_eq!(model.efforts, ["xhigh", "max", "ultra"]);
        let efforts = model.resolved().reasoning.unwrap().efforts;
        assert_eq!(efforts[2].name, "Ultra (DSH parallel · xhigh)");
        assert_eq!(model.own_effort("ultra"), Some("xhigh"));
        assert_eq!(model.own_effort("max"), Some("max"));
        assert_eq!(model.own_effort("low"), None);
        assert_eq!(
            ultra(&["max", "high", "ultra"], None).as_deref(),
            Some("max")
        );
        assert_eq!(
            ultra(&["high", "low", "ultra"], None).as_deref(),
            Some("low")
        );
        assert_eq!(ultra(&["ultra"], None).as_deref(), Some("medium"));
        assert_eq!(ultra(&["ultra", "future"], None), None);
        assert_eq!(ultra(&["max"], Some("max")), None);
        Ok(())
    }

    #[test]
    fn retirement_preserves_identity_and_rejects_urls() {
        let row = json!({"upgrade":{"model":"gpt-next","retirement_at":"2030-01-01T00:00:00Z"}});
        let when = 1_893_456_000_000;
        assert_eq!(
            retirement(&row, when - 1),
            (Some(when), Some("gpt-next".into()))
        );
        assert_eq!(retirement(&row, when).0, None);
        assert_eq!(
            retirement(
                &json!({"upgradeInfo":{"retirementAt":1893456000,"model":"https://example.invalid"}}),
                0
            ),
            (Some(when), None)
        );
    }

    #[test]
    fn forced_refresh_reuses_only_a_newer_result() -> Result<(), CatalogError> {
        let entry = Entry {
            schema_version: 1,
            account_key: account_key("fixture"),
            saved_at: 500,
            etag: None,
            raw_catalog: json!({"models":[{"slug":"gpt-next","visibility":"list"}]}),
        };
        let mut snapshot = Snapshot {
            models: entry.models()?,
            entry,
            refreshed: None,
        };
        let key = account_key("fixture");
        let started = Instant::now();
        assert!(snapshot.cached(&key, 501, false, started).is_some());
        assert!(snapshot.cached(&key, 501, true, started).is_none());
        snapshot.refreshed = Some(started);
        assert!(snapshot.cached(&key, 501, true, started).is_some());
        assert!(
            snapshot
                .cached(&key, 501, true, started + Duration::from_secs(1))
                .is_none()
        );
        Ok(())
    }

    #[tokio::test]
    async fn cache_rejects_wrong_account_schema_age_and_invalid_models() {
        let catalog = Catalog::default();
        let first = account_key("fixture-a");
        let second = account_key("fixture-b");
        let slot = catalog.slot(&first).await;
        assert!(Arc::ptr_eq(&slot, &catalog.slot(&first).await));
        assert!(!Arc::ptr_eq(&slot, &catalog.slot(&second).await));
        let mut entry = Entry {
            schema_version: 1,
            account_key: first.clone(),
            saved_at: 500,
            etag: Some("fixture".into()),
            raw_catalog: json!({"models":[]}),
        };
        assert!(entry.valid(&first, 500 + DAY_MS));
        assert!(!entry.valid(&first, 499));
        assert!(!entry.valid(&first, 501 + DAY_MS));
        assert!(!entry.valid(&second, 500));
        assert!(matches!(entry.models(), Err(CatalogError::Empty)));
        entry.schema_version = 2;
        assert!(!entry.valid(&first, 500));
        entry.schema_version = 1;
        entry.etag = Some("invalid\r\n".into());
        assert!(!entry.valid(&first, 500));
    }

    // tests/model-catalog.test.mjs officialReviewModel
    #[test]
    fn the_reviewer_comes_from_the_directory() {
        let mut raw = json!({"models":[{"slug":"gpt-6-sol"},{"slug":"codex-auto-review","visibility":"hide",
            "default_reasoning_level":"medium","supported_reasoning_levels":[{"effort":"low"},{"effort":"medium"}]},
            {"slug":"special","default_reasoning_level":"high"}]});
        assert_eq!(reviewer(&raw, "gpt-6-sol"), Some(("codex-auto-review".into(), Some("low".into()))));
        raw["models"][0]["auto_review_model_override"] = json!("special");
        assert_eq!(reviewer(&raw, "gpt-6-sol"), Some(("special".into(), Some("high".into()))));
        raw["models"][0]["auto_review_model_override"] = json!("missing");
        assert_eq!(reviewer(&raw, "gpt-6-sol"), None);
    }
}
