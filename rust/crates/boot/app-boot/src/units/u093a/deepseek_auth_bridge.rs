use dsh_account_deepseek_auth::units::u004a::{
    AuthorizeFailure, CredentialRef, DeepSeekApiKeyHeader, DeepSeekAuth, DeepSeekAuthBilling,
    DeepSeekAuthCandidateResolution, DeepSeekAuthConnection, DeepSeekAuthDestination,
    DeepSeekAuthKind, DeepSeekAuthRequest, DeepSeekAuthorization,
};
use dsh_prelude::serde::Deserialize;
use dsh_prelude::serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(crate = "dsh_prelude::serde", rename_all = "kebab-case")]
enum Kind {
    ApiKey,
    Account,
}

impl From<Kind> for DeepSeekAuthKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::ApiKey => Self::ApiKey,
            Kind::Account => Self::Account,
        }
    }
}

#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "kebab-case")]
enum Billing {
    Auto,
    ApiKey,
    Account,
}

#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "kebab-case")]
enum Header {
    Authorization,
    XApiKey,
}

#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
struct Connection {
    #[serde(rename = "baseURL")]
    base_url: String,
    reference: Option<String>,
    owner: Option<String>,
}

#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
enum Destination {
    Path(String),
    Url(String),
}

#[derive(Deserialize)]
#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
struct Request {
    consumer: String,
    accepts: Vec<Kind>,
    billing: Option<Billing>,
    route: Option<String>,
    destination: Destination,
    #[serde(default)]
    connections: BTreeMap<Kind, Connection>,
    api_key_headers: Option<Vec<Header>>,
}

impl TryFrom<Request> for DeepSeekAuthRequest {
    type Error = String;

    fn try_from(request: Request) -> Result<Self, Self::Error> {
        let mut connections = BTreeMap::new();
        for (kind, connection) in request.connections {
            let reference = connection
                .reference
                .as_deref()
                .map(CredentialRef::new)
                .transpose()
                .map_err(|_| "invalid DeepSeek credential reference".to_owned())?;
            connections.insert(
                kind.into(),
                DeepSeekAuthConnection {
                    base_url: connection.base_url,
                    reference,
                    owner: connection.owner,
                },
            );
        }
        Ok(Self {
            consumer: request.consumer,
            accepts: request.accepts.into_iter().map(Into::into).collect(),
            billing: request.billing.map(|value| match value {
                Billing::Auto => DeepSeekAuthBilling::Auto,
                Billing::ApiKey => DeepSeekAuthBilling::ApiKey,
                Billing::Account => DeepSeekAuthBilling::Account,
            }),
            route: request.route,
            destination: match request.destination {
                Destination::Path(path) => DeepSeekAuthDestination::Path(path),
                Destination::Url(url) => DeepSeekAuthDestination::Url(url),
            },
            connections,
            api_key_headers: request.api_key_headers.map(|headers| {
                headers
                    .into_iter()
                    .map(|value| match value {
                        Header::Authorization => DeepSeekApiKeyHeader::Authorization,
                        Header::XApiKey => DeepSeekApiKeyHeader::XApiKey,
                    })
                    .collect()
            }),
        })
    }
}

pub(super) fn snapshot(auth: &DeepSeekAuth, route: Option<&str>) -> Value {
    let mut bindings = Map::new();
    for (kind, billing) in [
        (DeepSeekAuthKind::ApiKey, DeepSeekAuthBilling::ApiKey),
        (DeepSeekAuthKind::Account, DeepSeekAuthBilling::Account),
    ] {
        let request = DeepSeekAuthRequest {
            consumer: "deepseek-auth".into(),
            accepts: vec![kind],
            billing: Some(billing),
            route: route.map(str::to_owned),
            destination: DeepSeekAuthDestination::Path("/".into()),
            connections: BTreeMap::new(),
            api_key_headers: None,
        };
        let binding = match auth.candidates(&request).into_iter().next() {
            Some(DeepSeekAuthCandidateResolution::Candidate(candidate)) => json!({
                "origin": candidate.endpoint().strip_suffix('/').unwrap_or(candidate.endpoint()),
                "reference": candidate.reference().map(CredentialRef::as_str),
            }),
            Some(DeepSeekAuthCandidateResolution::Unresolved(unresolved)) => json!({
                "unresolved": unresolved.unresolved.as_str(),
                "error": unresolved.error.to_string(),
            }),
            None => continue,
        };
        bindings.insert(kind.as_str().to_owned(), binding);
    }
    json!({ "route": route, "kind": auth.route_kind(route).map(DeepSeekAuthKind::as_str), "bindings": bindings })
}

