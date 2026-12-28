//! Cordis face of `@deepseek-ai/dsh-experimental-forge-session`.
//!
//! The TypeScript row is a `Service` that binds change requests to a Session,
//! publishes the `forgeChangeRequests` projection, registers provider command
//! rules, and watches the bound change requests through `ctx.forge`. The native
//! host publishes the same service under `ctx.forgeSession` over the session
//! store, the projection registry, and the forge registry.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core_session::units::u023a::{
    LiveSession, SessionEventPublication, SessionStore, append_plugin_record,
};
use dsh_cordis::events::{EVENT_PLANE_SERVICE_KEY, Event, EventError, EventPlane};
use dsh_cordis::{Context, Plugin};
use dsh_experimental_forge::units::u075a::registry::{
    FORGE_SERVICE_KEY, ForgeRegistry, MAX_TIMER_DELAY_MS, WatchOptions,
};
use dsh_experimental_forge::units::u075a::{ChangeRequestRef, ChangeRequestUpdate};
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::{self, Value},
};
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_session_session_projection::units::u038a::{ProjectionDefinition, ProjectionEvent};

use crate::units::u082a::{
    BINDING_RECORD, BindingState, CommandRules, ForgeChangeRequestsState, ForgeCommandRule,
    apply_forge_change_request_event, same_change_request_url, validate_rule,
};

/// Cordis plugin name used by loader diagnostics.
pub const NAME: &str = "forge-session";
/// Service key the TypeScript service class publishes.
pub const FORGE_SESSION_SERVICE_KEY: &str = "forgeSession";
/// Projection key the service owns.
pub const PROJECTION_KEY: &str = "forgeChangeRequests";
/// Services the row injects.
pub const INJECT: [&str; 3] = ["forge", "sessions", "sessionProjections"];
/// Default deadline of one branch discovery lookup.
pub const DEFAULT_DISCOVERY_TIMEOUT_MS: u64 = 30_000;
/// Timeout code of one discovery lookup.
pub const DISCOVERY_TIMEOUT_CODE: &str = "FORGE_DISCOVERY_TIMEOUT";

/// One change request a Session shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionChangeRequest {
    pub url: String,
    pub origin: crate::units::u082a::BindingOrigin,
    pub reference: Option<ChangeRequestRef>,
    pub update: Option<ChangeRequestUpdate>,
}

/// Listener for the complete visible list of one Session.
pub type ChangeRequestsListener = Arc<dyn Fn(&[SessionChangeRequest]) + Send + Sync>;

/// Discovery deadline of the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForgeSessionConfig {
    pub discovery_timeout_ms: Option<u64>,
}

impl ForgeSessionConfig {
    /// Parse one row's `config` object.
    ///
    /// # Errors
    /// The schemastery-shaped field type error when `discoveryTimeoutMs` is not a number.
    pub fn from_value(value: &Value) -> Result<Self> {
        Ok(Self {
            discovery_timeout_ms: match value.get("discoveryTimeoutMs") {
                None | Some(Value::Null) => None,
                Some(Value::Number(number)) => {
                    let number = number.as_f64().ok_or_else(|| {
                        anyhow!("$.discoveryTimeoutMs expected number but got {number}")
                    })?;
                    if number < 0.0 || number.fract() != 0.0 || number > u64::MAX as f64 {
                        Some(0)
                    } else {
                        Some(number as u64)
                    }
                }
                Some(other) => {
                    return Err(anyhow!(
                        "$.discoveryTimeoutMs expected number but got {}",
                        display_json(other)
                    ));
                }
            },
        })
    }

