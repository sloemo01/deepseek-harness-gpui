//! Moves a phone from the local network to an encrypted address.
//!
//! Browsers offer a microphone and WebGPU only on an encrypted page. A signed-in
//! phone on the local network asks here for one, and gets a code of its own to
//! sign in there without a scan. It works once and for [`LIFETIME`].
//!
//! There are two such addresses. A code for Tailscale's opens nothing in the
//! local network, so a listener there gains nothing from it. A code for the
//! encrypted door of the local network ([`LOCAL_PATH`]) could be used by a
//! listener who is faster than the phone, who could as well use the phone's own
//! key, which passes the same network unencrypted until then.

use std::path::Path;
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, Method};
use dsh_host_webserver::units::u007c::WebResponse;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::super::phone_door::CHECK_PATH;
use super::{
    CERTIFICATE_PATH, PATH, Phone, Phones, Reach, answer, certificate, is_encrypted, network,
    random,
};

/// Asked by a page on the local network. The door lets no phone without a key
/// through to it.
pub(in crate::webhost) const SECURE_PATH: &str = "/gpui/phone/secure";
/// The same for the encrypted door of the local network.
pub(in crate::webhost) const LOCAL_PATH: &str = "/gpui/phone/local";
/// How long the code can be used.
const LIFETIME: Duration = Duration::from_secs(60);

/// Where a code signs the phone in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Address {
    Tailscale,
    Local,
}

/// The address `headers` came through, if a code can lead there.
fn address(headers: &HeaderMap) -> Option<Address> {
    match (network(headers), is_encrypted(headers)) {
        (None, _) => Some(Address::Tailscale),
        (Some(_), true) => Some(Address::Local),
        (Some(_), false) => None,
    }
}

/// A code for one phone.
pub(super) struct Handover {
    code: String,
    address: Address,
    /// The local network of the phone.
    network: Option<String>,
    issued: Instant,
    used: bool,
    /// The phone that asked, and the end of its sign-in.
    phone: String,
    removed: CancellationToken,
}

impl Handover {
    fn is_recent(&self) -> bool {
        self.issued.elapsed() < LIFETIME
    }

    fn opens(&self, code: &str, headers: &HeaderMap) -> bool {
        let here = address(headers) == Some(self.address)
            && (self.address == Address::Tailscale || self.network.as_deref() == network(headers));
        here && !self.used
            && self.is_recent()
            && !self.removed.is_cancelled()
            && self.code == code
    }
}

impl Phones {
    /// Tell the phone behind `headers` whether the encrypted address is ready,
    /// and for a POST, a link that signs it in there. The link grants a sign-in,
    /// so it must not be logged. Tailscale's settings are never changed.
    pub(in crate::webhost) async fn secure(
        &self,
        method: &Method,
        headers: &HeaderMap,
        program: Option<&Path>,
    ) -> WebResponse {
        let Some(phone) = self.behind(headers).filter(|phone| phone.network.is_some()) else {
            return answer(403, &json!({ "error": "local-phone-only" }));
        };
        if method != Method::POST {
            let state = self.reach(program).await.name();
            return answer(200, &json!({ "state": state }));
        }
        let code = self.hand_over(phone, Address::Tailscale);
        // The code keeps the door open from here on; an address that was known
        // before may have none.
        *self.address.lock().await = None;
        match self.reach(program).await {
            Reach::Ready(origin) => answer(
                200,
                &json!({ "url": format!("{origin}{PATH}?code={code}") }),
            ),
            reach => {
                self.handovers().retain(|handover| handover.code != code);
                answer(409, &json!({ "state": reach.name() }))
            }
        }
    }

