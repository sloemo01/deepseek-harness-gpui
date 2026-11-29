use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

use dsh_prelude::{
    anyhow::Result,
    async_trait,
    futures::executor::block_on,
    serde_json::{Value, json},
};
use dsh_ui_prelude::Locale;

use super::*;

#[test]
fn validates_key_paste_without_rejecting_base64_padding() {
    assert_eq!(api_key_failure(""), None);
    assert_eq!(api_key_failure(" \u{feff} "), Some(ApiKeyFailure::Blank));
    for input in ["KEY=token", "'sk-token'", "sk-to ken", "sk-🔑"] {
        assert_eq!(
            api_key_failure(input),
            Some(ApiKeyFailure::IllegalCharacters)
        );
    }
    for input in ["   sk-token   ", "KEY==", "KEY=", "sk-ABC=token"] {
        assert_eq!(api_key_failure(input), None);
    }
    assert_eq!(derive_key_ref("minimax--cn"), "MINIMAX_CN_API_KEY");
}

#[test]
fn provider_path_ops_are_minimal_recursive_leaf_edits() {
    let before = json!({
        "a": 1,
        "nest": {"keep": 1, "change": 2, "gone": 3},
        "scalar": "x"
    });
    let after = json!({
        "a": 1,
        "nest": {"keep": 1, "change": 4, "new": 5},
        "scalar": {"leaf": 6}
    });
    let base = vec!["profiles".to_owned(), "provider".to_owned()];
    assert_eq!(
        provider_path_ops(&base, Some(&before), &after),
        vec![
            SettingsPathOp::Set {
                path: vec![
                    "profiles".into(),
                    "provider".into(),
                    "nest".into(),
                    "change".into()
                ],
                value: json!(4),
            },
            SettingsPathOp::Set {
                path: vec![
                    "profiles".into(),
                    "provider".into(),
                    "nest".into(),
                    "new".into()
                ],
                value: json!(5),
            },
            SettingsPathOp::Unset {
                path: vec![
                    "profiles".into(),
                    "provider".into(),
                    "nest".into(),
                    "gone".into()
                ],
            },
            SettingsPathOp::Set {
                path: vec!["profiles".into(), "provider".into(), "scalar".into()],
                value: json!({"leaf": 6}),
            },
        ]
    );
}

#[test]
fn gemini_only_offers_supported_schema_levels_in_schema_order() {
    let levels = ["off", "minimal", "high", "xhigh", "low"].map(str::to_string);
    assert_eq!(
        protocol_reasoning_levels(Some("google-generative-ai"), &levels),
        (vec!["minimal", "high", "low"], true)
    );
    assert_eq!(
        protocol_label(Locale::Zh, "google-generative-ai"),
        "Gemini API"
    );
    assert_eq!(protocol_label(Locale::En, "future-api"), "future-api");
}

#[test]
fn draft_moves_keep_identity_expansion_and_unfinished_capacity() {
    let mut rows = ModelRows::default();
    let mut models = ["first", "second", "third"];
    let key = rows.sync(3)[0].key;
    rows.toggle(0);
    rows.edit(0, CapacityField::MaxTokens, Some("1e".into()));
    rows.start_drag(0);
    rows.drag_over(2, DropHalf::After);
    assert_eq!(rows.order(2, false).unwrap().target, Some(DropHalf::After));
    assert!(rows.drop_at(&mut models, 2, DropHalf::After, false));
    assert_eq!(models, ["second", "third", "first"]);
    assert!(!rows.move_adjacent(&mut models, 2, false, true));
    rows.forget(&HashSet::from([0]));
    let moved = &rows.sync(2)[1];
    assert_eq!(moved.key, key);
    assert!(moved.expanded);
    assert_eq!(moved.editing[&CapacityField::MaxTokens], "1e");
    rows.reset(2);
    assert_ne!(rows.sync(2)[1].key, key);
}

struct WelcomeScope {
    state: Mutex<WelcomeScopeSnapshot>,
    refuse: bool,
}

#[async_trait]
impl WelcomeSettingsScope for WelcomeScope {
    fn snapshot(&self) -> WelcomeScopeSnapshot {
        self.state.lock().unwrap().clone()
    }
    fn subscribe(&self, _: Arc<dyn Fn() + Send + Sync>) -> Subscription {
        Subscription::new(|| {})
    }
    async fn set(&self, field: &str, value: &str) -> Result<()> {
        assert_eq!(field, WELCOME_NOTICE_ACK_FIELD);
        assert_eq!(value, WELCOME_NOTICE_VERSION);
        if !self.refuse {
            *self.state.lock().unwrap() =
                WelcomeScopeSnapshot::Ready(Some(json!({ (field): value })));
        }
        Ok(())
    }
}

