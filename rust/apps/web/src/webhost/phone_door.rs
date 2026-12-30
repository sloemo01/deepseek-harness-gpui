//! The ways from a phone to the desktop Host.
//!
//! The Host itself listens on this Mac alone and answers browsers there.
//! [`Door`] is a second listener for phones, which serves the same routes. It
//! lets a request through only if it comes from where the door leads to, names
//! this Mac, and was not sent by another site. Without a phone's key it serves
//! the sign-in alone: routes of plugins check their callers themselves, or not
//! at all. The app's own session is not passed on, so it cannot be used from
//! outside.
//!
//! One door listens on the Mac's address in the local network. That connection
//! is not encrypted: browsers accept no certificate for a local address without
//! a warning. [`super::phones`] therefore opens it only on request, and only in
//! the network a phone was added in. The encrypted door beside it is for phones
//! that installed this Mac's own certificate. The third listens on this Mac
//! alone, for Tailscale, which ends the encryption and passes requests on.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Weak};

use axum::extract::connect_info::Connected;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, FromRequestParts as _, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse as _, Response};
use axum::serve::IncomingStream;
use dsh_host::{HostState, TlsConfig, TlsListener};
use tokio::net::TcpListener;
use tokio_util::sync::{CancellationToken, DropGuard};

/// Names the local network a request came through. Set by the door alone; a
/// request that reaches the Host directly gains nothing from it.
pub(super) const NETWORK_HEADER: HeaderName = HeaderName::from_static("x-dsh-phone-network");
/// Tailscale marks requests from the internet with it.
const FUNNEL_HEADER: HeaderName = HeaderName::from_static("tailscale-funnel-request");
pub(super) const SCHEME_HEADER: HeaderName = HeaderName::from_static("x-forwarded-proto");
/// A WebSocket of the encrypted door that ends at once. The page without
/// encryption opens it to see whether this phone trusts the certificate; a page
/// cannot tell that from a request to another address.
pub(super) const CHECK_PATH: &str = "/gpui/phone/check";
/// Paths that belong to the app's window and to browsers on this Mac.
const CLOSED: [&str; 5] = [
    super::phones::API_PATH,
    "/gpui/open",
    "/oauth/callback",
    // Editing these folders gives sessions new writable roots on the Host.
    "/api/workspace/canUpdateEnvironment",
    "/api/workspace/updateEnvironment",
];
/// What a phone may open without a key: the sign-in, the page that says it is
/// signed out, and what its Home Screen reads for the icon.
const OPEN: [&str; 11] = [
    super::phones::PATH,
    super::phones::CERTIFICATE_PATH,
    "/gpui",
    "/gpui/",
    "/gpui/session",
    "/gpui/manifest.webmanifest",
    "/gpui/apple-touch-icon.png",
    "/gpui/favicon.svg",
    "/gpui/icon-192.png",
    "/gpui/icon-512.png",
    "/gpui/icon-maskable-512.png",
];
/// A name for the loopback address, which then stands for the local network, for
/// checks that must not open this Mac to others.
const TEST_VARIABLE: &str = "DSH_PHONE_NETWORK";

/// The local network this Mac is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Network {
    /// This Mac's address there.
    pub address: Ipv4Addr,
    /// This Mac's name there.
    pub name: String,
    /// Tells this network from others.
    pub id: String,
}

/// The local network, or `None` while this Mac is in none.
pub(super) fn network() -> Option<Network> {
    if let Some(name) = std::env::var(TEST_VARIABLE)
        .ok()
        .filter(|name| !name.is_empty())
    {
        return Some(Network {
            address: Ipv4Addr::LOCALHOST,
            name,
            id: "test".to_owned(),
        });
    }
    system::network()
}

/// Where a door leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Local(Network),
    /// The same network, encrypted with this Mac's own certificate.
    Secure(Network),
    /// Tailscale's own network, where this is the Mac's name.
    Tailscale(String),
}

/// The open door. Dropping it closes the listener; connections that are open
/// end with the sign-in of their phone.
pub(super) struct Door {
    pub side: Side,
    pub port: u16,
    _open: DropGuard,
}

