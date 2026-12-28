//! Host side of the worker's rc.3 `connection`, `connection.authentication`,
//! `hmr` and `shellEnv` services.
//!
//! `authenticate`, `admit` and `createPeer` return their value directly in
//! rc.3. The worker asks the Host's own login methods through the blocking
//! channel and then asks its own, so no call here waits for the worker while
//! the worker waits for it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use dsh_boot_hmr::units::u100a::{HMR_SERVICE, Hmr, Watcher};
use dsh_client_connection::units::u139b::ConnectionInteractions;
use dsh_client_connection::{
    ConnectionAuthentication, HostAuthenticationProvider, HostAuthenticationRegistration,
    HostConnectionService, HostPeer, HostPeerAdmission,
};
use dsh_client_connection_trust::ConnectionTrustRequest;
use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::{JsHostServiceHandler, NodeJsBridge};
use dsh_host_webserver::units::u007c::WebServer;
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::tokio;
use dsh_prelude::uuid::Uuid;
use dsh_shell_shell::units::u109b::ManagedEnvironment;
use dsh_shell_shell_env::units::u114a::{RESERVED, ShellEnvironment};

use super::sandbox_factories::LaunchFacts;

/// Longest a web request waits for the plugins' login methods.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(5);

const LOOPBACK_HEADER: &str = "x-dsh-plugin-loopback";

pub(super) struct ConnectionBridgeHandler {
    services: WeakServices,
    bridge: Weak<NodeJsBridge>,
    seat: Mutex<Option<LoginSeat>>,
    watchers: tokio::sync::Mutex<HashMap<String, Watcher>>,
    loopback: Mutex<Option<(HostAuthenticationRegistration, String)>>,
}

struct LoginSeat {
    registration: HostAuthenticationRegistration,
    login: Arc<WorkerLogin>,
}

impl ConnectionBridgeHandler {
    pub(super) fn new(services: WeakServices, bridge: &Arc<NodeJsBridge>) -> Self {
        Self {
            services,
            bridge: Arc::downgrade(bridge),
            seat: Mutex::new(None),
            watchers: tokio::sync::Mutex::default(),
            loopback: Mutex::new(None),
        }
    }

    fn connection(&self) -> Result<Arc<HostConnectionService>, String> {
        self.services
            .get("connection")
            .ok_or_else(|| "connection is not running".to_owned())
    }

    fn hmr(&self) -> Result<Arc<Hmr>, String> {
        self.services.get(HMR_SERVICE).ok_or_else(|| "HMR is disposed".to_owned())
    }

    /// Seat the worker's login methods behind the Host's own.
    fn attach(&self, fn_id: &str) -> Result<Value, String> {
        let browser = self.connection()?.browser_peer();
        let authentication = self
            .services
            .get::<ConnectionAuthentication>("connection.authentication")
            .ok_or("connection.authentication is not running")?;
        let login = Arc::new(WorkerLogin {
            bridge: self.bridge.clone(),
            fn_id: fn_id.to_owned(),
            browser,
            peers: Mutex::default(),
        });
        let mut seat = self.seat.lock().unwrap();
        // A restarted worker attaches again; its earlier seat answers nothing.
        drop(seat.take());
        *seat = Some(LoginSeat {
            registration: authentication.register(login.clone()),
            login,
        });
        Ok(Value::Null)
    }

    /// Where the worker sends its own `/api` calls, and the login they carry.
    /// The value is random per process and leaves it only on that connection.
    fn loopback(&self) -> Result<Value, String> {
        let server = self
            .services
            .get::<WebServer>("webServer")
            .ok_or("connection: in-process API calls require a WebServer")?;
        let port = server.port().ok_or("connection: the WebServer is not listening yet")?;
        let connection = self.connection()?;
        let mut loopback = self.loopback.lock().unwrap();
        let (_, value) = loopback.get_or_insert_with(|| {
            let value = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
            let login = Arc::new(LoopbackLogin { value: value.clone(), peer: connection.browser_peer() });
            (connection.authentication().register(login), value)
        });
        let host = match server.host() {
            "0.0.0.0" => "127.0.0.1".to_owned(),
            "::" => "[::1]".to_owned(),
            host if host.contains(':') => format!("[{host}]"),
            host => host.to_owned(),
        };
        Ok(json!({
            "origin": format!("{}//{host}:{port}", server.protocol()),
            "header": LOOPBACK_HEADER,
            "value": value,
        }))
    }

