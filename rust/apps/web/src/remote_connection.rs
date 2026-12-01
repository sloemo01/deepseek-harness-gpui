//! Remote connection Remote namespace, ported from the oracle's
//! `packages/client/remote-connection` deployment answers.
//!
//! The launcher publishes the advertised URL and the token-bearing entry URL
//! once the bound address is known; the unary handlers project the oracle's
//! exact `remoteConnection/status`, `remoteConnection/loginUrl`, and
//! `remoteConnection/pairingRequests` wire shapes from that deployment.

use std::sync::{Arc, Mutex};

use dsh_api_gateway::units::u001::error::RemoteFailure;
use serde_json::{Value, json};

use crate::backend::failure_with_details;

/// Oracle `pollIntervalMs` Config default for status reads.
const STATUS_POLL_INTERVAL_MS: u64 = 1000;
/// Oracle `pairing.pollIntervalMs` Config default.
const PAIRING_POLL_INTERVAL_MS: u64 = 2000;

/// Advertised deployment facts the launcher publishes once the bound address
/// is final. `url` carries no trailing slash, matching the oracle's
/// `getAdvertisedUrl()` wire text; `entry_url` is the token-bearing login URL
/// the oracle derives through its `webserver/entry-url` waterfall.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteConnectionDeployment {
    pub url: String,
    pub entry_url: String,
}

/// Process-shared deployment cell. One cell is created per host composition
/// and shared with the launcher, which publishes exactly once when readiness
/// resolves the ephemeral port.
#[derive(Debug, Clone, Default)]
pub struct RemoteConnectionState {
    deployment: Arc<Mutex<Option<RemoteConnectionDeployment>>>,
}

impl RemoteConnectionState {
    pub fn publish(&self, deployment: RemoteConnectionDeployment) {
        *self
            .deployment
            .lock()
            .expect("remote connection deployment cell poisoned") = Some(deployment);
    }

    fn deployment(&self) -> Result<RemoteConnectionDeployment, RemoteFailure> {
        self.deployment
            .lock()
            .expect("remote connection deployment cell poisoned")
            .clone()
            .ok_or_else(|| {
                failure_with_details(
                    "remote-connection/unavailable",
                    "Configure a reachable, trusted URL before signing in remotely.",
                    json!({ "reason": "unreachable-host" }),
                )
            })
    }
}

/// The oracle's `deployment()` availability decision. Anonymous admission is
/// always allowed on this host because token login is the only browser
/// authentication flow, so `loginUrlAllowed` is true wherever the oracle's
/// authorize waterfall would admit an anonymous document request.
fn deployment_facts(deployment: &RemoteConnectionDeployment) -> (String, &'static str, bool) {
    let url = deployment.url.clone();
    let parsed = url::Url::parse(&url);
    let hostname = parsed
        .as_ref()
        .map(|parsed| parsed.host_str().unwrap_or_default().to_owned())
        .unwrap_or_default();
    if hostname.ends_with(".localhost") || hostname == "[::]" || hostname == "0.0.0.0" {
        return (url, "unreachable-host", false);
    }
    let login_allowed = true;
    let loopback = hostname == "localhost"
        || hostname == "[::1]"
        || (hostname.starts_with("127.")
            && hostname
                .parse::<std::net::Ipv4Addr>()
                .map(|address| address.is_loopback())
                .unwrap_or(false));
    if loopback {
        return (url, "unreachable-host", login_allowed);
    }
    if login_allowed {
        (url, "available", login_allowed)
    } else {
        (url, "untrusted-host", login_allowed)
    }
}

/// `remoteConnection/status`: deployment prerequisites and the state of one
/// invitation. This host never mints QR invitations, so a null id reads `none`
/// and any other id reads `replaced`, exactly as the oracle's empty ticket
/// book answers.
pub fn remote_connection_status(
    state: &RemoteConnectionState,
    id: Value,
) -> Result<Value, RemoteFailure> {
    let deployment = state.deployment()?;
    let (url, availability, login_url_allowed) = deployment_facts(&deployment);
    let ticket = if id.is_null() { "none" } else { "replaced" };
    Ok(json!({
        "url": url,
        "availability": availability,
        "loginUrlAllowed": login_url_allowed,
        "ticket": ticket,
        "pollIntervalMs": STATUS_POLL_INTERVAL_MS,
    }))
}

