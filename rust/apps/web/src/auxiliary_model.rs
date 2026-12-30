//! The models the person chose for auxiliary tasks: one shared default and a
//! choice per task. Without a choice every task keeps the model it has.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsCompatFacade, JsHostServiceHandler};
use dsh_llm_llm::units::u085c::runtime::LlmRuntime;
use serde_json::{Value, json};

/// The default that tasks following the auxiliary model share.
pub(crate) const SHARED_NAMESPACE: &str = "auxiliary-model";
pub(crate) const TIMELINE_NAMESPACE: &str = "auxiliary-model-timeline-report";
pub(crate) const REVIEW_NAMESPACE: &str = "auxiliary-model-auto-review";
pub(crate) const TRANSLATION_NAMESPACE: &str = "auxiliary-model-translation";

/// The settings of auxiliary models, which a profile written by the original
/// holds as rows of its patch.
pub(crate) const NAMESPACES: [&str; 5] = [
    SHARED_NAMESPACE,
    crate::title_model::NAMESPACE,
    TIMELINE_NAMESPACE,
    REVIEW_NAMESPACE,
    TRANSLATION_NAMESPACE,
];

/// What Automatic asks for, in this order.
const CANDIDATES: [(&str, &str); 2] = [
    ("deepseek-account", "deepseek-flash"),
    ("deepseek-official", "deepseek-flash"),
];

const REVIEW_BUNDLE: &str = "@deepseek-ai/dsh-experimental-auto-review";
const TRANSLATION_BUNDLE: &str = "@deepseek-ai/dsh-experimental-cot-translation-bundle";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Task {
    pub id: &'static str,
    pub namespace: &'static str,
    /// Whether it follows the shared default without a choice of its own.
    follows_shared: bool,
    /// Whether it takes the shared default's effort. Titles take the lowest.
    inherits_effort: bool,
    /// Whether it asks for Automatic while the shared default is unset.
    automatic: bool,
}

pub(crate) const TITLES: Task = Task {
    id: "session-title",
    namespace: crate::title_model::NAMESPACE,
    follows_shared: true,
    inherits_effort: false,
    automatic: false,
};
const TIMELINE: Task = Task {
    id: "timeline-report",
    namespace: TIMELINE_NAMESPACE,
    follows_shared: true,
    inherits_effort: true,
    automatic: false,
};
const REVIEW: Task = Task {
    id: "auto-review",
    namespace: REVIEW_NAMESPACE,
    follows_shared: false,
    inherits_effort: true,
    automatic: false,
};
const TRANSLATION: Task = Task {
    id: "translation",
    namespace: TRANSLATION_NAMESPACE,
    follows_shared: true,
    inherits_effort: false,
    automatic: true,
};
const TASKS: [Task; 4] = [TITLES, TIMELINE, REVIEW, TRANSLATION];

/// The saved values that decide one task's model.
#[derive(Debug, Clone, Default)]
pub(crate) struct Rows {
    pub task: Value,
    pub shared: Value,
}

impl Rows {
    pub(crate) fn of(saved: &Value, task: Task) -> Self {
        Self {
            task: saved[task.namespace]["value"].clone(),
            shared: saved[SHARED_NAMESPACE]["value"].clone(),
        }
    }
}

/// What a choice changes about a task's request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selection {
    /// `None` keeps the model the task has without a choice.
    pub route: Option<(String, String)>,
    pub effort: Option<String>,
    /// The effort is the shared default's, which a model without it ignores.
    pub inherited: bool,
}

