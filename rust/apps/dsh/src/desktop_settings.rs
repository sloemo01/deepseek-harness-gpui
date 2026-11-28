//! Desktop settings persistence backed by the migrated Settings service.
//!
//! The desktop Host does not yet expose the Loader's live profile as a native
//! settings catalog. Until that seam exists, this module keeps the service
//! boundary real: durable namespace sections are adapted into
//! `SettingsForms`, and every Remote call still passes through
//! `SettingsFormsAdapter` and `SettingsController` for redaction, revision,
//! conflict, and wire classification behavior.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context as _, anyhow};
use dsh_api_settings_controller::units::u006b::{
    CancelToken, RemoteFailure as SettingsRemoteFailure, SettingsPathOpView,
};
use dsh_api_settings_controller::units::u006b::{
    SettingsController, SettingsFormsAdapter, StaticServiceLocator,
};
use dsh_boot_config_editor::units::u099a::{Config, Configuration, Entry};
use dsh_host::rpc::{Invocation, RemoteEndpoint, RemoteFailure, RemoteResult};
use dsh_prelude::{async_trait, serde, serde_json};
use dsh_settings_settings::units::u041a::{
    EffectiveConfig, NullSettingsEventSink, PresentationOwner, SchemaNode, SettingsConfigEditor,
    SettingsEditChange, SettingsForms, SettingsProfileContext, SettingsRuntimeCatalog,
    SettingsRuntimeEntry, SettingsSchema, TracingSettingsLogger,
};
use dsh_util_atomic_write::units::u077b::{WriteFileAtomicOptions, write_file_atomic};
use serde_json::{Map, Value};

const DOCUMENT_VERSION: u64 = 1;
const DOCUMENT_FILE: &str = "settings.json";
const WELCOME_NAMESPACE: &str = "ui-settings-general";
const WELCOME_PACKAGE: &str = "@deepseek-ai/dsh-client-ui-settings-general";

fn welcome_schema() -> SchemaNode {
    SchemaNode::object(vec![(
        "welcomeNoticeVersion".to_owned(),
        SchemaNode::scalar("string").volatile(),
    )])
}

fn namespace_rows() -> Vec<(Entry, SchemaNode)> {
    vec![(
        Entry {
            id: WELCOME_NAMESPACE.to_owned(),
            name: WELCOME_PACKAGE.to_owned(),
            revision: 0,
        },
        welcome_schema(),
    )]
}

struct DesktopSettingsDocument {
    path: PathBuf,
    sections: Mutex<HashMap<String, Config>>,
    write_gate: tokio::sync::Mutex<()>,
}

impl DesktopSettingsDocument {
    fn load(path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("create {}: {error}", parent.display()))?;
        }
        if !path.exists() {
            let initial = serde_json::to_vec_pretty(&serde_json::json!({
                "version": DOCUMENT_VERSION,
                "namespaces": {},
            }))
            .map_err(|error| error.to_string())?;
            fs::write(&path, initial)
                .map_err(|error| format!("write {}: {error}", path.display()))?;
        }
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("read {}: {error}", path.display()))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|error| format!("parse {}: {error}", path.display()))?;
        let object = value
            .as_object()
            .ok_or_else(|| format!("{} must contain a JSON object", path.display()))?;
        if object.get("version").and_then(Value::as_u64) != Some(DOCUMENT_VERSION) {
            return Err(format!(
                "{} has an unsupported settings document version",
                path.display()
            ));
        }
        let namespaces = object
            .get("namespaces")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                format!(
                    "{} must contain an object member named namespaces",
                    path.display()
                )
            })?;
        let mut sections = HashMap::new();
        for (ns, section) in namespaces {
            let Some(section) = section.as_object() else {
                return Err(format!(
                    "{} namespace {ns:?} must contain a JSON object",
                    path.display()
                ));
            };
            sections.insert(ns.clone(), section.clone());
        }
        Ok(Self {
            path,
            sections: Mutex::new(sections),
            write_gate: tokio::sync::Mutex::new(()),
        })
    }

    fn section(&self, ns: &str) -> Config {
        self.sections
            .lock()
            .expect("desktop settings sections poisoned")
            .get(ns)
            .cloned()
            .unwrap_or_default()
    }

    async fn replace_section(&self, ns: &str, section: Config) -> Result<(), String> {
        let mut sections = self
            .sections
            .lock()
            .expect("desktop settings sections poisoned")
            .clone();
        if section.is_empty() {
            sections.remove(ns);
        } else {
            sections.insert(ns.to_owned(), section);
        }
        let namespaces = sections
            .iter()
            .map(|(ns, section)| (ns.clone(), Value::Object(section.clone())))
            .collect::<Map<_, _>>();
        let serialized = serde_json::to_vec_pretty(&serde_json::json!({
            "version": DOCUMENT_VERSION,
            "namespaces": Value::Object(namespaces),
        }))
        .map_err(|error| error.to_string())?;
        write_file_atomic(
            &self.path,
            serialized,
            WriteFileAtomicOptions {
                mode: 0o600,
                dir_mode: Some(0o700),
            },
        )
        .await
        .map_err(|error| format!("write {}: {error}", self.path.display()))?;
        *self
            .sections
            .lock()
            .expect("desktop settings sections poisoned") = sections;
        Ok(())
    }
}

