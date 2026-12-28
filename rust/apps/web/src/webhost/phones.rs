//! Phones that stay signed in to the desktop app.
//!
//! The app's window asks for a code, which works once and for
//! [`CODE_LIFETIME`]. The phone that opens it gets a key of its own in a
//! cookie. The Host stores a hash of each key, so a phone stays signed in
//! across restarts, and removing one leaves the others alone. A phone reaches
//! this Mac through Tailscale or through the local network, each with a door of
//! its own ([`super::phone_door`]). Tailscale's settings are changed only when
//! the person asks for an address, and what they serve already is left alone. A
//! key works only the way its phone was added; [`handover`] gets a phone from
//! the local network a second one for Tailscale.

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use axum::http::{HeaderMap, header};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use dsh_host::HostState;
use dsh_host::authentication::DesktopSecret;
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebResourceRequest, WebResourceRoute, WebResponse,
    WebRouteKind, WebServer, WebServerError, owner_resource,
};
use dsh_util_atomic_write::units::u077b::{WriteFileAtomicOptions, write_file_atomic};
use rand::{Rng as _, RngCore as _};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use tokio_util::sync::CancellationToken;

use super::phone_door::{self, Door, NETWORK_HEADER, Network, SCHEME_HEADER, Side};

mod certificate;
mod handover;
pub(super) use handover::{LOCAL_PATH, SECURE_PATH};

/// Exchanges a code for a phone's key, and answers this Host's own check.
pub(super) const PATH: &str = "/gpui/phone";
/// The certificate a phone installs for the encrypted address in the local network.
pub(super) const CERTIFICATE_PATH: &str = "/gpui/phone/certificate";
/// The window's requests about phones.
pub const API_PATH: &str = "/api/phones";
/// Name of the stored list, in the Host's state folder.
pub const FILE: &str = "phones.json";

const COOKIE: &str = "dsh-phone";
/// What the cookie of a phone starts with.
pub(super) const COOKIE_PREFIX: &str = "dsh-phone=";
/// The cookie of the encrypted address in the local network. Browsers keep a
/// page without encryption from replacing a cookie of one with it, so a shared
/// name would end the sign-in at the other address.
const SECURE_COOKIE: &str = "__Host-dsh-phone";
pub(super) const SECURE_COOKIE_PREFIX: &str = "__Host-dsh-phone=";
/// Browsers cap the lifetime of a cookie at 400 days.
const COOKIE_SECONDS: u64 = 400 * 24 * 60 * 60;
/// How long a code can be used.
const CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
/// How long an address that led here is offered without another check.
const ADDRESS_LIFETIME: Duration = Duration::from_secs(10);
/// How many wrong codes are taken before the short one ends.
const WRONG_CODES: u8 = 10;
/// How long a door stays open after the dialog last asked for it.
const ASKED_LIFETIME: Duration = Duration::from_secs(10);
/// How often the network is looked at while a phone uses it.
const NETWORK_INTERVAL: Duration = Duration::from_secs(15);
/// How often Tailscale is asked for this Mac's name until it has one.
const NAME_INTERVAL: Duration = Duration::from_secs(60);
/// The door for Tailscale listens this far above the Host's own port, which
/// stays the same, so an address keeps leading here after a restart.
const TAILSCALE_STEP: u16 = 2;
/// The same for the encrypted door in the local network.
const SECURE_STEP: u16 = 3;
/// How long a door that did not open is left alone.
const SECURE_PAUSE: Duration = Duration::from_secs(10 * 60);
/// The ports Tailscale serves HTTPS on, in the order they are taken.
const HTTPS_PORTS: [&str; 3] = ["443", "8443", "10000"];
/// Where Tailscale asks its owner to allow HTTPS addresses.
const ALLOW_ORIGIN: &str = "https://login.tailscale.com/";
const PROGRAM_TIMEOUT: Duration = Duration::from_secs(5);
/// Setting an address can include fetching its certificate.
const SET_TIMEOUT: Duration = Duration::from_secs(20);
const CHECK_TIMEOUT: Duration = Duration::from_secs(3);
/// Path of the Tailscale program, in place of the usual ones.
const PROGRAM_VARIABLE: &str = "DSH_TAILSCALE";
const PROGRAMS: [&str; 3] = [
    "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
    "/opt/homebrew/bin/tailscale",
    "/usr/local/bin/tailscale",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Phone {
    id: String,
    name: String,
    /// SHA-256 of the key.
    hash: String,
    /// The same for the key of the encrypted address in the local network, once
    /// the phone is signed in there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secure_hash: Option<String>,
    /// Milliseconds since 1970.
    added_at: i64,
    /// The local network the phone was added in; `None` for one that uses
    /// Tailscale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    network: Option<String>,
    /// Cancelled once the phone is removed.
    #[serde(skip)]
    removed: CancellationToken,
}

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    phones: Vec<Phone>,
}

/// Whether a phone can open this Host, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Reach {
    /// This origin leads to this Host.
    Ready(String),
    /// Tailscale is not installed.
    Missing,
    /// Tailscale does not run.
    Off,
    /// The address does not lead to this Host.
    Unserved,
    /// This Mac is in no local network.
    Offline,
    /// The local network is not open to phones; the dialog can ask for it.
    Closed,
}

impl Reach {
    fn name(&self) -> &'static str {
        match self {
            Self::Ready(_) => "ready",
            Self::Missing => "missing",
            Self::Off => "off",
            Self::Unserved => "unserved",
            Self::Offline => "offline",
            Self::Closed => "closed",
        }
    }
}

/// The door the dialog needs.
#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Network,
    Tailscale,
}

/// A code that was not used yet.
struct Code {
    text: String,
    /// The same to type by hand, for a page the camera does not open: an icon on
    /// the phone's Home Screen has a sign-in of its own. `None` after too many
    /// wrong ones.
    short: Option<String>,
    wrong: u8,
    issued: Instant,
    /// The local network it works in; `None` for one that works through
    /// Tailscale.
    network: Option<String>,
}

