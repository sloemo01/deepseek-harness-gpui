use std::sync::{Arc, Mutex};

use dsh_client_remote_connection::units::u134a::{LoginTickets, PairingLimits, PairingRequests};
use dsh_cordis::{Context, Plugin};
use dsh_host_webserver::units::u007c::{
    WebAdmission, WebAuthPolicy, WebAuthRequest, WebAuthenticationRule, WebServer, WebTransport,
};
use dsh_prelude::{
    anyhow::{Result, anyhow, ensure},
    async_trait,
};
use dsh_vendor_loader::units::u101b::NativeFactory;
use serde::Deserialize;
use serde_json::{Value, json};
use url::{Host, Position, Url};

use super::WebAppService;

pub(super) struct RemoteConnectionFactory([String; 2]);

impl RemoteConnectionFactory {
    pub(super) fn new() -> Self {
        Self(["webServer".into(), "webApp".into()])
    }
}

impl NativeFactory for RemoteConnectionFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: Config = if config.is_null() {
            Config::default()
        } else {
            serde_json::from_value(config)?
        };
        ensure!(
            (100..=i32::MAX as u64).contains(&config.poll_interval_ms),
            "invalid remote-connection pollIntervalMs",
        );
        let limits = config.pairing;
        ensure!(
            (1..=i32::MAX as u64).contains(&limits.poll_interval_ms)
                && (limits.poll_interval_ms + 1..=i32::MAX as u64).contains(&limits.request_ttl_ms)
                && limits.max_requests > 0
                && limits.request_interval_ms > 0,
            "invalid remote-connection pairing limits",
        );
        Ok(Arc::new(RemoteConnectionPlugin(config)))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Config {
    poll_interval_ms: u64,
    pairing: PairingConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            poll_interval_ms: 1_000,
            pairing: PairingConfig::default(),
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PairingConfig {
    request_ttl_ms: u64,
    max_requests: usize,
    request_interval_ms: u64,
    poll_interval_ms: u64,
}

impl Default for PairingConfig {
    fn default() -> Self {
        Self {
            request_ttl_ms: 300_000,
            max_requests: 32,
            request_interval_ms: 1_000,
            poll_interval_ms: 2_000,
        }
    }
}

struct RemoteConnectionPlugin(Config);

#[async_trait]
impl Plugin for RemoteConnectionPlugin {
    fn name(&self) -> &'static str {
        "remote-connection"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let webserver = ctx
            .get::<WebServer>("webServer")
            .ok_or_else(|| anyhow!("remote-connection requires webServer"))?;
        let web_app = ctx
            .get::<WebAppService>("webApp")
            .ok_or_else(|| anyhow!("remote-connection requires webApp"))?;
        let limits = self.0.pairing;
        ctx.provide(
            "remoteConnection",
            Arc::new(RemoteConnectionService {
                webserver,
                web_app,
                poll_interval_ms: self.0.poll_interval_ms,
                pairing_poll_interval_ms: limits.poll_interval_ms,
                tickets: Mutex::new(LoginTickets::default()),
                pairing: Mutex::new(PairingRequests::new(PairingLimits {
                    request_ttl_ms: limits.request_ttl_ms,
                    max_requests: limits.max_requests,
                    request_interval_ms: limits.request_interval_ms,
                    poll_interval_ms: limits.poll_interval_ms,
                })),
            }),
        )?;
        Ok(())
    }
}

pub struct RemoteConnectionService {
    webserver: Arc<WebServer>,
    web_app: Arc<WebAppService>,
    poll_interval_ms: u64,
    pairing_poll_interval_ms: u64,
    tickets: Mutex<LoginTickets>,
    pairing: Mutex<PairingRequests>,
}

impl RemoteConnectionService {
    pub fn status(&self, id: Option<&str>) -> Result<Value> {
        let root = self
            .web_app
            .advertised_url()
            .map_err(|error| anyhow!("{error}"))?;
        let root = Url::parse(&root)?;
        let (availability, login_url_allowed) = deployment(&self.webserver, &root);
        let ticket = self
            .tickets
            .lock()
            .expect("remote login tickets lock poisoned")
            .state(id);
        Ok(json!({
            "url": root.as_str(),
            "availability": availability,
            "loginUrlAllowed": login_url_allowed,
            "ticket": ticket,
            "pollIntervalMs": self.poll_interval_ms,
        }))
    }

    pub fn pairing_requests(&self) -> Value {
        let requests = self
            .pairing
            .lock()
            .expect("pairing requests lock poisoned")
            .list();
        json!({"requests": requests, "pollIntervalMs": self.pairing_poll_interval_ms})
    }
}

fn deployment(webserver: &WebServer, root: &Url) -> (&'static str, bool) {
    let host = root.host();
    if matches!(
        &host,
        Some(Host::Domain(name)) if name.ends_with(".localhost")
    ) || matches!(&host, Some(Host::Ipv4(ip)) if ip.is_unspecified())
        || matches!(&host, Some(Host::Ipv6(ip)) if ip.is_unspecified())
    {
        return ("unreachable-host", false);
    }
    let admission = webserver.authorize(
        &WebAuthRequest {
            method: Some("GET".into()),
            url: root.as_str().into(),
            transport: WebTransport::Http,
            headers: vec![
                (
                    "host".into(),
                    root[Position::BeforeHost..Position::AfterPort].into(),
                ),
                ("origin".into(), root.origin().ascii_serialization()),
            ],
            signal: None,
            socket_destroyed: false,
            remote_addr: None,
        },
        &WebAuthenticationRule::Fixed(WebAuthPolicy::Anonymous),
    );
    let allowed = matches!(admission, WebAdmission::Allow { .. });
    let availability = match host {
        Some(Host::Domain("localhost")) => "unreachable-host",
        Some(Host::Ipv4(ip)) if ip.is_loopback() => "unreachable-host",
        Some(Host::Ipv6(ip)) if ip.is_loopback() => "unreachable-host",
        _ if allowed => "available",
        _ => "untrusted-host",
    };
    (availability, allowed)
}
