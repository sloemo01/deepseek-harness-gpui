//! Independent subtasks that a Codex CLI of this profile runs, signed in with
//! the subscription (subagent-backend.js, subagent-cli.js, subagent-defaults.js,
//! runtime-management.js). The token reaches that program only through its own
//! sign-in request, so only the pinned package of the profile may be started.
use crate::{
    accounts::{Access, Accounts},
    catalog::Model,
    provider::{PROVIDER, Subscription},
};
use dsh_subagent_subagent_codex::units::u041b::{
    AbortController, CodexAccount, CodexChild, CodexPermissionMode,
    CodexRunSpec, CodexSession, CodexSpawnSpec, CodexStartError, CodexTokens, ContentBlock,
    SubagentResult, SubagentRun, SubagentStartRequest, start_codex_run,
};
#[cfg(unix)]
use dsh_subagent_subagent_codex::units::u041b::{CodexProcessControl, SubprocessOutcome};
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
#[cfg(unix)]
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// The name DSH's subagent service lists this engine under.
pub const SUBTASK_PROVIDER: &str = "codex-subscription-subagent";
pub(crate) const EFFORTS: [&str; 8] =
    ["auto", "off", "minimal", "low", "medium", "high", "xhigh", "max"];
const CLI: &str = "dsh-codex-subtask-cli";
const CLI_SPEC: &str = "dsh-codex-subtask-cli@npm:@openai/codex@latest";
const CLI_MINIMUM: [u64; 3] = [0, 153, 4];
const GRACE_MS: u64 = 1_000;
/// What the account would add to a Codex chat: its apps, plugins and browsers,
/// all approved. A subtask gets the workspace tools only.
const OFF: [&str; 10] = [
    "apps",
    "plugins",
    "plugin_sharing",
    "remote_plugin",
    "tool_suggest",
    "browser_use",
    "browser_use_external",
    "browser_use_full_cdp_access",
    "computer_use",
    "in_app_browser",
];

/// What the engine needs from DSH.
#[async_trait::async_trait]
pub trait SubtaskHost: Send + Sync {
    /// The profile whose packages DSH manages.
    fn profile(&self) -> Option<PathBuf>;
    fn node(&self) -> PathBuf;
    /// DSH's own choice of models a subtask may ask for: `{enabled, allowedModels}`.
    fn allowed(&self) -> Value;
    /// Run one package command in the profile; whether it succeeded.
    async fn packages(&self, args: Vec<String>, cancel: CancellationToken) -> bool;
    /// Save DSH as the engine; whether it was saved.
    async fn use_dsh(&self) -> bool;
}

/// One delegated task.
pub struct Subtask {
    pub prompt: Vec<String>,
    pub cwd: String,
    /// The chat that delegates, and the route of its latest request.
    pub parent: String,
    pub route: Value,
    /// The sandbox mode DSH resolved for that chat.
    pub sandbox: String,
    /// The route the model asked for; empty without a choice.
    pub options: Value,
    /// Cancels the start. A running task stops through its handle.
    pub cancel: CancellationToken,
}

pub struct RunningSubtask {
    pub run: SubagentRun,
    _active: Active,
    /// Dropping it would read as a stop.
    _stop: AbortController,
}

impl RunningSubtask {
    /// Wait for the closing output and end the process; `cancel` ends it early.
    pub async fn finish(self, cancel: CancellationToken) -> SubagentResult {
        let result = self.run.result.clone();
        tokio::select! {
            biased;
            _ = result.clone() => {}
            _ = cancel.cancelled() => {}
        }
        if self.run.dispose().await.is_err() {
            eprintln!("[codex-subscription] a subtask process did not end cleanly");
        }
        result.await
    }
}

struct Active(Arc<AtomicUsize>);
impl Active {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count.clone())
    }
}
impl Drop for Active {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Default)]
pub(crate) struct Subtasks {
    host: OnceLock<Arc<dyn SubtaskHost>>,
    active: Arc<AtomicUsize>,
    change: Arc<Mutex<Change>>,
}

/// The package change in progress or last made.
#[derive(Default)]
struct Change {
    phase: Option<&'static str>,
    running: Option<(bool, CancellationToken)>,
}

#[derive(Default, Debug, PartialEq)]
struct Found {
    /// Whether this profile can hold the CLI.
    available: bool,
    owned: bool,
    cli: Option<(String, PathBuf)>,
}