    /// Validate the deadline exactly as the service constructor does.
    ///
    /// # Errors
    /// The service's own message for a value outside `1..=MAX_TIMER_DELAY_MS`.
    pub fn validate(&self) -> Result<u64, String> {
        let value = self
            .discovery_timeout_ms
            .unwrap_or(DEFAULT_DISCOVERY_TIMEOUT_MS);
        if value == 0 || value > MAX_TIMER_DELAY_MS {
            return Err(format!(
                "forge-session: discoveryTimeoutMs must be a positive integer no greater than {MAX_TIMER_DELAY_MS}"
            ));
        }
        Ok(value)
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

/// The registered rule set: the live rules, the recognized set the projection
/// folds with, and the compiled view of the latter.
struct RuleState {
    live: BTreeMap<String, Arc<ForgeCommandRule>>,
    recognized: BTreeMap<String, Arc<ForgeCommandRule>>,
    compiled: Arc<CommandRules>,
}

struct SessionWatch {
    listeners: Vec<(u64, ChangeRequestsListener)>,
    options: WatchOptions,
    bindings: Vec<BindingState>,
    forge_watches: BTreeMap<String, dsh_experimental_forge::units::u075a::registry::WatchRegistration>,
}

/// The `forgeSession` service.
pub struct ForgeSessionService {
    forge: Arc<ForgeRegistry>,
    projections: Arc<SessionProjectionRuntime>,
    sessions: SessionStore,
    discovery_timeout: Duration,
    rules: Mutex<RuleState>,
    watches: Mutex<HashMap<String, SessionWatch>>,
    tool_results: Mutex<HashMap<String, u64>>,
    next_listener_id: AtomicU64,
}

impl ForgeSessionService {
    /// Assemble the service over the host's registries.
    pub fn new(
        forge: Arc<ForgeRegistry>,
        projections: Arc<SessionProjectionRuntime>,
        sessions: SessionStore,
        discovery_timeout: Duration,
    ) -> Self {
        let compiled = Arc::new(CommandRules::compile(Vec::new()).expect("an empty rule set compiles"));
        Self {
            forge,
            projections,
            sessions,
            discovery_timeout,
            rules: Mutex::new(RuleState {
                live: BTreeMap::new(),
                recognized: BTreeMap::new(),
                compiled,
            }),
            watches: Mutex::new(HashMap::new()),
            tool_results: Mutex::new(HashMap::new()),
            next_listener_id: AtomicU64::new(1),
        }
    }

    /// Publish the projection at the current rule set's state version.
    ///
    /// # Errors
    /// The projection registry's message for a rejected definition.
    pub fn install_projection(&self) -> Result<(), String> {
        let compiled = Arc::clone(&self.rules.lock().expect("rules poisoned").compiled);
        self.register_projection(compiled)
    }

    fn register_projection(&self, compiled: Arc<CommandRules>) -> Result<(), String> {
        self.projections.registry().release(PROJECTION_KEY);
        self.projections
            .register(definition(compiled))
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// Register the commands of one forge CLI.
    ///
    /// # Errors
    /// The row's message for a malformed rule or a live rule with the same id
    /// or executable, and the projection registry's message when the refolded
    /// projection cannot be published.
    pub fn register_commands(
        self: &Arc<Self>,
        rule: ForgeCommandRule,
    ) -> Result<CommandRegistration, String> {
        validate_rule(&rule)?;
        let rule = Arc::new(rule);
        let compiled = {
            let mut rules = self.rules.lock().expect("rules poisoned");
            for existing in rules.live.values() {
                if existing.id == rule.id || existing.executable == rule.executable {
                    return Err(format!(
                        "forge-session: command rule {:?} conflicts with the registered rule {:?}",
                        rule.id, existing.id
                    ));
                }
            }
            rules.live.insert(rule.id.clone(), Arc::clone(&rule));
            rules
                .recognized
                .retain(|id, existing| *id != rule.id && existing.executable != rule.executable);
            rules.recognized.insert(rule.id.clone(), Arc::clone(&rule));
            let compiled = Arc::new(
                CommandRules::compile(rules.recognized.values().cloned().collect())
                    .map_err(|error| error.to_string())?,
            );
            rules.compiled = Arc::clone(&compiled);
            compiled
        };
        self.register_projection(compiled)?;
        Ok(CommandRegistration {
            service: Arc::clone(self),
            rule_id: rule.id.clone(),
            done: AtomicBool::new(false),
        })
    }

    fn unregister_commands(&self, rule_id: &str) {
        let mut rules = self.rules.lock().expect("rules poisoned");
        rules.live.remove(rule_id);
        // Disposal keeps the recognized set: a disposed rule keeps classifying
        // already-logged commands, but runs no lookups.
        if let Ok(compiled) =
            CommandRules::compile(rules.recognized.values().cloned().collect())
        {
            rules.compiled = Arc::new(compiled);
        }
    }

    /// List the change requests bound to a Session and not dismissed.
    pub fn change_requests(&self, session: &LiveSession) -> Vec<SessionChangeRequest> {
        self.entries(&self.state(session).bindings)
    }

    fn entries(&self, bindings: &[BindingState]) -> Vec<SessionChangeRequest> {
        let mut entries = Vec::new();
        for binding in bindings {
            if binding.dismissed {
                continue;
            }
            let reference = self.forge.change_request_from_url(&binding.url);
            let update = reference
                .as_ref()
                .and_then(|reference| self.forge.latest(reference));
            entries.push(SessionChangeRequest {
                url: binding.url.clone(),
                origin: binding.origin,
                reference,
                update,
            });
        }
        entries
    }

    /// Bind a change request to a Session by URL, or restore a dismissed binding.
    ///
    /// # Errors
    /// The row's message when no registered provider recognizes the URL.
    pub fn track(&self, session: &LiveSession, url: &str) -> Result<(), String> {
        let reference = self.forge.change_request_from_url(url).ok_or_else(|| {
            format!("forge-session: no forge provider recognizes {url:?}")
        })?;
        let canonical = self
            .forge
            .change_request_url(&reference)
            .map_err(|error| error.to_string())?;
        let visible = self
            .state(session)
            .bindings
            .into_iter()
            .find(|binding| same_change_request_url(&binding.url, &canonical));
        if !visible.is_some_and(|binding| !binding.dismissed) {
            self.append(session, "track", &canonical);
        }
        Ok(())
    }

    /// Hide a visible binding.
    pub fn dismiss(&self, session: &LiveSession, url: &str) {
        let existing = self
            .state(session)
            .bindings
            .into_iter()
            .find(|binding| !binding.dismissed && same_change_request_url(&binding.url, url));
        if let Some(binding) = existing {
            self.append(session, "dismiss", &binding.url);
        }
    }

    /// Look up open change requests whose head is a branch the Session works on.
    pub async fn discover_branch(&self, session: &LiveSession, remote: &str, branch: &str) {
        let Some(repository) = self.forge.repository_from_remote(remote) else {
            return;
        };
        let Ok(Ok(Ok(references))) = tokio_timeout(
            self.discovery_timeout,
            self.forge.find_by_head(&repository, branch, None),
        )
        .await
        else {
            return;
        };
        for reference in references {
            if !self.is_live(session) {
                return;
            }
            let Ok(url) = self.forge.change_request_url(&reference) else {
                continue;
            };
            if self
                .state(session)
                .bindings
                .iter()
                .any(|binding| same_change_request_url(&binding.url, &url))
            {
                continue;
            }
            self.append(session, "discover", &url);
        }
    }

    fn is_live(&self, session: &LiveSession) -> bool {
        self.sessions.get(&session.id()).is_some()
    }

    fn append(&self, session: &LiveSession, action: &str, url: &str) {
        let _ = append_plugin_record(
            session,
            BINDING_RECORD,
            serde_json::json!({ "action": action, "url": url }),
        );
    }

    fn state(&self, session: &LiveSession) -> ForgeChangeRequestsState {
        self.projections
            .registry()
            .state_of(PROJECTION_KEY, session)
            .and_then(|state| serde_json::from_value(state).ok())
            .unwrap_or_default()
    }

    /// Watch a Session's visible change requests.
    pub fn watch(
        self: &Arc<Self>,
        session: &LiveSession,
        listener: ChangeRequestsListener,
        options: WatchOptions,
    ) -> SessionWatchRegistration {
        let id = session.id().0.clone();
        let listener_id = self.next_listener_id.fetch_add(1, Ordering::SeqCst);
        {
            let mut watches = self.watches.lock().expect("watches poisoned");
            let watch = watches.entry(id.clone()).or_insert_with(|| SessionWatch {
                listeners: Vec::new(),
                options,
                bindings: self.state(session).bindings,
                forge_watches: BTreeMap::new(),
            });
            if watch.listeners.is_empty() {
                watch.options = options;
            }
            watch.listeners.push((listener_id, Arc::clone(&listener)));
        }
        self.sync(session, &id);
        listener(&self.change_requests(session));
        SessionWatchRegistration {
            service: Arc::clone(self),
            session_id: id,
            listener_id,
            done: AtomicBool::new(false),
        }
    }

    fn close_listener(&self, session_id: &str, listener_id: u64) {
        let mut watches = self.watches.lock().expect("watches poisoned");
        let Some(watch) = watches.get_mut(session_id) else {
            return;
        };
        watch.listeners.retain(|(id, _)| *id != listener_id);
        if !watch.listeners.is_empty() {
            return;
        }
        for (_, registration) in std::mem::take(&mut watch.forge_watches) {
            registration.dispose();
        }
        watches.remove(session_id);
    }

    /// Subscribe exactly the visible change requests that a provider recognizes.
    fn sync(self: &Arc<Self>, session: &LiveSession, session_id: &str) {
        let wanted: Vec<(String, ChangeRequestRef)> = self
            .change_requests(session)
            .into_iter()
            .filter_map(|entry| {
                let reference = entry.reference?;
                Some((reference.key().0, reference))
            })
            .collect();
        let mut watches = self.watches.lock().expect("watches poisoned");
        let Some(watch) = watches.get_mut(session_id) else {
            return;
        };
        watch
            .forge_watches
            .retain(|key, _| wanted.iter().any(|(candidate, _)| candidate == key));
        for (key, reference) in wanted {
            if watch.forge_watches.contains_key(&key) {
                continue;
            }
            // The registry owns the callback, so it must not retain the service.
            let weak = Arc::downgrade(self);
            let session_id = session_id.to_owned();
            let callback: Arc<dyn Fn(&ChangeRequestUpdate) + Send + Sync> =
                Arc::new(move |_| {
                    if let Some(service) = weak.upgrade() {
                        service.notify_registry(&session_id);
                    }
                });
            let registration = self.forge.watch(&reference, callback, watch.options);
            watch.forge_watches.insert(key, registration);
        }
    }

    fn notify_registry(&self, session_id: &str) {
        let listeners: Vec<ChangeRequestsListener> = {
            let watches = self.watches.lock().expect("watches poisoned");
            let Some(watch) = watches.get(session_id) else {
                return;
            };
            watch
                .listeners
                .iter()
                .map(|(_, listener)| Arc::clone(listener))
                .collect()
        };
        if listeners.is_empty() {
            return;
        }
        let changes = self
            .sessions
            .get(&SessionId::from(session_id))
            .map(|session| self.change_requests(&session))
            .unwrap_or_default();
        for listener in listeners {
            listener(&changes);
        }
    }

    /// React to one committed Session event.
    pub fn react(self: &Arc<Self>, session: &LiveSession, event: &EventEnvelope) {
        let session_id = session.id().0.clone();
        match event.kind.as_str() {
            "turn/end" => self.turn_ended(session, &session_id),
            "tool/result" | "tool/ptc-dispatch" => {
                self.tool_results
                    .lock()
                    .expect("tool results poisoned")
                    .insert(session_id.clone(), self.sequence_time(event));
                self.react_to_bindings(session, &session_id);
                self.discover_pushes(session, event);
            }
            BINDING_RECORD => self.react_to_bindings(session, &session_id),
            _ => {}
        }
    }

    fn sequence_time(&self, _event: &EventEnvelope) -> u64 {
        (self.forge.now() / 1_000) * 1_000
    }

    fn react_to_bindings(self: &Arc<Self>, session: &LiveSession, session_id: &str) {
        let bindings = self.state(session).bindings;
        let changed = {
            let mut watches = self.watches.lock().expect("watches poisoned");
            let Some(watch) = watches.get_mut(session_id) else {
                return;
            };
            if watch.bindings == bindings {
                false
            } else {
                watch.bindings = bindings;
                true
            }
        };
        if changed {
            self.sync(session, session_id);
            self.notify_registry(session_id);
        }
    }

    fn turn_ended(&self, session: &LiveSession, session_id: &str) {
        let tool_result = self
            .tool_results
            .lock()
            .expect("tool results poisoned")
            .remove(session_id);
        let Some(tool_result) = tool_result else {
            return;
        };
        let max_age = self.forge.now().saturating_sub(tool_result);
        for entry in self.change_requests(session) {
            if let Some(reference) = entry.reference {
                self.forge
                    .refresh(&reference, WatchOptions::newer_than(max_age));
            }
        }
    }

    fn discover_pushes(self: &Arc<Self>, session: &LiveSession, event: &EventEnvelope) {
        let state = self.state(session);
        for push in state
            .pushes
            .iter()
            .filter(|push| push.seq == event.seq.get())
        {
            for entry in self.entries(&state.bindings) {
                if let Some(reference) = entry.reference {
                    self.forge.expect_change(&reference);
                }
            }
            let repository = self.forge.repository_from_remote(&push.remote);
            if repository.is_some() {
                let remote = push.remote.clone();
                let branch = push.branch.clone();
                let session = session.clone();
                let weak = Arc::downgrade(self);
                dsh_prelude::tokio::spawn(async move {
                    if let Some(service) = weak.upgrade() {
                        service.discover_branch(&session, &remote, &branch).await;
                    }
                });
            }
        }
    }
}

/// Registration of one command rule; disposing it ends the live registration.
pub struct CommandRegistration {
    service: Arc<ForgeSessionService>,
    rule_id: String,
    done: AtomicBool,
}

impl std::fmt::Debug for CommandRegistration {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        output
            .debug_struct("CommandRegistration")
            .field("rule_id", &self.rule_id)
            .finish_non_exhaustive()
    }
}

impl CommandRegistration {
    /// End this registration.
    pub fn dispose(&self) {
        if self.done.swap(true, Ordering::SeqCst) {
            return;
        }
        self.service.unregister_commands(&self.rule_id);
    }
}

/// Registration of one Session watcher.
pub struct SessionWatchRegistration {
    service: Arc<ForgeSessionService>,
    session_id: String,
    listener_id: u64,
    done: AtomicBool,
}

impl SessionWatchRegistration {
    /// Stop this watcher.
    pub fn dispose(&self) {
        if self.done.swap(true, Ordering::SeqCst) {
            return;
        }
        self.service
            .close_listener(&self.session_id, self.listener_id);
    }
}

/// Projection definition of `forgeChangeRequests`.
fn definition(compiled: Arc<CommandRules>) -> ProjectionDefinition {
    let version = compiled.state_version();
    ProjectionDefinition {
        decode: None,
        fold: None,
        key: PROJECTION_KEY.into(),
        init: Box::new(|_header, _inherited| {
            serde_json::to_value(ForgeChangeRequestsState::default())
                .unwrap_or(Value::Null)
        }),
        apply: Box::new(move |state, event: &ProjectionEvent| {
            let state: ForgeChangeRequestsState =
                serde_json::from_value(state.clone()).unwrap_or_default();
            let event = serde_json::json!({
                "type": event.kind,
                "seq": event.seq,
                "time": event.time,
                "data": event.data,
            });
            serde_json::to_value(apply_forge_change_request_event(state, &event, &compiled))
                .unwrap_or(Value::Null)
        }),
        wire: None,
        state_version: u64::from(version),
    }
}

async fn tokio_timeout<T>(
    duration: Duration,
    future: impl std::future::Future<Output = T>,
) -> Result<T, ()> {
    dsh_prelude::tokio::time::timeout(duration, future)
        .await
        .map_err(|_| ())
}

/// The `forgeSession` plugin.
pub struct ForgeSessionPlugin {
    discovery_timeout: Duration,
}

impl ForgeSessionPlugin {
    /// Parse and validate one row's config.
    ///
    /// # Errors
    /// The service constructor's message for an out-of-range deadline.
    pub fn from_value(value: &Value) -> Result<Self> {
        let config = ForgeSessionConfig::from_value(value)?;
        let timeout = config.validate().map_err(|error| anyhow!(error))?;
        Ok(Self {
            discovery_timeout: Duration::from_millis(timeout),
        })
    }
}

#[async_trait]
impl Plugin for ForgeSessionPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let forge = ctx
            .get::<ForgeRegistry>(FORGE_SERVICE_KEY)
            .ok_or_else(|| anyhow!("{NAME} requires injected service forge"))?;
        let projections = ctx
            .get::<SessionProjectionRuntime>("sessionProjections")
            .ok_or_else(|| anyhow!("{NAME} requires injected service sessionProjections"))?;
        let sessions = ctx
            .get::<SessionStore>("sessions")
            .ok_or_else(|| anyhow!("{NAME} requires injected service sessions"))?
            .as_ref()
            .clone();

        let service = Arc::new(ForgeSessionService::new(
            forge,
            projections.clone(),
            sessions,
            self.discovery_timeout,
        ));
        service
            .install_projection()
            .map_err(|error| anyhow!("{NAME}: {error}"))?;
        ctx.provide(FORGE_SESSION_SERVICE_KEY, Arc::clone(&service))?;

        // Events react against the projection, so the listeners start once its
        // reader is ready.
        if let Some(plane) = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
            let events: Arc<Event<SessionEventPublication>> =
                plane.event::<SessionEventPublication>("session/event");
            let reactor = Arc::clone(&service);
            events.on(ctx, false, move |publication: &SessionEventPublication| {
                reactor.react(&publication.session, &publication.event);
                Ok::<(), EventError>(())
            })?;
        }
        let registry = Arc::clone(&service);
        ctx.effect(move || async move {
            for (_, watch) in registry.watches.lock().expect("watches poisoned").drain() {
                for (_, registration) in watch.forge_watches {
                    registration.dispose();
                }
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core_session::{
        SESSION_FORMAT_VERSION, SessionHeader, SessionId,
    };
    use dsh_experimental_forge::units::u075a::registry::KnownState;
    use dsh_experimental_forge::units::u075a::*;
    use dsh_prelude::serde_json::json;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        dsh_prelude::tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    fn header(id: &str) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(id),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        }
    }

    #[test]
    fn config_defaults_and_bounds() {
        assert_eq!(
            ForgeSessionConfig::from_value(&json!({}))
                .expect("defaults")
                .validate()
                .expect("valid"),
            30_000
        );
        assert_eq!(
            ForgeSessionConfig::from_value(&json!({"discoveryTimeoutMs": 0}))
                .expect("parsed")
                .validate()
                .expect_err("zero"),
            "forge-session: discoveryTimeoutMs must be a positive integer no greater than 2147483647"
        );
        assert_eq!(
            ForgeSessionConfig::from_value(&json!({"discoveryTimeoutMs": 2_147_483_648_u64}))
                .expect("parsed")
                .validate()
                .expect_err("too large"),
            "forge-session: discoveryTimeoutMs must be a positive integer no greater than 2147483647"
        );
    }

    #[test]
    fn a_rule_registration_conflict_names_both_rules() {
        let service = block_on(async { service().await });
        service
            .register_commands(rule("gh", "gh"))
            .expect("first registration");
        assert_eq!(
            service
                .register_commands(rule("other", "gh"))
                .expect_err("conflict"),
            "forge-session: command rule \"other\" conflicts with the registered rule \"gh\""
        );
        assert_eq!(
            service
                .register_commands(rule("gh", "other"))
                .expect_err("conflict"),
            "forge-session: command rule \"gh\" conflicts with the registered rule \"gh\""
        );
    }

    #[test]
    fn a_registration_ends_with_its_disposer() {
        let service = block_on(async { service().await });
        let registration = service
            .register_commands(rule("gh", "gh"))
            .expect("registration");
        registration.dispose();
        // Disposal frees the live registration, so the same rule can register again.
        let again = service
            .register_commands(rule("gh", "gh"))
            .expect("a disposed registration frees its id");
        again.dispose();
    }

    fn rule(id: &str, executable: &str) -> ForgeCommandRule {
        ForgeCommandRule {
            id: id.into(),
            version: 1,
            executable: executable.into(),
            creates: vec![vec!["pr".into(), "create".into()]],
            references: crate::units::u082a::ForgeCommandGroup {
                subcommands: vec![vec!["pr".into(), "view".into()]],
                value_options: ["--repo".to_owned()].into_iter().collect(),
                flag_options: std::collections::HashSet::new(),
            },
            api_requests: crate::units::u082a::ForgeCommandGroup {
                subcommands: Vec::new(),
                value_options: std::collections::HashSet::new(),
                flag_options: std::collections::HashSet::new(),
            },
            change_request_path: r"\/pull\/\d+".into(),
            url_members: vec!["url".into()],
            select: Box::new(|_| None),
        }
    }

    /// A provider of the `fake` family that answers one pull request.
    struct FakeProvider;

    #[async_trait]
    impl ForgeProvider for FakeProvider {
        fn forge(&self) -> &str {
            "fake"
        }
        fn hosts(&self) -> &[String] {
            static HOSTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
            HOSTS.get_or_init(|| vec!["fake.test".into()])
        }
        fn label(&self) -> &str {
            "Fake"
        }
        fn change_request_noun(&self) -> ChangeRequestNoun {
            ChangeRequestNoun::PullRequest
        }
        fn capabilities(&self) -> &ForgeProviderCapabilities {
            static CAPABILITIES: std::sync::OnceLock<ForgeProviderCapabilities> =
                std::sync::OnceLock::new();
            CAPABILITIES.get_or_init(ForgeProviderCapabilities::default)
        }
        fn repository_from_remote(&self, url: &str) -> Option<ForgeRepository> {
            let (host, name) = url.strip_prefix("fake://")?.split_once('/')?;
            Some(ForgeRepository::new("fake", host, "Octo", name))
        }
        fn change_request_from_url(&self, url: &str) -> Option<ChangeRequestRef> {
            let rest = url.strip_prefix("https://fake.test/Octo/Demo/change/")?;
            Some(ChangeRequestRef {
                repository: ForgeRepository::new("fake", "fake.test", "Octo", "Demo"),
                number: rest.parse().ok()?,
            })
        }
        fn change_request_url(&self, reference: &ChangeRequestRef) -> String {
            format!(
                "https://fake.test/{}/{}/change/{}",
                reference.repository.owner, reference.repository.name, reference.number
            )
        }
        fn file_url(&self, _reference: &ChangeRequestRef, _commit: &str, _path: &str) -> String {
            String::new()
        }
        async fn fetch(
            &self,
            _references: &[ChangeRequestRef],
            _cancellation: Cancellation,
        ) -> HashMap<ChangeRequestKey, ForgeRead<ChangeRequestSnapshot>> {
            HashMap::new()
        }
        async fn find_by_head(
            &self,
            _repository: &ForgeRepository,
            _branch: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<Vec<ChangeRequestRef>> {
            Ok(Vec::new())
        }
        async fn readiness(&self, _host: &str, _cancellation: Cancellation) -> ForgeReadiness {
            ForgeReadiness {
                state: ReadinessState::Ready,
                message: None,
                sign_in: None,
            }
        }
        async fn mark_ready(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn merge(
            &self,
            _reference: &ChangeRequestRef,
            _request: MergeRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn diff(
            &self,
            _reference: &ChangeRequestRef,
            _head_sha: &str,
            _cancellation: Cancellation,
            _base: Option<&str>,
        ) -> ForgeRead<String> {
            Ok(String::new())
        }
        async fn file_text(
            &self,
            _reference: &ChangeRequestRef,
            _commit: &str,
            _path: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<String> {
            Ok(String::new())
        }
        async fn fetch_checks(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> ForgeRead<ChangeRequestSnapshot> {
            unimplemented!("no test reads checks")
        }
        async fn commits(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeCommitList> {
            Ok(ForgeCommitList {
                head_sha: String::new(),
                commits: Vec::new(),
                truncated: false,
            })
        }
        async fn compare(
            &self,
            _reference: &ChangeRequestRef,
            _base: &str,
            _head: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<String> {
            Ok(String::new())
        }
        async fn merge_base(
            &self,
            _reference: &ChangeRequestRef,
            _base: &str,
            _head: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<String> {
            Ok(String::new())
        }
        async fn viewed_files(
            &self,
            _reference: &ChangeRequestRef,
            _head_sha: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeViewedFiles> {
            unimplemented!("no test reads viewed marks")
        }
        async fn set_viewed(
            &self,
            _reference: &ChangeRequestRef,
            _request: ForgeViewedRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn rerun_checks(
            &self,
            _reference: &ChangeRequestRef,
            _request: ForgeRerunRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn request_reviews(
            &self,
            _reference: &ChangeRequestRef,
            _request: ForgeReviewersRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn reviewer_candidates(
            &self,
            _reference: &ChangeRequestRef,
            _query: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<Vec<ForgeReviewerCandidate>> {
            Ok(Vec::new())
        }
        async fn update_branch(
            &self,
            _reference: &ChangeRequestRef,
            _request: BranchUpdateRequest,
            _cancellation: Cancellation,
        ) -> Option<ForgeActionFailure> {
            None
        }
        async fn list_for_viewer(
            &self,
            _query: &ForgeViewerQuery,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeViewerList> {
            unimplemented!("no test lists viewer rows")
        }
        async fn count_for_viewer(
            &self,
            _host: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<HashMap<ForgeViewerFilter, u64>> {
            unimplemented!("no test counts viewer rows")
        }
        async fn read_description(
            &self,
            _reference: &ChangeRequestRef,
            _cancellation: Cancellation,
        ) -> ForgeRead<ChangeRequestDescription> {
            unimplemented!("no test reads descriptions")
        }
        async fn submit_review(
            &self,
            _reference: &ChangeRequestRef,
            _request: ForgeReviewRequest,
            _cancellation: Cancellation,
        ) -> ForgeReviewResult {
            unimplemented!("no test submits reviews")
        }
        async fn read_review(
            &self,
            _reference: &ChangeRequestRef,
            _head_sha: &str,
            _cancellation: Cancellation,
        ) -> ForgeRead<ForgeReviewData> {
            unimplemented!("no test reads reviews")
        }
        async fn write_review(
            &self,
            _reference: &ChangeRequestRef,
            _write: ForgeReviewWrite,
            _cancellation: Cancellation,
        ) -> ForgeReviewWriteResult {
            unimplemented!("no test writes reviews")
        }
    }

    async fn service() -> Arc<ForgeSessionService> {
        let forge = ForgeRegistry::new(PollIntervals::default(), Duration::from_millis(250));
        forge
            .register(Arc::new(FakeProvider))
            .expect("provider registers");
        let projections = SessionProjectionRuntime::new();
        let sessions = SessionStore::new();
        Arc::new(ForgeSessionService::new(
            forge,
            projections,
            sessions,
            Duration::from_millis(250),
        ))
    }

    #[test]
    fn the_projection_is_published_and_folds_a_binding_record() {
        block_on(async {
            let service = service().await;
            service.install_projection().expect("projection");
            let sessions = SessionStore::new();
            let session = sessions
                .create(header("s1"), Vec::new())
                .expect("session");
            service.track(&session, "https://fake.test/Octo/Demo/change/1").expect("track");
            let visible = service.change_requests(&session);
            assert_eq!(visible.len(), 1);
            assert_eq!(visible[0].url, "https://fake.test/Octo/Demo/change/1");
            assert_eq!(visible[0].origin.as_str(), "tracked");
            assert_eq!(
                visible[0].reference.as_ref().map(|reference| reference.number),
                Some(1)
            );
            service.dismiss(&session, "https://fake.test/Octo/Demo/change/1");
            assert!(service.change_requests(&session).is_empty());
        });
    }

    #[test]
    fn a_watcher_receives_the_visible_list() {
        block_on(async {
            let service = service().await;
            service.install_projection().expect("projection");
            let sessions = SessionStore::new();
            let session = sessions
                .create(header("s2"), Vec::new())
                .expect("session");
            service.track(&session, "https://fake.test/Octo/Demo/change/2").expect("track");
            let seen = Arc::new(Mutex::new(Vec::new()));
            let sink = Arc::clone(&seen);
            let registration = service.watch(
                &session,
                Arc::new(move |entries| sink.lock().expect("seen").push(entries.len())),
                WatchOptions::default(),
            );
            assert_eq!(*seen.lock().expect("seen"), vec![1]);
            registration.dispose();
        });
    }

    #[test]
    fn an_unknown_url_names_the_provider_gap() {
        block_on(async {
            let service = service().await;
            let sessions = SessionStore::new();
            let session = sessions
                .create(header("s3"), Vec::new())
                .expect("session");
            assert_eq!(
                service
                    .track(&session, "https://unknown.test/o/r/pull/1")
                    .expect_err("unknown provider"),
                "forge-session: no forge provider recognizes \"https://unknown.test/o/r/pull/1\""
            );
        });
    }

    #[test]
    fn a_brief_watch_starts_from_the_known_state() {
        let known = KnownState {
            fetched_at: 1_000,
            state: ChangeRequestState::Open,
            mergeability: Mergeability::Mergeable,
            checks_rollup: ChecksRollup::Pending,
        };
        assert!(known.poll_state().checks_rollup == ChecksRollup::Pending);
    }
}
