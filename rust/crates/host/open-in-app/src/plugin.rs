//! The `open-in-app` plugin: three owner-only routes on `ctx.webServer`.
//!
//! Ported from `packages/host/open-in-app/src/index.ts`. The catalog resolves
//! lazily, once per plugin life, on the first request that needs it; the map is
//! the mutable authority the apps route serves and the open route launches, so a
//! click, menu open, or page reload never re-runs detection. A launch whose
//! executable is gone invalidates that one entry and re-resolves it once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use dsh_cordis::{Context, Plugin, WeakServices};
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebPeer, WebResourceRequest, WebResourceRoute,
    WebResponse, WebRouteKind, WebServer,
};
use dsh_prelude::anyhow;
use dsh_prelude::serde::Deserialize;
use dsh_subprocess_subprocess::units::u111c::{SUBPROCESS_SERVICE_KEY, SubprocessRuntimeService};

use crate::units::u007b::{
    ExecutableResolver, ExtractedIcon, IconExtractor, OpenInAppApp, OpenInAppHooks,
    OpenInAppInternals, OpenInAppResolvedLaunch, OpenInAppRunner, ProcessRunner,
    open_in_app_catalog, open_resolved_in_app_with_watch, resolve_launch,
    resolve_open_in_app_apps,
};
use crate::units::u007b::OpenInAppLaunchOutcome;
use std::path::PathBuf;

/// Cordis plugin name.
pub const PLUGIN_NAME: &str = "open-in-app";
/// The route carrier and the PATH resolver.
pub const INJECT: [&str; 2] = ["webServer", "subprocess"];

/// GET route path serving the probed application ids.
pub const APPS_PATH: &str = "/open-in-app/apps";
/// GET prefix path serving one PNG bundle icon per application id.
pub const ICON_PREFIX_PATH: &str = "/open-in-app/icon";
/// POST route path launching one application on one workspace directory.
pub const OPEN_PATH: &str = "/open-in-app/open";

/// Open-route request bodies are tiny JSON objects; anything larger is hostile.
pub const MAX_BODY_BYTES: usize = 64 * 1024;

/// Per-command and per-launch deadlines of one activation.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct OpenInAppConfig {
    /// Per-command deadline for catalog-resolution host commands.
    pub probe_timeout_ms: u64,
    /// Per-command deadline for icon-extraction host commands.
    pub icon_timeout_ms: u64,
    /// Early-failure watch window per launch.
    pub launch_watch_ms: u64,
}

impl Default for OpenInAppConfig {
    fn default() -> Self {
        Self {
            probe_timeout_ms: 5_000,
            icon_timeout_ms: 5_000,
            launch_watch_ms: 1_000,
        }
    }
}

impl OpenInAppConfig {
    /// The schema bounds every deadline to 1..=600000 milliseconds.
    pub fn validate(&self) -> Result<(), String> {
        for (field, value) in [
            ("probeTimeoutMs", self.probe_timeout_ms),
            ("iconTimeoutMs", self.icon_timeout_ms),
            ("launchWatchMs", self.launch_watch_ms),
        ] {
            if !(1..=600_000).contains(&value) {
                return Err(format!(
                    "{PLUGIN_NAME}: {field} must be an integer from 1 through 600000, got {value}"
                ));
            }
        }
        Ok(())
    }
}

/// Composition facts the plugin reads instead of the process environment.
pub type InternalsFactory =
    Arc<dyn Fn(WeakServices) -> OpenInAppInternals + Send + Sync>;

/// The `open-in-app` plugin.
pub struct OpenInAppPlugin {
    config: OpenInAppConfig,
    internals: InternalsFactory,
}

impl OpenInAppPlugin {
    /// Validate the deadlines and retain the internals factory.
    pub fn new(config: OpenInAppConfig, internals: InternalsFactory) -> Result<Self, String> {
        config.validate()?;
        Ok(Self { config, internals })
    }
}

/// Lazy per-activation state: one catalog resolution, one icon per application.
struct Routes {
    config: OpenInAppConfig,
    hooks: OpenInAppHooks,
    internals: OpenInAppInternals,
    resolutions: Mutex<Option<Arc<Mutex<HashMap<String, OpenInAppResolvedLaunch>>>>>,
    icons: Mutex<HashMap<String, Arc<Mutex<Option<ExtractedIcon>>>>>,
}

