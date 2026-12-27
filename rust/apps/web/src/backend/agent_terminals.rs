//! Host side of the plugins' `terminalController` service: the terminals a
//! plugin opens for the Agent are the ones the sidebar shows.
//!
//! The worker holds one handle per opened terminal and drops it when its own
//! object is collected, so a closed or handed-over terminal stays readable for
//! as long as the plugin can still ask about it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use dsh_api_terminal_controller::units::u004b::agent::{
    AgentTerminal, AgentTerminalError, AgentTerminalErrorCode, AgentTerminalHandle,
    AgentTerminalRequest,
};
use dsh_api_terminal_controller::units::u004b::signal::CancelToken;
use dsh_api_terminal_controller::units::u004b::terminal::TerminalScreenMark;
use dsh_api_terminal_controller::units::u004b::types::{
    SandboxExecutionPolicy, SubprocessTerminalSignal, TerminalProcessState, TerminalScreenRequest,
};
use dsh_boot_app_boot::units::u093a::remote_service_bridge::RemoteServiceBridge;
use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{BrowserBackend, RemoteFailure, terminal_failure};

const PREFIX: &str = "terminalController/";

struct Held {
    terminal: Arc<AgentTerminalHandle>,
    marks: HashMap<u64, TerminalScreenMark>,
    released: bool,
}

/// Every Agent terminal the plugin worker holds.
pub(super) struct AgentTerminals {
    backend: Weak<BrowserBackend>,
    held: Mutex<HashMap<u64, Held>>,
    waits: Mutex<HashMap<String, CancelToken>>,
    next: AtomicU64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenRequest {
    title: String,
    cwd: Option<String>,
    cols: usize,
    rows: usize,
    policy: SandboxExecutionPolicy,
    #[serde(default)]
    preferred_shells: Vec<String>,
    env: Option<std::collections::BTreeMap<String, String>>,
}

/// Removes a cancellable wait once its call ends.
struct Wait<'a> {
    owner: &'a AgentTerminals,
    id: Option<String>,
    token: CancelToken,
}

impl Drop for Wait<'_> {
    fn drop(&mut self) {
        if let Some(id) = &self.id {
            self.owner.waits.lock().expect("terminal waits poisoned").remove(id);
        }
    }
}

fn field<T: DeserializeOwned>(params: &Value, name: &str) -> Result<T, String> {
    T::deserialize(&params[name]).map_err(|error| format!("terminalController {name}: {error}"))
}

fn remote_error(failure: RemoteFailure) -> String {
    json!({ "code": failure.code, "message": failure.message, "data": failure.details }).to_string()
}

fn refusal(error: AgentTerminalError) -> String {
    let code = match error.code {
        AgentTerminalErrorCode::UserControl => "user-control",
        AgentTerminalErrorCode::NotRunning => "not-running",
        AgentTerminalErrorCode::Unavailable => "unavailable",
    };
    json!({ "code": code, "message": error.message }).to_string()
}

fn gone() -> String {
    refusal(AgentTerminalError::new(AgentTerminalErrorCode::Unavailable, "The terminal was closed"))
}

impl AgentTerminals {
    fn new(backend: &Arc<BrowserBackend>) -> Self {
        Self {
            backend: Arc::downgrade(backend),
            held: Mutex::default(),
            waits: Mutex::default(),
            next: AtomicU64::new(1),
        }
    }