/// `None` when nothing the person chose changes the request.
pub(crate) async fn select(
    task: Task,
    rows: &Rows,
    llm: Option<&LlmRuntime>,
) -> Result<Option<Selection>, String> {
    let own = &rows.task["model"];
    let follows = own == "auxiliary" || (own.is_null() && task.follows_shared);
    let source = if follows { &rows.shared } else { &rows.task };
    // An unset shared default changes nothing, its effort included.
    let shared_is_set = follows && !rows.shared["model"].is_null();
    let own_effort = text(&rows.task["reasoningEffort"]);
    let inherited = shared_is_set && task.inherits_effort && own_effort.is_none();
    let effort = if inherited {
        text(&rows.shared["reasoningEffort"])
    } else {
        own_effort
    };
    let unset = follows && rows.shared["model"].is_null();
    let route = if source["model"] == "automatic" || (unset && task.automatic) {
        automatic(llm).await?
    } else {
        crate::title_model::choice(source).map(|choice| (choice.provider, choice.model))
    };
    if route.is_none() && effort.is_none() {
        return Ok(None);
    }
    Ok(Some(Selection {
        route,
        inherited: inherited && effort.is_some(),
        effort,
    }))
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The first candidate its provider lists. A provider that cannot be listed
/// stops the task instead of sending it to the next one.
async fn automatic(llm: Option<&LlmRuntime>) -> Result<Option<(String, String)>, String> {
    let Some(llm) = llm else { return Ok(None) };
    let providers = llm.list_providers();
    for (provider, model) in CANDIDATES {
        if !providers.iter().any(|known| known.id == provider) {
            continue;
        }
        let listed = llm
            .list_models(provider)
            .await
            .map_err(|error| error.failure.message)?;
        if listed.iter().any(|known| known.id == model) {
            return Ok(Some((provider.to_owned(), model.to_owned())));
        }
    }
    Ok(None)
}

/// The request of a plugin's task with the choice applied, `Null` without one.
async fn plugin_request(
    task: Task,
    rows: &Rows,
    llm: &LlmRuntime,
    primary: (&str, &str),
) -> Result<Value, String> {
    let Some(selection) = select(task, rows, Some(llm)).await? else {
        return Ok(Value::Null);
    };
    let (provider, model) = selection
        .route
        .unwrap_or_else(|| (primary.0.to_owned(), primary.1.to_owned()));
    let mut request = json!({ "provider": provider, "model": model });
    if let Some(effort) = selection.effort {
        let info = llm
            .resolve_model_info(&provider, &model, None)
            .await
            .map_err(|error| error.failure.message)?;
        if info
            .reasoning
            .is_some_and(|reasoning| reasoning.efforts.iter().any(|known| known.id == effort))
        {
            request["reasoningEffort"] = json!(effort);
        } else {
            let message = format!(
                "{}: {provider}/{model} does not support reasoning effort \"{effort}\"",
                task.id
            );
            if !selection.inherited {
                return Err(message);
            }
            tracing::warn!("{message}");
        }
    }
    Ok(request)
}

/// Add the empty rows of the settings this module owns beside the title's.
pub(crate) fn with_rows(mut rows: Value) -> Value {
    for namespace in NAMESPACES {
        rows[namespace] = json!({});
    }
    rows
}

pub(crate) fn owns(namespace: &str) -> bool {
    namespace == SHARED_NAMESPACE || TASKS.iter().any(|task| task.namespace == namespace)
}

pub(crate) fn validate(namespace: &str, next: &Value) -> Result<(), String> {
    if namespace != SHARED_NAMESPACE {
        return crate::title_model::validate_task(namespace, next);
    }
    let model = &next["model"];
    let named = crate::title_model::choice(next).is_some()
        && model.as_object().is_some_and(|model| model.len() == 2);
    if !(model.is_null() || model == "automatic" || named) {
        return Err(format!(
            "{namespace}.model must be \"automatic\" or a provider and a model"
        ));
    }
    crate::title_model::validate_effort(namespace, next)
}

/// Name in the model catalog the tasks whose plugin is on.
pub(crate) fn add_tasks(catalog: &mut Value, profile_dir: &Path) {
    let on = |bundle| crate::plugin_inventory::bundle_enabled(profile_dir, bundle);
    let mut tasks = vec![TITLES.id];
    if on(crate::timeline_plane::TIMELINE_BUNDLE) {
        tasks.push(TIMELINE.id);
    }
    if on(REVIEW_BUNDLE) {
        tasks.push(REVIEW.id);
    }
    if on(TRANSLATION_BUNDLE) {
        tasks.push(TRANSLATION.id);
    }
    catalog["auxiliaryTasks"] = json!(tasks);
}

/// Answers the plugin worker, which asks before the request of a task.
struct Choices {
    saved: Arc<Mutex<Value>>,
    llm: Arc<LlmRuntime>,
}

#[async_trait]
impl JsHostServiceHandler for Choices {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if service != "auxiliaryModel/select" {
            return Ok(None);
        }
        let task = TASKS
            .into_iter()
            .find(|task| params["task"] == task.id)
            .ok_or_else(|| format!("unknown auxiliary task {}", params["task"]))?;
        let rows = Rows::of(
            &*self.saved.lock().map_err(|_| "settings state poisoned")?,
            task,
        );
        let part = |name: &str| params[name].as_str().unwrap_or_default();
        plugin_request(task, &rows, &self.llm, (part("provider"), part("model")))
            .await
            .map(Some)
    }
}