struct DesktopSettingsEditor {
    entries: Vec<Entry>,
    document: Arc<DesktopSettingsDocument>,
}

#[async_trait]
impl SettingsConfigEditor for DesktopSettingsEditor {
    fn entries(&self) -> Vec<Entry> {
        self.entries.clone()
    }

    fn configuration(&self) -> Result<Vec<Configuration>, String> {
        Ok(self
            .entries
            .iter()
            .map(|entry| Configuration {
                entry: entry.clone(),
                inherited: Config::new(),
                r#override: self.document.section(&entry.id),
            })
            .collect())
    }

    fn document_path(&self) -> PathBuf {
        self.document.path.clone()
    }

    async fn edit(&self, entry: &Entry, change: SettingsEditChange) -> Result<(), String> {
        let _gate = self.document.write_gate.lock().await;
        let current = self.document.section(&entry.id);
        let next = change(current, Config::new())?;
        self.document.replace_section(&entry.id, next).await
    }
}

struct DesktopSettingsCatalog {
    rows: Vec<(Entry, SchemaNode)>,
    document: Arc<DesktopSettingsDocument>,
}

#[async_trait]
impl SettingsRuntimeCatalog for DesktopSettingsCatalog {
    fn entry(&self, entry: &Entry) -> Option<SettingsRuntimeEntry> {
        let (_, schema) = self
            .rows
            .iter()
            .find(|(row, _)| row.id == entry.id && row.revision == entry.revision)?;
        let raw = self.document.section(&entry.id);
        Some(SettingsRuntimeEntry::active(
            1,
            SettingsSchema::Serialized(schema.clone()),
            raw.clone(),
            EffectiveConfig::from(Value::Object(raw)),
            PresentationOwner::new(entry.id.clone()),
        ))
    }
}

fn controller(state_root: &Path) -> anyhow::Result<SettingsController> {
    let document = Arc::new(
        DesktopSettingsDocument::load(state_root.join(DOCUMENT_FILE))
            .map_err(|error| anyhow!(error))?,
    );
    let rows = namespace_rows();
    let entries = rows
        .iter()
        .map(|(entry, _)| entry.clone())
        .collect::<Vec<_>>();
    let editor = Arc::new(DesktopSettingsEditor {
        entries,
        document: document.clone(),
    });
    let catalog = Arc::new(DesktopSettingsCatalog { rows, document });
    let service = SettingsForms::new(
        editor,
        catalog,
        SettingsProfileContext {
            name: "desktop".to_owned(),
            home: state_root.to_path_buf(),
        },
        Arc::new(NullSettingsEventSink),
        Arc::new(TracingSettingsLogger),
    );
    let adapter: Arc<dyn dsh_api_settings_controller::units::u006b::SettingsFormsPort> =
        Arc::new(SettingsFormsAdapter::new(service));
    Ok(SettingsController::new(Arc::new(StaticServiceLocator {
        settings: Some(adapter),
        credentials: None,
    })))
}

#[derive(Clone, Copy)]
enum SettingsMethod {
    Describe,
    Update,
    Replace,
    Mutate,
    OpenDocument,
}

struct DesktopSettingsEndpoint {
    controller: Arc<SettingsController>,
    method: SettingsMethod,
}

fn bad_request(message: impl Into<String>) -> RemoteFailure {
    RemoteFailure {
        code: "gateway/bad-request".into(),
        message: message.into(),
        details: Map::new(),
    }
}