/// The address a connection comes from.
#[derive(Clone, Copy)]
struct Caller(SocketAddr);

impl Connected<IncomingStream<'_, TcpListener>> for Caller {
    fn connect_info(stream: IncomingStream<'_, TcpListener>) -> Self {
        Self(*stream.remote_addr())
    }
}

impl Connected<IncomingStream<'_, TlsListener>> for Caller {
    fn connect_info(stream: IncomingStream<'_, TlsListener>) -> Self {
        Self(*stream.remote_addr())
    }
}

impl Door {
    /// Listen for `side` on `port`, or on a free one for 0, and pass requests
    /// on to `host`, which listens at `inside`. The door is encrypted with
    /// `certificate` if there is one.
    pub async fn open(
        side: Side,
        port: u16,
        host: Arc<HostState>,
        inside: SocketAddr,
        phones: Weak<super::phones::Phones>,
        certificate: Option<&TlsConfig>,
    ) -> std::io::Result<Self> {
        let certificate = certificate
            .map(dsh_host::load_tls_server_config)
            .transpose()?;
        let address = match &side {
            Side::Local(network) | Side::Secure(network) => {
                HeaderValue::from_str(&network.id).map_err(std::io::Error::other)?;
                network.address
            }
            Side::Tailscale(_) => Ipv4Addr::LOCALHOST,
        };
        let listener = TcpListener::bind((address, port)).await?;
        let port = listener.local_addr()?.port();
        let gate = Arc::new(Gate {
            side: side.clone(),
            port,
            inside: inside.to_string(),
            phones,
        });
        let app = dsh_host::router(host)
            .layer(middleware::from_fn_with_state(gate, pass))
            .into_make_service_with_connect_info::<Caller>();
        let closed = CancellationToken::new();
        let open = closed.clone().drop_guard();
        tokio::spawn(async move {
            let closed = closed.cancelled_owned();
            let served = match certificate {
                Some(certificate) => {
                    axum::serve(TlsListener::new(listener, certificate), app)
                        .with_graceful_shutdown(closed)
                        .await
                }
                None => axum::serve(listener, app).with_graceful_shutdown(closed).await,
            };
            if let Err(error) = served {
                tracing::warn!("phones are not served any more: {error}");
            }
        });
        Ok(Self {
            side,
            port,
            _open: open,
        })
    }
}

impl Network {
    /// The address a phone opens in this network, on the door's `port`.
    pub fn origin(&self, port: u16) -> String {
        format!("http://{}:{port}", self.name)
    }

    /// The same for the encrypted door.
    pub fn secure_origin(&self, port: u16) -> String {
        format!("https://{}:{port}", self.name)
    }
}

/// What a request must carry to pass the door.
struct Gate {
    side: Side,
    /// Where the door listens.
    port: u16,
    /// Where the Host itself listens.
    inside: String,
    phones: Weak<super::phones::Phones>,
}

async fn pass(
    State(gate): State<Arc<Gate>>,
    ConnectInfo(Caller(caller)): ConnectInfo<Caller>,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if path == CHECK_PATH {
        return match gate.is_near(caller.ip()) && gate.is_check(request.headers()) {
            true => check(request).await,
            false => (StatusCode::FORBIDDEN, "forbidden").into_response(),
        };
    }
    if !gate.is_near(caller.ip())
        || CLOSED.contains(&path)
        || request.headers().contains_key(FUNNEL_HEADER)
        || !gate.is_own_page(request.headers())
    {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    let open = OPEN.contains(&path);
    gate.translate(request.headers_mut());
    request.extensions_mut().insert(ConnectInfo(caller));
    let phones = gate.phones.upgrade();
    if !open && phones.is_none_or(|phones| phones.signed_in(request.headers()).is_none()) {
        return (StatusCode::UNAUTHORIZED, "signed out").into_response();
    }
    next.run(request).await
}

/// Open the WebSocket and end it.
async fn check(request: Request) -> Response {
    let (mut parts, _) = request.into_parts();
    match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
        Ok(upgrade) => upgrade.on_upgrade(async |socket| drop(socket)),
        Err(refused) => refused.into_response(),
    }
}

