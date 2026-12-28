//! The `file-reference-local` plugin: local `@` file-reference discovery.
//!
//! Port of `packages/context/file-reference-local/src/index.ts`. `apply`
//! registers one `fileReferences` service and one `context:file-reference`
//! prompt section whose text depends on the assembling Agent's own tool set:
//! an Agent that cannot call `read` gets no guidance. Discovery caches one
//! workspace index per directory and invalidates it after a tool result, as
//! the oracle's per-Agent cache does.
//!
//! The shared `dsh-context-file-reference` service contract carries only the
//! Agent's working directory into `list`, so directory validation and recovery
//! stay with the working-directory owner and the index is keyed by that
//! directory rather than by Agent identity.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dsh_context_file_reference::units::u039a::{
    AbortSignal, FILE_REFERENCE_PROMPT, FileReferenceAgent, FileReferenceCandidate,
    FileReferenceError, FileReferenceKind, FileReferenceService, provide,
};
use dsh_cordis::{Context, Plugin};
use dsh_core_agent::{Agent, AgentLifecycleEdge, LiveAgentRegistry};
use dsh_core_system_prompt::units::u042a::{ContributionText, PromptSection, SystemPrompt};
use dsh_core_tools::units::u022a::ToolRegistry;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;
use dsh_session_working_directory::units::u030c::{
    LiveWorkingDirectoryAgent, WorkingDirectoryService,
};

use crate::units::u030a::{FileSearchConfig, LocalFileReferenceConfig, WorkspaceFileSearch};

/// Cordis plugin identity.
pub const NAME: &str = "file-reference-local";

/// Services this row consumes.
pub const INJECT: [&str; 2] = ["agents", "workingDirectory"];

/// Registered section name.
pub const SECTION_NAME: &str = "context:file-reference";

/// Owner-table key for the centrally allocated section placement.
pub const ORDER_KEY: &str = "FILE_REFERENCE";

/// Literal retirement notice admitted when no visible registration remains.
pub const RETIREMENT: &str = "The instructions for context:file-reference no longer apply.";

/// Parse one composed row's config exactly as the oracle's schema does: every
/// field is optional and falls back to its documented default, and the resolved
/// values are validated as the service constructor validates them.
///
/// # Errors
/// Fails on a non-object config, a non-number or non-integer limit, a non-array
/// `excludedDirectories` or non-string entry, a non-positive limit, or an
/// exclusion that is not a bare directory basename.
pub fn parse_config(config: Value) -> Result<FileSearchConfig> {
    let config = if config.is_null() {
        Value::Object(Default::default())
    } else {
        config
    };
    let object = config
        .as_object()
        .ok_or_else(|| anyhow!("expected object but got {}", js_display(&config)))?;
    let limit = |key: &str| -> Result<Option<usize>> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(number)) => {
                let value = number.as_f64().expect("finite JSON number");
                if value.fract() != 0.0 || value < 1.0 {
                    return Err(anyhow!(
                        "file-reference-local: {key} must be a positive safe integer"
                    ));
                }
                Ok(Some(value as usize))
            }
            Some(value) => Err(anyhow!(
                "$.{key} expected number but got {}",
                js_display(value)
            )),
        }
    };
    let excluded_directories = match object.get("excludedDirectories") {
        None | Some(Value::Null) => None,
        Some(Value::Array(values)) => {
            let mut names = Vec::with_capacity(values.len());
            for value in values {
                match value.as_str() {
                    Some(name) => names.push(name.to_owned()),
                    None => {
                        return Err(anyhow!(
                            "$.excludedDirectories expected string but got {}",
                            js_display(value)
                        ));
                    }
                }
            }
            Some(names)
        }
        Some(value) => {
            return Err(anyhow!(
                "$.excludedDirectories expected array but got {}",
                js_display(value)
            ));
        }
    };
    LocalFileReferenceConfig {
        max_results: limit("maxResults")?,
        max_entries: limit("maxEntries")?,
        excluded_directories,
    }
    .resolve()
    .map_err(|error| anyhow!("{error}"))
}

