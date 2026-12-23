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

fn snapshot(auth: &DeepSeekAuth, route: Option<&str>) -> Value {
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

    #[dsh_prelude::tokio::test]
    async fn snapshot_and_candidate_operations_use_native_route_and_overrides() {
        let auth = DeepSeekAuth::new(Arc::new(TestCredentials), Arc::new(TestEnvironment), None);
        let _connection = auth
            .connect(
                DeepSeekAuthKind::ApiKey,
                "deepseek-official",
                Arc::new(|| {
                    Ok(DeepSeekAuthConnection {
                        base_url: "https://model.example/v1".into(),
                        ..Default::default()
                    })
                }),
            )
            .unwrap();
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