/// The signed-in phones of one desktop Host.
pub struct Phones {
    file: PathBuf,
    list: Mutex<Vec<Phone>>,
    code: Mutex<Option<Code>>,
    /// Phones on their way from the local network to the encrypted address.
    handovers: Mutex<Vec<handover::Handover>>,
    /// Held while the list is written, so two changes do not overwrite each other.
    saving: tokio::sync::Mutex<()>,
    /// What an address is asked, and what only this Host answers.
    check: (String, String),
    address: tokio::sync::Mutex<Option<(Instant, String)>>,
    /// For the door, which looks keys up here.
    me: Weak<Self>,
    /// The Host's routes, and where it listens itself.
    host: OnceLock<(Arc<HostState>, SocketAddr)>,
    door: tokio::sync::Mutex<Option<Door>>,
    /// The encrypted door beside it, and when it last did not open.
    secure_door: tokio::sync::Mutex<(Option<Door>, Option<Instant>)>,
    certificates: certificate::Certificates,
    /// The door for Tailscale, and when its name was last asked for.
    tailscale: tokio::sync::Mutex<(Option<Door>, Option<Instant>)>,
    /// When the dialog last asked for a door, and for which.
    asked: Mutex<Option<(Instant, Asked)>>,
    /// The dialog or the list changed what the door is needed for.
    changed: tokio::sync::Notify,
}

impl Phones {
    /// Read the list in `folder`. A list that cannot be read signs no phone in.
    pub async fn open(folder: &Path) -> Arc<Self> {
        let file = folder.join(FILE);
        let list = match tokio::fs::read(&file).await {
            Ok(bytes) => {
                serde_json::from_slice::<Document>(&bytes).map_err(|error| error.to_string())
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Document {
                version: 1,
                phones: Vec::new(),
            }),
            Err(error) => Err(error.to_string()),
        };
        let list = list
            .map(|document| document.phones)
            .unwrap_or_else(|error| {
                tracing::warn!("the list of signed-in phones was not read: {error}");
                Vec::new()
            });
        Arc::new_cyclic(|me| Self {
            file,
            list: Mutex::new(list),
            code: Mutex::default(),
            handovers: Mutex::default(),
            saving: tokio::sync::Mutex::default(),
            check: (random(), random()),
            address: tokio::sync::Mutex::default(),
            me: me.clone(),
            host: OnceLock::new(),
            door: tokio::sync::Mutex::default(),
            secure_door: tokio::sync::Mutex::default(),
            certificates: certificate::Certificates::new(folder),
            tailscale: tokio::sync::Mutex::default(),
            asked: Mutex::default(),
            changed: tokio::sync::Notify::new(),
        })
    }

    /// Serve phones with the routes of `host`, which listens at `inside`. No
    /// door is open before the dialog asks for it or while no phone uses it.
    pub fn serve_phones(self: &Arc<Self>, host: Arc<HostState>, inside: SocketAddr) {
        if self.host.set((host, inside)).is_err() {
            return;
        }
        let phones = self.clone();
        tokio::spawn(async move {
            loop {
                phones.tend().await;
                phones.tend_tailscale(program().as_deref()).await;
                let used = phones.is_asked(Asked::Network)
                    || phones.is_asked(Asked::Tailscale)
                    || !phones.snapshot().is_empty();
                tokio::select! {
                    () = phones.changed.notified() => {}
                    () = tokio::time::sleep(NETWORK_INTERVAL), if used => {}
                }
            }
        });
    }

    fn is_asked(&self, door: Asked) -> bool {
        let asked = self.asked.lock().expect("phone dialog mutex poisoned");
        asked.is_some_and(|(at, asked)| asked == door && at.elapsed() < ASKED_LIFETIME)
    }

    /// Open or close the door for Tailscale. It is open while the dialog asks
    /// for it, while a phone uses it and while one is on its way to it.
    async fn tend_tailscale(&self, program: Option<&Path>) {
        let used = self.hands_over()
            || self.snapshot().iter().any(|phone| phone.network.is_none());
        let name = {
            let mut tailscale = self.tailscale.lock().await;
            let (door, looked) = &mut *tailscale;
            if !used && !self.is_asked(Asked::Tailscale) {
                *door = None;
                return;
            }
            let waits = looked.is_some_and(|looked| looked.elapsed() < NAME_INTERVAL);
            let Some(program) = program.filter(|_| door.is_none() && !waits) else {
                return;
            };
            *looked = Some(Instant::now());
            ask(program, &["status", "--json"])
                .await
                .and_then(|status| own_name(&status))
        };
        if let Some(name) = name {
            self.open_to_tailscale(name).await;
        }
    }

    /// The port of the door for Tailscale, where this Mac is `name`.
    async fn open_to_tailscale(&self, name: String) -> Option<u16> {
        let (host, inside) = self.host.get()?;
        let side = Side::Tailscale(name);
        let mut tailscale = self.tailscale.lock().await;
        let door = &mut tailscale.0;
        if door.as_ref().is_none_or(|open| open.side != side) {
            *door = None;
            let port = inside.port().checked_add(TAILSCALE_STEP)?;
            match Door::open(side, port, host.clone(), *inside, self.me.clone(), None).await {
                Ok(open) => *door = Some(open),
                Err(error) => {
                    tracing::warn!("phones cannot be served through Tailscale: {error}");
                }
            }
        }
        door.as_ref().map(|open| open.port)
    }

    /// Open, move or close the door to the local network. It is open while the
    /// dialog asks for it, and in the networks signed-in phones were added in.
    async fn tend(&self) -> Reach {
        let (reach, network) = self.tend_local().await;
        self.tend_secure(network).await;
        reach
    }

