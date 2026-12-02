use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use dsh_boot_app_boot::units::u093a::{
    PATCH_FILENAME, dsh_runtime_version, read_profile_version_exemptions,
};
use dsh_boot_config_editor::units::u099a::{Config, Editor, Entry, LiveProfile, ProfileLayers};
use dsh_boot_plugin_manager::units::u094b::manager::PluginManager;
use dsh_boot_plugin_market::units::u099b::{
    BundleInfo, MarketQuery, PluginMarketConfig, PluginMarketCore, RemoteError,
    detail::{DetailLimits, DetailReader, REASON_TOO_LARGE},
    service::normalize_set_indexes,
};
use dsh_client_ui_plugin_manager::units::u153a::registry::RegistryProbe;
use dsh_prelude::anyhow::{Result as AnyResult, anyhow, ensure};
use dsh_vendor_include::units::u102a::ComposedEntries;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::{
    backend::{bad_request, failure_with_details, internal},
    plugin_inventory,
};
use dsh_api_gateway::units::u001::error::RemoteFailure;

const MARKET_ID: &str = "plugin-market";
const MARKET_PACKAGE: &str = "@deepseek-ai/dsh-plugin-market";
const PROBE_ID: &str = "ui-plugin-manager";
const PROBE_PACKAGE: &str = "@deepseek-ai/dsh-client-ui-plugin-manager";

fn entry_config(rows: &[Value], id: &str, name: &str) -> Option<Config> {
    let entries = dsh_vendor_include::units::u102a::flatten(rows);
    let row = &entries.get(id)?.options;
    (row["name"] == name && !plugin_inventory::disabled_value(row.get("disabled"), "web").0)
        .then(|| row["config"].as_object().cloned().unwrap_or_default())
}

struct MarketProfile(PathBuf);

impl MarketProfile {
    fn config(&self) -> AnyResult<Option<Config>> {
        let rows = plugin_inventory::composed_rows(&self.0).map_err(|error| anyhow!(error))?;
        Ok(entry_config(&rows, MARKET_ID, MARKET_PACKAGE))
    }
}

#[async_trait]
impl LiveProfile for MarketProfile {
    fn layers(&self) -> AnyResult<ProfileLayers> {
        Ok(ProfileLayers {
            bundle_patches: plugin_inventory::bundle_layers(&self.0)
                .map_err(|error| anyhow!(error))?
                .into_iter()
                .flatten()
                .collect(),
            home_and_command_line_patches: Vec::new(),
        })
    }

    fn entries(&self) -> Vec<Entry> {
        self.config()
            .ok()
            .flatten()
            .map(|_| Entry {
                id: MARKET_ID.to_owned(),
                name: MARKET_PACKAGE.to_owned(),
                revision: 0,
            })
            .into_iter()
            .collect()
    }

    fn current_config(&self, _entry: &Entry) -> AnyResult<Config> {
        self.config()?
            .ok_or_else(|| anyhow!("plugin market is no longer enabled"))
    }

    async fn validate(&self, _entry: &Entry, config: &Config) -> AnyResult<()> {
        serde_json::from_value::<PluginMarketConfig>(Value::Object(config.clone()))?;
        Ok(())
    }

    async fn reconcile(&self, tree: ComposedEntries, required: Option<&str>) -> AnyResult<()> {
        ensure!(
            required.is_none() || entry_config(&tree.entries, MARKET_ID, MARKET_PACKAGE).is_some(),
            "plugin market is no longer enabled"
        );
        Ok(())
    }
}

pub(crate) struct WebPluginMarket {
    profile: Arc<MarketProfile>,
    editor: Editor,
    state: Mutex<Option<Arc<MarketState>>>,
    registry: Mutex<Option<Arc<RegistryProbe>>>,
}

struct MarketState {
    core: PluginMarketCore,
    reader: Mutex<DetailReader>,
    max_image_bytes: u64,
}