fn version(text: &str) -> Option<[u64; 3]> {
    let parts: Vec<_> = text.split('.').map(|part| part.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok().filter(|parts: &[u64; 3]| {
        text == format!("{}.{}.{}", parts[0], parts[1], parts[2])
    })
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The profile's own CLI, never one from PATH, the workspace or another app.
#[cfg(not(windows))]
fn find(profile: Option<&Path>) -> Found {
    let Some(profile) = profile else { return Found::default() };
    let manifest = read_json(&profile.join("package.json")).unwrap_or_default();
    let saved = &manifest["dependencies"][CLI];
    let pinned = saved
        .as_str()
        .and_then(|spec| spec.strip_prefix("npm:@openai/codex@"))
        .filter(|text| version(text).is_some());
    let elsewhere = ["devDependencies", "optionalDependencies", "peerDependencies"]
        .iter()
        .any(|field| manifest[field].get(CLI).is_some());
    if elsewhere || (!saved.is_null() && pinned.is_none()) {
        return Found::default();
    }
    let package = profile.join("node_modules").join(CLI);
    let cli = pinned.and_then(|pinned| {
        let found = read_json(&package.join("package.json"))?;
        (found["name"] == "@openai/codex"
            && found["version"] == pinned
            && found["bin"]["codex"] == "bin/codex.js"
            && version(pinned)? >= CLI_MINIMUM)
            .then(|| (pinned.to_owned(), package.join("bin/codex.js")))
    });
    Found { available: true, owned: pinned.is_some(), cli }
}

#[cfg(windows)]
fn find(_: Option<&Path>) -> Found {
    Found::default()
}

/// Ask the CLI for its version and transport, without a shell or PATH lookup.
async fn check(node: &Path, cli: &(String, PathBuf)) -> Result<Vec<String>, String> {
    let ask = async |args: &[&str]| {
        let output = tokio::process::Command::new(node)
            .arg(&cli.1)
            .args(args)
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(Duration::from_secs(10), output).await.ok()?.ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let incomplete = "Codex subtask runtime is incomplete; prepare it for this platform";
    let answer = ask(&["--version"]).await;
    if answer.as_deref().map(str::trim) != Some(format!("codex-cli {}", cli.0).as_str()) {
        return Err(incomplete.into());
    }
    let help = ask(&["app-server", "--help"]).await.unwrap_or_default();
    let transport: &[&str] = if help.contains("--listen") {
        &["--listen", "stdio://"]
    } else if help.contains("--stdio") {
        &["--stdio"]
    } else {
        return Err(incomplete.into());
    };
    let mut argv = vec![
        node.to_string_lossy().into_owned(),
        cli.1.to_string_lossy().into_owned(),
        "app-server".into(),
    ];
    argv.extend(transport.iter().map(|arg| (*arg).to_owned()));
    for feature in ["apps", "plugins"] {
        argv.extend(["-c".into(), format!("features.{feature}=false")]);
    }
    Ok(argv)
}

/// The thread the child must run: the parent's model, effort and sandbox unless
/// the call chose a route, and never the CLI's own defaults.
fn policy(route: &Value, sandbox: &str, options: &Value) -> Result<Map<String, Value>, String> {
    if !matches!(sandbox, "read-only" | "workspace-write" | "danger-full-access") {
        return Err("DSH subagent sandbox policy is unavailable".into());
    }
    for (key, value) in options.as_object().into_iter().flatten() {
        match key.as_str() {
            "provider" if value != PROVIDER => {
                return Err("Codex subtasks require the openai-codex provider".into());
            }
            "provider" | "model" | "reasoningEffort" => {}
            _ => return Err(format!("Unsupported Codex child option: {key}")),
        }
    }
    let chosen = &options["model"];
    let inherited = route["provider"] == PROVIDER;
    let model = chosen
        .as_str()
        .or_else(|| route["model"].as_str().filter(|_| chosen.is_null() && inherited))
        .filter(|model| !model.trim().is_empty())
        .ok_or("Select an openai-codex model for this subtask; the parent model cannot be inherited")?;
    let effort = options["reasoningEffort"]
        .as_str()
        .or_else(|| route["reasoningEffort"].as_str().filter(|_| chosen.is_null() && inherited));
    let mut config = json!({"features": OFF.iter().map(|name| (*name, false)).collect::<BTreeMap<_, _>>()});
    if let Some(effort) = effort {
        let effort = match effort {
            "off" => "none",
            // A subtask ends with its task; only the chat itself works on.
            crate::catalog::PERSISTENT => "max",
            effort => effort,
        };
        if !matches!(effort, "none" | crate::catalog::ULTRA) && !EFFORTS[2..].contains(&effort) {
            return Err("Unsupported Codex reasoning effort".into());
        }
        config["model_reasoning_effort"] = json!(effort);
    }
    let thread = json!({"model":model,"modelProvider":"openai","approvalPolicy":"never",
        "sandbox":sandbox,"config":config});
    Ok(thread.as_object().cloned().unwrap_or_default())
}

/// The models a subtask may use by default, with the efforts each has.
fn choices(models: &[Model], prefs: &Value, allowed: &Value) -> Vec<Value> {
    let Some(limited) = allowed["enabled"].as_bool() else { return Vec::new() };
    let listed = |id: &str| {
        allowed["allowedModels"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["provider"] == PROVIDER && row["model"] == id))
    };
    let hidden = |id: &str| prefs["disabledModels"].as_array().is_some_and(|ids| ids.iter().any(|row| row == id));
    models
        .iter()
        .filter(|model| !hidden(&model.id) && (!limited || listed(&model.id)))
        .map(|model| {
            let efforts: Vec<_> = model
                .efforts
                .iter()
                .map(|effort| if effort == "none" { "off" } else { effort })
                .filter(|effort| EFFORTS.contains(effort))
                .collect();
            json!({"id":model.id,"name":model.name,"efforts":efforts})
        })
        .collect()
}

/// Fill in the saved default where the call chose nothing.
fn with_defaults(options: Value, route: &Value, prefs: &Value, choices: &[Value]) -> Value {
    if options.as_object().is_some_and(|options| !options.is_empty()) {
        return options;
    }
    let saved = prefs["subagentDefaultModel"].as_str().unwrap_or_default();
    let effort = prefs["subagentDefaultEffort"].as_str().unwrap_or("auto");
    let id = if saved.is_empty() {
        route["model"].as_str().filter(|_| route["provider"] == PROVIDER).unwrap_or_default()
    } else {
        saved
    };
    let Some(model) = choices.iter().find(|model| model["id"] == id) else { return options };
    let mut filled = Map::new();
    if !saved.is_empty() {
        filled.insert("model".into(), json!(saved));
    }
    if model["efforts"].as_array().is_some_and(|efforts| efforts.iter().any(|row| row == effort)) {
        filled.insert("reasoningEffort".into(), json!(effort));
    }
    Value::Object(filled)
}

/// One run stays with the account it started on.
struct Pinned {
    accounts: Accounts,
    access: tokio::sync::Mutex<Access>,
}
#[async_trait::async_trait]
impl CodexAccount for Pinned {
    async fn tokens(&self, workspace: Option<&str>, refused: bool) -> Option<CodexTokens> {
        let mut access = self.access.lock().await;
        if workspace.is_some_and(|id| id != access.account_id) {
            return None;
        }
        let next = if refused {
            self.accounts.renew(&access).await.ok()?
        } else {
            self.accounts.active().await.ok()?
        };
        if next.id != access.id || next.account_id != access.account_id {
            return None;
        }
        let tokens =
            CodexTokens { access_token: next.token.clone(), account_id: next.account_id.clone() };
        *access = next;
        Some(tokens)
    }
}

/// The child and every process it started.
#[cfg(unix)]
struct Group {
    id: u32,
    done: watch::Receiver<Option<SubprocessOutcome>>,
}
#[cfg(unix)]
impl Group {
    fn signal(id: u32, signal: rustix::process::Signal) {
        if let Some(group) = i32::try_from(id).ok().and_then(rustix::process::Pid::from_raw) {
            let _ = rustix::process::kill_process_group(group, signal);
        }
    }
}
#[cfg(unix)]
#[async_trait::async_trait]
impl CodexProcessControl for Group {
    fn terminate(&self) {
        if self.done.borrow().is_some() {
            return;
        }
        Self::signal(self.id, rustix::process::Signal::TERM);
        let (id, mut done) = (self.id, self.done.clone());
        tokio::spawn(async move {
            let grace = Duration::from_millis(GRACE_MS);
            if tokio::time::timeout(grace, done.wait_for(Option::is_some)).await.is_err() {
                Self::signal(id, rustix::process::Signal::KILL);
            }
        });
    }
    async fn wait_for_exit(&self, timeout: Option<Duration>) -> Result<bool, String> {
        let mut done = self.done.clone();
        let exit = async { done.wait_for(Option::is_some).await.is_ok() };
        match timeout {
            None => Ok(exit.await),
            Some(timeout) => Ok(tokio::time::timeout(timeout, exit).await.unwrap_or(false)),
        }
    }
    async fn done(&self) -> Result<SubprocessOutcome, String> {
        let mut done = self.done.clone();
        let outcome = done.wait_for(Option::is_some).await.map_err(|e| e.to_string())?;
        outcome.clone().ok_or_else(|| "the process is still running".into())
    }
}

#[cfg(unix)]
fn spawn(spec: CodexSpawnSpec) -> Result<CodexChild, String> {
    let (program, args) = spec.argv.split_first().ok_or("no program")?;
    let mut child = tokio::process::Command::new(program)
        .args(args)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(dsh_subprocess_subprocess::units::u111c::scrubbed_parent_env())
        .envs(&spec.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| error.to_string())?;
    let (Some(id), Some(stdin), Some(stdout), Some(stderr)) =
        (child.id(), child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err("the process has no pipes".into());
    };
    let (sender, done) = watch::channel(None);
    tokio::spawn(async move {
        use std::os::unix::process::ExitStatusExt;
        let status = child.wait().await.ok();
        // The wrapper can end before the program it started.
        Group::signal(id, rustix::process::Signal::KILL);
        let _ = sender.send(Some(SubprocessOutcome {
            exit_code: status.and_then(|status| status.code()),
            signal: status.and_then(|status| status.signal()).map(|signal| signal.to_string()),
        }));
    });
    Ok(CodexChild {
        stdin: Box::new(stdin),
        stdout: Box::new(stdout),
        stderr: Box::new(stderr),
        control: Arc::new(Group { id, done }),
    })
}

#[cfg(windows)]
fn spawn(_: CodexSpawnSpec) -> Result<CodexChild, String> {
    Err(SUBTASKS_UNAVAILABLE.into())
}

#[cfg(windows)]
const SUBTASKS_UNAVAILABLE: &str = "Codex subtask process supervision is not available on Windows yet";

impl Subtasks {
    fn find(&self) -> Found {
        find(self.host.get().and_then(|host| host.profile()).as_deref())
    }
    fn changing(&self) -> bool {
        self.change.lock().expect("subtask change poisoned").running.is_some()
    }
    /// Whether the profile's CLI can run now.
    #[cfg(not(windows))]
    pub(crate) async fn prepare(&self) -> Result<Vec<String>, String> {
        if self.changing() {
            return Err("Codex subtask component is being changed; try again when it is done".into());
        }
        let host = self.host.get().ok_or("Codex subagent is unavailable")?;
        let cli = self.find().cli.ok_or("Codex subtask runtime is not prepared")?;
        check(&host.node(), &cli).await
    }
    #[cfg(windows)]
    pub(crate) async fn prepare(&self) -> Result<Vec<String>, String> {
        Err(SUBTASKS_UNAVAILABLE.into())
    }
    fn status(&self) -> Value {
        let found = self.find();
        let phase = self.change.lock().expect("subtask change poisoned").phase.unwrap_or("idle");
        json!({"phase":phase,"available":found.available,"installed":found.cli.is_some(),
            "installable":found.available&&found.cli.is_none(),"removable":found.owned,
            "codexVersion":found.cli.map(|cli|cli.0),"active":self.active.load(Ordering::SeqCst)})
    }
    fn start_change(&self, install: bool) -> Result<(), &'static str> {
        let host = self.host.get().ok_or("unavailable")?.clone();
        let found = self.find();
        let mut change = self.change.lock().expect("subtask change poisoned");
        if change.running.is_some() {
            return Err("busy");
        }
        if self.active.load(Ordering::SeqCst) > 0 {
            return Err("active-tasks");
        }
        if !(if install { found.available && found.cli.is_none() } else { found.owned }) {
            return Err("unavailable");
        }
        let cancel = CancellationToken::new();
        change.phase = Some(if install { "installing" } else { "removing" });
        change.running = Some((install, cancel.clone()));
        let shared = self.change.clone();
        tokio::spawn(async move {
            let args: &[&str] = if install {
                &["add", "--save-exact", "--ignore-scripts", CLI_SPEC]
            } else {
                &["remove", CLI]
            };
            let args = args.iter().map(|arg| (*arg).to_owned()).collect();
            let done = (install || host.use_dsh().await)
                && host.packages(args, cancel.clone()).await
                && !cancel.is_cancelled()
                && (!install || find(host.profile().as_deref()).cli.is_some());
            let mut change = shared.lock().expect("subtask change poisoned");
            change.running = None;
            change.phase = Some(match done {
                true => "done",
                false if cancel.is_cancelled() => "cancelled",
                false => "failed",
            });
        });
        Ok(())
    }
    pub(crate) fn rpc(&self, method: &str) -> Result<Value, &'static str> {
        match method {
            "runtime/install" => self.start_change(true)?,
            "runtime/remove" => self.start_change(false)?,
            "runtime/cancel" => {
                let change = self.change.lock().expect("subtask change poisoned");
                if let Some((true, cancel)) = &change.running {
                    cancel.cancel();
                }
            }
            _ => {}
        }
        Ok(self.status())
    }
    pub(crate) fn list(&self, models: &[Model], prefs: &Value) -> Vec<Value> {
        let Some(host) = self.host.get() else { return Vec::new() };
        choices(models, prefs, &host.allowed())
    }
    pub(crate) fn available(&self) -> bool {
        !cfg!(windows) && self.host.get().is_some()
    }
    pub(crate) fn installed(&self) -> bool {
        self.find().cli.is_some()
    }
}