    /// Tell the phone behind `headers` what it needs for the encrypted door of
    /// the local network, and for a POST, a link that signs it in there. The link
    /// grants a sign-in, so it must not be logged.
    pub(in crate::webhost) async fn local(
        &self,
        method: &Method,
        headers: &HeaderMap,
    ) -> WebResponse {
        let Some(phone) = self.behind(headers).filter(|phone| phone.network.is_some()) else {
            return answer(403, &json!({ "error": "local-phone-only" }));
        };
        let Some((network, port)) = self.secure_network().await else {
            return answer(404, &json!({ "error": "no-encrypted-address" }));
        };
        let origin = network.secure_origin(port);
        if method == Method::POST {
            let code = self.hand_over(phone, Address::Local);
            return answer(
                200,
                &json!({ "url": format!("{origin}{PATH}?code={code}") }),
            );
        }
        answer(
            200,
            &json!({
                "encrypted": is_encrypted(headers),
                "check": format!("{}{CHECK_PATH}", origin.replacen("https", "wss", 1)),
                "certificate": CERTIFICATE_PATH,
                "name": certificate::title(&network.name),
            }),
        )
    }

    /// A code for `phone`, which replaces its last one.
    fn hand_over(&self, phone: Phone, address: Address) -> String {
        let code = random();
        let mut handovers = self.handovers();
        handovers.retain(|handover| handover.is_recent() && handover.phone != phone.id);
        handovers.push(Handover {
            code: code.clone(),
            address,
            network: phone.network,
            issued: Instant::now(),
            used: false,
            phone: phone.id,
            removed: phone.removed,
        });
        code
    }

    #[cfg(test)]
    pub(in crate::webhost) fn test_handover(&self, headers: &HeaderMap) -> String {
        self.hand_over(self.behind(headers).unwrap(), Address::Tailscale)
    }

    /// Whether `code` signs in the phone behind `headers`.
    pub(in crate::webhost) fn is_handover(&self, code: &str, headers: &HeaderMap) -> bool {
        self.handovers()
            .iter()
            .any(|handover| handover.opens(code, headers))
    }

    /// The phone `code` was made for, if it signs in the phone behind `headers`.
    /// The code is used up by this call.
    pub(in crate::webhost) fn use_handover(
        &self,
        code: &str,
        headers: &HeaderMap,
    ) -> Option<String> {
        let mut handovers = self.handovers();
        let handover = handovers
            .iter_mut()
            .find(|handover| handover.opens(code, headers))?;
        handover.used = true;
        Some(handover.phone.clone())
    }

    /// Whether a phone is on its way to Tailscale's address. A used code counts,
    /// since that phone is in the list only a moment later.
    pub(super) fn hands_over(&self) -> bool {
        self.handovers()
            .iter()
            .any(|handover| handover.address == Address::Tailscale && handover.is_recent())
    }

    fn handovers(&self) -> std::sync::MutexGuard<'_, Vec<Handover>> {
        self.handovers
            .lock()
            .expect("phone handover mutex poisoned")
    }
}

#[cfg(test)]
mod tests {
    use super::super::{NETWORK_HEADER, Network, SCHEME_HEADER, TAILSCALE_STEP};
    use super::*;
    use axum::http::{HeaderValue, header};
    use dsh_host::HostState;
    use serde_json::Value;
    use std::net::SocketAddr;
    use std::sync::Arc;