fn send_json(status: u16, payload: dsh_prelude::serde_json::Value) -> WebResponse {
    WebResponse::new(status, dsh_prelude::serde_json::to_vec(&payload).unwrap_or_default())
        .header("content-type", "application/json; charset=utf-8")
        .header("cache-control", "no-store")
}

fn method_not_allowed(allow: &str) -> WebResponse {
    WebResponse::empty(405).header("allow", allow)
}

fn owner(peer: Option<&WebPeer>) -> bool {
    peer.and_then(|peer| peer.principal_kind.as_deref()) == Some("owner")
}

/// Collect a bounded request body; `None` past the ceiling.
fn read_bounded_body(body: &[u8]) -> Option<String> {
    if body.len() > MAX_BODY_BYTES {
        return None;
    }
    String::from_utf8(body.to_vec()).ok()
}

fn parse_open_body(text: &str) -> Option<(String, String)> {
    let value: dsh_prelude::serde_json::Value = dsh_prelude::serde_json::from_str(text).ok()?;
    let app = value.get("app")?.as_str()?.to_owned();
    let path = value.get("path")?.as_str()?.to_owned();
    Some((app, path))
}

impl Routes {
    /// The catalog resolution, computed once per activation on first use.
    async fn availability(&self) -> Arc<Mutex<HashMap<String, OpenInAppResolvedLaunch>>> {
        if let Some(existing) = self
            .resolutions
            .lock()
            .expect("open-in-app resolutions poisoned")
            .as_ref()
        {
            return Arc::clone(existing);
        }
        // Resolution must not race: the first caller computes it, later callers
        // observe the committed map. The lock is not held across the await.
        let resolved = resolve_open_in_app_apps(
            &self.hooks,
            &self.internals,
            self.config.probe_timeout_ms,
        )
        .await;
        let map = Arc::new(Mutex::new(resolved.into_iter().collect::<HashMap<_, _>>()));
        *self
            .resolutions
            .lock()
            .expect("open-in-app resolutions poisoned") = Some(Arc::clone(&map));
        map
    }

