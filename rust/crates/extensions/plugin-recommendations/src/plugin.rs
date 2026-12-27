//! Cordis face of `@deepseek-ai/dsh-plugin-recommendations`.
//!
//! The oracle mounts one service (`pluginRecommendations`), one card action
//! (`enable_official_plugin`) and the `official-plugins` bundled, model-only
//! skill at the bundled skill rank. Enabling a plugin goes through the profile
//! owner: the accepted mutation is enqueued before its receipt is returned, so
//! an unload only ends the wait, never the committed change.

use std::sync::Arc;

use dsh_cordis::{BoxedEffect, Context, Plugin};
use dsh_interaction_action_cards::units::u011a::{
    ActionCardDecision, ActionCardFields, ActionCardId, ActionCardKind, ActionCardProposal,
    ActionCardResult, ActionCardVerb, CardAgent,
};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::{self, Value},
};
use dsh_skill_skill::units::u031c::{
    BUNDLED_SKILL_RANK, SkillCandidate, SkillDefinition, SkillInvocationPolicy,
    SkillLookupOptions, SkillProvider, SkillProviderControl, SkillProviderObservation,
    SkillRegistry, SkillRegistrationDisposer, SkillSummary,
};

use crate::units::u102a::{
    ACTION, CardId, Cards, Decision, LiveRoot, OPEN_PHASES, PluginManager, Proposal,
    Recommendations, SERVICE, STATUS_GUIDANCE,
};

/// Cordis plugin identity, matching `name` in the oracle.
pub const PLUGIN_NAME: &str = "plugin-recommendations";

/// Services the row consumes, in the oracle's `inject` order.
pub const INJECT: [&str; 4] = ["pluginManager", "agents", "skills", "actionCards"];

/// Skill registry the `official-plugins` provider registers into.
pub const SKILLS_SERVICE_KEY: &str = "skills";

/// Card registry the `enable_official_plugin` kind registers into.
pub const ACTION_CARDS_SERVICE_KEY: &str = "actionCards";

/// Provider name the oracle gives the skill, which is also its registry name.
pub const SKILL_PROVIDER: &str = "dsh-official-plugins";

/// Skill name the model addresses.
pub const SKILL_NAME: &str = "official-plugins";

/// Skill source shown by discovery consumers.
pub const SKILL_SOURCE: &str = "bundled";

/// Explicit user actions besides `dismiss`.
pub const ENABLE_VERB: &str = "enable";
pub const APPROVE_VERB: &str = "approve";

fn fields_value(fields: &ActionCardFields) -> Value {
    serde_json::to_value(fields).unwrap_or(Value::Null)
}

fn fields(fields: &Value) -> Option<ActionCardFields> {
    serde_json::from_value(fields.clone()).ok()
}

/// The card view and log of one exact live root, borrowed from its
/// `actionCards` agent for the duration of one user action.
pub struct LiveCards {
    agent: Arc<dyn CardAgent>,
}

impl LiveCards {
    pub fn new(agent: Arc<dyn CardAgent>) -> Self {
        Self { agent }
    }

    /// The root this agent currently stands for.
    pub fn root(&self) -> LiveRoot {
        LiveRoot {
            session_id: self.agent.id().to_owned(),
            generation: 0,
        }
    }
}

impl Cards for LiveCards {
    fn current_root(&self, session_id: &str) -> Option<LiveRoot> {
        // Liveness is read from the card service on every call, exactly as the
        // oracle re-reads `ctx.agents.get(id) === agent` after each await.
        (self.agent.id() == session_id && self.agent.is_live_root()).then(|| LiveRoot {
            session_id: session_id.to_owned(),
            generation: 0,
        })
    }

    fn proposal(&self, _root: &LiveRoot, id: &CardId) -> Option<Proposal> {
        let state = self.agent.card_state();
        let proposal = state.view.proposals.get(&id.0)?;
        Some(Proposal {
            action: proposal.action.clone(),
            title: proposal.title.clone(),
            brief: proposal.brief.clone(),
            details: fields_value(&proposal.details),
        })
    }

    fn decision(&self, _root: &LiveRoot, id: &CardId) -> Option<Decision> {
        let state = self.agent.card_state();
        let decision = state.view.decisions.get(&id.0)?;
        Some(Decision {
            card_id: CardId(decision.card_id.0.clone()),
            action: decision.action.clone(),
            phase: decision.phase.clone(),
            data: decision.data.as_ref().map(fields_value),
        })
    }