    fn wait(&self, params: &Value) -> Wait<'_> {
        let id = params["wait"].as_str().map(str::to_owned);
        let token = CancelToken::new();
        if let Some(id) = &id {
            self.waits.lock().expect("terminal waits poisoned").insert(id.clone(), token.clone());
        }
        Wait { owner: self, id, token }
    }

    fn terminal(&self, params: &Value) -> Result<Arc<AgentTerminalHandle>, String> {
        let handle: u64 = field(params, "handle")?;
        let held = self.held.lock().expect("agent terminals poisoned");
        held.get(&handle).map(|held| held.terminal.clone()).ok_or_else(gone)
    }

    async fn open(&self, params: &Value) -> Result<Value, String> {
        let backend = self.backend.upgrade().ok_or("the terminal host stopped")?;
        let wait = self.wait(params);
        let session: String = field(params, "agentId")?;
        let request: OpenRequest = field(params, "request")?;
        backend
            .refresh_terminal_working_directory(&session)
            .await
            .map_err(remote_error)?;
        let terminal = backend
            .terminals
            .open_for_agent(
                &session,
                AgentTerminalRequest {
                    title: request.title,
                    cwd: request.cwd,
                    cols: request.cols,
                    rows: request.rows,
                    policy: request.policy,
                    preferred_shells: request.preferred_shells,
                    env: request.env,
                },
                &wait.token,
            )
            .await
            .map_err(|error| remote_error(terminal_failure(error)))?;
        let handle = self.next.fetch_add(1, Ordering::Relaxed);
        let reply = json!({ "handle": handle, "id": terminal.id(), "pid": terminal.pid() });
        self.held.lock().expect("agent terminals poisoned").insert(
            handle,
            Held { terminal, marks: HashMap::new(), released: false },
        );
        Ok(reply)
    }

    async fn operate(&self, method: &str, params: &Value) -> Result<Value, String> {
        let terminal = self.terminal(params)?;
        match method {
            "changed" => {
                let wait = self.wait(params);
                let after = field(params, "after")?;
                terminal.changed(after, &wait.token).await.map(Value::from).map_err(|error| error.0)
            }
            "write" => {
                let data: String = field(params, "data")?;
                terminal.write(&data).await.map_err(refusal)?;
                Ok(Value::Null)
            }
            "drain" => {
                terminal.drain().await;
                Ok(Value::Null)
            }
            "inspectForeground" => Ok(json!(terminal.inspect_foreground().await?)),
            "signal" => {
                let signal: SubprocessTerminalSignal = field(params, "signal")?;
                terminal.signal(signal).await.map(Value::from).map_err(refusal)
            }
            "close" => {
                terminal.close().await.map_err(refusal)?;
                Ok(Value::Null)
            }
            other => Err(format!("unknown terminal operation {other}")),
        }
    }

    async fn screen(&self, method: &str, params: &Value) -> Result<Value, String> {
        let backend = self.backend.upgrade().ok_or("the terminal host stopped")?;
        let (session, id): (String, String) = (field(params, "agentId")?, field(params, "id")?);
        let failed = |error| remote_error(terminal_failure(error));
        if method == "inspectActivity" {
            let activity = backend.terminals.inspect_activity(&session, &id).await;
            return activity.map(|activity| json!(activity)).map_err(failed);
        }
        let request: TerminalScreenRequest = field(params, "request")?;
        let page = backend.terminals.read_screen(&session, &id, request).await;
        page.map(|page| json!(page)).map_err(failed)
    }

    /// Reads that rc.4 answers directly. None of them waits for the worker.
    fn read(&self, method: &str, params: &Value) -> Result<Value, String> {
        let terminal = self.terminal(params)?;
        let handle: u64 = field(params, "handle")?;
        let mut held = self.held.lock().expect("agent terminals poisoned");
        let held = held.get_mut(&handle).ok_or_else(gone)?;
        match method {
            "info" => Ok(json!(terminal.info())),
            "revision" => Ok(json!(terminal.revision())),
            "read" => {
                let request: TerminalScreenRequest = field(params, "request")?;
                terminal.read(request).map(|page| json!(page)).map_err(refusal)
            }
            "mark" => {
                let mark = terminal.mark().map_err(refusal)?;
                let id = self.next.fetch_add(1, Ordering::Relaxed);
                held.marks.insert(id, mark);
                Ok(json!(id))
            }
            "markLines" => {
                let mark: u64 = field(params, "mark")?;
                let rendered = held.marks.get_mut(&mark).ok_or_else(gone)?.lines().map_err(refusal)?;
                Ok(json!({ "lines": rendered.lines, "truncated": rendered.truncated }))
            }
            "markDispose" => {
                if let Some(mut mark) = held.marks.remove(&field(params, "mark")?) {
                    mark.dispose();
                }
                Ok(Value::Null)
            }
            "release" => {
                held.released = true;
                terminal.release();
                Ok(Value::Null)
            }
            other => Err(format!("terminalController {other} cannot be called synchronously")),
        }
    }

    /// The plugins that opened these terminals are gone; the person keeps them.
    fn hand_over(&self) {
        for (_, wait) in self.waits.lock().expect("terminal waits poisoned").drain() {
            wait.abort("the plugin worker stopped");
        }
        for (_, held) in self.held.lock().expect("agent terminals poisoned").drain() {
            if !held.released {
                held.terminal.release();
            }
        }
    }
}