impl Subscription {
    pub fn on_subtasks(&self, host: Arc<dyn SubtaskHost>) {
        let _ = self.subtasks.host.set(host);
    }
    /// Check a change of the subtask settings before it is saved.
    pub async fn accepts_subtasks(&self, patch: &Value) -> bool {
        if let Some(model) = patch["subagentDefaultModel"].as_str().filter(|id| !id.is_empty()) {
            let models = self.load(false).await.map(|(_, models)| models).unwrap_or_default();
            if !self.subtasks.list(&models, &self.tool_settings()).iter().any(|row| row["id"] == model) {
                return false;
            }
        }
        patch["subagentBackend"] != "codex" || self.subtasks.prepare().await.is_ok()
    }
    /// Start one task in the profile's Codex CLI. Returns after the CLI accepted
    /// the account, the model and the sandbox.
    pub async fn start_subtask(&self, task: Subtask) -> Result<RunningSubtask, String> {
        let active = Active::new(&self.subtasks.active);
        let stop = AbortController::new();
        let run = {
            let start = self.start_child(&task, &stop);
            tokio::pin!(start);
            // A stopped start still ends its process before it returns.
            tokio::select! {
                biased;
                _ = task.cancel.cancelled() => {
                    stop.abort();
                    start.await
                }
                run = &mut start => run,
            }
        }?;
        Ok(RunningSubtask { run, _active: active, _stop: stop })
    }
    async fn start_child(&self, task: &Subtask, stop: &AbortController) -> Result<SubagentRun, String> {
        let argv = self.subtasks.prepare().await?;
        let access = self
            .accounts
            .active()
            .await
            .map_err(|e| self.tool_message(e.key()))?;
        let models = self.load(false).await.map(|(_, models)| models).unwrap_or_default();
        let prefs = self.tool_settings();
        let list = self.subtasks.list(&models, &prefs);
        let options = with_defaults(task.options.clone(), &task.route, &prefs, &list);
        let mut thread = policy(&task.route, &task.sandbox, &options)?;
        if task.route["provider"] == PROVIDER
            && let Some(speed) = self.speed_of(&task.parent)
        {
            let model = models.iter().find(|model| thread["model"] == model.id.as_str());
            // Naming the standard tier overrules the CLI's own fast default.
            let tier = match speed.as_str() {
                "fast" if model.is_some_and(|m| m.supports_fast) => "priority",
                "ultrafast" if model.is_some_and(|m| m.supports_ultrafast) => "ultrafast",
                _ => "default",
            };
            thread.insert("serviceTier".into(), json!(tier));
        }
        let account = Pinned {
            accounts: self.accounts.clone(),
            access: tokio::sync::Mutex::new(access),
        };
        launch(argv, &self.native_home, thread, account, task, stop).await
    }
}