impl Gate {
    /// Whether a page of this Mac asks the encrypted door for [`CHECK_PATH`].
    /// The page came through another door, so its port is another.
    fn is_check(&self, headers: &HeaderMap) -> bool {
        let Side::Secure(Network { address, name, .. }) = &self.side else {
            return false;
        };
        let page = only(headers, header::ORIGIN)
            .and_then(|origin| origin.split_once("://"))
            .and_then(|(_, page)| page.rsplit_once(':'))
            .map(|(name, _)| name);
        only(headers, header::HOST).is_some_and(|host| self.is_own_name(host))
            && page.is_some_and(|page| {
                page.eq_ignore_ascii_case(name) || page == address.to_string()
            })
    }

    fn is_near(&self, caller: IpAddr) -> bool {
        let IpAddr::V4(caller) = caller.to_canonical() else {
            return false;
        };
        match &self.side {
            Side::Local(network) | Side::Secure(network) => {
                caller.is_private()
                    || caller.is_link_local()
                    || (network.address.is_loopback() && caller.is_loopback())
            }
            Side::Tailscale(_) => caller.is_loopback(),
        }
    }

    /// Whether `host`, the value of the header, names this Mac.
    fn is_own_name(&self, host: &str) -> bool {
        match &self.side {
            Side::Local(Network { address, name, .. })
            | Side::Secure(Network { address, name, .. }) => [name, &address.to_string()]
                .iter()
                .any(|name| format!("{name}:{}", self.port).eq_ignore_ascii_case(host)),
            // Any port: which one Tailscale serves is its own setting.
            Side::Tailscale(name) => host
                .rsplit_once(':')
                .filter(|(_, port)| port.parse::<u16>().is_ok())
                .map_or(host, |(name, _)| name)
                .eq_ignore_ascii_case(name),
        }
    }

    /// Whether the request names this Mac and no other site sent it. A name of
    /// someone else's that leads here is refused with that.
    fn is_own_page(&self, headers: &HeaderMap) -> bool {
        let Some(host) = only(headers, header::HOST) else {
            return false;
        };
        let scheme = match &self.side {
            Side::Local(_) => "http://",
            Side::Secure(_) | Side::Tailscale(_) => "https://",
        };
        let origin = match headers.contains_key(header::ORIGIN) {
            true => {
                only(headers, header::ORIGIN).and_then(|origin| origin.strip_prefix(scheme))
                    == Some(host)
            }
            false => true,
        };
        self.is_own_name(host) && origin
    }

    /// Give a request that passed the form the Host expects of its own page.
    fn translate(&self, headers: &mut HeaderMap) {
        let prefix = match &self.side {
            Side::Secure(_) => super::phones::SECURE_COOKIE_PREFIX,
            Side::Local(_) | Side::Tailscale(_) => super::phones::COOKIE_PREFIX,
        };
        let key = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|cookie| cookie.to_str().ok())
            .flat_map(|cookie| cookie.split(';'))
            .map(str::trim)
            .filter(|cookie| cookie.starts_with(prefix))
            .collect::<Vec<_>>()
            .join("; ");
        let foreign: Vec<_> = headers
            .keys()
            .filter(|name| name.as_str().starts_with("x-forwarded-") || **name == header::FORWARDED)
            .cloned()
            .collect();
        for name in foreign
            .iter()
            .chain([&header::COOKIE, &header::REFERER, &NETWORK_HEADER])
        {
            headers.remove(name);
        }
        if let Ok(key) = HeaderValue::from_str(&key)
            && !key.is_empty()
        {
            headers.insert(header::COOKIE, key);
        }
        if let Ok(inside) = HeaderValue::from_str(&self.inside) {
            headers.insert(header::HOST, inside);
        }
        if headers.contains_key(header::ORIGIN)
            && let Ok(inside) = HeaderValue::from_str(&format!("http://{}", self.inside))
        {
            headers.insert(header::ORIGIN, inside);
        }
        if let Side::Local(network) | Side::Secure(network) = &self.side
            && let Ok(id) = HeaderValue::from_str(&network.id)
        {
            headers.insert(NETWORK_HEADER, id);
        }
        if let Side::Secure(_) | Side::Tailscale(_) = &self.side {
            headers.insert(SCHEME_HEADER, HeaderValue::from_static("https"));
        }
    }
}