#[derive(Deserialize)]
struct SearchArgs {
    url: String,
    query: MarketQuery,
}

#[derive(Deserialize)]
struct SetIndexesArgs {
    urls: Vec<String>,
}

#[derive(Deserialize)]
struct DetailArgs {
    url: String,
    name: String,
    version: String,
    language: String,
    #[serde(default)]
    options: DetailOptions,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DetailOptions {
    refresh: bool,
    npm_file_sources: Vec<String>,
}

#[derive(Deserialize)]
struct BundleFacts {
    name: String,
    version: Option<String>,
    installed: bool,
    availability: Option<String>,
    update: Option<String>,
    source: Option<String>,
}

impl From<BundleFacts> for BundleInfo {
    fn from(value: BundleFacts) -> Self {
        let BundleFacts {
            name,
            version,
            installed,
            availability,
            update,
            source,
        } = value;
        Self {
            name,
            version,
            installed,
            availability,
            update,
            source,
        }
    }
}

fn remote(error: RemoteError) -> RemoteFailure {
    failure_with_details(&error.code, error.message, error.details)
}

fn decode<T: DeserializeOwned>(value: Value) -> Result<T, RemoteFailure> {
    serde_json::from_value(value).map_err(|error| bad_request(error.to_string()))
}

fn encode(value: impl Serialize) -> Result<Value, RemoteFailure> {
    serde_json::to_value(value).map_err(|error| internal(error.to_string()))
}

impl WebPluginMarket {
    pub(crate) fn new(profile_dir: PathBuf) -> Self {
        let profile = Arc::new(MarketProfile(profile_dir));
        let editor = Editor::new(
            profile.0.join(PATCH_FILENAME),
            profile.clone(),
            Arc::default(),
        );
        Self {
            profile,
            editor,
            state: Mutex::default(),
            registry: Mutex::default(),
        }
    }

    async fn state(&self) -> Result<Arc<MarketState>, RemoteFailure> {
        let mut cached = self.state.lock().await;
        let Some(config) = self
            .profile
            .config()
            .map_err(|error| internal(error.to_string()))?
        else {
            *cached = None;
            return Err(failure_with_details(
                "gateway/endpoint-unavailable",
                "the plugin market is not enabled",
                json!({}),
            ));
        };
        let mut config: PluginMarketConfig = decode(Value::Object(config))?;
        if let Some(state) = &*cached {
            if state.core.indexes() != config.indexes {
                state.core.apply_index_update(config.indexes).await;
            }
            return Ok(state.clone());
        }
        config.detail_cache_dir =
            self.profile
                .0
                .join(if config.detail_cache_dir.as_os_str().is_empty() {
                    Path::new(".plugin-market/repositories")
                } else {
                    &config.detail_cache_dir
                });
        let max_image_bytes = config.detail_image_max_bytes;
        let reader = DetailReader::new(DetailLimits {
            max_document_bytes: config.detail_max_bytes,
            max_image_bytes,
            ttl_ms: config.cache_ttl_ms,
        });
        let state = Arc::new(MarketState {
            core: PluginMarketCore::new(config),
            reader: Mutex::new(reader),
            max_image_bytes,
        });
        *cached = Some(state.clone());
        Ok(state)
    }