fn authorization(value: Option<DeepSeekAuthorization>) -> Value {
    value.map_or(Value::Null, |authorization| {
        json!({
            "kind": authorization.kind.as_str(),
            "endpoint": authorization.endpoint,
            "headers": authorization.headers.into_iter().collect::<BTreeMap<_, _>>(),
            "reference": authorization.reference.as_ref().map(CredentialRef::as_str),
        })
    })
}

fn auth_error(error: AuthorizeFailure) -> String {
    error.to_string()
}

/// Answers `deepseekAuth/...` for plugins that ask while they start, before
/// the agent plane has its own owner: balance-dsh searches the web then.
pub(super) struct DeepSeekAuthBridgeHandler(pub dsh_cordis::WeakServices);

#[dsh_prelude::async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for DeepSeekAuthBridgeHandler {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix("deepseekAuth/") else {
            return Ok(None);
        };
        match self.0.get::<DeepSeekAuth>("deepseekAuth") {
            Some(auth) => call(&auth, method, params).await,
            None => Ok(None),
        }
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service != "deepseekAuth/snapshot" {
            return None;
        }
        let auth = self.0.get::<DeepSeekAuth>("deepseekAuth")?;
        Some(Ok(snapshot(&auth, params["route"].as_str())))
    }
}

pub(super) async fn call(
    auth: &DeepSeekAuth,
    method: &str,
    params: Value,
) -> Result<Option<Value>, String> {
    if method == "snapshot" {
        return Ok(Some(snapshot(auth, params["route"].as_str())));
    }
    if !matches!(method, "authorize" | "configured" | "resolve") {
        return Ok(None);
    }
    let request: Request = dsh_prelude::serde_json::from_value(params["request"].clone())
        .map_err(|_| "invalid DeepSeek auth request".to_owned())?;
    let request = request.try_into()?;
    if method == "authorize" {
        return auth
            .authorize(&request, None)
            .await
            .map(|value| Some(authorization(value)))
            .map_err(auth_error);
    }
    let Some(DeepSeekAuthCandidateResolution::Candidate(candidate)) = auth
        .candidates(&request)
        .into_iter()
        .find(|candidate| match candidate {
            DeepSeekAuthCandidateResolution::Candidate(candidate) => {
                Some(candidate.kind().as_str()) == params["kind"].as_str()
            }
            DeepSeekAuthCandidateResolution::Unresolved(_) => false,
        })
        .filter(|candidate| {
            matches!(candidate, DeepSeekAuthCandidateResolution::Candidate(candidate)
            if Some(candidate.endpoint()) == params["endpoint"].as_str()
            && candidate.reference().map(CredentialRef::as_str) == params["reference"].as_str())
        })
    else {
        return Err("DeepSeek auth binding changed; refresh the request".into());
    };
    if method == "configured" {
        candidate
            .configured()
            .await
            .map(|value| Some(json!(value)))
            .map_err(auth_error)
    } else {
        candidate
            .resolve(None)
            .await
            .map(|value| Some(authorization(value)))
            .map_err(auth_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_account_deepseek_auth::units::u004a::facades::{
        BoxedResultFuture, CredentialRefResolver, LaunchEnvironment,
    };
    #[cfg(unix)]
    use dsh_cordis::js_bridge::NodeJsBridge;
    use std::sync::Arc;

    struct TestCredentials;
    impl CredentialRefResolver for TestCredentials {
        fn resolve(&self, reference: &CredentialRef) -> BoxedResultFuture<Option<String>> {
            let present = reference.as_str() == "TEST_KEY";
            Box::pin(async move { Ok(present.then(|| "fixture".to_owned())) })
        }

        fn configured(&self, reference: &CredentialRef) -> BoxedResultFuture<bool> {
            let present = reference.as_str() == "TEST_KEY";
            Box::pin(async move { Ok(present) })
        }
    }

    struct TestEnvironment;
    impl LaunchEnvironment for TestEnvironment {
        fn get(&self, _: &str) -> Option<String> {
            None
        }
    }

    fn model_connection() -> dsh_account_deepseek_auth::units::u004a::ConnectionFactory {
        Arc::new(|| {
            Ok(DeepSeekAuthConnection {
                base_url: "https://model.example/v1".into(),
                ..Default::default()
            })
        })
    }

    /// dsh-codex-subscription's settings page asks which web sources can be
    /// used, and the source of DeepSeek answers from its sign-in.
    #[cfg(unix)]
    #[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_plugin_reads_the_sign_in_outside_a_tool_call() {
        let directory = tempfile::tempdir().unwrap();
        let (subagents, agents, _) =
            super::super::subagent_service::tests::service_with_registry(&directory.path().join("sessions")).await;
        let (auth, _connection) = signed_in();
        let bridge = Arc::new(NodeJsBridge::default());
        super::super::agent_plane_bridge::install_agent_plane_bridge(&bridge, agents, subagents, None, Some(auth), None, None);
        reads_its_sources(&bridge).await;
    }

    /// balance-dsh searches the web as it starts, before the agent plane.
    #[cfg(unix)]
    #[dsh_prelude::tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_starting_plugin_reads_the_sign_in() {
        let (auth, _connection) = signed_in();
        let bridge = Arc::new(NodeJsBridge::default());
        let host = Host(auth, bridge.clone());
        let mut runtime = dsh_cordis::Runtime::new();
        runtime.mount(&host).await.unwrap();
        reads_its_sources(&bridge).await;
    }

    #[cfg(unix)]
    struct Host(Arc<DeepSeekAuth>, Arc<NodeJsBridge>);

    #[cfg(unix)]
    #[dsh_prelude::async_trait]
    impl dsh_cordis::Plugin for Host {
        fn name(&self) -> &'static str {
            "host"
        }

        async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
            ctx.provide("deepseekAuth", self.0.clone())?;
            self.1.add_host_service_handler(Arc::new(DeepSeekAuthBridgeHandler(ctx.weak_services())));
            Ok(())
        }
    }

    #[cfg(unix)]
    fn signed_in() -> (Arc<DeepSeekAuth>, impl Sized) {
        let auth = Arc::new(DeepSeekAuth::new(Arc::new(TestCredentials), Arc::new(TestEnvironment), None));
        let connection = auth.connect(DeepSeekAuthKind::ApiKey, "deepseek-official", model_connection()).unwrap();
        (auth, connection)
    }

    #[cfg(unix)]
    async fn reads_its_sources(bridge: &NodeJsBridge) {
        use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsPluginSpec};
        let directory = tempfile::tempdir().unwrap();
        let (seen, plugin) = (directory.path().join("seen.json"), directory.path().join("sources.mjs"));
        let source = r#"