/// Start the CLI with a home of its own and hand it the task.
async fn launch(
    argv: Vec<String>,
    home: &Path,
    thread: Map<String, Value>,
    account: Pinned,
    task: &Subtask,
    stop: &AbortController,
) -> Result<SubagentRun, String> {
    tokio::fs::create_dir_all(home).await.map_err(|e| e.to_string())?;
    start_codex_run(
        SubagentStartRequest {
            prompt: task.prompt.iter().map(ContentBlock::text).collect(),
            signal: stop.signal(),
        },
        CodexRunSpec {
            argv,
            cwd: task.cwd.clone(),
            model: thread["model"].as_str().map(str::to_owned),
            permission_mode: CodexPermissionMode::Never,
            session: Some(CodexSession { account: Arc::new(account), thread }),
            env: BTreeMap::from([("CODEX_HOME".to_owned(), home.to_string_lossy().into_owned())]),
            dispose_grace_ms: GRACE_MS as f64,
            spawn: Arc::new(spawn),
            on_error: None,
        },
    )
    .await
    .map_err(|error| match error {
        CodexStartError::Run(failure) => failure.cause.unwrap_or(failure.message),
        other => other.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use dsh_subagent_subagent_codex::units::u041b::CodexStdioSpec;

    fn features() -> Value {
        json!({"apps":false,"plugins":false,"plugin_sharing":false,"remote_plugin":false,"tool_suggest":false,
            "browser_use":false,"browser_use_external":false,"browser_use_full_cdp_access":false,
            "computer_use":false,"in_app_browser":false})
    }

    // tests/subagent-backend.test.mjs:31–44,95–108.
    #[test]
    fn a_subtask_takes_the_parents_route_and_sandbox_unless_it_chose() {
        let astra = json!({"provider":PROVIDER,"model":"gpt-6-astra","reasoningEffort":"ultra"});
        let other = json!({"provider":"deepseek","model":"deepseek"});
        let none = json!({});
        assert_eq!(
            Value::Object(policy(
                &json!({"provider":PROVIDER,"model":"gpt-5.6-luna","reasoningEffort":"max"}), "read-only", &none,
            ).unwrap()),
            json!({"model":"gpt-5.6-luna","modelProvider":"openai","approvalPolicy":"never","sandbox":"read-only",
                "config":{"features":features(),"model_reasoning_effort":"max"}})
        );
        for mode in ["", "allow", "dangerously"] {
            assert!(policy(&astra, mode, &none).unwrap_err().contains("sandbox"));
        }
        let chosen = json!({"provider":PROVIDER,"model":"gpt-5.6-luna","reasoningEffort":"low"});
        let thread = policy(&astra, "read-only", &chosen).unwrap();
        assert_eq!((&thread["model"], &thread["config"]["model_reasoning_effort"], &thread["sandbox"]),
            (&json!("gpt-5.6-luna"), &json!("low"), &json!("read-only")));
        let thread = policy(&astra, "read-only", &json!({"model":"gpt-5.6-luna"})).unwrap();
        assert_eq!(thread["config"], json!({"features":features()}));
        assert!(policy(&other, "read-only", &none).unwrap_err().contains("Select an openai-codex model"));
        assert_eq!(policy(&other, "read-only", &chosen).unwrap()["model"], "gpt-5.6-luna");
        assert!(policy(&astra, "read-only", &other).unwrap_err().contains("require the openai-codex"));
        assert!(policy(&astra, "read-only", &json!({"sandbox":"danger-full-access"}))
            .unwrap_err().contains("Unsupported Codex child option"));
        assert!(policy(&astra, "read-only", &json!({"reasoningEffort":"auto"})).is_err());
    }

    // tests/subagent-backend.test.mjs:152–183.
    #[test]
    fn saved_defaults_yield_to_the_call_and_to_the_allowed_models() {
        let models = crate::catalog::parse_catalog(&json!({"models":[
            {"slug":"gpt-6-luna","visibility":"list","supported_reasoning_levels":[{"effort":"low"},{"effort":"none"}]},
            {"slug":"gpt-6.1-sol","visibility":"list","supported_reasoning_levels":[{"effort":"low"}]}]})).unwrap();
        let route = json!({"provider":PROVIDER,"model":"gpt-6.1-sol","reasoningEffort":"high"});
        let resolve = |prefs: &Value, allowed: &Value, asked: Value| {
            let list = choices(&models, prefs, allowed);
            let thread = policy(&route, "read-only", &with_defaults(asked, &route, prefs, &list)).unwrap();
            (thread["model"].as_str().unwrap().to_owned(),
                thread["config"]["model_reasoning_effort"].as_str().map(str::to_owned))
        };
        let is = |model: &str, effort: Option<&str>| (model.to_owned(), effort.map(str::to_owned));
        let only = |id: &str| json!({"enabled":true,"allowedModels":[{"provider":PROVIDER,"model":id}]});
        let saved = json!({"subagentDefaultModel":"gpt-6-luna","subagentDefaultEffort":"low"});
        let luna = only("gpt-6-luna");
        assert_eq!(choices(&models, &saved, &luna), [json!({"id":"gpt-6-luna","name":"gpt-6-luna","efforts":["off","low"]})]);
        assert_eq!(resolve(&saved, &luna, json!({})), is("gpt-6-luna", Some("low")));
        assert_eq!(resolve(&saved, &luna, json!({"reasoningEffort":"xhigh"})), is("gpt-6.1-sol", Some("xhigh")));
        assert_eq!(resolve(&saved, &luna, json!({"model":"gpt-6.1-sol"})), is("gpt-6.1-sol", None));
        let max = json!({"subagentDefaultModel":"gpt-6-luna","subagentDefaultEffort":"max"});
        assert_eq!(resolve(&max, &luna, json!({})), is("gpt-6-luna", None));
        assert_eq!(resolve(&saved, &only("gpt-6.1-sol"), json!({})), is("gpt-6.1-sol", Some("high")));
        let open = json!({"enabled":false});
        let hidden = json!({"subagentDefaultModel":"gpt-6-luna","subagentDefaultEffort":"low","disabledModels":["gpt-6-luna"]});
        assert_eq!(resolve(&hidden, &open, json!({})), is("gpt-6.1-sol", Some("high")));
        let effort = json!({"subagentDefaultModel":"","subagentDefaultEffort":"low"});
        assert_eq!(resolve(&effort, &open, json!({})), is("gpt-6.1-sol", Some("low")));
        let off = json!({"subagentDefaultModel":"gpt-6-luna","subagentDefaultEffort":"off"});
        assert_eq!(resolve(&off, &open, json!({})), is("gpt-6-luna", Some("none")));
        assert!(choices(&models, &saved, &Value::Null).is_empty());
    }

    fn write(path: &Path, value: &Value) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, value.to_string()).unwrap();
    }
    fn pin(profile: &Path, version: &str) {
        write(&profile.join("package.json"),
            &json!({"dependencies":{"@openai/codex":"0.153.4",CLI:format!("npm:@openai/codex@{version}")}}));
    }
    fn put(profile: &Path, name: &str, version: &str, bin: &str) {
        write(&profile.join("node_modules").join(CLI).join("package.json"),
            &json!({"name":name,"version":version,"bin":{"codex":bin}}));
    }

    // tests/subagent-cli.test.mjs:8–66.
    #[cfg(not(windows))]
    #[test]
    fn only_the_profiles_pinned_stable_codex_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path();
        let inspect = || find(Some(profile));
        assert_eq!(find(None), Found::default());
        write(&profile.join("package.json"), &json!({"dependencies":{"@openai/codex":"0.153.4"}}));
        put(profile, "@openai/codex", "0.173.0", "bin/codex.js");
        assert_eq!(inspect(), Found { available: true, owned: false, cli: None });
        pin(profile, "0.173.0");
        let wrapper = profile.join("node_modules").join(CLI).join("bin/codex.js");
        assert_eq!(inspect().cli, Some(("0.173.0".into(), wrapper)));
        for (name, version, bin) in [
            ("@openai/codex", "0.171.0", "bin/codex.js"),
            ("other-package", "0.173.0", "bin/codex.js"),
            ("@openai/codex", "0.173.0", "../other.js"),
        ] {
            put(profile, name, version, bin);
            assert_eq!(inspect(), Found { available: true, owned: true, cli: None });
        }
        for version in ["0.152.0", "0.174.0-alpha.1"] {
            pin(profile, version);
            put(profile, "@openai/codex", version, "bin/codex.js");
            assert_eq!(inspect().cli, None);
        }
        for field in ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"] {
            write(&profile.join("package.json"), &json!({field:{CLI:"someone-else@1.0.0"}}));
            assert_eq!(inspect(), Found::default());
        }
    }

    /// A profile whose package manager is this test.
    struct Desk {
        dir: tempfile::TempDir,
        calls: Mutex<Vec<String>>,
        hold: bool,
    }
    #[async_trait::async_trait]
    impl SubtaskHost for Desk {
        fn profile(&self) -> Option<PathBuf> {
            Some(self.dir.path().to_owned())
        }
        fn node(&self) -> PathBuf {
            self.dir.path().join("node")
        }
        fn allowed(&self) -> Value {
            json!({"enabled":false})
        }
        async fn packages(&self, args: Vec<String>, cancel: CancellationToken) -> bool {
            self.calls.lock().unwrap().push(args.join(" "));
            if self.hold {
                cancel.cancelled().await;
                return false;
            }
            if args[0] == "add" {
                pin(self.dir.path(), "0.173.0");
                put(self.dir.path(), "@openai/codex", "0.173.0", "bin/codex.js");
            } else {
                write(&self.dir.path().join("package.json"), &json!({}));
            }
            true
        }
        async fn use_dsh(&self) -> bool {
            self.calls.lock().unwrap().push("dsh".into());
            true
        }
    }
    fn desk(hold: bool) -> (Arc<Desk>, Subtasks) {
        let desk = Arc::new(Desk { dir: tempfile::tempdir().unwrap(), calls: Default::default(), hold });
        let subtasks = Subtasks::default();
        let _ = subtasks.host.set(desk.clone());
        (desk, subtasks)
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn unsupported_subtasks_never_prepare_or_install_a_cli() {
        let (desk, subtasks) = desk(false);
        assert!(!subtasks.available());
        assert_eq!(subtasks.prepare().await.unwrap_err(), SUBTASKS_UNAVAILABLE);
        assert_eq!(subtasks.rpc("runtime/install").unwrap_err(), "unavailable");
        assert!(desk.calls.lock().unwrap().is_empty());
    }

    async fn settled(subtasks: &Subtasks) -> Value {
        while subtasks.changing() {
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        subtasks.status()
    }

    // tests/runtime-management.test.mjs:20–57.
    #[cfg(not(windows))]
    #[tokio::test]
    async fn the_cli_is_prepared_and_removed_through_the_profile() {
        let (desk, subtasks) = desk(false);
        assert_eq!(subtasks.rpc("runtime/remove").unwrap_err(), "unavailable");
        let active = Active::new(&subtasks.active);
        assert_eq!(subtasks.rpc("runtime/install").unwrap_err(), "active-tasks");
        drop(active);
        assert_eq!(subtasks.rpc("runtime/status").unwrap()["installable"], true);
        assert_eq!(subtasks.rpc("runtime/install").unwrap()["phase"], "installing");
        assert!(subtasks.prepare().await.unwrap_err().contains("is being changed"));
        let done = settled(&subtasks).await;
        assert_eq!((&done["phase"], &done["codexVersion"], &done["installable"]),
            (&json!("done"), &json!("0.173.0"), &json!(false)));
        assert_eq!(subtasks.rpc("runtime/install").unwrap_err(), "unavailable");
        subtasks.rpc("runtime/remove").unwrap();
        assert_eq!(settled(&subtasks).await["installed"], false);
        assert_eq!(*desk.calls.lock().unwrap(), [
            "add --save-exact --ignore-scripts dsh-codex-subtask-cli@npm:@openai/codex@latest",
            "dsh",
            "remove dsh-codex-subtask-cli",
        ]);
    }

    // tests/runtime-management.test.mjs:78–95.
    #[cfg(not(windows))]
    #[tokio::test]
    async fn one_change_runs_at_a_time_and_an_installation_can_be_cancelled() {
        let (_desk, subtasks) = desk(true);
        subtasks.rpc("runtime/install").unwrap();
        assert_eq!(subtasks.rpc("runtime/install").unwrap_err(), "busy");
        subtasks.rpc("runtime/cancel").unwrap();
        assert_eq!(settled(&subtasks).await["phase"], "cancelled");
    }

    // tests/subagent-runtime.test.mjs:14–45,79–86.
    #[cfg(unix)]
    #[tokio::test]
    async fn preparation_asks_the_pinned_program_itself() {
        use std::os::unix::fs::PermissionsExt;
        let (desk, subtasks) = desk(false);
        assert!(subtasks.prepare().await.unwrap_err().contains("not prepared"));
        pin(desk.dir.path(), "0.173.0");
        put(desk.dir.path(), "@openai/codex", "0.173.0", "bin/codex.js");
        let answers = |version: &str, help: &str| {
            let script = format!(
                "#!/bin/sh\nshift\ncase \"$*\" in\n--version) echo 'codex-cli {version}';;\n'app-server --help') echo '{help}';;\n*) exit 1;;\nesac\n"
            );
            let path = desk.node();
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        assert!(subtasks.prepare().await.unwrap_err().contains("incomplete"));
        for (help, transport) in [("--listen <URL>", "--listen stdio://"), ("--stdio", "--stdio")] {
            answers("0.173.0", help);
            let argv = subtasks.prepare().await.unwrap();
            assert_eq!(argv[0], desk.node().to_string_lossy());
            assert!(argv[1].ends_with("dsh-codex-subtask-cli/bin/codex.js"));
            assert_eq!(argv[2..].join(" "),
                format!("app-server {transport} -c features.apps=false -c features.plugins=false"));
        }
        for (version, help) in [("0.172.0", "--stdio"), ("0.173.0", "unsupported")] {
            answers(version, help);
            assert!(subtasks.prepare().await.unwrap_err().contains("incomplete"));
        }
    }

    /// Ending the child ends what it started, and the host learns of the exit.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_stopped_child_takes_its_group_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("pid");
        let child = spawn(CodexSpawnSpec {
            argv: ["/bin/sh", "-c", "sleep 60 & echo $! > \"$NOTE\"; trap '' TERM; wait; wait"].map(str::to_owned).into(),
            cwd: dir.path().to_string_lossy().into_owned(),
            env: BTreeMap::from([("NOTE".to_owned(), note.to_string_lossy().into_owned())]),
            stdio: CodexStdioSpec::default(),
            grace_ms: GRACE_MS as f64,
        }).unwrap();
        let inner = loop {
            if let Some(pid) = std::fs::read_to_string(&note).ok().and_then(|text| text.trim().parse::<i32>().ok()) {
                break pid;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        };
        assert!(!child.control.wait_for_exit(Some(Duration::from_millis(20))).await.unwrap());
        child.control.terminate();
        assert!(child.control.wait_for_exit(Some(Duration::from_secs(5))).await.unwrap());
        let gone = async {
            while rustix::process::test_kill_process(rustix::process::Pid::from_raw(inner).unwrap()).is_ok() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), gone).await.unwrap();
    }

    /// A stand-in for `codex app-server`: it writes down its environment and
    /// every request, and answers one task. `hang` never finishes the task.
    const STAND_IN: &str = r#"
env > "$CODEX_HOME/env"; printf '%s\n' "$0" "$@" > "$CODEX_HOME/argv"
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$CODEX_HOME/requests"
  id=$(printf '%s' "$line" | sed -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/')
  case "$line" in
    *'"method":"initialize"'*|*'"method":"account/login/start"'*) echo "{\"id\":$id,\"result\":{}}";;
    *'"method":"thread/start"'*) echo "{\"id\":$id,\"result\":{\"model\":\"gpt-6-luna\",\"thread\":{\"id\":\"t\",\"ephemeral\":true}}}";;
    *'"method":"turn/start"'*)
      echo "{\"id\":$id,\"result\":{\"turn\":{\"id\":\"u\"}}}"
      [ "$1" = hang ] && continue
      echo '{"method":"item/completed","params":{"threadId":"t","turnId":"u","item":{"type":"agentMessage","text":"found it","phase":"final_answer"}}}'
      echo '{"method":"turn/completed","params":{"threadId":"t","turn":{"id":"u","status":"completed","error":null}}}';;
  esac