    fn record(&self, _root: &LiveRoot, decision: Decision) -> Result<()> {
        self.agent.append_decision(&ActionCardDecision {
            card_id: ActionCardId(decision.card_id.0),
            action: decision.action,
            phase: decision.phase,
            data: decision.data.as_ref().and_then(fields),
        });
        Ok(())
    }
}

/// The `enable_official_plugin` card kind.
pub struct OfficialPluginCard {
    service: Arc<Recommendations>,
    open_phases: Vec<String>,
    status_fields: Vec<String>,
}

impl OfficialPluginCard {
    pub fn new(service: Arc<Recommendations>) -> Self {
        Self {
            service,
            status_fields: vec!["application".into(), "errorCode".into()],
            open_phases: OPEN_PHASES.iter().map(|phase| (*phase).to_owned()).collect(),
        }
    }
}

fn card_id(proposal: &ActionCardProposal) -> CardId {
    CardId(proposal.card_id.0.clone())
}

#[async_trait]
impl ActionCardKind for OfficialPluginCard {
    fn action(&self) -> &str {
        ACTION
    }

    fn validate_details(&self, details: &ActionCardFields) -> bool {
        details
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| !name.trim().is_empty())
    }

    fn verb(&self, verb: &str) -> Option<ActionCardVerb> {
        matches!(verb, ENABLE_VERB | APPROVE_VERB).then(|| ActionCardVerb {
            global: true,
            writes: false,
        })
    }

    fn open_phases(&self) -> &[String] {
        &self.open_phases
    }

    fn status_fields(&self) -> Option<&[String]> {
        Some(&self.status_fields)
    }

    fn status_guidance(&self) -> Option<&str> {
        Some(STATUS_GUIDANCE)
    }

    fn reconciles(&self) -> bool {
        true
    }

    async fn reconcile(
        &self,
        agent: &Arc<dyn CardAgent>,
        proposal: &ActionCardProposal,
    ) -> std::result::Result<(), String> {
        let cards = LiveCards::new(agent.clone());
        let root = cards.root();
        self.service
            .reconcile(&cards, &root, &card_id(proposal))
            .await
            .map_err(|error| error.to_string())
    }

    async fn act(
        &self,
        agent: &Arc<dyn CardAgent>,
        proposal: &ActionCardProposal,
        verb: &str,
        _payload: Option<&ActionCardFields>,
    ) -> ActionCardResult {
        if !matches!(verb, ENABLE_VERB | APPROVE_VERB) {
            return ActionCardResult::refused("unknown");
        }
        let cards = LiveCards::new(agent.clone());
        let root = cards.root();
        match self.service.act(&cards, &root, &card_id(proposal), verb == APPROVE_VERB).await {
            Ok(result) => result.into(),
            Err(error) => ActionCardResult::refused(error.to_string()),
        }
    }
}

impl From<crate::units::u102a::ActionResult> for ActionCardResult {
    fn from(result: crate::units::u102a::ActionResult) -> Self {
        use crate::units::u102a::ActionResult;
        match result {
            ActionResult::Accepted => Self::Accepted,
            ActionResult::Settled { decision } => Self::Settled {
                decision: ActionCardDecision {
                    card_id: ActionCardId(decision.card_id.0),
                    action: decision.action,
                    phase: decision.phase,
                    data: decision.data.map(|data| fields(&data)).flatten(),
                },
            },
            ActionResult::Refused { reason } => Self::refused(reason),
            ActionResult::Unconfirmed { reason } => Self::Unconfirmed {
                reason: reason.to_owned(),
            },
        }
    }
}

/// The `official-plugins` provider: the shipped policy plus the English
/// catalog of eligible official plugins, read on demand.
pub struct OfficialPluginsSkill {
    service: Arc<Recommendations>,
}

impl OfficialPluginsSkill {
    pub fn new(service: Arc<Recommendations>) -> Self {
        Self { service }
    }

    fn summary(&self, description: String) -> SkillSummary {
        SkillSummary {
            path: None,
            name: SKILL_NAME.to_owned(),
            description,
            when_to_use: None,
            invocation: SkillInvocationPolicy {
                model_invocable: true,
                user_invocable: false,
            },
            source: SKILL_SOURCE.to_owned(),
            provider: SKILL_PROVIDER.to_owned(),
            resource_base: None,
        }
    }
}

#[async_trait]
impl SkillProvider for OfficialPluginsSkill {
    fn name(&self) -> &str {
        SKILL_PROVIDER
    }