fn js_display(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        Value::Array(_) => "[array]".to_owned(),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// The row's plugin: one discovery service per composed row.
pub struct FileReferenceLocalPlugin {
    config: FileSearchConfig,
}

impl FileReferenceLocalPlugin {
    /// Build from already resolved configuration.
    pub fn new(config: FileSearchConfig) -> Self {
        Self { config }
    }

    /// Build from one composed row's config value.
    ///
    /// # Errors
    /// See [`parse_config`].
    pub fn parse(config: Value) -> Result<Self> {
        Ok(Self::new(parse_config(config)?))
    }
}

#[async_trait]
impl Plugin for FileReferenceLocalPlugin {
    fn name(&self) -> &'static str {
        NAME
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let prompt = ctx
            .get::<SystemPrompt>("systemPrompt")
            .ok_or_else(|| anyhow!("{NAME}: missing required service systemPrompt"))?;
        let agents = ctx
            .get::<LiveAgentRegistry>("agents")
            .ok_or_else(|| anyhow!("{NAME}: missing required service agents"))?;
        let working_directory = ctx
            .get::<WorkingDirectoryService>("workingDirectory")
            .ok_or_else(|| anyhow!("{NAME}: missing required service workingDirectory"))?;
        let tools = ctx.get::<ToolRegistry>("tools");
        let order = prompt
            .get_section_order(ORDER_KEY)
            .ok_or_else(|| anyhow!("unknown prompt section order key \"{ORDER_KEY}\""))?;

        // One section, addressed by the assembling scope: an Agent whose tool
        // set has no `read` sees no guidance, which is the oracle's per-Agent
        // text provider without a registration per Agent.
        let section_tools = tools.clone();
        prompt
            .section(
                ctx,
                None,
                PromptSection {
                    name: SECTION_NAME.to_owned(),
                    order,
                    text: ContributionText::Dynamic(Arc::new(move |assembly| {
                        let Some(scope) = assembly.scope else {
                            return Ok(String::new());
                        };
                        Ok(match &section_tools {
                            Some(tools) if tools.get("read", Some(scope)).is_some() => {
                                FILE_REFERENCE_PROMPT.to_owned()
                            }
                            _ => String::new(),
                        })
                    })),
                    interpolate: None,
                    complete: None,
                    replacement: None,
                    retirement: Some(RETIREMENT.to_owned()),
                },
            )
            .map_err(|error| anyhow!("{error}"))?;

        let state = Arc::new(SharedState {
            config: self.config.clone(),
            working_directory: Arc::clone(&working_directory),
            searches: Arc::new(Mutex::new(HashMap::new())),
            watched: Arc::new(Mutex::new(HashMap::new())),
        });
        provide(ctx, Arc::new(LocalDiscovery::new(Arc::clone(&state))))?;

        for agent in agents.list() {
            state.watch(&agent);
        }
        let observer_state = Arc::clone(&state);
        agents.observe_lifecycle(move |agent, edge| match edge {
            AgentLifecycleEdge::Created => observer_state.watch(agent),
            AgentLifecycleEdge::Disposed => {
                observer_state.forget(agent);
                observer_state
                    .searches
                    .lock()
                    .expect("searches poisoned")
                    .remove(&directory_of(&observer_state.working_directory, agent));
            }
        });

        let effect_state = Arc::clone(&state);
        ctx.effect(move || async move {
            effect_state.dispose_all();
        })?;
        Ok(())
    }
}

/// Per-row state shared by the service, the lifecycle observer, and disposal.
struct SharedState {
    config: FileSearchConfig,
    working_directory: Arc<WorkingDirectoryService>,
    searches: Arc<Mutex<HashMap<String, Arc<WorkspaceFileSearch>>>>,
    /// Session id and its observer id, for one entry per watched Agent.
    watched: Arc<Mutex<HashMap<String, u64>>>,
}