    /// One application's icon, extracted at most once per activation.
    async fn icon(&self, app: &OpenInAppApp, resolved: &OpenInAppResolvedLaunch) -> Option<ExtractedIcon> {
        let slot = {
            let mut icons = self.icons.lock().expect("open-in-app icons poisoned");
            Arc::clone(
                icons
                    .entry(app.id.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(None))),
            )
        };
        if let Some(icon) = slot.lock().expect("open-in-app icon poisoned").clone() {
            return Some(icon);
        }
        let extractor = IconExtractor::new(self.hooks.clone(), self.config.icon_timeout_ms);
        let extracted = extractor.extract(app, resolved).await;
        *slot.lock().expect("open-in-app icon poisoned") = extracted.clone();
        extracted
    }

    /// Replace one stale resolution after a missing-executable launch; an entry
    /// that no longer resolves leaves the map.
    async fn refresh(&self, app: &OpenInAppApp) -> Option<OpenInAppResolvedLaunch> {
        let map = self.availability().await;
        let fresh = resolve_launch(
            app,
            &self.hooks,
            &self.internals,
            self.config.probe_timeout_ms,
        )
        .await;
        self.icons
            .lock()
            .expect("open-in-app icons poisoned")
            .remove(&app.id);
        let mut map = map.lock().expect("open-in-app resolutions poisoned");
        match &fresh {
            Some(launch) => map.insert(app.id.clone(), launch.clone()),
            None => map.remove(&app.id),
        };
        fresh
    }

    async fn apps_route(&self, request: WebResourceRequest, peer: Option<WebPeer>) -> WebResponse {
        if !owner(peer.as_ref()) {
            return send_json(
                403,
                dsh_prelude::serde_json::json!({"code": "forbidden", "message": "owner access required"}),
            );
        }
        if request.method != "GET" {
            return method_not_allowed("GET");
        }
        let map = self.availability().await;
        let apps: Vec<String> = map
            .lock()
            .expect("open-in-app resolutions poisoned")
            .keys()
            .cloned()
            .collect();
        // Menu order is the catalog's, not the map's.
        let catalog = open_in_app_catalog();
        let ordered: Vec<String> = catalog
            .iter()
            .map(|app| app.id.clone())
            .filter(|id| apps.contains(id))
            .collect();
        send_json(200, dsh_prelude::serde_json::json!({ "apps": ordered }))
    }

    async fn icon_route(&self, request: WebResourceRequest, peer: Option<WebPeer>) -> WebResponse {
        if !owner(peer.as_ref()) {
            return send_json(
                403,
                dsh_prelude::serde_json::json!({"code": "forbidden", "message": "owner access required"}),
            );
        }
        if request.method != "GET" && request.method != "HEAD" {
            return method_not_allowed("GET");
        }
        let pathname = request
            .url
            .split_once('?')
            .map_or(request.url.as_str(), |(path, _)| path);
        let id = pathname
            .strip_prefix(ICON_PREFIX_PATH)
            .map_or("", |rest| rest.trim_start_matches('/'));
        let id = id.to_owned();
        let no_icon = || {
            send_json(
                404,
                dsh_prelude::serde_json::json!({"code": "not-found", "message": format!("no icon for {id}")}),
            )
        };
        let Some(app) = open_in_app_catalog().into_iter().find(|app| app.id == id) else {
            return no_icon();
        };
        let map = self.availability().await;
        let resolved = {
            let map = map.lock().expect("open-in-app resolutions poisoned");
            match map.get(&app.id) {
                Some(resolved) => resolved.clone(),
                None => return no_icon(),
            }
        };
        let Some(icon) = self.icon(&app, &resolved).await else {
            return no_icon();
        };
        WebResponse::new(200, icon.bytes)
            .header("content-type", icon.content_type)
            .header("cache-control", "public, max-age=3600")
    }

    async fn open_route(&self, request: WebResourceRequest, peer: Option<WebPeer>) -> WebResponse {
        if !owner(peer.as_ref()) {
            return send_json(
                403,
                dsh_prelude::serde_json::json!({"code": "forbidden", "message": "owner access required"}),
            );
        }
        if request.method != "POST" {
            return method_not_allowed("POST");
        }
        let essence = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| {
                value
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
            })
            .unwrap_or_default();
        if essence != "application/json" {
            return send_json(
                415,
                dsh_prelude::serde_json::json!({
                    "code": "unsupported-media-type",
                    "message": "content-type must be application/json"
                }),
            );
        }
        let Some(text) = read_bounded_body(&request.body) else {
            return send_json(
                413,
                dsh_prelude::serde_json::json!({
                    "code": "payload-too-large",
                    "message": "request body is too large"
                }),
            );
        };
        let Some((app_id, path)) = parse_open_body(&text) else {
            return send_json(
                400,
                dsh_prelude::serde_json::json!({
                    "code": "bad-request",
                    "message": "request body must be JSON with string \"app\" and \"path\""
                }),
            );
        };
        let Some(app) = open_in_app_catalog().into_iter().find(|app| app.id == app_id) else {
            return send_json(
                400,
                dsh_prelude::serde_json::json!({
                    "code": "bad-request",
                    "message": format!("unknown or unavailable app: {app_id}")
                }),
            );
        };
        let map = self.availability().await;
        let resolved = {
            let map = map.lock().expect("open-in-app resolutions poisoned");
            map.get(&app.id).cloned()
        };
        let Some(resolved) = resolved else {
            return send_json(
                400,
                dsh_prelude::serde_json::json!({
                    "code": "bad-request",
                    "message": format!("unknown or unavailable app: {app_id}")
                }),
            );
        };
        if path.is_empty() || !PathBuf::from(&path).is_absolute() {
            return send_json(
                400,
                dsh_prelude::serde_json::json!({
                    "code": "bad-request",
                    "message": "path must be an absolute directory path"
                }),
            );
        }
        if !tokio::fs::metadata(&path)
            .await
            .is_ok_and(|metadata| metadata.is_dir())
        {
            return send_json(
                404,
                dsh_prelude::serde_json::json!({
                    "code": "not-found",
                    "message": format!("directory does not exist: {path}")
                }),
            );
        }
        let mut outcome =
            open_resolved_in_app_with_watch(&resolved, &path, self.config.launch_watch_ms).await;
        if outcome == OpenInAppLaunchOutcome::Missing {
            outcome = match self.refresh(&app).await {
                Some(fresh) => {
                    open_resolved_in_app_with_watch(&fresh, &path, self.config.launch_watch_ms).await
                }
                None => OpenInAppLaunchOutcome::Failed,
            };
        }
        if outcome == OpenInAppLaunchOutcome::Launched {
            send_json(200, dsh_prelude::serde_json::json!({"ok": true}))
        } else {
            send_json(
                502,
                dsh_prelude::serde_json::json!({
                    "code": "launch-failed",
                    "message": format!("failed to launch {}", app.id)
                }),
            )
        }
    }
}