    async fn list(
        &self,
        _options: &SkillLookupOptions,
    ) -> std::result::Result<SkillProviderObservation, dsh_skill_skill::units::u031c::SkillError>
    {
        let Ok(description) = self.service.skill_description().await else {
            return Ok(SkillProviderObservation { candidates: vec![], complete: false });
        };
        Ok(SkillProviderObservation {
            candidates: vec![SkillCandidate {
                summary: self.summary(description),
                rank: BUNDLED_SKILL_RANK,
                locator: Arc::new(()),
                metadata: None,
            }],
            complete: true,
        })
    }

    async fn get(
        &self,
        candidate: &SkillCandidate,
        _options: &SkillLookupOptions,
    ) -> std::result::Result<
        Option<SkillDefinition>,
        dsh_skill_skill::units::u031c::SkillError,
    > {
        let content = self
            .service
            .load_skill()
            .await
            .map_err(|error| {
                dsh_skill_skill::units::u031c::SkillError::new(
                    error.to_string(),
                    dsh_skill_skill::units::u031c::SkillErrorCode::SkillReadFailed,
                )
            })?;
        Ok(Some(SkillDefinition {
            summary: candidate.summary.clone(),
            content,
            metadata: None,
        }))
    }
}

/// Host seam for the card-kind registry.
///
/// The action-card owner holds a kind for its own lifetime and removes it on
/// disposal. The native `ActionCards::register` returns a disposer borrowing
/// the service, so the owned removal handle belongs to whoever owns that
/// service; the composition root installs it here.
pub trait CardKinds: Send + Sync {
    /// Register the kind and return its removal effect.
    fn register_card(&self, kind: Arc<dyn ActionCardKind>) -> Result<BoxedEffect, String>;
}

/// Mounts `pluginRecommendations`, the `enable_official_plugin` kind and the
/// `official-plugins` skill.
pub struct PluginRecommendationsPlugin {
    manager: Arc<dyn PluginManager>,
    card_kinds: Option<Arc<dyn CardKinds>>,
}

impl PluginRecommendationsPlugin {
    /// Construct the row from the profile owner the composition root supplies.
    pub fn new(manager: Arc<dyn PluginManager>, card_kinds: Option<Arc<dyn CardKinds>>) -> Self {
        Self {
            manager,
            card_kinds,
        }
    }
}