/// `remoteConnection/loginUrl`: the advertised URL carrying the process
/// launch token. The oracle refuses QR-class bases when the deployment is not
/// available and token login is disallowed; token login remains readable
/// whenever anonymous admission is allowed.
pub fn remote_connection_login_url(state: &RemoteConnectionState) -> Result<Value, RemoteFailure> {
    let deployment = state.deployment()?;
    let (_url, availability, login_url_allowed) = deployment_facts(&deployment);
    if availability != "available" && !login_url_allowed {
        return Err(failure_with_details(
            "remote-connection/unavailable",
            "Configure a reachable, trusted URL before signing in remotely.",
            json!({ "reason": availability }),
        ));
    }
    Ok(json!(deployment.entry_url))
}

/// `remoteConnection/pairingRequests`: pending owner-approval pairing rows.
/// Pairing collection is not composed in this host, so the pending list is
/// empty; the refresh interval is the oracle's validated default.
pub fn remote_connection_pairing_requests() -> Result<Value, RemoteFailure> {
    Ok(json!({
        "requests": [],
        "pollIntervalMs": PAIRING_POLL_INTERVAL_MS,
    }))
}

/// `remoteConnection/decidePairing`: no pairing request is retained by this
/// host, so every decision reports the oracle's `unavailable` outcome.
pub fn remote_connection_decide_pairing() -> Result<Value, RemoteFailure> {
    Ok(json!("unavailable"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> RemoteConnectionState {
        let state = RemoteConnectionState::default();
        state.publish(RemoteConnectionDeployment {
            url: "http://127.0.0.1:3081".to_owned(),
            entry_url: "http://127.0.0.1:3081/?token=probe".to_owned(),
        });
        state
    }

    #[test]
    fn status_matches_oracle_loopback_shape() {
        let value = remote_connection_status(&state(), Value::Null).expect("status");
        assert_eq!(value["url"], json!("http://127.0.0.1:3081"));
        assert_eq!(value["availability"], json!("unreachable-host"));
        assert_eq!(value["loginUrlAllowed"], json!(true));
        assert_eq!(value["ticket"], json!("none"));
        assert_eq!(value["pollIntervalMs"], json!(1000));
    }

    #[test]
    fn status_reads_non_null_invitation_as_replaced() {
        let value = remote_connection_status(&state(), json!("invite-id")).expect("status");
        assert_eq!(value["ticket"], json!("replaced"));
    }

    #[test]
    fn login_url_is_token_bearing() {
        let value = remote_connection_login_url(&state()).expect("login url");
        assert_eq!(value, json!("http://127.0.0.1:3081/?token=probe"));
    }

    #[test]
    fn pairing_requests_empty_with_oracle_interval() {
        let value = remote_connection_pairing_requests().expect("pairing");
        assert_eq!(value, json!({"requests": [], "pollIntervalMs": 2000}));
    }

    #[test]
    fn decide_pairing_is_unavailable_without_collection() {
        assert_eq!(
            remote_connection_decide_pairing().unwrap(),
            json!("unavailable")
        );
    }

    #[test]
    fn wildcard_advertised_host_disallows_login_url() {
        let state = RemoteConnectionState::default();
        state.publish(RemoteConnectionDeployment {
            url: "http://0.0.0.0:3081".to_owned(),
            entry_url: "http://0.0.0.0:3081/?token=probe".to_owned(),
        });
        let value = remote_connection_status(&state, Value::Null).expect("status");
        assert_eq!(value["loginUrlAllowed"], json!(false));
        let error = remote_connection_login_url(&state).expect_err("refused");
        assert_eq!(error.code, "remote-connection/unavailable");
    }
}