    pub(crate) async fn invoke(
        &self,
        method: &str,
        args: Value,
        manager: &PluginManager,
    ) -> Result<Value, RemoteFailure> {
        let state = self.state().await?;
        match method {
            "listIndexes" => encode(state.core.list_indexes().await),
            "setIndexes" => {
                let SetIndexesArgs { urls } = decode(args)?;
                let entry = self.editor.entries().into_iter().next().ok_or_else(|| {
                    remote(
                        dsh_boot_plugin_market::units::u099b::service::settings_unavailable_error(),
                    )
                })?;
                let validation = Arc::new(std::sync::Mutex::new(None));
                let error_slot = validation.clone();
                let result = self
                    .editor
                    .edit(&entry, move |mut config, _| {
                        let current: PluginMarketConfig =
                            serde_json::from_value(Value::Object(config.clone()))?;
                        let urls = normalize_set_indexes(&current.indexes, &urls).map_err(
                            |(_, error)| {
                                let failure = anyhow!("{}", error.message);
                                *error_slot.lock().expect("validation error") = Some(error);
                                failure
                            },
                        )?;
                        config.insert("indexes".into(), json!(urls));
                        Ok(config)
                    })
                    .await;
                if let Some(error) = validation.lock().expect("validation error").take() {
                    return Err(remote(error));
                }
                result.map_err(|error| internal(error.to_string()))?;
                self.state().await?;
                Ok(Value::Null)
            }
            "search" => {
                let SearchArgs { url, query } = decode(args)?;
                let facts = encode(manager.list_bundles().map_err(internal)?)?;
                let facts: Vec<BundleFacts> =
                    serde_json::from_value(facts).map_err(|error| internal(error.to_string()))?;
                let bundles: Vec<_> = facts.into_iter().map(BundleInfo::from).collect();
                let exemptions = read_profile_version_exemptions(&self.profile.0);
                encode(
                    state
                        .core
                        .search(&url, &query, &bundles, &exemptions, &dsh_runtime_version())
                        .await
                        .map_err(remote)?,
                )
            }
            "readEntryDetail" => {
                let DetailArgs {
                    url,
                    name,
                    version,
                    language,
                    options,
                } = decode(args)?;
                let mut reader = state.reader.lock().await;
                encode(
                    state
                        .core
                        .read_entry_detail(
                            &url,
                            &name,
                            &version,
                            &language,
                            options.refresh,
                            &options.npm_file_sources,
                            &mut reader,
                        )
                        .await
                        .map_err(remote)?,
                )
            }
            _ => Err(bad_request("unknown plugin market method")),
        }
    }

    pub(crate) async fn fastest_registry(&self) -> Result<Value, RemoteFailure> {
        let probe = {
            let mut cached = self.registry.lock().await;
            if cached.is_none() {
                let rows = plugin_inventory::composed_rows(&self.profile.0).map_err(internal)?;
                let config = entry_config(&rows, PROBE_ID, PROBE_PACKAGE).ok_or_else(|| {
                    failure_with_details(
                        "gateway/endpoint-unavailable",
                        "the registry probe is not enabled",
                        json!({}),
                    )
                })?;
                let client = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .map_err(|error| internal(error.to_string()))?;
                *cached = Some(Arc::new(
                    RegistryProbe::with_ping(decode(Value::Object(config))?, move |endpoint| {
                        let request = client.get(endpoint);
                        Box::pin(async move {
                            request
                                .send()
                                .await
                                .is_ok_and(|response| response.status().is_success())
                        })
                    })
                    .map_err(|error| internal(error.to_string()))?,
                ));
            }
            cached.as_ref().expect("initialized registry probe").clone()
        };
        encode(
            probe
                .fastest()
                .await
                .map_err(|error| internal(error.to_string()))?,
        )
    }

    pub(crate) async fn image(
        &self,
        document: &str,
        path: &str,
    ) -> Result<Option<(String, Vec<u8>)>, bool> {
        let state = self.state().await.map_err(|_| false)?;
        let (file, path, media) = {
            let mut reader = state.reader.lock().await;
            let Some((_, path, media)) = reader.image_location(document, path) else {
                return Ok(None);
            };
            let Some((file, _)) = reader.document_files(document) else {
                return Ok(None);
            };
            (file, path, media)
        };
        let bytes = file
            .read(&path, state.max_image_bytes)
            .await
            .map_err(|error| error.reason == REASON_TOO_LARGE)?;
        Ok(bytes.map(|bytes| (media, bytes)))
    }
}