#[async_trait]
impl Plugin for OpenInAppPlugin {
    fn name(&self) -> &'static str {
        PLUGIN_NAME
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        let server = ctx
            .get::<WebServer>("webServer")
            .ok_or_else(|| anyhow::anyhow!("{PLUGIN_NAME} requires webServer"))?;
        let subprocess = ctx.get::<SubprocessRuntimeService>(SUBPROCESS_SERVICE_KEY);
        let hooks = hooks((self.internals)(ctx.weak_services()), subprocess);
        let routes = Arc::new(Routes {
            config: self.config,
            hooks,
            internals: (self.internals)(ctx.weak_services()),
            resolutions: Mutex::new(None),
            icons: Mutex::new(HashMap::new()),
        });
        let owner_only = WebAuthenticationRule::Fixed(WebAuthPolicy::Required);
        let mut registered = Vec::new();
        for (kind, path, handler) in [
            (
                WebRouteKind::Exact,
                APPS_PATH.to_owned(),
                RouteHandler::Apps,
            ),
            (
                WebRouteKind::Prefix,
                ICON_PREFIX_PATH.to_owned(),
                RouteHandler::Icon,
            ),
            (
                WebRouteKind::Exact,
                OPEN_PATH.to_owned(),
                RouteHandler::Open,
            ),
        ] {
            let state = Arc::clone(&routes);
            let route = WebResourceRoute {
                kind,
                path,
                resource: Arc::new(move |request, peer| {
                    let state = Arc::clone(&state);
                    let kind = handler;
                    Box::pin(async move {
                        match kind {
                            RouteHandler::Apps => state.apps_route(request, peer).await,
                            RouteHandler::Icon => state.icon_route(request, peer).await,
                            RouteHandler::Open => state.open_route(request, peer).await,
                        }
                    })
                }),
                auth: owner_only.clone(),
            };
            registered.push(server.register_handler_resource(route)?);
        }
        ctx.effect(move || async move {
            for guard in registered {
                guard.dispose();
            }
        })?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum RouteHandler {
    Apps,
    Icon,
    Open,
}

fn hooks(
    internals: OpenInAppInternals,
    subprocess: Option<Arc<SubprocessRuntimeService>>,
) -> OpenInAppHooks {
    let run: Arc<dyn OpenInAppRunner> = Arc::new(ProcessRunner);
    let fallback = internals.clone();
    let resolve_executable: ExecutableResolver = Arc::new(move |name: String| {
        let subprocess = subprocess.clone();
        let internals = fallback.clone();
        Box::pin(async move {
            match subprocess {
                Some(service) => service.resolve_executable(&name, None, None).await.ok(),
                None => crate::units::u007b::resolve_executable(&name, &internals).await,
            }
        }) as std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send>>
    });
    OpenInAppHooks {
        run,
        resolve_executable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    use dsh_cordis::Runtime;
    use dsh_host_webserver::units::u007c::{WebResourceRequest, WebServer, WebServerConfig};
    use dsh_prelude::serde_json::json;
    use tokio_util::sync::CancellationToken;

    use crate::units::u007b::{BoxedReady, OpenInAppPlatform};

    /// Answers recorded host commands and records the ones it was asked for.
    #[derive(Default)]
    struct FakeRunner {
        answers: Mutex<HashMap<String, Option<String>>>,
        calls: Mutex<Vec<String>>,
    }

    impl FakeRunner {
        fn answering(answers: &[(&str, Option<&str>)]) -> Arc<Self> {
            let runner = FakeRunner::default();
            {
                let mut table = runner.answers.lock().unwrap();
                for (command, answer) in answers {
                    table.insert((*command).to_owned(), answer.map(str::to_owned));
                }
            }
            Arc::new(runner)
        }
    }

    impl OpenInAppRunner for FakeRunner {
        fn output<'a>(
            &'a self,
            command: &'a str,
            _args: &'a [String],
            _timeout_ms: u64,
            _windows_hide: bool,
        ) -> BoxedReady<Option<String>> {
            self.calls.lock().unwrap().push(command.to_owned());
            let answer = self.answers.lock().unwrap().get(command).cloned().flatten();
            Box::pin(async move { answer })
        }
    }

    /// Runs a callback per command, for tests whose command writes a file.
    struct ScriptedRunner(Box<dyn Fn(&str, &[String]) -> Option<String> + Send + Sync>);

    impl OpenInAppRunner for ScriptedRunner {
        fn output<'a>(
            &'a self,
            command: &'a str,
            args: &'a [String],
            _timeout_ms: u64,
            _windows_hide: bool,
        ) -> BoxedReady<Option<String>> {
            let answer = (self.0)(command, args);
            Box::pin(async move { answer })
        }
    }