    /// The Host's own decision for one request. `trust` also applies the
    /// Host/Origin check, as `connection.admit` does.
    fn admit(&self, params: &Value) -> Result<Value, String> {
        let connection = self.connection()?;
        let request = trust_request(params);
        if params["trust"] == true {
            let server = self.services.get::<WebServer>("webServer");
            let (host, protocol) = server
                .as_deref()
                .map_or((None, "http:"), |server| (Some(server.host()), server.protocol()));
            if !connection.is_trusted(&request, host, protocol) {
                return Ok(json!({ "rejection": 403 }));
            }
        }
        let skip = self.seat.lock().unwrap().as_ref().map(|seat| seat.registration.id());
        Ok(match connection.authentication().authenticate_except(&request, skip) {
            HostPeerAdmission::Peer(peer) => json!({ "peer": {
                "id": peer.id(),
                "principal": peer.principal(),
                "interactions": interactions_name(peer.interactions()),
            } }),
            HostPeerAdmission::Rejection(status) => json!({ "rejection": status }),
        })
    }

    async fn run_exclusive(&self, params: &Value) -> Result<Value, String> {
        let fn_id = required(params, "fnId")?;
        let bridge = self.bridge.upgrade().ok_or("the plugin bridge stopped")?;
        self.hmr()?
            .run_exclusive(async {
                bridge
                    .call_worker_function(fn_id, Vec::new(), None)
                    .await
                    .map_err(|(message, _)| dsh_prelude::anyhow::Error::msg(message))
            })
            .await
            .map_err(|error| error.to_string())
    }