pub(crate) fn serve_worker(
    services: Option<&dsh_cordis::WeakServices>,
    saved: Arc<Mutex<Value>>,
    llm: Arc<LlmRuntime>,
) {
    let worker =
        services.and_then(|services| services.get::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY));
    if let Some(worker) = worker {
        worker
            .bridge()
            .add_host_service_handler(Arc::new(Choices { saved, llm }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_llm_llm::units::u085b::types::{
        GenerateOptions, LlmModelInfo, LlmModelReasoningInfo, LlmReasoningEffortInfo,
        LlmResolvedModelInfo,
    };
    use dsh_llm_llm::units::u085c::error::LlmError;
    use dsh_llm_llm::units::u085c::runtime::{LlmAdapter, LlmStream};

    /// Lists `deepseek-flash`, which takes the levels `off` and `high`; `None` fails to list.
    struct Provider(Option<&'static str>);

    #[async_trait]
    impl LlmAdapter for Provider {
        async fn list_models(&self, provider: &str) -> Result<Vec<LlmModelInfo>, LlmError> {
            let id = self
                .0
                .ok_or_else(|| LlmError::new("listing failed", "TRANSPORT"))?;
            Ok(vec![LlmModelInfo {
                provider: provider.to_owned(),
                id: id.to_owned(),
                name: id.to_owned(),
                description: None,
                input_modalities: None,
                badge: None,
            }])
        }

        async fn resolve_model(
            &self,
            provider: &str,
            model: &str,
            _signal: Option<tokio_util::sync::CancellationToken>,
        ) -> Result<LlmResolvedModelInfo, LlmError> {
            let level = |id: &str| LlmReasoningEffortInfo {
                id: id.to_owned(),
                name: id.to_owned(),
                description: None,
            };
            Ok(LlmResolvedModelInfo {
                provider: provider.to_owned(),
                id: model.to_owned(),
                name: model.to_owned(),
                description: None,
                input_modalities: None,
                badge: None,
                context: None,
                default_max_tokens: None,
                reasoning: Some(LlmModelReasoningInfo {
                    efforts: vec![level("off"), level("high")],
                    default_effort: None,
                }),
                system_prompt_update: None,
                tool_update: None,
            })
        }

        fn stream(&self, _options: GenerateOptions) -> LlmStream {
            Box::pin(futures::stream::empty())
        }
    }

    fn rows(task: Value, shared: Value) -> Rows {
        Rows { task, shared }
    }

    fn route(provider: &str, model: &str) -> Option<(String, String)> {
        Some((provider.to_owned(), model.to_owned()))
    }

    #[tokio::test]
    async fn without_a_choice_every_task_keeps_its_model() {
        let llm = LlmRuntime::new();
        for task in TASKS {
            for saved in [json!({}), json!(null), json!({ "model": "primary" })] {
                let rows = rows(saved.clone(), json!({}));
                assert_eq!(
                    select(task, &rows, Some(&llm)).await,
                    Ok(None),
                    "{} {saved}",
                    task.id
                );
                assert_eq!(
                    plugin_request(task, &rows, &llm, ("p", "m")).await,
                    Ok(Value::Null)
                );
            }
        }
    }

    #[tokio::test]
    async fn a_translation_without_a_choice_asks_for_automatic() {
        let llm = LlmRuntime::new();
        let _provider = llm
            .register_adapter(&["deepseek-official".to_owned()], Arc::new(Provider(Some("deepseek-flash"))))
            .unwrap();
        let unset = rows(json!({}), json!({}));
        let chosen = select(TRANSLATION, &unset, Some(&llm)).await.unwrap().unwrap();
        assert_eq!(chosen.route, route("deepseek-official", "deepseek-flash"));
        let own = rows(json!({ "model": { "provider": "p", "model": "own" } }), json!({}));
        let chosen = select(TRANSLATION, &own, Some(&llm)).await.unwrap().unwrap();
        assert_eq!(chosen.route, route("p", "own"));
    }

    #[tokio::test]
    async fn the_shared_default_reaches_the_tasks_that_follow_it() {
        let shared =
            json!({ "model": { "provider": "p", "model": "shared" }, "reasoningEffort": "high" });
        let of = |task, own: Value| {
            let rows = rows(own, shared.clone());
            async move { select(task, &rows, None).await.unwrap() }
        };
        let titles = of(TITLES, json!({})).await.unwrap();
        assert_eq!(
            (titles.route, titles.effort),
            (route("p", "shared"), None),
            "titles take the lowest level"
        );
        let timeline = of(TIMELINE, json!({})).await.unwrap();
        assert_eq!(
            (timeline.route, timeline.effort.as_deref()),
            (route("p", "shared"), Some("high"))
        );
        assert_eq!(
            of(REVIEW, json!({})).await,
            None,
            "Auto review stays with the chat's model"
        );
        let review = of(REVIEW, json!({ "model": "auxiliary" })).await.unwrap();
        assert_eq!(review.route, route("p", "shared"));
        assert_eq!(of(TIMELINE, json!({ "model": "primary" })).await, None);
    }

    #[tokio::test]
    async fn a_task_of_its_own_wins_and_an_old_title_choice_reads_as_before() {
        let saved = json!({
            "auxiliary-model-session-title": { "value": {
                "model": { "provider": "old", "model": "title" }, "reasoningEffort": "low"
            } },
            "auxiliary-model": { "value": { "model": "automatic" } },
        });
        let chosen = select(TITLES, &Rows::of(&saved, TITLES), None)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            chosen,
            Selection {
                route: route("old", "title"),
                effort: Some("low".into()),
                inherited: false
            }
        );
    }

    #[tokio::test]
    async fn automatic_takes_the_first_listed_candidate_and_a_failed_list_stops_the_task() {
        let shared = json!({ "model": "automatic" });
        let llm = LlmRuntime::new();
        assert_eq!(
            select(TITLES, &rows(json!({}), shared.clone()), Some(&llm)).await,
            Ok(None)
        );
        let _official = llm
            .register_adapter(
                &["deepseek-official".to_owned()],
                Arc::new(Provider(Some("deepseek-flash"))),
            )
            .unwrap();
        let chosen = select(TITLES, &rows(json!({}), shared.clone()), Some(&llm))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(chosen.route, route("deepseek-official", "deepseek-flash"));
        let _account = llm
            .register_adapter(&["deepseek-account".to_owned()], Arc::new(Provider(None)))
            .unwrap();
        assert!(
            select(TITLES, &rows(json!({}), shared), Some(&llm))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_plugin_request_carries_the_choice_and_only_a_supported_effort() {
        let llm = LlmRuntime::new();
        let _handle = llm
            .register_adapter(&["p".to_owned()], Arc::new(Provider(Some("m"))))
            .unwrap();
        let own = json!({ "model": { "provider": "p", "model": "m" }, "reasoningEffort": "high" });
        let request = plugin_request(REVIEW, &rows(own, json!({})), &llm, ("chat", "big")).await;
        assert_eq!(
            request,
            Ok(json!({ "provider": "p", "model": "m", "reasoningEffort": "high" }))
        );
        let unsupported =
            json!({ "model": { "provider": "p", "model": "m" }, "reasoningEffort": "max" });
        assert!(
            plugin_request(REVIEW, &rows(unsupported, json!({})), &llm, ("chat", "big"))
                .await
                .is_err()
        );
        let shared =
            json!({ "model": { "provider": "p", "model": "m" }, "reasoningEffort": "max" });
        let request =
            plugin_request(TIMELINE, &rows(json!({}), shared), &llm, ("chat", "big")).await;
        assert_eq!(request, Ok(json!({ "provider": "p", "model": "m" })));
    }

    #[test]
    fn saved_values_are_checked_and_the_catalog_names_the_tasks_that_are_on() {
        assert!(validate(SHARED_NAMESPACE, &json!({ "model": "automatic" })).is_ok());
        assert!(validate(SHARED_NAMESPACE, &json!({ "model": "primary" })).is_err());
        assert!(validate(REVIEW_NAMESPACE, &json!({ "model": "auxiliary" })).is_ok());
        assert!(validate(TIMELINE_NAMESPACE, &json!({ "model": "automatic" })).is_err());
        let profile = tempfile::tempdir().unwrap();
        std::fs::write(
            profile.path().join("package.json"),
            json!({ "dsh": { "profile": { "bundles": [REVIEW_BUNDLE] } } }).to_string(),
        )
        .unwrap();
        let mut catalog = json!({});
        add_tasks(&mut catalog, profile.path());
        assert_eq!(
            catalog["auxiliaryTasks"],
            json!(["session-title", "auto-review"])
        );
    }

    /// The plugin worker's half, run in Node with stand-ins for the worker.
    #[test]
    fn a_plugins_model_call_goes_to_the_chosen_model() {
        let script = format!(
            r#"
import {{ isDeepStrictEqual }} from 'node:util';
const asked = [];
let choice = null;
let dir = '/x/dsh-timeline/lib';
const activationContext = {{ getStore: () => ({{ packageDir: dir }}) }};
const hostServiceCall = async (service, params) => {{ asked.push(params.task); if (choice instanceof Error) throw choice; return choice; }};
{source}
const sent = [];
const runtime = {{
  async prepareCall(config, signal, configure) {{ return configure ? {{ ...configure({{}}, {{}}), provider: config.provider, model: config.model }} : config; }},
  stream(options) {{ sent.push(options); return (async function* () {{ yield options.model; }})(); }},
}};
routeAuxiliaryModels(runtime);
const same = (got, want) => {{ if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(JSON.stringify(got)); }};
const read = async (stream) => {{ const out = []; for await (const item of stream) out.push(item); return out; }};
const chat = {{ provider: 'chat', model: 'big' }};
same(await runtime.prepareCall(chat), chat);
same(await read(runtime.stream({{ ...chat, purpose: 'auto-review' }})), ['big']);
choice = {{ provider: 'p', model: 'small', reasoningEffort: 'off' }};
same(await runtime.prepareCall(chat, undefined, () => ({{ maxTokens: 5 }})), {{ maxTokens: 5, reasoningEffort: 'off', provider: 'p', model: 'small' }});
same(await read(runtime.stream({{ ...chat, purpose: 'auto-review' }})), ['small']);
same(sent.at(-1).reasoningEffort, 'off');
same(await read(runtime.stream(chat)), ['big']);
dir = '/x/dsh-other/lib';
same(await runtime.prepareCall(chat), chat);
choice = new Error('listing failed');
let failed = false;
try {{ await read(runtime.stream({{ ...chat, purpose: 'auto-review' }})); }} catch {{ failed = true; }}
same(failed, true);
choice = new Error('unknown worker service call auxiliaryModel/select');
same(await read(runtime.stream({{ ...chat, purpose: 'auto-review' }})), ['big']);
same([...new Set(asked)].sort(), ['auto-review', 'timeline-report']);
const service = makeAuxiliaryModelProjection();
const review = {{ id: 'auto-review', defaultModel: 'primary', defaultEffort: 'inherit', rowId: 'one' }};
const leave = service.register(review);
service.checkDeclaration({{ ...review, rowId: 'two' }});
let conflict;
try {{ service.checkDeclaration({{ ...review, defaultModel: 'auxiliary' }}); }} catch (error) {{ conflict = error.code; }}
same(conflict, 'AUXILIARY_TASK_CONFLICT');
choice = {{ provider: 'p', model: 'small', reasoningEffort: 'high' }};
const chosen = await service.select(review, () => {{}}, async () => chat);
same([chosen.route, chosen.requestedEffort, chosen.configure({{ maxTokens: 5 }}, {{}})], [{{ provider: 'p', model: 'small' }}, 'high', {{ maxTokens: 5, reasoningEffort: 'high' }}]);
same(await read(runtime.stream({{ ...chat, purpose: 'auto-review' }})), ['big']);
choice = null;
const lowest = {{ reasoning: {{ efforts: [{{ id: 'off' }}, {{ id: 'high' }}] }} }};
const kept = await service.select({{ id: 'translation', defaultEffort: 'lowest' }}, undefined, chat);
same([kept.route, kept.configure({{}}, lowest)], [chat, {{ reasoningEffort: 'off' }}]);
let missing;
try {{ await service.select(review, undefined, () => {{ throw new Error('no model yet'); }}); }} catch (error) {{ missing = error.message; }}
same(missing, 'no model yet');
leave();
same(service.tasks.size, 0);
choice = {{ provider: 'p', model: 'small' }};
same(await read(runtime.stream({{ ...chat, purpose: 'auto-review' }})), ['small']);
"#,
            source = include_str!("../../../crates/cordis/src/js_bridge/llm_auxiliary.js"),
        );
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("harness.mjs");
        std::fs::write(&file, script).unwrap();
        let output = std::process::Command::new("node")
            .arg(&file)
            .output()
            .expect("node");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