#[async_trait::async_trait]
impl JsHostServiceHandler for AgentTerminals {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        match method {
            "open" => self.open(&params).await,
            "readScreen" | "inspectActivity" => self.screen(method, &params).await,
            "cancel" => {
                let wait: String = field(&params, "wait")?;
                if let Some(wait) = self.waits.lock().expect("terminal waits poisoned").get(&wait) {
                    wait.abort("the plugin stopped waiting");
                }
                Ok(Value::Null)
            }
            "forget" => {
                let handle: u64 = field(&params, "handle")?;
                self.held.lock().expect("agent terminals poisoned").remove(&handle);
                Ok(Value::Null)
            }
            _ => self.operate(method, &params).await,
        }
        .map(Some)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        Some(self.read(service.strip_prefix(PREFIX)?, params))
    }

    fn worker_exited(&self) {
        self.hand_over();
    }

    fn worker_suspended(&self) {
        self.hand_over();
    }

    /// The plugin's list of open terminals lives in the worker.
    fn idle_pin(&self) -> Option<String> {
        let held = self.held.lock().expect("agent terminals poisoned");
        held.values()
            .any(|held| {
                !held.released
                    && !held.terminal.browser_terminal().screen_released()
                    && held.terminal.info().state == TerminalProcessState::Running
            })
            .then(|| "an agent terminal is open".to_owned())
    }
}

/// Answer the booted profile's plugins from this backend's terminals.
pub(super) fn connect(backend: &Arc<BrowserBackend>, services: &WeakServices) {
    if let Some(bridge) = services.get::<RemoteServiceBridge>("terminalController") {
        bridge.install_terminals(Arc::new(AgentTerminals::new(backend)));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    async fn until(terminals: &AgentTerminals, handle: &Value, text: &str) {
        let request = json!({ "offset": 0, "count": 50, "maxBytes": 4096 });
        for _ in 0..200 {
            let page = terminals.read("read", &json!({ "handle": handle, "request": request })).unwrap();
            if page["text"].as_str().unwrap().contains(text) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("the screen never showed {text}");
    }

    /// The terminal a plugin opens is the Session's own sidebar terminal, and
    /// the person keeps it when the plugins stop.
    #[tokio::test]
    async fn a_plugins_terminal_is_the_one_the_sidebar_shows() {
        let (backend, session, root) = super::super::tests::backend_with_session().await;
        let terminals = AgentTerminals::new(&backend);
        let opened = terminals
            .open(&json!({ "agentId": session, "request": {
                "title": " dev server ", "cols": 80, "rows": 24, "preferredShells": ["sh"], "env": { "PS1": "ready> " },
                "policy": { "mode": "danger-full-access", "workspaceRoot": root },
            }}))
            .await
            .unwrap();
        let handle = &opened["handle"];
        let listed = backend.terminals.list(&session);
        assert_eq!((listed.len(), listed[0].title.as_str()), (1, "dev server"));
        assert_eq!(opened["id"], json!(listed[0].id));
        assert!(terminals.idle_pin().is_some());

        let typed = json!({ "handle": handle, "data": "echo $((40 + 2))-done\r" });
        terminals.operate("write", &typed).await.unwrap();
        until(&terminals, handle, "42-done").await;
        let mark = terminals.read("mark", &json!({ "handle": handle })).unwrap();
        let lines = terminals.read("markLines", &json!({ "handle": handle, "mark": mark })).unwrap();
        assert_eq!(lines["truncated"], false);

        terminals.worker_exited();
        assert!(terminals.idle_pin().is_none());
        assert_eq!(json!(backend.terminals.list(&session)[0].control), "user");
        let refused = terminals.read("info", &json!({ "handle": handle })).unwrap_err();
        assert!(refused.contains("\"unavailable\""), "{refused}");
        backend.terminals.close(&session, &listed[0].id).await.unwrap();
        let _ = std::fs::remove_dir_all(root);
    }
}