impl SharedState {
    /// Invalidate one directory's index after a tool result, as the oracle's
    /// `session/event` listener does for `tool/result`.
    fn watch(&self, agent: &Arc<Agent>) {
        let session = agent.session();
        let session_id = session.id().to_string();
        if self
            .watched
            .lock()
            .expect("watched poisoned")
            .contains_key(&session_id)
        {
            return;
        }
        let searches = Arc::clone(&self.searches);
        let directory = directory_of(&self.working_directory, agent);
        let observer = session.observe(Arc::new(move |event| {
            if event.kind == "tool/result" {
                let removed = searches
                    .lock()
                    .expect("searches poisoned")
                    .remove(&directory);
                if let Some(search) = removed {
                    search.dispose();
                }
            }
        }));
        self.watched
            .lock()
            .expect("watched poisoned")
            .insert(session_id, observer);
    }

    fn forget(&self, agent: &Arc<Agent>) {
        let session_id = agent.session().id().to_string();
        let observer = self
            .watched
            .lock()
            .expect("watched poisoned")
            .remove(&session_id);
        if let Some(observer) = observer {
            agent.session().unobserve(observer);
        }
    }

    fn dispose_all(&self) {
        self.watched.lock().expect("watched poisoned").clear();
        for (_, search) in self.searches.lock().expect("searches poisoned").drain() {
            search.dispose();
        }
    }

    /// The cached index for one directory, created on first use.
    fn search_for(&self, directory: &str) -> Result<Arc<WorkspaceFileSearch>, FileReferenceError> {
        let mut searches = self.searches.lock().expect("searches poisoned");
        if let Some(search) = searches.get(directory) {
            return Ok(Arc::clone(search));
        }
        let search = Arc::new(
            WorkspaceFileSearch::new(PathBuf::from(directory), self.config.clone())
                .map_err(|error| FileReferenceError::Backend(error.to_string()))?,
        );
        searches.insert(directory.to_owned(), Arc::clone(&search));
        Ok(search)
    }
}

fn directory_of(service: &Arc<WorkingDirectoryService>, agent: &Arc<Agent>) -> String {
    let session = LiveWorkingDirectoryAgent::new(Arc::clone(agent))
        .into_facade()
        .session();
    service.get(&session)
}

/// The registered `fileReferences` provider.
struct LocalDiscovery {
    state: Arc<SharedState>,
}

impl LocalDiscovery {
    fn new(state: Arc<SharedState>) -> Self {
        Self { state }
    }
}

#[async_trait]
impl FileReferenceService for LocalDiscovery {
    async fn list(
        &self,
        agent: &dyn FileReferenceAgent,
        query: &str,
        signal: &AbortSignal,
    ) -> std::result::Result<Vec<FileReferenceCandidate>, FileReferenceError> {
        if signal.aborted() {
            return Err(FileReferenceError::Aborted);
        }
        let directory = agent.working_directory().to_string_lossy().into_owned();
        let search = self.state.search_for(&directory)?;
        let candidates = search
            .list(query)
            .map_err(|error| FileReferenceError::Backend(error.to_string()))?;
        if signal.aborted() {
            return Err(FileReferenceError::Aborted);
        }
        Ok(candidates
            .into_iter()
            .map(|candidate| FileReferenceCandidate {
                path: candidate.path,
                kind: match candidate.kind {
                    crate::units::u030a::CandidateKind::File => FileReferenceKind::File,
                    crate::units::u030a::CandidateKind::Directory => FileReferenceKind::Directory,
                },
            })
            .collect())
    }
}

/// Adapt one live Agent to the discovery contract the service consumes.
pub struct LiveReferenceAgent {
    working_directory: String,
}

impl LiveReferenceAgent {
    /// Adapt one exact live Agent through the working-directory owner.
    pub fn new(service: &Arc<WorkingDirectoryService>, agent: &Arc<Agent>) -> Self {
        Self {
            working_directory: directory_of(service, agent),
        }
    }
}