#[async_trait]
impl Plugin for PluginRecommendationsPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let skills = ctx
            .get::<SkillRegistry>(SKILLS_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{PLUGIN_NAME} requires the `skills` service"))?;
        let service = Arc::new(Recommendations::new(self.manager.clone()));
        ctx.provide(SERVICE, service.clone())?;

        let provider = service.clone();
        let disposer: SkillRegistrationDisposer = skills
            .register_provider(None, move |_control: &SkillProviderControl| {
                Arc::new(OfficialPluginsSkill::new(provider.clone()))
            })
            .map_err(|error| anyhow!("{}", error.message))?;
        ctx.effect(move || async move { disposer.dispose() })?;

        if let Some(kinds) = self.card_kinds.clone() {
            let registration = kinds
                .register_card(Arc::new(OfficialPluginCard::new(service.clone())))
                .map_err(|error| anyhow!(error))?;
            ctx.effect(move || async move { registration().await })?;
        }

        ctx.effect(move || async move { service.close().await })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u102a::{
        Application, Bundle, Catalog, ChangeResult, Description, LocalizedText,
    };
    use dsh_cordis::BoxFuture;
    use dsh_interaction_action_cards::units::u011a::{ActionCardState, DISMISS};
    use dsh_prelude::serde_json::json;
    use std::sync::Mutex;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    fn bundle(name: &str, enabled: bool) -> Bundle {
        Bundle {
            name: name.to_owned(),
            title: Some(LocalizedText::Plain("Terminal".to_owned())),
            description: None,
            fallback_description: Some("Persistent terminals".to_owned()),
            official: true,
            optional: true,
            missing: false,
            read_only: false,
            error: false,
            enabled,
            installed: true,
        }
    }

    struct Manager(Mutex<Bundle>);

    #[async_trait]
    impl Catalog for Manager {
        async fn list_bundles(&self) -> Result<Vec<Bundle>> {
            Ok(vec![self.0.lock().unwrap().clone()])
        }
    }

    impl PluginManager for Manager {
        fn enable(&self, _: &str) -> Result<BoxFuture<'static, Result<ChangeResult>>> {
            Ok(Box::pin(async {
                Ok(ChangeResult {
                    application: Application::Applied,
                    error_code: None,
                })
            }))
        }
    }

    struct Agent {
        decisions: Mutex<Vec<ActionCardDecision>>,
        state: Mutex<ActionCardState>,
        live: bool,
    }

    impl CardAgent for Agent {
        fn id(&self) -> &str {
            "root"
        }
        fn is_live_root(&self) -> bool {
            self.live
        }
        fn append_decision(&self, decision: &ActionCardDecision) {
            self.decisions
                .lock()
                .unwrap()
                .push(decision.clone());
        }
        fn card_state(&self) -> ActionCardState {
            self.state.lock().unwrap().clone()
        }
        fn sandbox_read_only(&self) -> bool {
            false
        }
        fn allows_global_remote_access(&self) -> bool {
            true
        }
    }

    fn proposal() -> ActionCardProposal {
        ActionCardProposal {
            card_id: ActionCardId("card-1".into()),
            turn: 1,
            action: ACTION.into(),
            title: "Terminal".into(),
            brief: "Enable persistent terminals".into(),
            details: [(
                "name".to_owned(),
                Value::String("official/terminal".into()),
            )]
            .into_iter()
            .collect(),
        }
    }

    fn card_state() -> ActionCardState {
        let mut state = ActionCardState::init(0, false);
        state.view.proposals.insert("card-1".to_owned(), proposal());
        state
    }

    fn agent(state: ActionCardState, live: bool) -> Arc<Agent> {
        Arc::new(Agent {
            decisions: Mutex::new(Vec::new()),
            state: Mutex::new(state),
            live,
        })
    }

    #[test]
    fn a_card_offers_enable_and_approval_but_keeps_build_names_out_of_status() {
        let service = Arc::new(Recommendations::new(Arc::new(Manager(Mutex::new(bundle(
            "official/terminal",
            false,
        ))))));
        let kind = OfficialPluginCard::new(service);
        assert_eq!(kind.action(), "enable_official_plugin");
        assert_eq!(
            kind.verb("enable"),
            Some(ActionCardVerb {
                global: true,
                writes: false
            })
        );
        assert_eq!(kind.verb("approve"), kind.verb("enable"));
        assert_eq!(kind.status_fields().unwrap(), ["application", "errorCode"]);
        assert_eq!(kind.verb(DISMISS), None);
        assert_eq!(kind.open_phases(), ["failed", "unconfirmed"]);
        assert_eq!(kind.status_guidance(), Some(STATUS_GUIDANCE));
        assert!(kind.reconciles());
        let details = |value: Value| -> ActionCardFields {
            serde_json::from_value(value).unwrap()
        };
        assert!(kind.validate_details(&details(json!({"name": "official/terminal"}))));
        assert!(!kind.validate_details(&details(json!({"name": "  "}))));
        assert!(!kind.validate_details(&details(json!({}))));
    }

    #[test]
    fn enabling_records_the_decision_on_the_live_root() {
        let manager = Arc::new(Manager(Mutex::new(bundle("official/terminal", false))));
        let service = Arc::new(Recommendations::new(manager));
        let kind = OfficialPluginCard::new(service);
        let root = agent(card_state(), true);
        let result = block_on(kind.act(&(root.clone() as Arc<dyn CardAgent>), &proposal(), "enable", None));
        assert!(
            matches!(
                result,
                ActionCardResult::Settled { ref decision }
                    if decision.phase == "enabled" && decision.action == ACTION
            ),
            "{result:?}"
        );
        let decisions = root.decisions.lock().unwrap();
        assert_eq!(decisions.len(), 1);
        assert_eq!(decisions[0].phase, "enabled");
    }

    #[test]
    fn a_settled_card_settles_unchanged_without_enabling_again() {
        let manager = Arc::new(Manager(Mutex::new(bundle("official/terminal", true))));
        let service = Arc::new(Recommendations::new(manager));
        let kind = OfficialPluginCard::new(service);
        let mut state = card_state();
        state.view.decisions.insert(
            "card-1".to_owned(),
            ActionCardDecision {
                card_id: ActionCardId("card-1".into()),
                action: ACTION.into(),
                phase: "enabled".into(),
                data: None,
            },
        );
        let root = agent(state, true);
        let result = block_on(kind.act(&(root.clone() as Arc<dyn CardAgent>), &proposal(), "enable", None));
        assert!(
            matches!(
                result,
                ActionCardResult::Settled { ref decision } if decision.phase == "enabled"
            ),
            "{result:?}"
        );
        assert!(root.decisions.lock().unwrap().is_empty());
    }

    #[test]
    fn a_closed_root_refuses_with_not_live_root() {
        let manager = Arc::new(Manager(Mutex::new(bundle("official/terminal", false))));
        let service = Arc::new(Recommendations::new(manager));
        let kind = OfficialPluginCard::new(service);
        let root = agent(card_state(), false);
        let result = block_on(kind.act(&(root.clone() as Arc<dyn CardAgent>), &proposal(), "enable", None));
        assert_eq!(
            result,
            ActionCardResult::Refused {
                reason: "not-live-root".into()
            }
        );
        assert!(root.decisions.lock().unwrap().is_empty());
    }

    #[test]
    fn the_skill_carries_the_shipped_policy_and_the_eligible_catalog() {
        let manager = Arc::new(Manager(Mutex::new(bundle("official/terminal", true))));
        let skill = OfficialPluginsSkill::new(Arc::new(Recommendations::new(manager)));
        assert_eq!(skill.name(), "dsh-official-plugins");
        let candidate = block_on(skill.list(&SkillLookupOptions::default()))
            .unwrap()
            .candidates
            .remove(0);
        assert_eq!(candidate.summary.name, "official-plugins");
        assert_eq!(candidate.summary.provider, "dsh-official-plugins");
        assert_eq!(candidate.summary.source, "bundled");
        assert_eq!(candidate.rank, BUNDLED_SKILL_RANK);
        assert!(candidate.summary.invocation.model_invocable);
        assert!(!candidate.summary.invocation.user_invocable);
        let definition = block_on(skill.get(&candidate, &SkillLookupOptions::default()))
            .unwrap()
            .expect("skill body");
        assert!(definition.content.contains("## Official plugins\n\n"));
        assert!(definition.content.contains(
            r#"[{"name":"official/terminal","title":"Terminal","description":"Persistent terminals","enabled":true}]"#
        ));
    }

    struct Kinds(Mutex<Option<Arc<dyn ActionCardKind>>>);

    impl CardKinds for Kinds {
        fn register_card(&self, kind: Arc<dyn ActionCardKind>) -> Result<BoxedEffect, String> {
            *self.0.lock().unwrap() = Some(kind);
            Ok(Box::new(|| Box::pin(async {})))
        }
    }

    struct SkillsProvider;

    #[async_trait]
    impl Plugin for SkillsProvider {
        fn name(&self) -> &'static str {
            "skills-provider"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide(
                SKILLS_SERVICE_KEY,
                SkillRegistry::new(
                    dsh_skill_skill::units::u031c::SkillRegistryConfig::default(),
                    Arc::new(dsh_skill_skill::units::u031c::NoopLogger),
                ),
            )?;
            Ok(())
        }
    }

    #[test]
    fn mounting_publishes_the_service_and_registers_the_skill() {
        let kinds = Arc::new(Kinds(Mutex::new(None)));
        let manager: Arc<dyn PluginManager> =
            Arc::new(Manager(Mutex::new(bundle("official/terminal", false))));
        let mut runtime = dsh_cordis::Runtime::new();
        block_on(async {
            runtime.mount(&SkillsProvider).await.unwrap();
            runtime
                .mount(&PluginRecommendationsPlugin::new(manager, Some(kinds.clone())))
                .await
                .unwrap();
            assert!(runtime.has(SERVICE));
            assert!(kinds.0.lock().unwrap().is_some());
            runtime.shutdown().await;
        });
    }

    #[test]
    fn a_missing_skills_service_fails_loudly() {
        let manager: Arc<dyn PluginManager> =
            Arc::new(Manager(Mutex::new(bundle("official/terminal", false))));
        let mut runtime = dsh_cordis::Runtime::new();
        let failure = block_on(
            runtime.mount(&PluginRecommendationsPlugin::new(manager, None)),
        )
        .unwrap_err();
        assert!(format!("{failure:#}").contains("requires the `skills` service"));
    }

    #[test]
    fn describe_reads_the_live_catalog() {
        let manager = Arc::new(Manager(Mutex::new(bundle("official/terminal", false))));
        let service = Recommendations::new(manager);
        let root = agent(card_state(), true);
        let cards = LiveCards::new(root.clone() as Arc<dyn CardAgent>);
        let description = block_on(service.describe(&cards, &cards.root(), &CardId("card-1".into())))
            .unwrap();
        assert!(
            matches!(
                description,
                Description::Available { ref title, enabled, .. }
                    if title.english() == "Terminal" && !enabled
            ),
            "{description:?}"
        );
    }

    #[test]
    fn the_row_declares_the_oracle_injections() {
        // `pluginManager` and `agents` reach the row through the composition
        // root and the card service; the skill registry is read from the
        // context at apply time.
        assert_eq!(INJECT, ["pluginManager", "agents", "skills", "actionCards"]);
    }
}