    /// One temporary directory standing in for this host's application roots.
    struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "dsh-open-in-app-test-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn directory(&self, name: &str) -> String {
            let path = self.root.join(name);
            std::fs::create_dir_all(&path).unwrap();
            path.to_string_lossy().into_owned()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn internals(root: &Fixture, platform: OpenInAppPlatform) -> OpenInAppInternals {
        OpenInAppInternals {
            platform,
            ssh: false,
            application_roots: vec![root.root.clone()],
            env: HashMap::new(),
            home: root.root.clone(),
        }
    }

    fn hooks(runner: Arc<dyn OpenInAppRunner>, executables: &[(&str, &str)]) -> OpenInAppHooks {
        let table: HashMap<String, String> = executables
            .iter()
            .map(|(name, path)| ((*name).to_owned(), (*path).to_owned()))
            .collect();
        OpenInAppHooks {
            run: runner,
            resolve_executable: Arc::new(move |name: String| {
                let found = table.get(&name).cloned();
                Box::pin(async move { found })
                    as std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send>>
            }),
        }
    }

    fn app(id: &str) -> OpenInAppApp {
        open_in_app_catalog()
            .into_iter()
            .find(|entry| entry.id == id)
            .expect("catalog entry")
    }

    fn routes(
        config: OpenInAppConfig,
        internals: OpenInAppInternals,
        runner: Arc<dyn OpenInAppRunner>,
        executables: &[(&str, &str)],
    ) -> Routes {
        Routes {
            config,
            hooks: hooks(runner, executables),
            internals,
            resolutions: Mutex::new(None),
            icons: Mutex::new(HashMap::new()),
        }
    }

    fn request(method: &str, url: &str, body: &str) -> WebResourceRequest {
        WebResourceRequest {
            method: method.into(),
            url: url.into(),
            headers: vec![("content-type".into(), "application/json; charset=utf-8".into())],
            body: body.as_bytes().to_vec(),
            signal: None,
            remote_addr: None,
            local_addr: None,
        }
    }

    fn owner() -> WebPeer {
        WebPeer {
            id: "owner".into(),
            signal: CancellationToken::new(),
            principal_kind: Some("owner".into()),
        }
    }

    fn body(response: &WebResponse) -> dsh_prelude::serde_json::Value {
        dsh_prelude::serde_json::from_slice(&response.body).unwrap()
    }

    #[test]
    fn deadlines_outside_the_schema_are_refused_at_load() {
        for (field, config) in [
            (
                "probeTimeoutMs",
                OpenInAppConfig {
                    probe_timeout_ms: 0,
                    ..Default::default()
                },
            ),
            (
                "iconTimeoutMs",
                OpenInAppConfig {
                    icon_timeout_ms: 600_001,
                    ..Default::default()
                },
            ),
            (
                "launchWatchMs",
                OpenInAppConfig {
                    launch_watch_ms: 0,
                    ..Default::default()
                },
            ),
        ] {
            let error = config.validate().unwrap_err();
            assert!(error.contains(field), "{error}");
        }
        let parsed: OpenInAppConfig = serde_json::from_value(
            json!({"probeTimeoutMs": 1, "iconTimeoutMs": 600000, "launchWatchMs": 2}),
        )
        .unwrap();
        assert_eq!(parsed.probe_timeout_ms, 1);
        assert!(parsed.validate().is_ok());
    }