fn host_failure(error: SettingsRemoteFailure) -> RemoteFailure {
    RemoteFailure {
        code: error.code,
        message: error.message,
        details: error.details.as_object().cloned().unwrap_or_default(),
    }
}

fn named_write_arguments(
    object: &Map<String, Value>,
    method: &str,
    value_key: &str,
) -> Result<Vec<Value>, RemoteFailure> {
    let ns = object
        .get("ns")
        .cloned()
        .ok_or_else(|| bad_request(format!("settings/{method} requires a namespace string")))?;
    let input = object
        .get(value_key)
        .cloned()
        .ok_or_else(|| bad_request(format!("settings/{method} requires {value_key}")))?;
    let mut args = vec![ns, input];
    if let Some(revision) = object.get("expectedRevision") {
        args.push(revision.clone());
    }
    Ok(args)
}

fn arguments(payload: Option<Value>, method: SettingsMethod) -> Result<Vec<Value>, RemoteFailure> {
    let Some(payload) = payload else {
        return Err(bad_request("settings Remote payload is missing"));
    };
    match payload.get("args") {
        Some(Value::Array(args)) => Ok(args.clone()),
        Some(Value::Object(object)) => match method {
            SettingsMethod::Describe | SettingsMethod::OpenDocument => Ok(Vec::new()),
            SettingsMethod::Update => named_write_arguments(object, "update", "patch"),
            SettingsMethod::Replace => named_write_arguments(object, "replace", "section"),
            SettingsMethod::Mutate => named_write_arguments(object, "mutate", "ops"),
        },
        _ => Err(bad_request(
            "settings Remote payload args must be an array or named object",
        )),
    }
}

fn namespace(args: &[Value], method: &str) -> Result<String, RemoteFailure> {
    args.first()
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| bad_request(format!("settings/{method} requires a namespace string")))
}

fn object_argument(args: &[Value], method: &str) -> Result<Map<String, Value>, RemoteFailure> {
    args.get(1)
        .and_then(Value::as_object)
        .cloned()
        .ok_or_else(|| bad_request(format!("settings/{method} requires an object section")))
}

fn expected_revision(args: &[Value], method: &str) -> Result<Option<u64>, RemoteFailure> {
    match args.get(2) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .map(Some)
            .ok_or_else(|| bad_request(format!("settings/{method} revision must be an integer"))),
    }
}

fn serialize<T: serde::Serialize>(value: T) -> RemoteResult {
    serde_json::to_value(value)
        .map(Some)
        .map_err(|error| RemoteFailure {
            code: "gateway/internal".into(),
            message: format!("settings response serialization failed: {error}"),
            details: Map::new(),
        })
}

#[async_trait]
impl RemoteEndpoint for DesktopSettingsEndpoint {
    async fn call(&self, invocation: Invocation, payload: Option<Value>) -> RemoteResult {
        let args = arguments(payload, self.method)?;
        match self.method {
            SettingsMethod::Describe => self
                .controller
                .describe()
                .map_err(host_failure)
                .and_then(serialize),
            SettingsMethod::Update => {
                let ns = namespace(&args, "update")?;
                let patch = object_argument(&args, "update")?;
                let revision = expected_revision(&args, "update")?;
                self.controller
                    .update(ns, patch, revision)
                    .await
                    .map_err(host_failure)
                    .and_then(serialize)
            }
            SettingsMethod::Replace => {
                let ns = namespace(&args, "replace")?;
                let section = object_argument(&args, "replace")?;
                let revision = expected_revision(&args, "replace")?;
                self.controller
                    .replace(ns, section, revision)
                    .await
                    .map_err(host_failure)
                    .and_then(serialize)
            }
            SettingsMethod::Mutate => {
                let ns = namespace(&args, "mutate")?;
                let ops = args
                    .get(1)
                    .cloned()
                    .ok_or_else(|| bad_request("settings/mutate requires an operation list"))
                    .and_then(|value| {
                        serde_json::from_value::<Vec<SettingsPathOpView>>(value).map_err(|error| {
                            bad_request(format!("settings/mutate operations are invalid: {error}"))
                        })
                    })?;
                let revision = expected_revision(&args, "mutate")?;
                self.controller
                    .mutate(ns, ops, revision)
                    .await
                    .map_err(host_failure)
                    .and_then(serialize)
            }
            SettingsMethod::OpenDocument => {
                let token = CancelToken::new();
                let cancelled = token.clone();
                tokio::spawn(async move {
                    invocation.cancelled().await;
                    cancelled.cancel();
                });
                self.controller
                    .open_settings_document(token)
                    .await
                    .map_err(host_failure)
                    .and_then(serialize)
            }
        }
    }
}

