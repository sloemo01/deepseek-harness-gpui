//! Explicit-need recommendations for shipped optional plugins.

mod connectors;
pub use connectors::{InstallRequest, InstallResult};
use connectors::{Target, target};
use dsh_cordis::BoxFuture;
use dsh_prelude::{
    anyhow::Result,
    async_trait,
    serde_json::{self, Value, json},
    tokio::{
        self,
        sync::{RwLock, watch},
    },
    tracing,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

pub const ACTION: &str = "enable_official_plugin";
pub const SERVICE: &str = "pluginRecommendations";
pub const OPEN_PHASES: &[&str] = &["failed", "unconfirmed"];
pub const STATUS_GUIDANCE: &str = "Plugin cards: enabled means the plugin is on now, or after a DSH restart when application is restart-required; already-enabled means it was on before; failed, or unconfirmed when a reload cut enabling off, can be retried from the card; dismissed means the user declined it, so do not offer it again in this conversation; enabling authorizes nothing beyond that plugin; an enabled connector works once the user connects their account from the card or its Plugins page.";
const OPENING: &str = "Check DSH’s plugins when the user asks how to do something in this app, whether it can, or says a capability is missing or should change: input, thinking or title display, session search, terminals, worktrees, desktop control, automation, access, approvals, badges or signatures, plugin sources";
const CLOSING: &str = ". Not a request to develop DSH, even in its repo: load before reading files. Not for other tasks or quoted wishes.";

const POLICY: &str = include_str!("official-plugins.md");

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LocalizedText {
    Plain(String),
    Translations {
        en: String,
        #[serde(flatten)]
        additional: BTreeMap<String, String>,
    },
}

impl LocalizedText {
    pub fn english(&self) -> &str {
        match self {
            Self::Plain(text) | Self::Translations { en: text, .. } => text,
        }
    }
}

#[derive(Clone)]
pub struct Bundle {
    pub name: String,
    pub title: Option<LocalizedText>,
    pub description: Option<LocalizedText>,
    pub fallback_description: Option<String>,
    pub official: bool,
    pub optional: bool,
    pub missing: bool,
    pub read_only: bool,
    pub error: bool,
    pub enabled: bool,
    pub installed: bool,
}

impl Bundle {
    pub fn eligible(&self) -> bool {
        self.official && self.optional && !connectors::hidden(&self.name) && !self.missing && !self.read_only && !self.error
    }

    pub fn text(&self) -> (LocalizedText, LocalizedText) {
        (
            self.title
                .clone()
                .unwrap_or_else(|| LocalizedText::Plain(self.name.clone())),
            self.description.clone().unwrap_or_else(|| {
                LocalizedText::Plain(self.fallback_description.clone().unwrap_or_default())
            }),
        )
    }

    pub fn english_catalog_entry(&self) -> Value {
        let (title, description) = self.text();
        json!({
            "name": self.name, "title": title.english(),
            "description": description.english(), "enabled": self.enabled,
        })
    }

    /// One catalog entry as JSON, in the oracle's declaration order.
    fn catalog_entry_json(&self) -> String {
        let (title, description) = self.text();
        let string = |value: &str| {
            dsh_prelude::serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned())
        };
        format!(
            "{{\"name\":{},\"title\":{},\"description\":{},\"enabled\":{}}}",
            string(&self.name),
            string(title.english()),
            string(description.english()),
            self.enabled
        )
    }
}