/// The value of a header that is there exactly once.
fn only(headers: &HeaderMap, name: HeaderName) -> Option<&str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

/// What macOS knows about the networks this Mac is in.
#[cfg(target_os = "macos")]
mod system {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use core_foundation::array::CFArray;
    use core_foundation::base::{CFType, TCFType as _};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;
    use sha2::{Digest as _, Sha256};
    use system_configuration::dynamic_store::{SCDynamicStore, SCDynamicStoreBuilder};

    use super::Network;

    type Values = CFDictionary<CFString, CFType>;

    pub fn network() -> Option<Network> {
        let store = SCDynamicStoreBuilder::new("DSH phones").build()?;
        let name = text(&read(&store, "Setup:/Network/HostNames")?, "LocalHostName")?;
        let first = read(&store, "State:/Network/Global/IPv4")
            .and_then(|global| text(&global, "PrimaryService"));
        let keys = store.get_keys("State:/Network/Service/[^/]+/IPv4")?;
        let mut found = None;
        for key in keys.iter() {
            let key = key.to_string();
            let Some(network) = read(&store, &key).and_then(|service| local(&service, &name))
            else {
                continue;
            };
            if first
                .as_ref()
                .is_some_and(|first| key.contains(first.as_str()))
            {
                return Some(network);
            }
            found.get_or_insert(network);
        }
        found
    }

    /// `service` as a local network: Wi-Fi or a cable, with a private address
    /// and a router that can be told from others.
    fn local(service: &Values, name: &str) -> Option<Network> {
        let interface = text(service, "InterfaceName")?;
        let signature = text(service, "NetworkSignature")?;
        let addresses = service
            .find(CFString::new("Addresses"))?
            .downcast::<CFArray>()?;
        let address = unsafe { CFType::wrap_under_get_rule(*addresses.get(0)?) };
        let address: std::net::Ipv4Addr =
            address.downcast::<CFString>()?.to_string().parse().ok()?;
        let usable = interface.starts_with("en")
            && signature.contains("RouterHardwareAddress")
            && address.is_private();
        usable.then(|| Network {
            address,
            name: format!("{name}.local"),
            id: URL_SAFE_NO_PAD.encode(Sha256::digest(signature)),
        })
    }

    fn read(store: &SCDynamicStore, key: &str) -> Option<Values> {
        let values = store.get(key)?.downcast_into::<CFDictionary>()?;
        // The keys of these entries are strings and the values objects.
        Some(unsafe { CFDictionary::wrap_under_get_rule(values.as_concrete_TypeRef()) })
    }