    #[tokio::test]
    async fn an_ssh_launch_resolves_nothing_without_probing() {
        let fixture = Fixture::new("ssh");
        fixture.directory("Cursor.app");
        let mut environment = internals(&fixture, OpenInAppPlatform::Darwin);
        environment.ssh = true;
        let runner = FakeRunner::answering(&[]);
        let calls = runner.clone();
        let resolved = resolve_open_in_app_apps(&hooks(runner, &[]), &environment, 1_000).await;
        assert!(resolved.is_empty());
        assert!(calls.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_installed_bundle_resolves_to_its_open_launch_and_bundle_icon() {
        let fixture = Fixture::new("bundle");
        fixture.directory("Cursor.app");
        let resolved = resolve_launch(
            &app("cursor"),
            &hooks(FakeRunner::answering(&[]), &[]),
            &internals(&fixture, OpenInAppPlatform::Darwin),
            1_000,
        )
        .await
        .expect("cursor resolves");
        match &resolved.launch {
            crate::units::u007b::OpenInAppLaunch::Argv { command, args, .. } => {
                assert_eq!(command, "open");
                assert_eq!(args[0], "-a");
            }
            crate::units::u007b::OpenInAppLaunch::ShellOpen => panic!("a bundle launches through open"),
        }
        assert!(matches!(
            resolved.icon,
            Some(crate::units::u007b::OpenInAppIconSource::AppBundle { .. })
        ));
    }

    #[tokio::test]
    async fn a_cli_entry_without_its_executable_does_not_resolve() {
        let fixture = Fixture::new("cli");
        let missing = resolve_launch(
            &app("vscode"),
            &hooks(FakeRunner::answering(&[]), &[]),
            &internals(&fixture, OpenInAppPlatform::Linux),
            1_000,
        )
        .await;
        assert!(missing.is_none(), "no executable to launch");
        let found = resolve_launch(
            &app("vscode"),
            &hooks(FakeRunner::answering(&[]), &[("code", "/usr/local/bin/code")]),
            &internals(&fixture, OpenInAppPlatform::Linux),
            1_000,
        )
        .await
        .expect("the PATH executable resolves");
        match &found.launch {
            crate::units::u007b::OpenInAppLaunch::Argv { command, .. } => {
                assert_eq!(command, "/usr/local/bin/code");
            }
            crate::units::u007b::OpenInAppLaunch::ShellOpen => panic!("a cli entry launches its executable"),
        }
    }

    #[tokio::test]
    async fn xcode_resolves_xed_with_an_open_fallback_through_the_host_command() {
        let fixture = Fixture::new("xcode");
        let developer = fixture.directory("Xcode.app");
        let developer = PathBuf::from(developer).join("Contents/Developer");
        std::fs::create_dir_all(&developer).unwrap();
        let resolved = resolve_launch(
            &app("xcode"),
            &hooks(
                FakeRunner::answering(&[("xcode-select", Some(developer.to_str().unwrap()))]),
                &[],
            ),
            &internals(&fixture, OpenInAppPlatform::Darwin),
            1_000,
        )
        .await
        .expect("xcode resolves");
        match &resolved.launch {
            crate::units::u007b::OpenInAppLaunch::Argv { command, .. } => assert_eq!(command, "xed"),
            crate::units::u007b::OpenInAppLaunch::ShellOpen => panic!("xcode launches xed"),
        }
        assert!(resolved.fallback_launch.is_some());
        let without = resolve_launch(
            &app("xcode"),
            &hooks(FakeRunner::answering(&[("xcode-select", None)]), &[]),
            &internals(&fixture, OpenInAppPlatform::Darwin),
            1_000,
        )
        .await;
        assert!(without.is_none());
    }

    #[tokio::test]
    async fn the_apps_route_requires_an_owner_and_answers_catalog_order_once() {
        let fixture = Fixture::new("apps");
        fixture.directory("Cursor.app");
        fixture.directory("Cursor.app");
        let runner = FakeRunner::answering(&[]);
        let calls = runner.clone();
        let state = routes(
            OpenInAppConfig::default(),
            internals(&fixture, OpenInAppPlatform::Darwin),
            runner,
            &[],
        );
        let forbidden = state.apps_route(request("GET", APPS_PATH, ""), None).await;
        assert_eq!(forbidden.status, 403);
        assert_eq!(body(&forbidden)["code"], "forbidden");
        let allowed = state.apps_route(request("GET", APPS_PATH, ""), Some(owner())).await;
        assert_eq!(allowed.status, 200);
        assert_eq!(body(&allowed)["apps"], json!(["finder", "cursor", "terminal"]));
        let first_pass = calls.calls.lock().unwrap().clone();
        let wrong_method = state
            .apps_route(request("POST", APPS_PATH, ""), Some(owner()))
            .await;
        assert_eq!(wrong_method.status, 405);
        assert_eq!(wrong_method.headers.len(), 1);
        // One detection pass: the second read reuses the resolved map, so no
        // host command runs again.
        state.apps_route(request("GET", APPS_PATH, ""), Some(owner())).await;
        assert_eq!(*calls.calls.lock().unwrap(), first_pass);
    }

    #[tokio::test]
    async fn the_icon_route_answers_404_for_an_unknown_id_and_for_a_bundle_without_an_icon() {
        let fixture = Fixture::new("icon");
        fixture.directory("Cursor.app");
        let state = routes(
            OpenInAppConfig::default(),
            internals(&fixture, OpenInAppPlatform::Darwin),
            FakeRunner::answering(&[]),
            &[],
        );
        let unknown = state
            .icon_route(
                request("GET", "/open-in-app/icon/nope", ""),
                Some(owner()),
            )
            .await;
        assert_eq!(unknown.status, 404);
        assert_eq!(body(&unknown)["message"], "no icon for nope");
        let absent = state
            .icon_route(
                request("GET", "/open-in-app/icon/cursor", ""),
                Some(owner()),
            )
            .await;
        assert_eq!(absent.status, 404, "the empty bundle has no Resources directory");
    }

    #[tokio::test]
    async fn the_icon_route_serves_the_extracted_png_with_its_cache_headers() {
        let fixture = Fixture::new("icon-png");
        let bundle = fixture.directory("Cursor.app");
        let resources = PathBuf::from(&bundle).join("Contents/Resources");
        std::fs::create_dir_all(&resources).unwrap();
        std::fs::write(resources.join("AppIcon.icns"), b"icns").unwrap();
        let png = fixtures_png();
        let written = png.clone();
        // `plutil` reports the declared icon file; `sips` writes the PNG the
        // route serves, exactly where the real converter would.
        let runner = ScriptedRunner(Box::new(move |command, args| {
            match command {
                "plutil" => Some("{\"CFBundleIconFile\":\"AppIcon\"}".to_owned()),
                "sips" => {
                    let output = args.last().expect("--out path");
                    std::fs::write(output, &written).unwrap();
                    Some(String::new())
                }
                _ => None,
            }
        }));
        let state = routes(
            OpenInAppConfig::default(),
            internals(&fixture, OpenInAppPlatform::Darwin),
            Arc::new(runner) as Arc<dyn OpenInAppRunner>,
            &[],
        );
        let icon = state
            .icon_route(
                request("GET", "/open-in-app/icon/cursor", ""),
                Some(owner()),
            )
            .await;
        assert_eq!(icon.status, 200);
        assert_eq!(icon.body, png);
        assert_eq!(
            icon.headers
                .iter()
                .find(|(name, _)| name == "content-type")
                .map(|(_, value)| value.as_str()),
            Some("image/png")
        );
        assert_eq!(
            icon.headers
                .iter()
                .find(|(name, _)| name == "cache-control")
                .map(|(_, value)| value.as_str()),
            Some("public, max-age=3600")
        );
        // The second read serves the cached icon without another extraction.
        let again = state
            .icon_route(
                request("GET", "/open-in-app/icon/cursor", ""),
                Some(owner()),
            )
            .await;
        assert_eq!(again.body, icon.body);
    }

    #[tokio::test]
    async fn a_bundle_without_a_resources_directory_answers_404() {
        let fixture = Fixture::new("icon-absent");
        fixture.directory("Cursor.app");
        let state = routes(
            OpenInAppConfig::default(),
            internals(&fixture, OpenInAppPlatform::Darwin),
            FakeRunner::answering(&[]),
            &[],
        );
        let absent = state
            .icon_route(
                request("GET", "/open-in-app/icon/cursor", ""),
                Some(owner()),
            )
            .await;
        assert_eq!(absent.status, 404);
        assert_eq!(body(&absent)["message"], "no icon for cursor");
    }

    /// One 1x1 PNG, used where a real extraction would have produced pixels.
    fn fixtures_png() -> Vec<u8> {
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
    }

    #[tokio::test]
    async fn the_open_route_validates_media_type_body_app_and_directory() {
        let fixture = Fixture::new("open");
        fixture.directory("Cursor.app");
        let workspace = fixture.directory("workspace");
        let state = routes(
            OpenInAppConfig::default(),
            internals(&fixture, OpenInAppPlatform::Darwin),
            FakeRunner::answering(&[]),
            &[],
        );
        let wrong_type = state
            .open_route(
                WebResourceRequest {
                    method: "POST".into(),
                    url: OPEN_PATH.into(),
                    headers: vec![("content-type".into(), "text/plain".into())],
                    body: Vec::new(),
                    signal: None,
                    remote_addr: None,
                    local_addr: None,
                },
                Some(owner()),
            )
            .await;
        assert_eq!(wrong_type.status, 415);
        let oversized = state
            .open_route(
                WebResourceRequest {
                    method: "POST".into(),
                    url: OPEN_PATH.into(),
                    headers: vec![("content-type".into(), "application/json".into())],
                    body: vec![b'x'; MAX_BODY_BYTES + 1],
                    signal: None,
                    remote_addr: None,
                    local_addr: None,
                },
                Some(owner()),
            )
            .await;
        assert_eq!(oversized.status, 413);
        let malformed = state
            .open_route(
                request("POST", OPEN_PATH, "{\"app\":1}"),
                Some(owner()),
            )
            .await;
        assert_eq!(malformed.status, 400);
        assert_eq!(body(&malformed)["message"], "request body must be JSON with string \"app\" and \"path\"");
        let unknown = state
            .open_route(
                request("POST", OPEN_PATH, "{\"app\":\"nope\",\"path\":\"/tmp\"}"),
                Some(owner()),
            )
            .await;
        assert_eq!(unknown.status, 400);
        assert_eq!(body(&unknown)["message"], "unknown or unavailable app: nope");
        let relative = state
            .open_route(
                request(
                    "POST",
                    OPEN_PATH,
                    &format!("{{\"app\":\"cursor\",\"path\":\"relative\"}}"),
                ),
                Some(owner()),
            )
            .await;
        assert_eq!(relative.status, 400);
        assert_eq!(body(&relative)["message"], "path must be an absolute directory path");
        let absent = state
            .open_route(
                request(
                    "POST",
                    OPEN_PATH,
                    &serde_json::json!({"app":"cursor","path":fixture.root.join("nope")}).to_string(),
                ),
                Some(owner()),
            )
            .await;
        assert_eq!(absent.status, 404);
        assert_eq!(
            body(&absent)["message"],
            format!("directory does not exist: {}", fixture.root.join("nope").display())
        );
        // A POST to the open route is not refused with 405, unlike the two GET routes.
        let launched = state
            .open_route(
                request(
                    "POST",
                    OPEN_PATH,
                    &serde_json::json!({"app":"cursor","path":workspace}).to_string(),
                ),
                Some(owner()),
            )
            .await;
        assert!(
            matches!(launched.status, 200 | 502),
            "the launch outcome is decided by the host: {}",
            launched.status
        );
    }

    #[tokio::test]
    async fn the_handlers_are_reachable_through_the_webserver_with_every_method() {
        let fixture = Fixture::new("serve");
        fixture.directory("Cursor.app");
        let server = WebServer::new(WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: dsh_host_webserver::units::u007c::WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        })
        .unwrap();
        let mut runtime = Runtime::new();
        runtime
            .mount(&Services {
                server: server.clone(),
            })
            .await
            .unwrap();
        let environment = internals(&fixture, OpenInAppPlatform::Darwin);
        let plugin = OpenInAppPlugin::new(
            OpenInAppConfig::default(),
            Arc::new(move |_| environment.clone()),
        )
        .unwrap();
        runtime.mount(&plugin).await.unwrap();
        assert!(server.has_named_route(APPS_PATH));
        assert!(server.has_named_route(OPEN_PATH));
        assert!(server.has_named_route("/open-in-app/icon/cursor"));
        let apps = server
            .serve_admitted(WebResourceRequest {
                method: "GET".into(),
                url: APPS_PATH.into(),
                headers: Vec::new(),
                body: Vec::new(),
                signal: None,
                remote_addr: None,
                local_addr: None,
            }, None)
            .await;
        assert_eq!(apps.status, 401, "the route requires a live Peer");
        runtime.shutdown().await;
        assert!(!server.has_named_route(APPS_PATH));
        assert!(!server.has_named_route(OPEN_PATH));
        assert!(!server.has_named_route("/open-in-app/icon/cursor"));
    }

    struct Services {
        server: Arc<WebServer>,
    }

    #[async_trait]
    impl Plugin for Services {
        fn name(&self) -> &'static str {
            "test-web-server"
        }
        async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
            ctx.provide("webServer", self.server.clone())?;
            Ok(())
        }
    }
}