    /// Keep the encrypted door open where the other one to the local network is.
    async fn tend_secure(&self, network: Option<Network>) {
        let mut secure = self.secure_door.lock().await;
        let (door, failed) = &mut *secure;
        let (Some(network), Some((host, inside))) = (network, self.host.get()) else {
            *door = None;
            return;
        };
        let side = Side::Secure(network.clone());
        let waits = failed.is_some_and(|failed| failed.elapsed() < SECURE_PAUSE);
        if waits || door.as_ref().is_some_and(|open| open.side == side) {
            return;
        }
        *door = None;
        let opened = async {
            let files = self.certificates.files(&network).await?;
            let port = inside.port().saturating_add(SECURE_STEP);
            let phones = self.me.clone();
            Door::open(side, port, host.clone(), *inside, phones, Some(&files)).await
        };
        match opened.await {
            Ok(open) => (*door, *failed) = (Some(open), None),
            Err(error) => {
                tracing::warn!("phones get no encrypted address in the local network: {error}");
                *failed = Some(Instant::now());
            }
        }
    }

    /// The network whose encrypted door is open, and the door's port.
    async fn secure_network(&self) -> Option<(Network, u16)> {
        match self.secure_door.lock().await.0.as_ref()? {
            Door {
                side: Side::Secure(network),
                port,
                ..
            } => Some((network.clone(), *port)),
            _ => None,
        }
    }

    /// What a phone installs to trust the encrypted address. It holds no secret.
    pub(super) async fn certificate(&self, language: &str) -> WebResponse {
        let Some((network, _)) = self.secure_network().await else {
            return WebResponse::empty(404);
        };
        match self.certificates.profile(&network.name, language).await {
            Ok(profile) => WebResponse::new(200, profile)
                .header("content-type", "application/x-apple-aspen-config")
                .header("content-disposition", "attachment; filename=\"DSH.mobileconfig\"")
                .header("cache-control", "no-store"),
            Err(error) => {
                tracing::warn!("the certificate for phones was not read: {error}");
                WebResponse::empty(500)
            }
        }
    }

    /// As [`Self::tend`], for the door without encryption. Also returns the
    /// network while the door is open.
    async fn tend_local(&self) -> (Reach, Option<Network>) {
        let mut door = self.door.lock().await;
        let known: Vec<_> = self
            .snapshot()
            .into_iter()
            .filter_map(|phone| phone.network)
            .collect();
        let asked = self.is_asked(Asked::Network);
        let network = (asked || !known.is_empty())
            .then(phone_door::network)
            .flatten();
        let Some(network) = network.filter(|network| asked || known.contains(&network.id)) else {
            *door = None;
            return (Reach::Offline, None);
        };
        let side = Side::Local(network.clone());
        if let Some(open) = door.as_ref().filter(|open| open.side == side) {
            return (Reach::Ready(network.origin(open.port)), Some(network));
        }
        *door = None;
        let Some((host, inside)) = self.host.get() else {
            return (Reach::Unserved, None);
        };
        // The Host's own port, which stays the same, on another address.
        let port = inside.port() + u16::from(network.address.is_loopback());
        // The door is not tried with a request: macOS can take one to this Mac's
        // own address for access to the local network, and ask the person first.
        match Door::open(side, port, host.clone(), *inside, self.me.clone(), None).await {
            Ok(open) => {
                let origin = network.origin(open.port);
                *door = Some(open);
                (Reach::Ready(origin), Some(network))
            }
            Err(error) => {
                tracing::warn!("phones on the local network cannot be served: {error}");
                (Reach::Unserved, None)
            }
        }
    }

    /// A one-time code, long to scan and short to type. It replaces the one
    /// before, and grants a sign-in, so it must not be logged.
    fn new_code(&self, network: Option<String>) -> (String, String) {
        let (code, short) = (random(), short_code());
        *self.code.lock().expect("phone code mutex poisoned") = Some(Code {
            text: code.clone(),
            short: Some(short.clone()),
            wrong: 0,
            issued: Instant::now(),
            network,
        });
        (code, short)
    }

    #[cfg(test)]
    pub(super) fn test_code(&self) -> String {
        self.new_code(None).0
    }

    fn drop_code(&self) {
        self.code.lock().expect("phone code mutex poisoned").take();
    }