import { writeFileSync } from 'node:fs';
export const inject = ['deepseekAuth'];
export function apply(ctx) {
  const request = { consumer: 'web', accepts: ['api-key', 'account'], billing: 'auto', destination: { path: '/fetch' } };
  setTimeout(() => {
    let seen;
    try {
      const { deepseekAuth } = ctx;
      seen = [deepseekAuth.candidates(request).map(({ kind, endpoint }) => [kind, endpoint]), deepseekAuth.routeKind('deepseek-official'), deepseekAuth.routeKind('nim') ?? null];
    } catch (error) { seen = String(error.stack); }
    writeFileSync(SEEN, JSON.stringify(seen));
  });
}
"#;
        std::fs::write(&plugin, source.replace("SEEN", &json!(seen.to_string_lossy()).to_string())).unwrap();
        let scope = EvalScope { service_names: vec!["deepseekAuth".to_owned()], ..EvalScope::default() };
        bridge.activate_plugin(&JsPluginSpec::new("sources", plugin.to_string_lossy()), &scope).await.unwrap();
        let mut answer = Value::Null;
        for _ in 0..500 {
            match std::fs::read(&seen).ok().and_then(|text| dsh_prelude::serde_json::from_slice(&text).ok()) {
                Some(value) => { answer = value; break }
                None => dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(10)).await,
            }
        }
        let sources = json!([["api-key", "https://model.example/fetch"], ["account", "https://api.deepseek.com/fetch"]]);
        assert_eq!(answer, json!([sources, "api-key", null]));
    }

    #[dsh_prelude::tokio::test]
    async fn snapshot_and_candidate_operations_use_native_route_and_overrides() {
        let auth = DeepSeekAuth::new(Arc::new(TestCredentials), Arc::new(TestEnvironment), None);
        let _connection = auth.connect(DeepSeekAuthKind::ApiKey, "deepseek-official", model_connection()).unwrap();
        let official = snapshot(&auth, Some("deepseek-official"));
        assert_eq!(official["kind"], "api-key");
        assert_eq!(
            official["bindings"]["api-key"]["origin"],
            "https://model.example"
        );
        assert!(snapshot(&auth, Some("nim"))["kind"].is_null());
        let mut params = json!({
            "request": {
                "consumer": "test",
                "accepts": ["api-key"],
                "billing": "api-key",
                "route": "nim",
                "destination": { "url": "https://tools.example/search" },
                "connections": { "api-key": { "baseURL": "https://tools.example", "reference": "TEST_KEY" } },
                "apiKeyHeaders": ["x-api-key"],
            },
            "kind": "api-key",
            "reference": "TEST_KEY",
            "endpoint": "https://tools.example/search",
        });
        assert_eq!(
            call(&auth, "configured", params.clone()).await.unwrap(),
            Some(json!(true))
        );
        let authorization = call(&auth, "resolve", params.clone())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(authorization["headers"], json!({ "x-api-key": "fixture" }));
        params["endpoint"] = json!("https://old.example/search");
        assert!(call(&auth, "resolve", params).await.is_err());
    }
}