#[test]
fn welcome_only_finishes_when_the_exact_version_is_held() {
    for refuse in [true, false] {
        let source = Arc::new(WelcomeScope {
            state: Mutex::new(WelcomeScopeSnapshot::Ready(Some(
                json!({"welcomeNoticeVersion": "older"}),
            ))),
            refuse,
        });
        let store = WelcomeNoticeStore::new(source);
        store.load();
        assert!(!store.snapshot().acknowledged);
        assert_eq!(block_on(store.acknowledge()).unwrap(), !refuse);
        assert_eq!(
            store.snapshot().status,
            if refuse {
                WelcomeStatus::Error
            } else {
                WelcomeStatus::Ready
            }
        );
    }
}

struct ReadFixture {
    batches: Mutex<Vec<Vec<String>>>,
}

#[async_trait]
impl ModelsReadHost for ReadFixture {
    async fn list_providers(&self) -> RemoteAnswer<Vec<RegisteredProvider>> {
        Ok(Ok((0..66)
            .map(|id| id.to_string())
            .chain(["deepseek-account".into()])
            .map(|id| RegisteredProvider {
                name: id.clone(),
                id,
            })
            .collect()))
    }
    async fn list_configurable_providers(&self) -> RemoteAnswer<Vec<ConfigurableProvider>> {
        Ok(Ok(Vec::new()))
    }
    async fn ensure_settings(&self) -> Result<()> {
        Ok(())
    }
    fn settings_snapshot(&self) -> SettingsMirrorSnapshot {
        SettingsMirrorSnapshot {
            view: Some(SettingsDescription {
                writable: true,
                has_document: false,
                namespaces: Vec::new(),
            }),
            error: None,
        }
    }
    async fn account_catalog_available(&self) -> RemoteAnswer<bool> {
        Ok(Ok(false))
    }
    async fn describe_credentials(
        &self,
        refs: &[String],
    ) -> RemoteAnswer<HashMap<String, CredentialInfo>> {
        self.batches.lock().unwrap().push(refs.to_vec());
        if refs.len() == 64 {
            Ok(Ok(HashMap::new()))
        } else {
            Ok(Err(RemoteRefusal {
                code: "credentials/rejected".into(),
                message: "unavailable".into(),
            }))
        }
    }
}

struct NoNamespaces;

impl SettingsSchemaOperations for NoNamespaces {
    fn rehydrate(&self, _: &Value) -> Value {
        unreachable!()
    }
    fn validate(&self, _: &Value, _: &Value) -> Option<String> {
        unreachable!()
    }
    fn node_at_path<'a>(&self, _: &'a Value, _: &[&str]) -> Option<&'a Value> {
        unreachable!()
    }
    fn get_path<'a>(&self, _: &'a Value, _: &[String]) -> Option<&'a Value> {
        unreachable!()
    }
    fn has_path(&self, _: &Value, _: &[String]) -> bool {
        unreachable!()
    }
    fn set_path(&self, _: &Value, _: &[String], _: Value) -> Result<Value> {
        unreachable!()
    }
    fn delete_path(&self, _: &Value, _: &[String]) -> Result<Value> {
        unreachable!()
    }
}

struct DirectoryFailureFixture {
    fail_next: Mutex<bool>,
    credential_configured: Mutex<bool>,
}