/// Render the English catalog exactly as the oracle's `JSON.stringify` does,
/// in the fields' declaration order rather than the map order of this build.
pub fn catalog_json(entries: &[Bundle]) -> String {
    let rows: Vec<String> = entries
        .iter()
        .map(Bundle::catalog_entry_json)
        .collect();
    format!("[{}]", rows.join(","))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Application {
    Applied,
    RestartRequired,
    Overridden,
    Failed,
    Cancelled,
}

pub struct ChangeResult {
    pub application: Application,
    pub error_code: Option<String>,
}

#[async_trait]
pub trait Catalog: Send + Sync {
    async fn list_bundles(&self) -> Result<Vec<Bundle>>;
}

#[async_trait]
pub trait PluginManager: Catalog {
    /// Older profile adapters may enable shipped plugins but cannot install.
    fn installer(&self) -> Option<&dyn ConnectorInstaller> { None }

    /// Enqueue the change in the profile owner before giving back a receipt.
    /// Dropping the receipt ends the wait while the committed operation continues.
    fn enable(&self, bundle: &str) -> Result<BoxFuture<'static, Result<ChangeResult>>>;
}

pub trait ConnectorInstaller: Send + Sync {
    fn runtime_version(&self) -> &str;
    fn install(&self, request: InstallRequest) -> Result<BoxFuture<'static, Result<InstallResult>>>;
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LiveRoot {
    pub session_id: String,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CardId(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub card_id: CardId,
    pub action: String,
    pub phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum ActionResult {
    Accepted,
    Settled { decision: Decision },
    Refused { reason: &'static str },
    Unconfirmed { reason: &'static str },
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum Description {
    Available {
        title: LocalizedText,
        description: LocalizedText,
        enabled: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        connector: Option<bool>,
    },
    Installable { title: LocalizedText, description: LocalizedText },
    Refused {
        reason: &'static str,
    },
}

pub struct Proposal {
    pub action: String,
    pub title: String,
    pub brief: String,
    pub details: Value,
}

/// The action-card owner serializes clicks and owns authorization and the log.
/// A generation represents the exact live root, including after a reopen.
pub trait Cards: Send + Sync {
    fn current_root(&self, session_id: &str) -> Option<LiveRoot>;
    fn proposal(&self, root: &LiveRoot, id: &CardId) -> Option<Proposal>;
    fn decision(&self, root: &LiveRoot, id: &CardId) -> Option<Decision>;
    fn record(&self, root: &LiveRoot, decision: Decision) -> Result<()>;
}

pub struct Recommendations {
    manager: Arc<dyn PluginManager>,
    in_flight: RwLock<()>,
    stopped: watch::Sender<bool>,
}

impl Recommendations {
    pub fn new(manager: Arc<dyn PluginManager>) -> Self {
        Self {
            manager,
            in_flight: RwLock::new(()),
            stopped: watch::Sender::new(false),
        }
    }

    // An enable-only profile must not offer an installation it cannot carry out.
    fn target<'a>(&self, bundles: &'a [Bundle], name: &str) -> Option<Target<'a>> {
        match target(bundles, name) {
            Some(Target::Install(_)) if self.manager.installer().is_none() => None,
            target => target,
        }
    }

    pub(crate) async fn skill_description(&self) -> Result<String> {
        let bundles = self.manager.list_bundles().await?;
        let mut apps: Vec<_> = connectors::catalog().iter().filter(|c| match self.target(&bundles, &c.name) {
            Some(Target::Install(_)) => true,
            Some(Target::Enable(b, _)) => !b.enabled,
            None => false,
        }).map(|c| c.title.english()).collect();
        let needs = match apps.pop() {
            None => String::new(),
            Some(last) if apps.is_empty() => format!("; or a task needs {last}"),
            Some(last) => format!("; or a task needs {} or {last}", apps.join(", ")),
        };
        Ok(format!("{OPENING}{needs}{CLOSING}"))
    }

    pub async fn load_skill(&self) -> Result<String> {
        let bundles = self.manager.list_bundles().await?;
        let mut entries: Vec<String> = bundles.iter().filter(|b| b.eligible())
            .map(Bundle::catalog_entry_json).collect();
        for c in connectors::catalog() {
            let (installed, enabled) = match self.target(&bundles, &c.name) {
                Some(Target::Install(_)) => (false, false),
                Some(Target::Enable(bundle, _)) => (true, bundle.enabled),
                None => continue,
            };
            entries.push(serde_json::to_string(&json!({
                "name":c.name,"title":c.title.english(),"description":c.description.english(),
                "installed":installed,"enabled":enabled
            }))?);
        }
        Ok(format!("{POLICY}\n## Official plugins\n\n[{}]", entries.join(",")))
    }

    pub async fn describe(
        &self,
        cards: &dyn Cards,
        root: &LiveRoot,
        id: &CardId,
    ) -> Result<Description> {
        if let Some(reason) = self.refusal(cards, root) {
            return Ok(Description::Refused { reason });
        }
        let Some(name) = self.bundle_name(cards, root, id) else {
            return Ok(Description::Refused { reason: "unknown" });
        };
        let bundles = self.manager.list_bundles().await?;
        Ok(match self.target(&bundles, &name) {
            Some(Target::Install(c)) => Description::Installable {
                title: c.title.clone(), description: c.description.clone(),
            },
            Some(Target::Enable(bundle, connector)) => {
                let (title, description) = bundle.text();
                Description::Available {
                    title, description, enabled: bundle.enabled, connector: connector.then_some(true),
                }
            }
            None => Description::Refused { reason: "unavailable" },
        })
    }

    /// Like the source `confirm`, reconciliation records even while closing:
    /// an interrupted enable that landed must not stay `unconfirmed`.
    pub async fn reconcile(&self, cards: &dyn Cards, root: &LiveRoot, id: &CardId) -> Result<()> {
        let _operation = self.in_flight.read().await;
        let Some(name) = self.bundle_name(cards, root, id) else {
            return Ok(());
        };
        let unconfirmed = cards
            .decision(root, id)
            .is_some_and(|decision| decision.phase == "unconfirmed");
        if unconfirmed
            && self
                .find_bundle(&name)
                .await?
                .is_some_and(|bundle| bundle.enabled)
        {
            self.record(cards, root, id, "enabled", None)?;
        }
        Ok(())
    }

    /// The source checks a settled decision and catalog eligibility before the
    /// closing and live-root refusals, so a settled card settles unchanged and
    /// an unavailable plugin refuses `unavailable` even while closing.
    pub async fn enable(
        &self,
        cards: &dyn Cards,
        root: &LiveRoot,
        id: &CardId,
    ) -> Result<ActionResult> {
        self.act(cards, root, id, false).await
    }

    pub(crate) async fn act(
        &self, cards: &dyn Cards, root: &LiveRoot, id: &CardId, approve: bool,
    ) -> Result<ActionResult> {
        let _operation = self.in_flight.read().await;
        let Some(name) = self.bundle_name(cards, root, id) else {
            return Ok(ActionResult::Refused { reason: "unknown" });
        };
        let previous = cards.decision(root, id);
        let approved = if approve {
            let Some(names) = connectors::recorded_builds(previous.as_ref(), id) else {
                return Ok(ActionResult::Refused { reason: "unavailable" });
            };
            Some(names)
        } else { None };
        if let Some(decision) = previous
            .as_ref()
            .filter(|decision| !OPEN_PHASES.contains(&decision.phase.as_str()))
        {
            return Ok(ActionResult::Settled {
                decision: decision.clone(),
            });
        }
        let bundles = self.manager.list_bundles().await?;
        let Some(target) = self.target(&bundles, &name) else {
            return Ok(ActionResult::Refused { reason: "unavailable" });
        };
        if let Some(reason) = self.refusal(cards, root) {
            return Ok(ActionResult::Refused { reason });
        }
        let mut stopped = self.stopped.subscribe();
        if !matches!(&target, Target::Enable(_, false))
            && bundles.iter().any(|b| b.name == connectors::TAB && b.eligible() && !b.enabled)
        {
            // Showing the tab is best effort, not a condition for the connector.
            if let Ok(tab) = self.manager.enable(connectors::TAB) {
                tokio::select! {
                    _ = stopped.wait_for(|s| *s) => (),
                    _ = tab => (),
                }
            }
            if let Some(reason) = self.refusal(cards, root) {
                return Ok(ActionResult::Refused { reason });
            }
        }
        if let Target::Enable(bundle, _) = &target && bundle.enabled {
            let continued = previous.is_some_and(|d| d.phase == "unconfirmed");
            return self.record(cards, root, id, if continued { "enabled" } else { "already-enabled" }, None);
        }
        let change = async {
            if let Target::Install(c) = target {
                let installer = self.manager.installer().ok_or_else(||
                    dsh_prelude::anyhow::anyhow!("connector installation unavailable"))?;
                let request = c.request(installer.runtime_version(), approved);
                let result = installer.install(request)?.await?;
                if result.change.error_code.as_deref() != Some("already-installed") || *self.stopped.borrow() {
                    let builds = result.blocked().map(<[String]>::to_vec);
                    return Ok::<_, dsh_prelude::anyhow::Error>((result.change, builds));
                }
            }
            Ok((self.manager.enable(&name)?.await?, None))
        };
        let result = tokio::select! {
            biased;
            _ = stopped.wait_for(|s| *s) => {
                self.record(cards, root, id, "unconfirmed", None)?;
                return Ok(ActionResult::Unconfirmed { reason: "closing" });
            }
            result = change => result,
        };
        match result {
            Err(error) => {
                tracing::warn!(plugin = %name, %error, "plugin enabling was rejected");
                self.record(
                    cards,
                    root,
                    id,
                    "failed",
                    Some(json!({"errorCode": "operation-error"})),
                )
            }
            Ok((result, builds)) => {
                let phase = if matches!(result.application, Application::Failed | Application::Cancelled) {
                    "failed"
                } else {
                    "enabled"
                };
                let mut data = serde_json::Map::new();
                if result.application == Application::RestartRequired {
                    data.insert("application".into(), json!(Application::RestartRequired));
                }
                if let Some(names) = builds.filter(|_| phase == "failed") {
                    data.insert("pendingBuilds".into(), json!(names));
                }
                if let Some(code) = result.error_code {
                    data.insert("errorCode".into(), Value::String(code));
                }
                self.record(
                    cards,
                    root,
                    id,
                    phase,
                    (!data.is_empty()).then_some(Value::Object(data)),
                )
            }
        }
    }

    async fn find_bundle(&self, name: &str) -> Result<Option<Bundle>> {
        Ok(self
            .manager
            .list_bundles()
            .await?
            .into_iter()
            .find(|bundle| bundle.name == name))
    }

    fn refusal(&self, cards: &dyn Cards, root: &LiveRoot) -> Option<&'static str> {
        if *self.stopped.borrow() {
            Some("closing")
        } else if cards.current_root(&root.session_id).as_ref() != Some(root) {
            Some("not-live-root")
        } else {
            None
        }
    }

    fn bundle_name(&self, cards: &dyn Cards, root: &LiveRoot, id: &CardId) -> Option<String> {
        let proposal = cards.proposal(root, id)?;
        if proposal.action != ACTION {
            return None;
        }
        let name = proposal.details.get("name")?.as_str()?.trim();
        (!name.is_empty()).then(|| name.to_owned())
    }

    fn record(
        &self,
        cards: &dyn Cards,
        root: &LiveRoot,
        id: &CardId,
        phase: &str,
        data: Option<Value>,
    ) -> Result<ActionResult> {
        let decision = Decision {
            card_id: id.clone(),
            action: ACTION.into(),
            phase: phase.into(),
            data,
        };
        cards.record(root, decision.clone())?;
        Ok(ActionResult::Settled { decision })
    }

    pub async fn close(&self) {
        self.stopped.send_replace(true);
        let _drained = self.in_flight.write().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{future::pending, sync::Mutex};
    use tokio::sync::oneshot;

    struct Manager {
        bundle: Mutex<Bundle>,
        reservation: Mutex<Option<oneshot::Sender<()>>>,
    }

    #[async_trait]
    impl Catalog for Manager {
        async fn list_bundles(&self) -> Result<Vec<Bundle>> {
            Ok(vec![self.bundle.lock().unwrap().clone()])
        }
    }

    impl PluginManager for Manager {
        fn enable(&self, bundle: &str) -> Result<BoxFuture<'static, Result<ChangeResult>>> {
            assert_eq!(bundle, "official/test");
            self.reservation
                .lock()
                .unwrap()
                .take()
                .unwrap()
                .send(())
                .unwrap();
            Ok(Box::pin(pending()))
        }
    }

    struct CardsInMemory {
        root: LiveRoot,
        name: String,
        decision: Mutex<Option<Decision>>,
    }

    impl Cards for CardsInMemory {
        fn current_root(&self, session_id: &str) -> Option<LiveRoot> {
            (session_id == self.root.session_id).then(|| self.root.clone())
        }
        fn proposal(&self, _: &LiveRoot, id: &CardId) -> Option<Proposal> {
            (id.0 == "card").then(|| Proposal {
                action: ACTION.into(),
                title: "Test".into(),
                brief: "Use test".into(),
                details: json!({"name": self.name}),
            })
        }
        fn decision(&self, _: &LiveRoot, _: &CardId) -> Option<Decision> {
            self.decision.lock().unwrap().clone()
        }
        fn record(&self, _: &LiveRoot, decision: Decision) -> Result<()> {
            *self.decision.lock().unwrap() = Some(decision);
            Ok(())
        }
    }

    mod connector_tests;

    #[tokio::test]
    async fn an_accepted_enable_reconciles_after_the_consumer_unloads() {
        let root = LiveRoot {
            session_id: "root".into(),
            generation: 1,
        };
        let id = CardId("card".into());
        let (accepted, started) = oneshot::channel();
        let manager = Arc::new(Manager {
            bundle: Mutex::new(Bundle {
                name: "official/test".into(),
                title: None,
                description: None,
                fallback_description: None,
                official: true,
                optional: true,
                missing: false,
                read_only: false,
                error: false,
                enabled: false,
                installed: true,
            }),
            reservation: Mutex::new(Some(accepted)),
        });
        let cards = Arc::new(CardsInMemory {
            root: root.clone(),
            name: "official/test".into(),
            decision: Mutex::new(None),
        });
        let service = Recommendations::new(manager.clone());
        let enable = service.enable(cards.as_ref(), &root, &id);
        let unload = async {
            started.await.unwrap();
            service.close().await;
        };
        let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::join!(enable, unload)
        })
        .await
        .unwrap();
        assert!(matches!(
            result.unwrap(),
            ActionResult::Unconfirmed { reason: "closing" }
        ));
        assert_eq!(cards.decision(&root, &id).unwrap().phase, "unconfirmed");
        manager.bundle.lock().unwrap().enabled = true;
        Recommendations::new(manager)
            .reconcile(cards.as_ref(), &root, &id)
            .await
            .unwrap();
        assert_eq!(cards.decision(&root, &id).unwrap().phase, "enabled");
    }
}