    /// Whether the request behind `headers` can use `code`. It is used up by
    /// this call.
    pub(super) fn redeem(&self, code: &str, headers: &HeaderMap) -> bool {
        let mut current = self.code.lock().expect("phone code mutex poisoned");
        let Some(known) = current.as_mut().filter(|known| {
            known.issued.elapsed() < CODE_LIFETIME && known.network.as_deref() == network(headers)
        }) else {
            return false;
        };
        let typed: String = code
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|letter| letter.to_ascii_uppercase())
            .collect();
        if known.text == code || known.short.as_ref() == Some(&typed) {
            current.take();
            return true;
        }
        known.wrong += 1;
        if known.wrong >= WRONG_CODES {
            known.short = None;
        }
        false
    }

    /// The answer to this Host's own `question`.
    pub(super) fn answer(&self, question: &str) -> Option<&str> {
        (question == self.check.0).then_some(self.check.1.as_str())
    }

    /// Sign in the phone behind `headers` and return its `Set-Cookie` value.
    /// `known` is the phone in the list that moved to the encrypted address of
    /// the local network; it stays one phone, with a second key.
    pub(super) async fn sign_in(
        &self,
        headers: &HeaderMap,
        known: Option<&str>,
    ) -> std::io::Result<String> {
        let (secure, local) = (is_encrypted(headers), network(headers));
        let twice = secure && local.is_some();
        let key = random();
        let _saving = self.saving.lock().await;
        let mut list = self.snapshot();
        let moved = list
            .iter_mut()
            .find(|phone| twice && known == Some(phone.id.as_str()));
        let id = match moved {
            Some(phone) => {
                phone.secure_hash = Some(hash(&key));
                phone.id.clone()
            }
            None => {
                let id = uuid::Uuid::new_v4().simple().to_string();
                list.push(Phone {
                    id: id.clone(),
                    name: device(headers).to_owned(),
                    // At the other address the phone has no key yet.
                    hash: hash(if twice { "" } else { &key }),
                    secure_hash: twice.then(|| hash(&key)),
                    added_at: chrono::Utc::now().timestamp_millis(),
                    network: local.map(str::to_owned),
                    removed: CancellationToken::new(),
                });
                id
            }
        };
        self.save(list).await?;
        let name = if twice { SECURE_COOKIE } else { COOKIE };
        Ok(format!(
            "{name}={id}.{key}; Max-Age={COOKIE_SECONDS}; Path=/; HttpOnly; SameSite=Strict{}",
            if secure { "; Secure" } else { "" }
        ))
    }

    /// Sign the phone `id` out and end its connections.
    async fn remove(&self, id: &str) -> std::io::Result<()> {
        let _saving = self.saving.lock().await;
        let (gone, kept): (Vec<_>, Vec<_>) = self
            .snapshot()
            .into_iter()
            .partition(|phone| phone.id == id);
        if gone.is_empty() {
            return Ok(());
        }
        self.save(kept).await?;
        gone.iter().for_each(|phone| phone.removed.cancel());
        Ok(())
    }

    fn snapshot(&self) -> Vec<Phone> {
        self.list.lock().expect("phone list mutex poisoned").clone()
    }

    /// Store `list`, then use it. The caller holds `saving`.
    async fn save(&self, list: Vec<Phone>) -> std::io::Result<()> {
        let document = Document {
            version: 1,
            phones: list,
        };
        let options = WriteFileAtomicOptions {
            mode: 0o600,
            dir_mode: Some(0o700),
        };
        write_file_atomic(&self.file, serde_json::to_vec_pretty(&document)?, options).await?;
        *self.list.lock().expect("phone list mutex poisoned") = document.phones;
        Ok(())
    }

    /// The signal that ends with the sign-in of the phone behind `headers`;
    /// `None` without a signed-in phone.
    pub(super) fn signed_in(&self, headers: &HeaderMap) -> Option<CancellationToken> {
        self.behind(headers).map(|phone| phone.removed)
    }

    /// The signed-in phone that sent `headers`.
    fn behind(&self, headers: &HeaderMap) -> Option<Phone> {
        let twice = is_encrypted(headers) && network(headers).is_some();
        let cookie = if twice { SECURE_COOKIE } else { COOKIE };
        let mut keys = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|cookie| cookie.to_str().ok())
            .flat_map(|cookie| cookie.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .filter(|(name, _)| *name == cookie);
        let (Some((_, value)), None) = (keys.next(), keys.next()) else {
            return None;
        };
        let (id, key) = value.split_once('.').filter(|(_, key)| !key.is_empty())?;
        let hash = hash(key);
        let list = self.list.lock().expect("phone list mutex poisoned");
        let phone = list
            .iter()
            .find(|phone| {
                let known = if twice { phone.secure_hash.as_ref() } else { Some(&phone.hash) };
                phone.id == id && known == Some(&hash)
            })?;
        (phone.network.as_deref() == network(headers)).then(|| phone.clone())
    }

    /// Serve [`API_PATH`] to the window that holds `secret`.
    pub fn mount(
        self: &Arc<Self>,
        server: &WebServer,
        secret: DesktopSecret,
    ) -> Result<(), WebServerError> {
        let phones = self.clone();
        let route = WebResourceRoute {
            kind: WebRouteKind::Exact,
            path: API_PATH.to_owned(),
            resource: owner_resource(move |request| {
                let (phones, secret) = (phones.clone(), secret.clone());
                async move {
                    if !from_window(&request, &secret) {
                        return answer(403, &json!({ "error": "window-only" }));
                    }
                    let program = program();
                    phones.serve(&request.body, program.as_deref()).await
                }
            }),
            auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
        };
        std::mem::forget(server.register_handler_resource(route)?);
        Ok(())
    }

    async fn serve(&self, body: &[u8], program: Option<&Path>) -> WebResponse {
        let request: Value = serde_json::from_slice(body).unwrap_or_default();
        let way = request["way"].as_str().unwrap_or_default();
        *self.asked.lock().expect("phone dialog mutex poisoned") = match way {
            "network" => Some((Instant::now(), Asked::Network)),
            "tailscale" => Some((Instant::now(), Asked::Tailscale)),
            _ => None,
        };
        self.changed.notify_one();
        let mut allow = None;
        match request["do"].as_str() {
            Some("status") => {}
            Some("code") => {
                let reach = self.way(way, program).await;
                let Reach::Ready(origin) = &reach else {
                    return answer(409, &json!({ "state": reach.name() }));
                };
                let network = match way {
                    "network" => match self.door.lock().await.as_ref().map(|door| &door.side) {
                        Some(Side::Local(network)) => Some(network.id.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                let (code, short) = self.new_code(network);
                return answer(
                    200,
                    &json!({
                        "url": format!("{origin}{PATH}?code={code}"),
                        "short": format!("{}-{}", &short[..4], &short[4..]),
                        "seconds": CODE_LIFETIME.as_secs(),
                    }),
                );
            }
            Some("serve") => match self.set_address(program).await {
                Ok(link) => allow = link,
                Err(()) => return answer(500, &json!({ "error": "not-set" })),
            },
            Some("close") => {
                self.drop_code();
                return answer(200, &json!({}));
            }
            Some("remove") => {
                if let Err(error) = self
                    .remove(request["id"].as_str().unwrap_or_default())
                    .await
                {
                    tracing::warn!("a phone was not removed: {error}");
                    return answer(500, &json!({ "error": "not-saved" }));
                }
                self.changed.notify_one();
            }
            _ => return answer(400, &json!({ "error": "unknown-request" })),
        }
        let phones: Vec<_> = self
            .snapshot()
            .iter()
            .map(|phone| {
                json!({
                    "id": phone.id,
                    "name": phone.name,
                    "addedAt": phone.added_at,
                    "way": if phone.network.is_some() { "network" } else { "tailscale" },
                    "secure": phone.secure_hash.is_some(),
                })
            })
            .collect();
        answer(
            200,
            &json!({
                "state": self.way(way, program).await.name(),
                "phones": phones,
                "allow": allow,
            }),
        )
    }

    /// Whether a phone can reach this Host in the `way` the dialog shows:
    /// `network` opens the local network, `none` only says whether there is one.
    async fn way(&self, way: &str, program: Option<&Path>) -> Reach {
        match way {
            "network" => self.tend().await,
            "none" if phone_door::network().is_some() => Reach::Closed,
            "none" => Reach::Offline,
            _ => self.reach(program).await,
        }
    }

    async fn reach(&self, program: Option<&Path>) -> Reach {
        let mut known = self.address.lock().await;
        if let Some((checked, origin)) = known.as_ref()
            && checked.elapsed() < ADDRESS_LIFETIME
        {
            return Reach::Ready(origin.clone());
        }
        let reach = self.look(program).await;
        *known = match &reach {
            Reach::Ready(origin) => Some((Instant::now(), origin.clone())),
            _ => None,
        };
        reach
    }

    async fn look(&self, program: Option<&Path>) -> Reach {
        let Some(program) = program else {
            return Reach::Missing;
        };
        let status = ask(program, &["status", "--json"]).await;
        let Some(name) = status.as_ref().and_then(own_name) else {
            return Reach::Off;
        };
        let door = self.open_to_tailscale(name).await;
        let served = ask(program, &["serve", "status", "--json"])
            .await
            .unwrap_or_default();
        let addresses = addresses(&served);
        // Straight to the door before the way through another server.
        let direct = addresses
            .iter()
            .find(|(_, target)| door.is_some_and(|port| is_local(target, port)));
        if let Some((origin, _)) = direct {
            return Reach::Ready(origin.clone());
        }
        for (origin, target) in addresses {
            if self.leads_here(&target).await {
                return Reach::Ready(origin);
            }
        }
        Reach::Unserved
    }

    /// Have Tailscale serve this Host at an address of its own, unless one leads
    /// here already. The answer is the page where Tailscale wants to be allowed
    /// to do that first, if it does.
    async fn set_address(&self, program: Option<&Path>) -> Result<Option<String>, ()> {
        *self.address.lock().await = None;
        if self.look(program).await != Reach::Unserved {
            return Ok(None);
        }
        let door = self.tailscale.lock().await.0.as_ref().map(|door| door.port);
        let (Some(program), Some(door)) = (program, door) else {
            return Err(());
        };
        let served = ask(program, &["serve", "status", "--json"])
            .await
            .unwrap_or_default();
        let Some(port) = free_port(&served) else {
            tracing::warn!("Tailscale serves something else on every HTTPS port");
            return Err(());
        };
        let arguments = [
            "serve".to_owned(),
            "--bg".to_owned(),
            format!("--https={port}"),
            format!("http://127.0.0.1:{door}"),
        ];
        let said = tell(program, &arguments).await;
        // The program waits for the permission, so it has not ended by itself.
        if let Some(page) = said.split_whitespace().find(|word| word.starts_with(ALLOW_ORIGIN)) {
            return Ok(Some(page.to_owned()));
        }
        match self.look(Some(program)).await {
            Reach::Ready(_) => Ok(None),
            _ => {
                tracing::warn!("Tailscale did not serve the address: {}", said.trim());
                Err(())
            }
        }
    }

    /// Whether `target`, a server on this Mac, passes requests on to this Host.
    async fn leads_here(&self, target: &str) -> bool {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(CHECK_TIMEOUT)
            .build();
        let Ok(client) = client else { return false };
        let address = format!("{target}{PATH}?check={}", self.check.0);
        let Ok(response) = client.get(address).send().await else {
            return false;
        };
        response.status().is_success()
            && response.text().await.is_ok_and(|text| text == self.check.1)
    }
}

/// Whether the app's window itself sent the request. A page the window shows,
/// such as a plugin's, holds the same cookie; WebKit marks its requests with
/// `Sec-Fetch` headers, which a script can neither set nor remove.
pub(super) fn from_window(request: &WebResourceRequest, secret: &DesktopSecret) -> bool {
    let named = |name: &'static str| {
        request
            .headers
            .iter()
            .filter(move |(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    };
    let mut cookies = named("cookie");
    let (Some(cookie), None) = (cookies.next(), cookies.next()) else {
        return false;
    };
    let from_page = request
        .headers
        .iter()
        .any(|(key, _)| key.to_ascii_lowercase().starts_with("sec-fetch-"));
    request.method == "POST" && !from_page && secret.matches_cookie_header(cookie)
}

/// The local network the request came through; `None` for one from this Mac,
/// which includes those Tailscale passes on.
fn network(headers: &HeaderMap) -> Option<&str> {
    headers.get(NETWORK_HEADER)?.to_str().ok()
}

/// Whether the request came encrypted. Tailscale and the encrypted door end the
/// encryption before the Host.
fn is_encrypted(headers: &HeaderMap) -> bool {
    headers
        .get(SCHEME_HEADER)
        .is_some_and(|scheme| scheme == "https")
}

pub(super) fn answer(status: u16, body: &Value) -> WebResponse {
    WebResponse::new(status, body.to_string())
        .header("content-type", "application/json")
        .header("cache-control", "no-store")
}

/// 32 random bytes as text.
/// Eight letters and digits that cannot be taken for one another.
fn short_code() -> String {
    const LETTERS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut letter = || char::from(LETTERS[rand::rngs::OsRng.gen_range(0..LETTERS.len())]);
    (0..8).map(|_| letter()).collect()
}

fn random() -> String {
    let mut bytes = [0; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn hash(key: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(key))
}

/// Whether a phone or a tablet sent the request. The local network is for those
/// alone, whatever they call themselves.
pub(super) fn is_phone(headers: &HeaderMap) -> bool {
    network(headers).is_some() || device(headers) != "Browser"
}

/// What the phone calls itself.
fn device(headers: &HeaderMap) -> &'static str {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|agent| agent.to_str().ok())
        .unwrap_or_default();
    ["iPhone", "iPad", "Android"]
        .into_iter()
        .find(|name| agent.contains(name))
        .unwrap_or("Browser")
}

pub(super) fn program() -> Option<PathBuf> {
    if let Some(program) = std::env::var_os(PROGRAM_VARIABLE).filter(|program| !program.is_empty())
    {
        return Some(program.into());
    }
    PROGRAMS
        .iter()
        .map(PathBuf::from)
        .find(|program| program.is_file())
}

/// What Tailscale's command line answers, or `None` while it does not run.
async fn ask(program: &Path, arguments: &[&str]) -> Option<Value> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(arguments)
        // The program of the Mac app opens its window without this.
        .env("TAILSCALE_BE_CLI", "1")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(PROGRAM_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

/// What Tailscale's command line says to `arguments`, up to [`SET_TIMEOUT`].
async fn tell(program: &Path, arguments: &[String]) -> String {
    use tokio::io::AsyncReadExt as _;
    let child = tokio::process::Command::new(program)
        .args(arguments)
        .env("TAILSCALE_BE_CLI", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    let mut said = Vec::new();
    let Ok(mut child) = child else {
        return String::new();
    };
    let (Some(mut out), Some(mut error)) = (child.stdout.take(), child.stderr.take()) else {
        return String::new();
    };
    let read = async {
        let (mut first, mut second) = ([0; 1024], [0; 1024]);
        let (mut open_out, mut open_error) = (true, true);
        while open_out || open_error {
            tokio::select! {
                read = out.read(&mut first), if open_out => match read {
                    Ok(1..) => said.extend_from_slice(&first[..read.unwrap_or(0)]),
                    _ => open_out = false,
                },
                read = error.read(&mut second), if open_error => match read {
                    Ok(1..) => said.extend_from_slice(&second[..read.unwrap_or(0)]),
                    _ => open_error = false,
                },
            }
            if String::from_utf8_lossy(&said).contains(ALLOW_ORIGIN) && said.ends_with(b"\n") {
                return;
            }
        }
        let _ = child.wait().await;
    };
    let _ = tokio::time::timeout(SET_TIMEOUT, read).await;
    String::from_utf8_lossy(&said).into_owned()
}

/// This Mac's name in Tailscale's network, while Tailscale runs.
fn own_name(status: &Value) -> Option<String> {
    let name = status["Self"]["DNSName"].as_str()?.trim_end_matches('.');
    (status["BackendState"] == "Running" && !name.is_empty()).then(|| name.to_owned())
}

/// The first of [`HTTPS_PORTS`] that Tailscale serves nothing on.
fn free_port(served: &Value) -> Option<&'static str> {
    let sessions = served["Foreground"]
        .as_object()
        .into_iter()
        .flat_map(|sessions| sessions.values());
    let taken: Vec<_> = std::iter::once(served)
        .chain(sessions)
        .filter_map(|config| config["TCP"].as_object())
        .flat_map(|ports| ports.keys())
        .collect();
    HTTPS_PORTS
        .into_iter()
        .find(|port| taken.iter().all(|taken| taken != port))
}

/// Whether `target` is the server on `port` of this Mac.
fn is_local(target: &str, port: u16) -> bool {
    reqwest::Url::parse(target)
        .is_ok_and(|url| url.host_str() == Some("127.0.0.1") && url.port() == Some(port))
}

/// The HTTPS origins that Tailscale serves to its own network from a server on
/// this Mac, each with that server. One that is open to the internet (Funnel)
/// is left out.
fn addresses(served: &Value) -> Vec<(String, String)> {
    let sessions = served["Foreground"]
        .as_object()
        .into_iter()
        .flat_map(|sessions| sessions.values());
    let mut found = Vec::new();
    for config in std::iter::once(served).chain(sessions) {
        for (address, site) in config["Web"].as_object().into_iter().flatten() {
            let Some((host, port)) = address.rsplit_once(':') else {
                continue;
            };
            let public =
                served["AllowFunnel"][address] == true || config["AllowFunnel"][address] == true;
            if public || config["TCP"][port]["HTTPS"] != true {
                continue;
            }
            let Some(target) = site["Handlers"]["/"]["Proxy"]
                .as_str()
                .and_then(local_server)
            else {
                continue;
            };
            let port = if port == "443" {
                String::new()
            } else {
                format!(":{port}")
            };
            found.push((format!("https://{host}{port}"), target));
        }
    }
    found
}

/// The origin of `target` if it is a plain HTTP server on this Mac.
fn local_server(target: &str) -> Option<String> {
    let url = reqwest::Url::parse(target).ok()?;
    let host = url.host_str()?.trim_matches(['[', ']']);
    let local = host == "localhost"
        || host
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback());
    (url.scheme() == "http" && local && url.path() == "/")
        .then(|| url.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(cookie: &str) -> HeaderMap {
        HeaderMap::from_iter([
            (header::COOKIE, HeaderValue::from_str(cookie).unwrap()),
            (
                header::USER_AGENT,
                HeaderValue::from_static("Mozilla/5.0 (iPhone; CPU iPhone OS 26_2)"),
            ),
        ])
    }

    async fn signed_in(phones: &Phones) -> HeaderMap {
        let cookie = phones.sign_in(&headers("a=b"), None).await.unwrap();
        assert!(
            cookie.contains("HttpOnly")
                && cookie.contains("SameSite=Strict")
                && !cookie.contains("Secure")
        );
        headers(cookie.split(';').next().unwrap())
    }

    #[tokio::test]
    async fn a_phone_stays_signed_in_after_a_restart_until_it_is_removed() {
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        let (first, second) = (signed_in(&phones).await, signed_in(&phones).await);

        let restarted = Phones::open(folder.path()).await;
        let open = restarted.signed_in(&first).unwrap();
        assert!(!open.is_cancelled() && restarted.signed_in(&second).is_some());

        let id = restarted.snapshot()[0].id.clone();
        restarted.remove(&id).await.unwrap();
        assert!(open.is_cancelled(), "its connections end");
        assert!(restarted.signed_in(&first).is_none() && restarted.signed_in(&second).is_some());
        let again = Phones::open(folder.path()).await;
        assert!(again.signed_in(&first).is_none() && again.signed_in(&second).is_some());
    }

    #[tokio::test]
    async fn the_list_holds_no_key_and_is_private() {
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        let phone = signed_in(&phones).await;
        let cookie = phone[header::COOKIE].to_str().unwrap();
        let (id, key) = cookie
            .strip_prefix("dsh-phone=")
            .unwrap()
            .split_once('.')
            .unwrap();
        let file = folder.path().join(FILE);
        let stored = std::fs::read_to_string(&file).unwrap();
        assert!(stored.contains(id) && stored.contains("iPhone") && !stored.contains(key));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        for wrong in [
            format!("dsh-phone={id}.{}", random()),
            format!("dsh-phone={}.{key}", random()),
            format!("dsh-phone={id}"),
            format!("dsh-phone={id}.{key}; dsh-phone={id}.{key}"),
        ] {
            assert!(phones.signed_in(&headers(&wrong)).is_none(), "{wrong}");
        }
        std::fs::write(&file, "{").unwrap();
        assert!(
            Phones::open(folder.path())
                .await
                .signed_in(&phone)
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_code_works_once_and_a_new_one_replaces_it() {
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        let redeem = |code: &str| phones.redeem(code, &HeaderMap::new());
        assert!(!redeem(""));
        let (old, code) = (phones.new_code(None).0, phones.new_code(None).0);
        assert!(!redeem(&old) && redeem(&code) && !redeem(&code));
        let closed = phones.new_code(None).0;
        phones.drop_code();
        assert!(!redeem(&closed));
    }

    #[tokio::test]
    async fn a_code_can_be_typed_until_it_was_guessed_at_too_often() {
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        let redeem = |code: &str| phones.redeem(code, &HeaderMap::new());
        let (long, short) = phones.new_code(None);
        assert!(redeem(
            &format!(" {}-{} ", &short[..4], &short[4..]).to_lowercase()
        ));
        assert!(!redeem(&short) && !redeem(&long), "both are one code");

        let (long, short) = phones.new_code(None);
        assert!((0..WRONG_CODES).all(|_| !redeem("AAAA-AAAA")));
        assert!(!redeem(&short) && redeem(&long));
    }

    #[tokio::test]
    async fn a_code_and_a_key_work_only_the_way_they_were_made_for() {
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        let from = |cookie: &str, network: Option<&'static str>| {
            let mut headers = headers(cookie);
            if let Some(network) = network {
                headers.insert(
                    NETWORK_HEADER,
                    axum::http::HeaderValue::from_static(network),
                );
            }
            headers
        };
        let (code, _) = phones.new_code(Some("home".to_owned()));
        assert!(!phones.redeem(&code, &from("a=b", None)));
        assert!(!phones.redeem(&code, &from("a=b", Some("cafe"))));
        assert!(phones.redeem(&code, &from("a=b", Some("home"))));

        let cookie = phones.sign_in(&from("a=b", Some("home")), None).await.unwrap();
        let key = cookie.split(';').next().unwrap();
        for phones in [phones, Phones::open(folder.path()).await] {
            assert!(phones.signed_in(&from(key, Some("home"))).is_some());
            assert!(phones.signed_in(&from(key, Some("cafe"))).is_none());
            assert!(phones.signed_in(&from(key, None)).is_none());
        }
    }

    #[test]
    fn only_the_window_itself_may_ask() {
        let secret = DesktopSecret::generate().unwrap();
        let request = |method: &str, rows: &[(&str, &str)]| WebResourceRequest {
            method: method.into(),
            url: format!("http://x{API_PATH}"),
            headers: rows
                .iter()
                .map(|(name, value)| ((*name).into(), (*value).into()))
                .collect(),
            body: Vec::new(),
            signal: None,
            remote_addr: None,
            local_addr: None,
        };
        let cookie = secret.cookie();
        let window = ("Cookie", cookie.as_str());
        assert!(from_window(&request("POST", &[window]), &secret));
        assert!(!from_window(&request("GET", &[window]), &secret));
        assert!(!from_window(&request("POST", &[]), &secret));
        assert!(!from_window(
            &request("POST", &[window, ("Sec-Fetch-Site", "same-origin")]),
            &secret
        ));
        assert!(!from_window(&request("POST", &[window, window]), &secret));
        let forged = ("cookie", "dsh-desktop-session=x; dsh-phone=a.b");
        assert!(!from_window(&request("POST", &[forged]), &secret));
    }

    #[test]
    fn only_private_https_addresses_of_this_mac_are_offered() {
        let site = |target: &str| json!({ "Handlers": { "/": { "Proxy": target } } });
        let served = json!({
            "TCP": { "443": { "HTTPS": true }, "8443": { "HTTPS": true }, "80": { "HTTP": true }, "10000": { "HTTPS": true } },
            "Web": {
                "mac.example.ts.net:443": site("http://127.0.0.1:3081"),
                "mac.example.ts.net:8443": site("http://10.0.0.2:3081"),
                "mac.example.ts.net:80": site("http://127.0.0.1:3081"),
                "mac.example.ts.net:10000": site("http://127.0.0.1:3081"),
            },
            "AllowFunnel": { "mac.example.ts.net:10000": true },
            "Foreground": { "1": {
                "TCP": { "8444": { "HTTPS": true } },
                "Web": { "mac.example.ts.net:8444": site("http://localhost:4000") },
            } },
        });
        let expected = [
            (
                "https://mac.example.ts.net".to_owned(),
                "http://127.0.0.1:3081".to_owned(),
            ),
            (
                "https://mac.example.ts.net:8444".to_owned(),
                "http://localhost:4000".to_owned(),
            ),
        ];
        assert_eq!(addresses(&served), expected);
        assert!(addresses(&Value::Null).is_empty());
    }

    /// A stand-in for Tailscale's program, and for the server it passes on to.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_code_is_offered_only_for_an_address_that_leads_here() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let phones = Phones::open(folder.path()).await;
        assert_eq!(phones.look(None).await, Reach::Missing);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = phones.clone();
        let page = move |uri: axum::http::Uri| async move {
            let question = uri
                .query()
                .and_then(|query| query.strip_prefix("check="))
                .unwrap_or_default();
            asked
                .answer(question)
                .unwrap_or("another server")
                .to_owned()
        };
        let site = axum::Router::new().route(PATH, axum::routing::get(page));
        tokio::spawn(async move { axum::serve(listener, site).await });

        let program = folder.path().join("tailscale");
        let install = |state: &str, port: u16| {
            let served = json!({
                "TCP": { "443": { "HTTPS": true } },
                "Web": { "mac.example.ts.net:443": { "Handlers": { "/": { "Proxy": format!("http://127.0.0.1:{port}") } } } },
            });
            let script = format!(
                "#!/bin/sh\n[ \"$1\" = serve ] && echo '{served}' && exit\necho '{{\"BackendState\":\"{state}\",\"Self\":{{\"DNSName\":\"mac.example.ts.net.\"}}}}'\n"
            );
            std::fs::write(&program, script).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        install("Stopped", port);
        assert_eq!(phones.look(Some(&program)).await, Reach::Off);
        install("Running", 1);
        assert_eq!(phones.look(Some(&program)).await, Reach::Unserved);
        let other = Phones::open(folder.path()).await;
        install("Running", port);
        assert_eq!(
            other.look(Some(&program)).await,
            Reach::Unserved,
            "that server leads to another Host"
        );

        let status = phones.serve(br#"{"do":"code"}"#, Some(&program)).await;
        assert_eq!(status.status, 200);
        let link: Value = serde_json::from_slice(&status.body).unwrap();
        let code = link["url"]
            .as_str()
            .unwrap()
            .strip_prefix("https://mac.example.ts.net/gpui/phone?code=");
        assert!(phones.redeem(code.unwrap(), &HeaderMap::new()));
    }

    #[test]
    fn an_address_takes_a_port_that_serves_nothing() {
        let served = |ports: Value| json!({ "TCP": ports });
        assert_eq!(free_port(&Value::Null), Some("443"));
        assert_eq!(free_port(&served(json!({ "443": {} }))), Some("8443"));
        let foreground = json!({ "TCP": { "443": {} }, "Foreground": { "1": served(json!({ "8443": {} })) } });
        assert_eq!(free_port(&foreground), Some("10000"));
        let all = json!({ "443": {}, "8443": {}, "10000": {} });
        assert_eq!(free_port(&served(all)), None);
    }

    /// The stand-in for Tailscale's program keeps what it is told to serve.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_address_is_set_beside_what_is_served_already() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let (program, told) = (folder.path().join("tailscale"), folder.path().join("told"));
        let install = |set: &str| {
            let served = |web: &str| format!(r#"{{"TCP":{{"443":{{"HTTPS":true}},"8443":{{"HTTPS":true}}}},"Web":{{"mac.example.ts.net:443":{{"Handlers":{{"/":{{"Proxy":"http://127.0.0.1:1"}}}}}}{web}}}}}"#);
            let script = format!(
                r#"#!/bin/sh
case "$1 $2" in
"status --json") echo '{{"BackendState":"Running","Self":{{"DNSName":"mac.example.ts.net."}}}}' ;;
"serve status") if [ -s '{told}' ]; then echo '{before}'"$(sed 's/.* //' '{told}')"'{after}'; else echo '{{"TCP":{{"443":{{"HTTPS":true}}}},"Web":{{}}}}'; fi ;;
"serve --bg") {set} ;;
esac
"#,
                told = told.display(),
                before = served(r#","mac.example.ts.net:8443":{"Handlers":{"/":{"Proxy":"@"}}}"#).split('@').next().unwrap(),
                after = served(r#","mac.example.ts.net:8443":{"Handlers":{"/":{"Proxy":"@"}}}"#).split('@').nth(1).unwrap(),
            );
            std::fs::write(&program, script).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let phones = Phones::open(folder.path()).await;
        let inside = {
            let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = free.local_addr().unwrap().port();
            SocketAddr::from(([127, 0, 0, 1], port - TAILSCALE_STEP))
        };
        let _ = phones.host.set((Arc::new(HostState::default()), inside));

        install("echo To enable, visit: https://login.tailscale.com/f/serve?node=1; sleep 30");
        let page = phones.set_address(Some(&program)).await;
        assert_eq!(page, Ok(Some("https://login.tailscale.com/f/serve?node=1".to_owned())));
        install("echo no >&2; exit 1");
        assert_eq!(phones.set_address(Some(&program)).await, Err(()));

        install(&format!("echo \"$@\" > '{}'", told.display()));
        assert_eq!(phones.set_address(Some(&program)).await, Ok(None));
        let door = inside.port() + TAILSCALE_STEP;
        let line = std::fs::read_to_string(&told).unwrap();
        assert_eq!(line.trim(), format!("serve --bg --https=8443 http://127.0.0.1:{door}"));
        let ready = Reach::Ready("https://mac.example.ts.net:8443".to_owned());
        assert_eq!(phones.look(Some(&program)).await, ready);

        *phones.asked.lock().unwrap() = Some((Instant::now(), Asked::Tailscale));
        phones.tend_tailscale(Some(&program)).await;
        assert!(phones.tailscale.lock().await.0.is_some(), "the dialog is open");
        *phones.asked.lock().unwrap() = None;
        phones.tend_tailscale(Some(&program)).await;
        assert!(phones.tailscale.lock().await.0.is_none(), "nothing uses it");
        signed_in(&phones).await;
        phones.tailscale.lock().await.1 = None;
        phones.tend_tailscale(Some(&program)).await;
        assert!(phones.tailscale.lock().await.0.is_some(), "a phone uses it");
    }
}