impl FileReferenceAgent for LiveReferenceAgent {
    fn working_directory(&self) -> PathBuf {
        PathBuf::from(&self.working_directory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::Path;

    use dsh_core_system_prompt::units::u042a::SystemPrompt;
    use dsh_core_tools::units::u022b::{DefineToolOptions, ToolDefinition, define_tool};
    use dsh_prelude::serde_json::json;

    struct PromptProvider(Arc<SystemPrompt>);

    #[async_trait]
    impl Plugin for PromptProvider {
        fn name(&self) -> &'static str {
            "systemPrompt"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("systemPrompt", Arc::clone(&self.0))?;
            Ok(())
        }
    }

    struct AgentsProvider(LiveAgentRegistry);

    #[async_trait]
    impl Plugin for AgentsProvider {
        fn name(&self) -> &'static str {
            "agents"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("agents", Arc::new(self.0.clone()))?;
            Ok(())
        }
    }

    struct DirectoryProvider(Arc<WorkingDirectoryService>);

    #[async_trait]
    impl Plugin for DirectoryProvider {
        fn name(&self) -> &'static str {
            "workingDirectory"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("workingDirectory", Arc::clone(&self.0))?;
            Ok(())
        }
    }

    struct ToolsProvider(Arc<ToolRegistry>);

    #[async_trait]
    impl Plugin for ToolsProvider {
        fn name(&self) -> &'static str {
            "tools"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("tools", Arc::clone(&self.0))?;
            Ok(())
        }
    }

    fn read_tool() -> ToolDefinition {
        define_tool(DefineToolOptions {
            name: "read".into(),
            description: "read".into(),
            parameters: json!({}),
            output_schema: json!({"type": "object", "additionalProperties": true}),
            render: Arc::new(|_, _| Ok(vec![])),
            presentation_meta: None,
            defer_loading: None,
            timeout_ms: None,
            is_concurrency_safe: None,
            execute: Arc::new(|args, _| Box::pin(async move { Ok(args) })),
            project_content: None,
            finalize_content: None,
            present_call: None,
            present_result: None,
        })
        .unwrap()
    }

    struct Directory(PathBuf);

    impl Directory {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "dsh-file-reference-{label}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The discovery contract's only input: the directory discovery is bounded by.
    struct Agent(PathBuf);

    impl FileReferenceAgent for Agent {
        fn working_directory(&self) -> PathBuf {
            self.0.clone()
        }
    }

    async fn mounted(registry: Arc<ToolRegistry>) -> (dsh_cordis::Runtime, Arc<SystemPrompt>) {
        let prompt = Arc::new(SystemPrompt::new());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime
            .mount(&PromptProvider(Arc::clone(&prompt)))
            .await
            .unwrap();
        runtime.mount(&ToolsProvider(registry)).await.unwrap();
        runtime
            .mount(&AgentsProvider(LiveAgentRegistry::new()))
            .await
            .unwrap();
        let working_directory = WorkingDirectoryService::new(
            Arc::new(dsh_session_working_directory::units::u030c::HostFsFacade),
            Default::default(),
            || std::env::temp_dir().to_string_lossy().into_owned(),
            None,
        )
        .unwrap();
        runtime
            .mount(&DirectoryProvider(working_directory))
            .await
            .unwrap();
        runtime
            .mount(&FileReferenceLocalPlugin::parse(json!({})).unwrap())
            .await
            .unwrap();
        (runtime, prompt)
    }

    #[test]
    fn config_defaults_and_validation_match_the_schema() {
        let config = parse_config(json!({})).unwrap();
        assert_eq!(config.max_results, 20);
        assert_eq!(config.max_entries, 50_000);
        assert!(
            config
                .excluded_directories
                .contains(&"node_modules".to_string())
        );
        assert_eq!(
            parse_config(
                json!({"maxResults": 5, "maxEntries": 10, "excludedDirectories": [".git"]})
            )
            .unwrap(),
            FileSearchConfig {
                max_results: 5,
                max_entries: 10,
                excluded_directories: vec![".git".into()],
            }
        );
        assert_eq!(
            parse_config(json!({"maxResults": 0}))
                .err()
                .unwrap()
                .to_string(),
            "file-reference-local: maxResults must be a positive safe integer"
        );
        assert_eq!(
            parse_config(json!({"maxEntries": 1.5}))
                .err()
                .unwrap()
                .to_string(),
            "file-reference-local: maxEntries must be a positive safe integer"
        );
        assert_eq!(
            parse_config(json!({"excludedDirectories": ["a/b"]}))
                .err()
                .unwrap()
                .to_string(),
            "file-reference-local: excludedDirectories entries must be non-empty directory basenames"
        );
        assert_eq!(
            parse_config(json!({"maxResults": "5"}))
                .err()
                .unwrap()
                .to_string(),
            "$.maxResults expected number but got 5"
        );
    }

    #[tokio::test]
    async fn the_section_text_follows_the_assembling_scopes_read_tool() {
        let registry = Arc::new(ToolRegistry::new());
        // A registration unregisters the tool when dropped, so keep it live.
        let read_registration = registry.register(Arc::new(read_tool())).unwrap();
        let (runtime, prompt) = mounted(Arc::clone(&registry)).await;
        let scope = dsh_core_scope::units::u041a::ScopeKey::from_routing_id(11);
        assert!(registry.get("read", Some(scope)).is_some(), "read tool is visible");
        let assembly = prompt.assemble(Some(scope)).unwrap();
        let section = assembly
            .sections
            .iter()
            .find(|section| section.name == SECTION_NAME)
            .expect("section registered");
        assert_eq!(section.text, FILE_REFERENCE_PROMPT);
        // An unscoped assembly has no Agent and therefore no guidance.
        let unscoped = prompt.assemble(None).unwrap();
        let section = unscoped
            .sections
            .iter()
            .find(|section| section.name == SECTION_NAME)
            .expect("section registered");
        assert_eq!(section.text, "");
        runtime.shutdown().await;
        assert!(
            prompt
                .assemble(None)
                .unwrap()
                .sections
                .iter()
                .all(|section| section.name != SECTION_NAME)
        );
        drop(read_registration);
    }

    #[tokio::test]
    async fn a_scope_without_the_read_tool_sees_no_guidance() {
        let (runtime, prompt) = mounted(Arc::new(ToolRegistry::new())).await;
        let scope = dsh_core_scope::units::u041a::ScopeKey::from_routing_id(12);
        let assembly = prompt.assemble(Some(scope)).unwrap();
        let section = assembly
            .sections
            .iter()
            .find(|section| section.name == SECTION_NAME)
            .expect("section registered");
        assert_eq!(section.text, "");
        runtime.shutdown().await;
    }

    #[tokio::test]
    async fn the_registered_service_lists_workspace_candidates() {
        let dir = Directory::new("list");
        std::fs::write(dir.0.join("alpha.txt"), "x").unwrap();
        std::fs::create_dir(dir.0.join("beta")).unwrap();
        let discovery = mounted_discovery(&dir.0);
        let candidates = discovery
            .list(&Agent(dir.0.clone()), "a", &AbortSignal::default())
            .await
            .unwrap();
        assert!(
            candidates
                .iter()
                .any(|candidate| candidate.path.contains("alpha.txt")),
            "{candidates:?}"
        );
        // The index is retained per directory, so a second query reuses it.
        let again = discovery
            .list(&Agent(dir.0.clone()), "a", &AbortSignal::default())
            .await
            .unwrap();
        assert_eq!(again.len(), candidates.len());
    }

    #[tokio::test]
    async fn a_cancelled_query_reports_aborted() {
        let dir = Directory::new("aborted");
        let discovery = mounted_discovery(&dir.0);
        let signal = AbortSignal::default();
        signal.abort();
        let error = discovery
            .list(&Agent(dir.0.clone()), "a", &signal)
            .await
            .err()
            .expect("aborted");
        assert!(matches!(error, FileReferenceError::Aborted));
    }

    fn mounted_discovery(directory: &Path) -> LocalDiscovery {
        LocalDiscovery::new(Arc::new(SharedState {
            config: parse_config(json!({})).unwrap(),
            working_directory: WorkingDirectoryService::new(
                Arc::new(dsh_session_working_directory::units::u030c::HostFsFacade),
                Default::default(),
                || directory.to_string_lossy().into_owned(),
                None,
            )
            .unwrap(),
            searches: Arc::new(Mutex::new(HashMap::new())),
            watched: Arc::new(Mutex::new(HashMap::new())),
        }))
    }
}