done
"#;

    #[cfg(unix)]
    async fn stand_in(home: &Path, mode: &str) -> RunningSubtask {
        let (_, accounts) = crate::accounts::tests::setup(u64::MAX).await;
        let access = accounts.active().await.unwrap();
        let account = Pinned { accounts, access: tokio::sync::Mutex::new(access) };
        let thread = policy(&Value::Null, "read-only", &json!({"model":"gpt-6-luna"})).unwrap();
        let task = Subtask {
            prompt: vec!["look around".into()],
            cwd: home.to_string_lossy().into_owned(),
            parent: "p".into(),
            route: Value::Null,
            sandbox: "read-only".into(),
            options: json!({}),
            cancel: CancellationToken::new(),
        };
        let argv = ["/bin/sh", "-c", STAND_IN, "app-server", mode].map(str::to_owned).into();
        let stop = AbortController::new();
        let run = launch(argv, home, thread, account, &task, &stop).await.unwrap();
        RunningSubtask { run, _active: Active::new(&Default::default()), _stop: stop }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_task_runs_in_the_child_and_its_token_stays_on_the_wire() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir(&home).unwrap();
        let output = stand_in(&home, "answer").await.finish(CancellationToken::new()).await;
        assert_eq!(output.output, [ContentBlock::text("found it")]);
        let read = |name: &str| std::fs::read_to_string(home.join(name)).unwrap();
        let requests = read("requests");
        let sent: Vec<Value> = requests.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let login = sent.iter().find(|row| row["method"] == "account/login/start").unwrap();
        let token = login["params"]["accessToken"].as_str().unwrap();
        assert!(token.ends_with(".old"));
        assert!(!read("env").contains(token) && !read("argv").contains(token));
        assert_eq!(requests.matches(token).count(), 1);
        let thread = sent.iter().find(|row| row["method"] == "thread/start").unwrap();
        assert_eq!((&thread["params"]["sandbox"], &thread["params"]["approvalPolicy"]), (&json!("read-only"), &json!("never")));
        assert!(requests.contains("look around"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_cancelled_task_ends_its_process() {
        let dir = tempfile::tempdir().unwrap();
        let running = stand_in(dir.path(), "hang").await;
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            stop.cancel();
        });
        let output = tokio::time::timeout(Duration::from_secs(5), running.finish(cancel)).await.unwrap();
        assert_eq!(output.stop_reason, dsh_subagent_subagent_codex::units::u041b::SubagentStopReason::Aborted);
    }
}