    fn from(network: Option<&'static str>, cookie: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(network) = network {
            headers.insert(NETWORK_HEADER, HeaderValue::from_static(network));
        }
        headers.insert(header::COOKIE, HeaderValue::from_str(cookie).unwrap());
        headers
    }

    /// The headers of a phone that was signed in through `network`.
    async fn phone(phones: &Phones, network: Option<&'static str>) -> HeaderMap {
        let cookie = phones.sign_in(&from(network, "a=b"), None).await.unwrap();
        from(network, cookie.split(';').next().unwrap())
    }

    #[tokio::test]
    async fn a_code_works_once_through_tailscale_and_ends_with_its_phone() {
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        let (first, second) = (
            phone(&phones, Some("home")).await,
            phone(&phones, Some("home")).await,
        );
        let (dialog, _) = phones.new_code(None);
        let there = HeaderMap::new();

        let (old, code) = (phones.test_handover(&first), phones.test_handover(&first));
        let other = phones.test_handover(&second);
        assert!(
            phones.use_handover(&code, &first).is_none(),
            "not on the local network"
        );
        assert!(phones.use_handover("", &there).is_none() && phones.use_handover(&old, &there).is_none());
        assert!(phones.is_handover(&code, &there) && phones.use_handover(&code, &there).is_some());
        assert!(!phones.is_handover(&code, &there) && phones.use_handover(&code, &there).is_none());
        assert!(
            phones.redeem(&dialog, &there),
            "the dialog's code is another"
        );

        assert!(phones.is_handover(&other, &there), "each phone has its own");
        let id = phones.behind(&second).unwrap().id;
        phones.remove(&id).await.unwrap();
        assert!(phones.use_handover(&other, &there).is_none());

        let late = phones.test_handover(&first);
        for handover in phones.handovers().iter_mut() {
            handover.issued = Instant::now().checked_sub(LIFETIME).unwrap();
        }
        assert!(phones.use_handover(&late, &there).is_none() && !phones.hands_over());
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_phone_that_trusts_the_certificate_moves_to_the_encrypted_address() {
        use super::super::{SECURE_COOKIE_PREFIX, SECURE_STEP};
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let inside = SocketAddr::from(([127, 0, 0, 1], port - SECURE_STEP));
        let _ = phones.host.set((Arc::new(HostState::default()), inside));
        let ask = async |method: Method, headers: &HeaderMap| {
            let answer = phones.local(&method, headers).await;
            let body: Value = serde_json::from_slice(&answer.body).unwrap();
            (answer.status, body)
        };
        let here = phone(&phones, Some("home")).await;
        assert_eq!(ask(Method::GET, &here).await.0, 404, "the door is closed");
        assert_eq!(phones.certificate("en").await.status, 404);
        phones
            .tend_secure(Some(Network {
                address: std::net::Ipv4Addr::LOCALHOST,
                name: "mac.local".to_owned(),
                id: "home".to_owned(),
            }))
            .await;
        assert_eq!(ask(Method::GET, &HeaderMap::new()).await.0, 403);
        assert_eq!(
            ask(Method::GET, &here).await,
            (
                200,
                json!({
                    "encrypted": false,
                    "check": format!("wss://mac.local:{port}/gpui/phone/check"),
                    "certificate": "/gpui/phone/certificate",
                    "name": "DSH on mac",
                })
            )
        );
        assert_eq!(phones.certificate("en").await.status, 200);

        // The code is for the encrypted door of the same network alone.
        let (_, body) = ask(Method::POST, &here).await;
        let code = body["url"]
            .as_str()
            .and_then(|url| url.strip_prefix(&format!("https://mac.local:{port}/gpui/phone?code=")))
            .unwrap();
        let secure = |network: &'static str, cookie: &str| {
            let mut headers = from(Some(network), cookie);
            headers.insert(SCHEME_HEADER, HeaderValue::from_static("https"));
            headers
        };
        for elsewhere in [here.clone(), HeaderMap::new(), secure("cafe", "a=b")] {
            assert!(phones.use_handover(code, &elsewhere).is_none());
        }
        let there = secure("home", "a=b");
        assert!(!phones.hands_over(), "Tailscale's door stays closed");
        let moved = phones.use_handover(code, &there);
        let cookie = phones.sign_in(&there, moved.as_deref()).await.unwrap();
        assert!(cookie.starts_with(SECURE_COOKIE_PREFIX) && cookie.ends_with("; Secure"));

        // One phone with a key for each address.
        let key = cookie.split(';').next().unwrap();
        let plain = here[header::COOKIE].to_str().unwrap();
        assert_eq!(phones.snapshot().len(), 1);
        assert!(phones.signed_in(&secure("home", key)).is_some());
        assert!(phones.signed_in(&here).is_some());
        let swapped = |key: &str| key.split_once('=').unwrap().1.to_owned();
        let plain_there = format!("{SECURE_COOKIE_PREFIX}{}", swapped(plain));
        assert!(phones.signed_in(&secure("home", &plain_there)).is_none());
        let secure_here = format!("dsh-phone={}", swapped(key));
        assert!(phones.signed_in(&from(Some("home"), &secure_here)).is_none());

        // The same through the door itself.
        let root = folder.path().join("phone-certificate/root/root.pem");
        let root = reqwest::Certificate::from_pem(&std::fs::read(root).unwrap()).unwrap();
        let client = |trusts: bool| {
            let client = reqwest::Client::builder()
                .no_proxy()
                .http1_only()
                .resolve("mac.local", SocketAddr::from(([127, 0, 0, 1], port)));
            let client = match trusts {
                true => client.add_root_certificate(root.clone()),
                false => client,
            };
            client.build().unwrap()
        };
        let address = |path: &str| format!("https://mac.local:{port}{path}");
        assert!(client(false).get(address("/health")).send().await.is_err());
        let client = client(true);
        for (cookie, status) in [(key, 200), (plain, 401)] {
            let answer = client.get(address("/health")).header("cookie", cookie);
            assert_eq!(answer.send().await.unwrap().status(), status);
        }
        for (page, status) in [("http://mac.local:4097", 101), ("http://evil.example", 403)] {
            let answer = client
                .get(address(CHECK_PATH))
                .header("origin", page)
                .header("connection", "upgrade")
                .header("upgrade", "websocket")
                .header("sec-websocket-version", "13")
                .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==");
            assert_eq!(answer.send().await.unwrap().status(), status, "{page}");
        }

        phones.remove(&moved.unwrap()).await.unwrap();
        assert!(phones.signed_in(&secure("home", key)).is_none());
        assert!(phones.signed_in(&here).is_none());
    }

    /// The stand-in for Tailscale's program serves the door and nothing else.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_address_is_offered_while_tailscale_serves_it_and_stays_open_for_the_phone() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        let inside = {
            let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            SocketAddr::from((
                [127, 0, 0, 1],
                free.local_addr().unwrap().port() - TAILSCALE_STEP,
            ))
        };
        let _ = phones.host.set((Arc::new(HostState::default()), inside));
        let (program, told) = (folder.path().join("tailscale"), folder.path().join("told"));
        let install = |state: &str| {
            let served = json!({
                "TCP": { "8443": { "HTTPS": true } },
                "Web": { "mac.example.ts.net:8443": { "Handlers": { "/": {
                    "Proxy": format!("http://127.0.0.1:{}", inside.port() + TAILSCALE_STEP),
                } } } },
            });
            let script = format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\n[ \"$1\" = serve ] && echo '{served}' && exit\necho '{{\"BackendState\":\"{state}\",\"Self\":{{\"DNSName\":\"mac.example.ts.net.\"}}}}'\n",
                told.display()
            );
            std::fs::write(&program, script).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let here = phone(&phones, Some("home")).await;
        let ask = async |method: Method, headers: &HeaderMap| {
            let answer = phones.secure(&method, headers, Some(&program)).await;
            let body: Value = serde_json::from_slice(&answer.body).unwrap();
            (answer.status, body)
        };

        install("Stopped");
        assert_eq!(
            ask(Method::GET, &here).await,
            (200, json!({ "state": "off" }))
        );
        assert_eq!(
            ask(Method::POST, &here).await,
            (409, json!({ "state": "off" }))
        );
        assert!(!phones.hands_over(), "no code is left behind");

        install("Running");
        assert_eq!(
            ask(Method::GET, &here).await,
            (200, json!({ "state": "ready" }))
        );
        assert!(!phones.hands_over(), "the question makes no code");
        // Nothing needs the door, so it closes, while the address is still known.
        phones.tend_tailscale(Some(&program)).await;
        assert!(phones.tailscale.lock().await.0.is_none());

        let (status, body) = ask(Method::POST, &here).await;
        assert_eq!(status, 200);
        let code = body["url"]
            .as_str()
            .and_then(|url| url.strip_prefix("https://mac.example.ts.net:8443/gpui/phone?code="))
            .unwrap();
        phones.tend_tailscale(Some(&program)).await;
        assert!(
            phones.tailscale.lock().await.0.is_some(),
            "a phone is on its way"
        );
        assert!(phones.use_handover(code, &HeaderMap::new()).is_some());

        let said = std::fs::read_to_string(&told).unwrap();
        assert!(
            said.lines()
                .all(|line| ["status --json", "serve status --json"].contains(&line))
        );
        assert!(phones.behind(&here).is_some());
    }
}