    async fn reconcile_profile(&self, params: &Value) -> Result<Value, String> {
        let required = params["requiredIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let result = self
            .hmr()?
            .reconcile_in_transaction(&required)
            .await
            .map_err(|error| format!("{error:#}"))?;
        let mut answer = json!({
            "warnings": result.warnings,
            "pending": result.pending.iter().map(|module| json!({
                "url": url::Url::from_file_path(&module.file)
                    .map_or_else(|()| module.file.display().to_string(), String::from),
                "reason": module.reason.to_string(),
            })).collect::<Vec<_>>(),
        });
        if let Some(reason) = result.restart_reason {
            answer["restartReason"] = json!(reason.to_string());
        }
        Ok(answer)
    }

    async fn watch_config(&self, params: &Value) -> Result<Value, String> {
        let fn_id = required(params, "fnId")?.to_owned();
        let bridge = self.bridge.clone();
        let refresh = {
            let fn_id = fn_id.clone();
            move || {
                let (bridge, fn_id) = (bridge.clone(), fn_id.clone());
                async move {
                    let Some(bridge) = bridge.upgrade() else { return Ok(()) };
                    bridge
                        .call_worker_function(&fn_id, Vec::new(), None)
                        .await
                        .map(|_| ())
                        .map_err(|(message, _)| dsh_prelude::anyhow::Error::msg(message))
                }
            }
        };
        let watcher = self
            .hmr()?
            .watch_config(required(params, "path")?.into(), Duration::from_secs(1), refresh)
            .await
            .map_err(|error| error.to_string())?;
        self.watchers.lock().await.insert(fn_id, watcher);
        Ok(Value::Null)
    }
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for ConnectionBridgeHandler {
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        Some(match service {
            "connection/facts" => self.connection().map(|connection| {
                json!({
                    "browserPeerId": connection.browser_peer().id(),
                    "allowsRemoteAuthorities": connection.allows_remote_authorities(),
                    "trustedHosts": connection.trusted_hosts(),
                })
            }),
            "connection/admit" => self.admit(params),
            "connection/loopback" => self.loopback(),
            "connection/authentication/attach" => {
                required(params, "fnId").and_then(|fn_id| self.attach(fn_id))
            }
            _ => return None,
        })
    }

    /// The exited worker's login methods and watches end with it.
    fn worker_exited(&self) {
        drop(self.seat.lock().unwrap().take());
        if let Ok(mut watchers) = self.watchers.try_lock() {
            watchers.clear();
        }
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        match service {
            "connection/authentication/detach" => {
                // A newer worker may already hold the seat.
                let mut seat = self.seat.lock().unwrap();
                if seat.as_ref().is_some_and(|seat| params["fnId"] == seat.login.fn_id.as_str()) {
                    drop(seat.take());
                }
                Ok(Some(Value::Null))
            }
            "connection/peer/dispose" => {
                let login = self.seat.lock().unwrap().as_ref().map(|seat| seat.login.clone());
                if let Some(login) = login {
                    login.dispose(required(&params, "id")?);
                }
                Ok(Some(Value::Null))
            }
            "hmr/runExclusive" => self.run_exclusive(&params).await.map(Some),
            "hmr/reconcileProfile" => self.reconcile_profile(&params).await.map(Some),
            "hmr/watchConfig" => self.watch_config(&params).await.map(Some),
            "hmr/unwatchConfig" => {
                let watcher = self.watchers.lock().await.remove(required(&params, "fnId")?);
                if let Some(watcher) = watcher {
                    watcher.close().await;
                }
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }
}

/// Admits the worker's own in-process API calls as the owner.
struct LoopbackLogin {
    value: String,
    peer: Arc<HostPeer>,
}

impl HostAuthenticationProvider for LoopbackLogin {
    fn authenticate(
        &self,
        request: &ConnectionTrustRequest,
    ) -> Result<Option<Arc<HostPeer>>, String> {
        let admitted = request.header(LOOPBACK_HEADER).is_some_and(|given| {
            // Every byte is compared, so timing tells nothing about the value.
            given.len() == self.value.len()
                && given.bytes().zip(self.value.bytes()).fold(0, |seen, (a, b)| seen | (a ^ b)) == 0
        });
        Ok(admitted.then(|| self.peer.clone()))
    }
}

/// Asks the worker's registered login methods about one web request.
struct WorkerLogin {
    bridge: Weak<NodeJsBridge>,
    fn_id: String,
    browser: Arc<HostPeer>,
    /// Peers a login method returned, so one login keeps one Peer.
    peers: Mutex<HashMap<String, Arc<HostPeer>>>,
}

impl WorkerLogin {
    fn peer(&self, facts: &Value) -> Result<Arc<HostPeer>, String> {
        let id = facts["id"].as_str().ok_or("a login method returned a Peer without an id")?;
        if id == self.browser.id() {
            return Ok(self.browser.clone());
        }
        let mut peers = self.peers.lock().unwrap();
        if let Some(peer) = peers.get(id) {
            return Ok(peer.clone());
        }
        let interactions = match facts["interactions"].as_str() {
            Some("answer") => ConnectionInteractions::Answer,
            _ => ConnectionInteractions::None,
        };
        let peer = Arc::new(HostPeer::with_id(id, facts["principal"].clone(), interactions));
        peers.insert(id.to_owned(), peer.clone());
        Ok(peer)
    }

    fn dispose(&self, id: &str) {
        let peer = self.peers.lock().unwrap().remove(id);
        if let Some(peer) = peer {
            peer.dispose();
        }
    }
}

impl Drop for WorkerLogin {
    fn drop(&mut self) {
        for peer in self.peers.get_mut().unwrap().values() {
            peer.dispose();
        }
    }
}

impl HostAuthenticationProvider for WorkerLogin {
    fn authenticate(
        &self,
        request: &ConnectionTrustRequest,
    ) -> Result<Option<Arc<HostPeer>>, String> {
        let Some(bridge) = self.bridge.upgrade() else { return Ok(None) };
        let facts = json!({
            "headers": request.headers,
            "method": request.method,
            "url": request.url,
        });
        let runtime = tokio::runtime::Handle::try_current().map_err(|error| error.to_string())?;
        if runtime.runtime_flavor() == tokio::runtime::RuntimeFlavor::CurrentThread {
            return Err("plugin login methods need a multi-threaded runtime".to_owned());
        }
        let answer = tokio::task::block_in_place(|| {
            runtime.block_on(bridge.call_worker_function(&self.fn_id, vec![facts], Some(LOGIN_TIMEOUT)))
        })
        .map_err(|(message, _)| message)?;
        if answer.is_null() { Ok(None) } else { self.peer(&answer).map(Some) }
    }
}

/// Service key of [`PluginShellEnv`].
pub(super) const PLUGIN_SHELL_ENV_KEY: &str = "shellEnv.plugins";

/// The variables plugins add to a model shell call.
pub(super) struct PluginShellEnv {
    bridge: Weak<NodeJsBridge>,
    seat: Mutex<Option<String>>,
}

impl PluginShellEnv {
    pub(super) fn new(bridge: &Arc<NodeJsBridge>) -> Self {
        Self { bridge: Arc::downgrade(bridge), seat: Mutex::new(None) }
    }

    /// Resolve every contribution for one call. An error means a contributor
    /// broke its declaration, so the command must not run.
    pub(super) async fn collect(
        &self,
        execution: Value,
    ) -> Result<ManagedEnvironment, (String, Option<String>)> {
        let seat = self.seat.lock().unwrap().clone();
        let (Some(fn_id), Some(bridge)) = (seat, self.bridge.upgrade()) else {
            return Ok(ManagedEnvironment::new());
        };
        let values = bridge.call_worker_function(&fn_id, vec![execution], Some(LOGIN_TIMEOUT)).await?;
        Ok(values
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(key, value)| Some((key.into(), value.as_str()?.into())))
            .collect())
    }
}

/// Answers `shellEnv/*` from the Host's registry.
pub(super) struct ShellEnvBridgeHandler {
    pub(super) services: WeakServices,
    pub(super) plugins: Arc<PluginShellEnv>,
}

#[dsh_prelude::async_trait]
impl JsHostServiceHandler for ShellEnvBridgeHandler {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn worker_exited(&self) {
        self.plugins.seat.lock().unwrap().take();
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let operation = service.strip_prefix("shellEnv/")?;
        if operation == "attach" {
            return Some(required(params, "fnId").map(|fn_id| {
                *self.plugins.seat.lock().unwrap() = Some(fn_id.to_owned());
                Value::Null
            }));
        }
        let Some(registry) = self.services.get::<ShellEnvironment>("shellEnv") else {
            return Some(Err("shellEnv is not running".to_owned()));
        };
        match operation {
            "describe" => Some(Ok(json!({
                "reserved": RESERVED,
                "variables": registry.list().iter().map(|variable| json!({
                    "key": variable.key,
                    "contributor": variable.contributor,
                    "description": variable.description,
                })).collect::<Vec<_>>(),
            }))),
            "collect" => {
                let launch = LaunchFacts::of(&self.services);
                Some(
                    registry
                        .collect(&launch.execution(params["sessionId"].as_str()))
                        .map(|values| {
                            values
                                .iter()
                                .map(|(key, value)| {
                                    (key.to_string_lossy().into_owned(), json!(value.to_string_lossy()))
                                })
                                .collect()
                        })
                        .map_err(|error| json!({ "code": error.code.as_str(), "message": error.to_string() }).to_string()),
                )
            }
            _ => None,
        }
    }
}

fn required<'a>(params: &'a Value, key: &str) -> Result<&'a str, String> {
    params[key].as_str().ok_or_else(|| format!("{key} is required"))
}