#[async_trait]
impl ModelsReadHost for DirectoryFailureFixture {
    async fn list_providers(&self) -> RemoteAnswer<Vec<RegisteredProvider>> {
        if std::mem::replace(&mut *self.fail_next.lock().unwrap(), false) {
            return Ok(Err(RemoteRefusal {
                code: "gateway/internal".into(),
                message: "provider directory unreachable".into(),
            }));
        }
        Ok(Ok(vec![RegisteredProvider {
            id: "openai".into(),
            name: "OpenAI".into(),
        }]))
    }
    async fn list_configurable_providers(&self) -> RemoteAnswer<Vec<ConfigurableProvider>> {
        Ok(Ok(Vec::new()))
    }
    async fn ensure_settings(&self) -> Result<()> {
        Ok(())
    }
    fn settings_snapshot(&self) -> SettingsMirrorSnapshot {
        SettingsMirrorSnapshot {
            view: Some(SettingsDescription {
                writable: true,
                has_document: false,
                namespaces: Vec::new(),
            }),
            error: Some("settings refresh down".into()),
        }
    }
    async fn account_catalog_available(&self) -> RemoteAnswer<bool> {
        Ok(Ok(false))
    }
    async fn describe_credentials(
        &self,
        refs: &[String],
    ) -> RemoteAnswer<HashMap<String, CredentialInfo>> {
        let configured = *self.credential_configured.lock().unwrap();
        Ok(Ok(refs
            .iter()
            .map(|reference| {
                (
                    reference.clone(),
                    CredentialInfo {
                        configured,
                        writable: true,
                        source: configured.then(|| "user".to_owned()),
                        masked: configured.then(|| "sk-…live".to_owned()),
                    },
                )
            })
            .collect()))
    }
}

#[test]
fn provider_directory_failure_is_visible_and_a_held_settings_view_still_refreshes() {
    let host = Arc::new(DirectoryFailureFixture {
        fail_next: Mutex::new(false),
        credential_configured: Mutex::new(false),
    });
    let store = ModelsSettingsStore::new(host.clone(), Arc::new(NoNamespaces));
    let first = store.load();
    block_on(first.refresh);
    block_on(first.completion).unwrap();
    assert_eq!(store.snapshot().rows.len(), 1);

    *host.fail_next.lock().unwrap() = true;
    let failed = store.load();
    block_on(failed.refresh);
    block_on(failed.completion).unwrap();
    assert_eq!(store.snapshot().status, ModelsStatus::Error);
    assert_eq!(
        store.snapshot().error.as_deref(),
        Some("provider directory unreachable")
    );
    assert_eq!(store.snapshot().rows.len(), 1);

    let recovered = store.load();
    block_on(recovered.refresh);
    block_on(recovered.completion).unwrap();
    assert_eq!(store.snapshot().status, ModelsStatus::Ready);
    assert!(store.snapshot().error.is_none());
    assert_eq!(
        store.snapshot().rows[0]
            .derived_credential
            .as_ref()
            .map(|info| info.configured),
        Some(false)
    );

    // A credential invalidation is represented here by refresh_if_loaded; the
    // exact event names that call it are pinned below.
    *host.credential_configured.lock().unwrap() = true;
    let refresh = store.refresh_if_loaded().expect("opened catalog refreshes");
    block_on(refresh.refresh);
    block_on(refresh.completion).unwrap();
    assert_eq!(
        store.snapshot().rows[0]
            .derived_credential
            .as_ref()
            .map(|info| info.configured),
        Some(true)
    );

    let idle = ModelsSettingsStore::new(host, Arc::new(NoNamespaces));
    assert!(idle.refresh_if_loaded().is_none());
}

#[test]
fn oracle_invalidation_trigger_set_is_exact() {
    assert_eq!(
        INVALIDATIONS,
        [
            "settings/document-updated",
            "credentials/record-updated",
            "credentials/reference-updated",
            "llm/adapters-updated",
            "connection/reset",
        ]
    );
}

#[test]
fn superseded_callers_follow_the_current_projection_and_partial_credentials_are_nonfatal() {
    let host = Arc::new(ReadFixture {
        batches: Mutex::new(Vec::new()),
    });
    let store = ModelsSettingsStore::new(host.clone(), Arc::new(NoNamespaces));
    assert!(store.refresh_if_loaded().is_none());
    let first = store.load();
    let latest = store.load();
    block_on(latest.refresh);
    block_on(first.completion).unwrap();
    block_on(latest.completion).unwrap();
    assert_eq!(store.snapshot().rows.len(), 66);
    assert_eq!(
        store.snapshot().credential_error.as_deref(),
        Some("unavailable")
    );
    assert_eq!(store.snapshot().status, ModelsStatus::Ready);
    assert_eq!(
        onboarding_readiness(&store.snapshot()),
        OnboardingReadiness::ProviderReady
    );
    {
        let batches = host.batches.lock().unwrap();
        assert_eq!(batches[0].len(), 64);
        assert_eq!(batches[1], ["64_API_KEY", "65_API_KEY"]);
    }
    block_on(first.refresh);
    assert_eq!(host.batches.lock().unwrap().len(), 2);
}