    fn text(values: &Values, key: &'static str) -> Option<String> {
        Some(
            values
                .find(CFString::new(key))?
                .downcast::<CFString>()?
                .to_string(),
        )
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    pub fn network() -> Option<super::Network> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate() -> Gate {
        to(Side::Local(Network {
            address: Ipv4Addr::new(192, 168, 1, 7),
            name: "mac.local".to_owned(),
            id: "home".to_owned(),
        }))
    }

    fn to(side: Side) -> Gate {
        Gate {
            side,
            port: 4100,
            inside: "127.0.0.1:39000".to_owned(),
            phones: Weak::new(),
        }
    }

    fn headers(rows: &[(HeaderName, &'static str)]) -> HeaderMap {
        rows.iter()
            .map(|(name, value)| (name.clone(), HeaderValue::from_static(value)))
            .collect()
    }

    #[test]
    fn only_the_local_network_passes() {
        let gate = gate();
        for near in [
            "192.168.1.20",
            "10.0.0.4",
            "169.254.3.3",
            "::ffff:192.168.1.20",
        ] {
            assert!(gate.is_near(near.parse().unwrap()), "{near}");
        }
        for far in [
            "127.0.0.1",
            "8.8.8.8",
            "100.100.1.1",
            "fe80::1",
            "2001:db8::1",
        ] {
            assert!(!gate.is_near(far.parse().unwrap()), "{far}");
        }
    }

    #[test]
    fn a_request_must_name_this_mac_and_come_from_its_own_page() {
        let gate = gate();
        let own = |rows: &[_]| gate.is_own_page(&headers(rows));
        assert!(own(&[(header::HOST, "Mac.local:4100")]));
        assert!(own(&[
            (header::HOST, "192.168.1.7:4100"),
            (header::ORIGIN, "http://192.168.1.7:4100")
        ]));
        assert!(!own(&[]));
        assert!(!own(&[(header::HOST, "evil.example:4100")]));
        assert!(!own(&[(header::HOST, "mac.local")]));
        for origin in [
            "http://evil.example",
            "null",
            "https://mac.local:4100",
            "http://192.168.1.7:4100",
        ] {
            let rows = [
                (header::HOST, HeaderValue::from_static("mac.local:4100")),
                (header::ORIGIN, HeaderValue::from_static(origin)),
            ];
            assert!(!gate.is_own_page(&rows.into_iter().collect()), "{origin}");
        }
        let mut twice = headers(&[(header::HOST, "mac.local:4100")]);
        twice.append(header::HOST, HeaderValue::from_static("mac.local:4100"));
        assert!(!gate.is_own_page(&twice));
    }

    #[tokio::test]
    async fn the_door_serves_this_mac_by_name_and_closes() {
        let free = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let network = Network {
            address: Ipv4Addr::LOCALHOST,
            name: "localhost".to_owned(),
            id: "test".to_owned(),
        };
        let inside = "127.0.0.1:39000".parse().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let phones = super::super::phones::Phones::open(folder.path()).await;
        let known = headers(&[(NETWORK_HEADER, "test")]);
        let key = phones
            .sign_in(&known, None)
            .await
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let host = Arc::new(HostState::default());
        assert_eq!(network.origin(free), format!("http://localhost:{free}"));
        let side = Side::Local(network);
        let door = Door::open(side, free, host, inside, Arc::downgrade(&phones), None)
            .await
            .unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let status = async |path: &str, host: Option<&str>, key: &str| {
            let mut request = client
                .get(format!("http://127.0.0.1:{}{path}", door.port))
                .header("cookie", key);
            if let Some(host) = host {
                request = request.header("host", host);
            }
            request.send().await.unwrap().status().as_u16()
        };
        assert_eq!(status("/health", None, &key).await, 200);
        assert_eq!(status("/health", Some("evil.example"), &key).await, 403);
        for closed in ["/health", "/", "/a-plugins-route", "/api/remote.mux", super::super::phones::SECURE_PATH] {
            assert_eq!(status(closed, None, "dsh-phone=a.b").await, 401, "{closed}");
        }
        for open in OPEN {
            assert_eq!(
                status(open, None, "a=b").await,
                404,
                "{open} reaches the Host, which has no routes here"
            );
        }
        for closed in CLOSED {
            assert_eq!(status(closed, None, &key).await, 403, "{closed}");
        }
        for method in ["updateEnvironment", "canUpdateEnvironment"] {
            let edit = client
                .post(format!("http://127.0.0.1:{}/api/workspace/{method}?edit=1", door.port))
                .header("cookie", key.as_str())
                .header("content-type", "application/json")
                .body("{}")
                .send()
                .await
                .unwrap();
            assert_eq!(edit.status().as_u16(), 403, "a signed-in phone cannot call {method}");
        }
        drop(door);
        let closed = async {
            while tokio::net::TcpStream::connect(("127.0.0.1", free))
                .await
                .is_ok()
            {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), closed)
            .await
            .expect("the listener closes");
    }

    #[test]
    fn the_encrypted_door_has_its_own_origin_and_cookie() {
        let Side::Local(network) = gate().side else {
            unreachable!("the gate of the local network");
        };
        let gate = to(Side::Secure(network));
        let own = |rows: &[_]| gate.is_own_page(&headers(rows));
        let host = (header::HOST, "mac.local:4100");
        assert!(own(&[host.clone(), (header::ORIGIN, "https://mac.local:4100")]));
        assert!(!own(&[host.clone(), (header::ORIGIN, "http://mac.local:4100")]));

        let check = |rows: &[_]| gate.is_check(&headers(rows));
        assert!(check(&[host.clone(), (header::ORIGIN, "http://mac.local:4097")]));
        assert!(check(&[host.clone(), (header::ORIGIN, "http://192.168.1.7:4097")]));
        assert!(!check(&[host.clone(), (header::ORIGIN, "http://evil.example:4097")]));
        assert!(!check(&[host.clone()]) && !check(&[(header::ORIGIN, "http://mac.local:4097")]));

        let mut sent = headers(&[
            host,
            (header::COOKIE, "dsh-phone=a.b; __Host-dsh-phone=c.d"),
            (NETWORK_HEADER, "elsewhere"),
        ]);
        gate.translate(&mut sent);
        let expected = headers(&[
            (header::HOST, "127.0.0.1:39000"),
            (header::COOKIE, "__Host-dsh-phone=c.d"),
            (NETWORK_HEADER, "home"),
            (SCHEME_HEADER, "https"),
        ]);
        assert_eq!(sent, expected);
    }

    #[test]
    fn tailscale_passes_requests_for_its_own_name_on() {
        let gate = to(Side::Tailscale("mac.example.ts.net".to_owned()));
        assert!(gate.is_near("127.0.0.1".parse().unwrap()));
        assert!(!gate.is_near("192.168.1.20".parse().unwrap()));
        let own = |rows: &[_]| gate.is_own_page(&headers(rows));
        assert!(own(&[(header::HOST, "mac.example.ts.net")]));
        assert!(own(&[
            (header::HOST, "Mac.example.ts.net:8443"),
            (header::ORIGIN, "https://Mac.example.ts.net:8443")
        ]));
        for host in [
            "127.0.0.1:4100",
            "localhost",
            "mac.example.ts.net:x",
            "evil.example",
            "mac.example.ts.net.evil.example",
        ] {
            let rows = [(header::HOST, HeaderValue::from_static(host))];
            assert!(!gate.is_own_page(&rows.into_iter().collect()), "{host}");
        }
        assert!(!own(&[
            (header::HOST, "mac.example.ts.net"),
            (header::ORIGIN, "http://mac.example.ts.net")
        ]));

        let mut sent = headers(&[
            (header::HOST, "mac.example.ts.net"),
            (header::ORIGIN, "https://mac.example.ts.net"),
            (header::COOKIE, "dsh-desktop-session=stolen; dsh-phone=a.b"),
            (HeaderName::from_static("x-forwarded-for"), "100.64.0.9"),
            (NETWORK_HEADER, "home"),
        ]);
        gate.translate(&mut sent);
        let expected = headers(&[
            (header::HOST, "127.0.0.1:39000"),
            (header::ORIGIN, "http://127.0.0.1:39000"),
            (header::COOKIE, "dsh-phone=a.b"),
            (SCHEME_HEADER, "https"),
        ]);
        assert_eq!(sent, expected);
    }

    #[test]
    fn only_a_phones_key_gets_through() {
        let mut sent = headers(&[
            (header::HOST, "mac.local:4100"),
            (header::ORIGIN, "http://mac.local:4100"),
            (header::REFERER, "http://mac.local:4100/gpui/"),
            (
                header::COOKIE,
                "dsh-desktop-session=stolen; dsh-phone=a.b; other=1",
            ),
            (HeaderName::from_static("x-forwarded-proto"), "https"),
            (HeaderName::from_static("x-dsh-phone-network"), "another"),
        ]);
        gate().translate(&mut sent);
        let expected = headers(&[
            (header::HOST, "127.0.0.1:39000"),
            (header::ORIGIN, "http://127.0.0.1:39000"),
            (header::COOKIE, "dsh-phone=a.b"),
            (NETWORK_HEADER, "home"),
        ]);
        assert_eq!(sent, expected);
    }
}