fn interactions_name(interactions: ConnectionInteractions) -> &'static str {
    match interactions {
        ConnectionInteractions::Answer => "answer",
        ConnectionInteractions::None => "none",
    }
}

fn trust_request(params: &Value) -> ConnectionTrustRequest {
    ConnectionTrustRequest {
        headers: params["headers"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, value)| Some((name.to_ascii_lowercase(), value.as_str()?.to_owned())))
            .collect(),
        method: params["method"].as_str().map(str::to_owned),
        url: params["url"].as_str().map(str::to_owned),
        aborted: false,
        socket_destroyed: false,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use dsh_boot_hmr::units::u100a::{ModuleGraph, Reconciliation, Replacement, Runtime};
    use dsh_cordis::js_bridge::{EvalScope, JsBridge as _, JsPluginSpec};
    use dsh_cordis::{Context, Plugin};
    use dsh_prelude::anyhow;
    use std::path::Path;

    struct ProfileRuntime;

    #[dsh_prelude::async_trait]
    impl Runtime for ProfileRuntime {
        async fn loaded_modules(&self) -> anyhow::Result<Option<ModuleGraph>> {
            Ok(Some(ModuleGraph::default()))
        }
        async fn invalidate_manifest(&self, _: &Path) -> anyhow::Result<()> {
            Ok(())
        }
        async fn reconcile(&self, required: &[String], _: &Replacement) -> anyhow::Result<Reconciliation> {
            Ok(Reconciliation { warnings: required.to_vec(), ..Default::default() })
        }
        async fn refresh_path(&self, _: &Path) -> anyhow::Result<()> {
            Ok(())
        }
        async fn reload_modules(&self, _: &Replacement) -> anyhow::Result<()> {
            Ok(())
        }
        async fn request_restart(&self) -> anyhow::Result<()> {
            Ok(())
        }
    }

    struct Fixture {
        runtime: dsh_cordis::Runtime,
        bridge: Arc<NodeJsBridge>,
        connection: Arc<HostConnectionService>,
        hmr: Arc<Hmr>,
        plugins: Arc<PluginShellEnv>,
        directory: tempfile::TempDir,
    }

    struct Services(Arc<HostConnectionService>, Arc<Hmr>);

    #[dsh_prelude::async_trait]
    impl Plugin for Services {
        fn name(&self) -> &'static str {
            "services"
        }

        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("connection", self.0.clone())?;
            ctx.provide("connection.authentication", self.0.authentication())?;
            ctx.provide(HMR_SERVICE, self.1.clone())?;
            ctx.provide("shellEnv", Arc::new(ShellEnvironment::new("/home/.dsh".into())))?;
            Ok(())
        }
    }

    impl Fixture {
        async fn start(source: &str) -> Self {
            let connection = HostConnectionService::new(Vec::new());
            let hmr = Arc::new(Hmr::new(Arc::new(ProfileRuntime)));
            let mut runtime = dsh_cordis::Runtime::new();
            runtime.mount(&Services(connection.clone(), hmr.clone())).await.unwrap();
            let bridge = Arc::new(NodeJsBridge::default());
            bridge.add_host_service_handler(Arc::new(ConnectionBridgeHandler::new(runtime.weak_services(), &bridge)));
            let plugins = Arc::new(PluginShellEnv::new(&bridge));
            bridge.add_host_service_handler(Arc::new(ShellEnvBridgeHandler {
                services: runtime.weak_services(),
                plugins: plugins.clone(),
            }));
            let directory = tempfile::tempdir().unwrap();
            let plugin = directory.path().join("index.mjs");
            std::fs::write(&plugin, source).unwrap();
            let scope = EvalScope {
                service_names: ["connection", "connection.authentication", "hmr", "shellEnv"]
                    .map(str::to_owned)
                    .to_vec(),
                ..EvalScope::default()
            };
            bridge
                .activate_plugin(&JsPluginSpec::new("row", plugin.to_string_lossy()), &scope)
                .await
                .unwrap();
            Self { runtime, bridge, connection, hmr, plugins, directory }
        }

        fn login(&self, token: &str) -> HostPeerAdmission {
            self.connection.authentication().authenticate(&ConnectionTrustRequest {
                headers: [("x-token".to_owned(), token.to_owned())].into(),
                method: Some("GET".to_owned()),
                url: Some("/api/x".to_owned()),
                aborted: false,
                socket_destroyed: false,
            })
        }

        async fn report(&self) -> Value {
            let path = self.directory.path().join("report.json");
            for _ in 0..500 {
                if let Ok(text) = std::fs::read(&path) {
                    return dsh_prelude::serde_json::from_slice(&text).unwrap();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the plugin wrote no report");
        }

        async fn stop(self) {
            self.bridge.shutdown().await.unwrap();
            self.runtime.shutdown().await;
        }
    }

    const REPORT: &str = r#"
import { writeFileSync, renameSync } from 'node:fs';
const report = (value) => {
  const target = new URL('./report.json', import.meta.url);
  const draft = new URL('./report.tmp', import.meta.url);
  writeFileSync(draft, JSON.stringify(value)); renameSync(draft, target);
};
"#;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_plugin_login_method_admits_only_what_it_accepts() {
        let fixture = Fixture::start(&format!("{REPORT}{}", r#"
export const name = 'login-probe';
export function apply(ctx) {
  const owner = ctx.connection.createPeer({ principal: { kind: 'owner' } });
  const guest = ctx.connection.createPeer({ principal: { kind: 'guest', id: 'g' }, interactions: 'none' });
  ctx.get('connection.authentication').register({ authenticate(request) {
    const token = request.headers['x-token'];
    if (token === 'boom') throw new Error('database is down');
    if (token === 'gone') { void owner.dispose(); return undefined; }
    return { good: owner, guest, window: ctx.connection.browserPeer }[token];
  } });
  const admit = (token) => ctx.connection.authentication.authenticate({ headers: { 'x-token': token }, method: 'GET', url: '/api/x' });
  report({
    owner: owner.id, browser: ctx.connection.browserPeer.id,
    same: admit('good').peer === owner, refused: admit('nope'), failed: admit('boom'),
    remote: ctx.connection.allowsRemoteAuthorities, trusted: ctx.connection.trustedHosts,
    invalid: (() => { try { ctx.connection.createPeer({}); } catch (error) { return error.name; } })(),
  });
}
"#)).await;
        let seen = fixture.report().await;
        assert_eq!(seen["same"], true);
        assert_eq!(seen["refused"], json!({ "rejection": 401 }));
        assert_eq!(seen["failed"], json!({ "rejection": 503 }));
        assert_eq!(seen["remote"], false);
        assert_eq!(seen["trusted"], json!(fixture.connection.trusted_hosts()));
        assert_eq!(seen["invalid"], "TypeError");
        assert_eq!(seen["browser"], fixture.connection.browser_peer().id());

        let HostPeerAdmission::Peer(owner) = fixture.login("good") else { panic!("good token refused") };
        assert_eq!(owner.id(), seen["owner"].as_str().unwrap());
        let HostPeerAdmission::Peer(again) = fixture.login("good") else { panic!("good token refused") };
        assert!(Arc::ptr_eq(&owner, &again), "one login keeps one Peer");
        let HostPeerAdmission::Peer(guest) = fixture.login("guest") else { panic!("guest refused") };
        assert_eq!(guest.principal(), &json!({ "kind": "guest", "id": "g" }), "a guest never becomes the owner");
        let HostPeerAdmission::Peer(window) = fixture.login("window") else { panic!("window refused") };
        assert!(Arc::ptr_eq(&window, &fixture.connection.browser_peer()));
        assert!(matches!(fixture.login("nope"), HostPeerAdmission::Rejection(401)));
        assert!(matches!(fixture.login("boom"), HostPeerAdmission::Rejection(503)));

        assert!(matches!(fixture.login("gone"), HostPeerAdmission::Rejection(401)));
        for _ in 0..200 {
            if !owner.is_live() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(!owner.is_live(), "disposing the plugin's Peer ends the Host's");
        assert!(matches!(fixture.login("good"), HostPeerAdmission::Rejection(401)));
        fixture.bridge.shutdown().await.unwrap();
        assert!(
            matches!(fixture.login("window"), HostPeerAdmission::Rejection(401)),
            "login methods end with their process instead of failing every visitor"
        );
        fixture.stop().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn hmr_runs_one_plugin_transaction_at_a_time() {
        let fixture = Fixture::start(&format!("{REPORT}{}", r#"
export const name = 'hmr-probe';
export function apply(ctx) {
  const hmr = ctx.get('hmr');
  const text = async (operation) => { try { return { value: await operation() }; } catch (error) { return { error: error.message, mine: error.mine }; } };
  void (async () => {
    let running = 0, peak = 0;
    const slow = () => hmr.runExclusive(async () => { peak = Math.max(peak, ++running); await new Promise((r) => setTimeout(r, 30)); running--; });
    await Promise.all([slow(), slow(), slow()]);
    report({
      peak,
      outside: await text(() => hmr.reconcileProfile(['a'])),
      inside: await text(() => hmr.runExclusive(() => hmr.reconcileProfile(['a']))),
      nested: await text(() => hmr.runExclusive(() => hmr.runExclusive(async () => 1))),
      thrown: await text(() => hmr.runExclusive(async () => { throw Object.assign(new Error('mine'), { mine: true }); })),
      after: await text(() => hmr.runExclusive(async () => 'free')),
    });
  })();
}
"#)).await;
        assert_eq!(fixture.report().await, json!({
            "peak": 1,
            "outside": { "error": "HMR profile reconciliation must run inside runExclusive" },
            "inside": { "value": { "warnings": ["a"], "pending": [] } },
            "nested": { "error": "HMR transactions cannot be nested" },
            "thrown": { "error": "mine", "mine": true },
            "after": { "value": "free" },
        }));
        // The plugin held the Host's own lock, which is free again.
        fixture.hmr.run_exclusive(async { Ok(()) }).await.unwrap();
        fixture.stop().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn plugin_shell_variables_reach_the_command_they_were_resolved_for() {
        let fixture = Fixture::start(&format!("{REPORT}{}", r#"
export const name = 'env-probe';
export function apply(ctx) {
  const env = ctx.get('shellEnv');
  const attempt = (name, variables) => { try { env.register({ name, variables, resolve: () => ({}) }); } catch (error) { return error.message; } };
  env.register({
    name: 'mine', variables: { DSH_CALL: { description: 'the call' } },
    resolve: (execution) => execution.args?.leak ? { DSH_OTHER: 'x' } : { DSH_CALL: execution.callId ?? 'direct' },
  });
  report({
    collected: env.collect({}), listed: env.list(),
    twice: attempt('mine', {}), reserved: attempt('b', { DSH_HOME: { description: 'x' } }),
    taken: attempt('c', { DSH_CALL: { description: 'x' } }), invalid: attempt('d', { PATH: { description: 'x' } }),
  });
}
"#)).await;
        assert_eq!(fixture.report().await, json!({
            "collected": { "DSH_CALL": "direct", "DSH_HOME": "/home/.dsh", "DSH_SHELL": "1" },
            "listed": [{ "contributor": "mine", "description": "the call", "key": "DSH_CALL" }],
            "twice": "bash env contributor \"mine\" is already registered",
            "reserved": "bash env contributor \"b\" cannot own reserved key \"DSH_HOME\"",
            "taken": "bash env key \"DSH_CALL\" is already owned by contributor \"mine\"; contributor \"c\" cannot also own it",
            "invalid": "bash env contributor \"d\" declared invalid key \"PATH\"",
        }));
        let values = fixture.plugins.collect(json!({ "callId": "call-7", "args": {} })).await.unwrap();
        assert_eq!(values, ManagedEnvironment::from([("DSH_CALL".into(), "call-7".into())]));
        let (message, code) =
            fixture.plugins.collect(json!({ "args": { "leak": true } })).await.unwrap_err();
        assert!(message.contains("undeclared key \"DSH_OTHER\""), "{message}");
        assert_eq!(code.as_deref(), Some("SHELL_ENV_CONTRIBUTION_INVALID"));
        fixture.stop().await;
    }
}