/// Register the durable settings namespace on the desktop Host router.
pub fn register_settings_endpoints(
    router: &mut dsh_host::rpc::RpcRouter,
    state_root: &Path,
) -> anyhow::Result<()> {
    let controller =
        Arc::new(controller(state_root).context("desktop settings service initialization failed")?);
    for (endpoint, method) in [
        ("settings/describe", SettingsMethod::Describe),
        ("settings/update", SettingsMethod::Update),
        ("settings/replace", SettingsMethod::Replace),
        ("settings/mutate", SettingsMethod::Mutate),
        (
            "settings/openSettingsDocument",
            SettingsMethod::OpenDocument,
        ),
    ] {
        router
            .register(
                endpoint,
                Arc::new(DesktopSettingsEndpoint {
                    controller: controller.clone(),
                    method,
                }),
            )
            .map_err(|error| anyhow!("desktop settings Remote registration failed: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_mutate_arguments_follow_the_generated_remote_shape() {
        let ops = serde_json::json!([{ "op": "set", "path": ["welcomeNoticeVersion"], "value": "2026.1" }]);
        let args = arguments(
            Some(serde_json::json!({
                "args": {
                    "ns": WELCOME_NAMESPACE,
                    "ops": ops.clone(),
                    "expectedRevision": 7,
                }
            })),
            SettingsMethod::Mutate,
        )
        .expect("named mutate arguments decode");
        assert_eq!(
            args,
            vec![
                serde_json::json!(WELCOME_NAMESPACE),
                ops,
                serde_json::json!(7),
            ]
        );
    }

    #[test]
    fn positional_settings_arguments_remain_accepted() {
        let args = arguments(
            Some(serde_json::json!({ "args": ["locale", [], 3] })),
            SettingsMethod::Mutate,
        )
        .expect("legacy positional arguments decode");
        assert_eq!(
            args,
            vec![
                serde_json::json!("locale"),
                serde_json::json!([]),
                serde_json::json!(3),
            ]
        );
    }

    #[tokio::test]
    async fn welcome_acknowledgement_round_trips_and_persists() {
        let root = tempfile::tempdir().expect("temporary settings root");
        let first = controller(root.path()).expect("first settings service");
        let initial = first.describe().expect("initial describe");
        assert!(initial.writable);
        assert_eq!(initial.namespaces.len(), 1);
        assert_eq!(initial.namespaces[0].revision, 0);
        assert_eq!(initial.namespaces[0].value, serde_json::json!({}));

        let written = first
            .mutate(
                WELCOME_NAMESPACE.to_owned(),
                vec![SettingsPathOpView::Set {
                    path: vec!["welcomeNoticeVersion".to_owned()],
                    value: Value::String("2026.1".to_owned()),
                }],
                Some(0),
            )
            .await
            .expect("welcome acknowledgement writes");
        assert_eq!(written.revision, 1);
        assert_eq!(
            written.value,
            serde_json::json!({"welcomeNoticeVersion":"2026.1"})
        );

        let second = controller(root.path()).expect("reloaded settings service");
        let reloaded = second.describe().expect("reloaded describe");
        assert_eq!(
            reloaded.namespaces[0].value,
            serde_json::json!({"welcomeNoticeVersion":"2026.1"})
        );
    }

    #[tokio::test]
    async fn stale_revision_is_reported_as_a_conflict() {
        let root = tempfile::tempdir().expect("temporary settings root");
        let controller = controller(root.path()).expect("settings service");
        let mut patch = Map::new();
        patch.insert(
            "welcomeNoticeVersion".to_owned(),
            Value::String("2026.1".to_owned()),
        );
        controller
            .update(WELCOME_NAMESPACE.to_owned(), patch, Some(0))
            .await
            .expect("initial write");
        let mut stale = Map::new();
        stale.insert(
            "welcomeNoticeVersion".to_owned(),
            Value::String("2026.2".to_owned()),
        );
        let error = controller
            .update(WELCOME_NAMESPACE.to_owned(), stale, Some(0))
            .await
            .expect_err("stale write conflicts");
        assert_eq!(error.code, "settings/conflict");
    }
}
