//! Lets a browser on this Mac use the Host of the running desktop app.
//!
//! The app asks for a link, which holds a code that works once and for
//! [`LINK_LIFETIME`]. The browser exchanges the code for its own session
//! cookie. The key that signs the cookie stays in memory, so every browser
//! session ends with the app, and no session exists before a link was asked
//! for. The app's own credential never reaches a browser. A phone that was
//! signed in stays so; [`super::phones`] keeps its key.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, header};
use axum::routing::{any, get};
use axum::{Router, middleware};
use dsh_host_authentication_token::units::u010c::{
    AuthenticationTokenRuntime, BrowserAuth, Config as AuthenticationConfig,
    InMemoryCredentialProvider, ProcessOwner,
};
use dsh_host_webserver::units::u007c::{
    WebAuthPolicy, WebAuthenticationRule, WebResourceRequest, WebResourceRoute, WebResponse,
    WebRouteKind, WebServer, WebServerError, owner_resource,
};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt as _;

use super::admission::{AdmissionController, auth_request};
use super::assets::AssetService;
use super::phones::{self, Phones};
use super::security::{APP_PERMISSIONS_POLICY, CONTENT_SECURITY_POLICY};
use super::{WebHostConfig, WebHostError, WebHostState};
use crate::backend::BrowserBackend;

/// The page of the browser version.
const APP_PATH: &str = "/gpui/";
/// Where DeepSeek Platform sends the browser after a sign-in.
const CALLBACK_PATH: &str = "/oauth/callback";
/// Exchanges the code of a link for a browser session.
const LINK_PATH: &str = "/gpui/open";
/// How long the code of a link can be used.
const LINK_LIFETIME: Duration = Duration::from_secs(60);
/// Unused links that stay valid beside each other.
const MAX_LINKS: usize = 4;
/// Largest answer of a route shared with the browser host.
const MAX_ANSWER_BYTES: usize = 64 * 1024 * 1024;

/// Answers whether the page is still signed in.
const SESSION_PATH: &str = "/gpui/session";

const EXPIRED_PAGE: &str = include_str!("desktop_browser_expired.html");
const EXPIRED_CODE_PAGE: &str = include_str!("desktop_phone_expired.html");
/// Signs a phone in that comes from its page on the local network.
const ARRIVAL_PAGE: &str = include_str!("desktop_phone_arrival.html");
/// The title of that page, and the one after a code that does not work.
const SIGNED_OUT: &str = "This phone is signed out";
const WRONG_CODE: &str = "That code didn't work";
const EXPIRED_PAGE_POLICY: &str = concat!(
    "default-src 'none'; style-src 'unsafe-inline'; img-src 'self'; manifest-src 'self'; ",
    "form-action 'self'; base-uri 'none'; frame-ancestors 'none'"
);

/// Browser sessions of one running desktop Host.
pub struct DesktopBrowser {
    auth: BrowserAuth,
    admission: Arc<AdmissionController>,
    links: Mutex<VecDeque<(String, Instant)>>,
    phones: Arc<Phones>,
}

impl DesktopBrowser {
    pub async fn create(phones: Arc<Phones>) -> Result<Arc<Self>, WebHostError> {
        let config = WebHostConfig::default();
        let owner = ProcessOwner::new();
        let credentials = InMemoryCredentialProvider::default();
        let days = config.cookie_max_age_days;
        // Both verify one signing key: the first call stores it.
        let auth = BrowserAuth::create(&owner, &credentials, days).await?;
        let runtime = AuthenticationTokenRuntime::create(
            &owner,
            &credentials,
            AuthenticationConfig::resolve(Some(days))?,
        )
        .await?;
        Ok(Arc::new(Self {
            auth,
            admission: AdmissionController::from_runtime(&config, runtime),
            links: Mutex::default(),
            phones,
        }))
    }

    /// A one-time address for the browser, on the Host's own `origin`. It
    /// grants a session, so it must not be logged.
    pub fn link(&self, origin: &str) -> String {
        let code = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let mut links = self.links.lock().expect("browser link mutex poisoned");
        links.retain(|(_, issued)| issued.elapsed() < LINK_LIFETIME);
        while links.len() >= MAX_LINKS {
            links.pop_front();
        }
        links.push_back((code.clone(), Instant::now()));
        format!("{origin}{LINK_PATH}?code={code}")
    }

    /// Whether `code` belongs to an unused link. It is used up by this call.
    fn redeem(&self, code: &str) -> bool {
        let mut links = self.links.lock().expect("browser link mutex poisoned");
        links.retain(|(_, issued)| issued.elapsed() < LINK_LIFETIME);
        let found = links.iter().position(|(known, _)| known == code);
        found.is_some_and(|index| links.remove(index).is_some())
    }

    /// Whether a request comes from this Host's own page. Cookies do not tell
    /// ports apart, so a page of another local server would otherwise act with
    /// the session.
    fn is_own_page(&self, method: &Method, target: &str, headers: &HeaderMap) -> bool {
        let site = headers.get("sec-fetch-site").map(HeaderValue::as_bytes);
        site != Some(b"same-site") && self.admission.is_trusted(method, target, headers)
    }

    /// Whether the request carries a browser session or a phone's key, and
    /// comes from this Host's own page.
    pub fn admits(&self, method: &Method, target: &str, headers: &HeaderMap) -> bool {
        self.is_own_page(method, target, headers)
            && (self
                .auth
                .is_authenticated(&auth_request(method, target, headers), false)
                || self.phones.signed_in(headers).is_some())
    }

    /// The signal that ends the connections of the phone behind `headers`.
    pub fn phone_ended(&self, headers: &HeaderMap) -> Option<CancellationToken> {
        self.phones.signed_in(headers)
    }

    /// Serve the routes the desktop Host does not have, and with `assets` the
    /// page and the link exchange, for as long as `server` lives. `backend` is
    /// read for each request, since it is built after the routes.
    pub fn mount(
        self: &Arc<Self>,
        server: &WebServer,
        assets: Option<Arc<AssetService>>,
        backend: impl Fn() -> Option<Arc<BrowserBackend>> + Send + Sync + 'static,
    ) -> Result<(), WebHostError> {
        if let Some(assets) = assets {
            let browser = self.clone();
            std::mem::forget(server.on_request(Arc::new(move |request| {
                let (browser, assets) = (browser.clone(), assets.clone());
                Box::pin(async move { browser.page(request, &assets).await })
            })));
        }
        let state = WebHostState::with_admission(
            WebHostConfig::default(),
            None,
            Some(self.admission.clone()),
        )?;
        let routes = routes(state.clone());
        let backend = Arc::new(backend);
        // Runs before admission: Platform navigates here cross-site, and the
        // attempt's state parameter authenticates the request.
        let account = backend.clone();
        std::mem::forget(server.on_request(Arc::new(move |request| {
            let account = account.clone();
            Box::pin(async move { sign_in_return(request, account()?).await })
        })));
        // The Session backend is installed before desktop transport opens.
        // If a profile already owns import, leave its routes and limits alone.
        if let Some(host) = backend() {
            crate::backend::chat_import::mount(server, &host);
        }
        for path in SHARED_PATHS {
            let (browser, state) = (self.clone(), state.clone());
            let (routes, backend) = (routes.clone(), backend.clone());
            let route = WebResourceRoute {
                kind: WebRouteKind::Exact,
                path: path.to_owned(),
                resource: owner_resource(move |request| {
                    if let Some(backend) = backend() {
                        state.install_backend(backend);
                    }
                    let (browser, routes) = (browser.clone(), routes.clone());
                    async move { browser.forward(request, routes).await }
                }),
                auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
            };
            match server.register_handler_resource(route) {
                Ok(guard) => std::mem::forget(guard),
                // A plugin of the profile serves this path already.
                Err(WebServerError::DuplicateRoute { .. }) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// Answers the link exchange and the page. Other requests, and those of
    /// the app's own window, take the Host's usual path.
    async fn page(
        &self,
        request: WebResourceRequest,
        assets: &AssetService,
    ) -> Option<WebResponse> {
        let url = reqwest::Url::parse(&request.url).ok()?;
        let path = url.path();
        let app = matches!(path, APP_PATH | "/gpui/index.html");
        if !app
            && !matches!(
                path,
                "/" | "/index.html" | "/gpui" | LINK_PATH | phones::PATH | phones::SECURE_PATH
                    | phones::LOCAL_PATH | phones::CERTIFICATE_PATH | SESSION_PATH
            )
        {
            return None;
        }
        let headers = header_map(&request.headers);
        if has_desktop_session(&headers) {
            return None;
        }
        let method = Method::from_bytes(request.method.as_bytes()).ok()?;
        let target = match url.query() {
            Some(query) => format!("{path}?{query}"),
            None => path.to_owned(),
        };
        if path == phones::SECURE_PATH && matches!(method, Method::GET | Method::POST) {
            if !self.is_own_page(&method, &target, &headers) {
                return Some(WebResponse::empty(403));
            }
            let program = phones::program();
            return Some(self.phones.secure(&method, &headers, program.as_deref()).await);
        }
        if path == phones::LOCAL_PATH && matches!(method, Method::GET | Method::POST) {
            if !self.is_own_page(&method, &target, &headers) {
                return Some(WebResponse::empty(403));
            }
            return Some(self.phones.local(&method, &headers).await);
        }
        if !matches!(method, Method::GET | Method::HEAD) {
            return Some(WebResponse::empty(405).header("allow", "GET, HEAD"));
        }
        if path == phones::CERTIFICATE_PATH {
            let language = url.query_pairs().find(|(name, _)| name == "language");
            let language = language.map(|(_, value)| value).unwrap_or_default();
            return Some(self.phones.certificate(&language).await);
        }
        if path == phones::PATH {
            return Some(self.phone(&method, &target, &url, &headers).await);
        }
        if path == SESSION_PATH {
            let status = if self.admits(&method, &target, &headers) { 204 } else { 401 };
            return Some(WebResponse::empty(status).header("cache-control", "no-store"));
        }
        if path == LINK_PATH {
            let code = url.query_pairs().find(|(name, _)| name == "code");
            let redeemed = method == Method::GET
                && self.is_own_page(&method, &target, &headers)
                && code.is_some_and(|(_, code)| self.redeem(&code));
            let cookie = redeemed
                .then(|| auth_request(&method, &target, &headers))
                .and_then(|request| self.auth.issue_browser_cookie(&request, false));
            return Some(match cookie {
                Some(cookie) => redirect().header("set-cookie", cookie),
                None => expired(&method, EXPIRED_PAGE),
            });
        }
        if !app {
            return Some(redirect());
        }
        if !self.admits(&method, &target, &headers) {
            return Some(match phones::is_phone(&headers) {
                true => once_more(&method),
                false => expired(&method, EXPIRED_PAGE),
            });
        }
        let page = assets.serve_web(request, None).await;
        Some(
            page.header("content-security-policy", CONTENT_SECURITY_POLICY)
                .header("permissions-policy", APP_PERMISSIONS_POLICY)
                .header("referrer-policy", "no-referrer")
                .header("x-content-type-options", "nosniff")
                .header("x-frame-options", "DENY"),
        )
    }

    /// Exchange a phone's code for its key, or answer this Host's own check.
    async fn phone(
        &self,
        method: &Method,
        target: &str,
        url: &reqwest::Url,
        headers: &HeaderMap,
    ) -> WebResponse {
        let query = |name: &str| url.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value);
        if let Some(question) = query("check") {
            return match self.phones.answer(&question) {
                Some(answer) => WebResponse::new(200, answer).header("cache-control", "no-store"),
                None => WebResponse::empty(404),
            };
        }
        let own = method == Method::GET && self.is_own_page(method, target, headers);
        // The Safari setup led here and goes on in the app (`safari_setup.rs`).
        let setup = query("setup").is_some();
        let arrived = || match setup {
            true => redirect_to(&format!("{APP_PATH}#safari-setup")),
            false => redirect(),
        };
        if let Some(code) = query("code").filter(|code| self.phones.is_handover(code, headers)) {
            // The page the phone left is another site, or the same without
            // encryption: the browser sends no cookie yet, so this site's own
            // page makes the request again.
            let foreign = headers
                .get("sec-fetch-site")
                .is_some_and(|site| site == "cross-site" || site == "same-site");
            if method == Method::GET && foreign {
                return arrival(&code, query("next").is_none(), setup);
            }
            // A phone that was here before keeps its key.
            if own && self.phones.signed_in(headers).is_some() {
                self.phones.use_handover(&code, headers);
                return arrived();
            }
        }
        let moved = query("code")
            .filter(|_| own)
            .and_then(|code| self.phones.use_handover(&code, headers));
        let redeemed = moved.is_some()
            || own && query("code").is_some_and(|code| self.phones.redeem(&code, headers));
        if !redeemed {
            return match query("code") {
                Some(_) => expired(method, EXPIRED_CODE_PAGE.replace(SIGNED_OUT, WRONG_CODE)),
                None if self.admits(method, target, headers) => redirect(),
                None => expired(method, EXPIRED_CODE_PAGE),
            };
        }
        match self.phones.sign_in(headers, moved.as_deref()).await {
            Ok(cookie) => arrived().header("set-cookie", cookie),
            Err(error) => {
                tracing::warn!("a phone was not signed in: {error}");
                expired(method, EXPIRED_CODE_PAGE)
            }
        }
    }

    /// Run a route of the browser host for a request of the owner.
    /// The route does its own admission, for which the request gets a session.
    async fn forward(&self, request: WebResourceRequest, routes: Router) -> WebResponse {
        let Ok(url) = reqwest::Url::parse(&request.url) else {
            return WebResponse::empty(400);
        };
        let target = url[url::Position::BeforePath..].to_owned();
        let Ok(method) = Method::from_bytes(request.method.as_bytes()) else {
            return WebResponse::empty(405);
        };
        let mut headers = header_map(&request.headers);
        headers.remove(header::COOKIE);
        let session = self
            .auth
            .issue_browser_cookie(&auth_request(&method, &target, &headers), false)
            .and_then(|cookie| HeaderValue::from_str(cookie.split(';').next()?).ok());
        let Some(session) = session else {
            return WebResponse::empty(400);
        };
        headers.insert(header::COOKIE, session);
        let mut forwarded = Request::new(Body::from(request.body));
        *forwarded.method_mut() = method;
        *forwarded.headers_mut() = headers;
        let Ok(uri) = target.parse() else {
            return WebResponse::empty(400);
        };
        *forwarded.uri_mut() = uri;
        let Ok(response) = routes.oneshot(forwarded).await;
        web_response(response).await
    }
}

/// Answers the browser's return from a DeepSeek sign-in this Host waits for.
async fn sign_in_return(
    request: WebResourceRequest,
    backend: Arc<BrowserBackend>,
) -> Option<WebResponse> {
    let url = reqwest::Url::parse(&request.url).ok()?;
    if url.path() != CALLBACK_PATH {
        return None;
    }
    let headers = header_map(&request.headers);
    let host = headers.get(header::HOST)?.to_str().ok()?;
    let query = url.query().unwrap_or_default();
    let response =
        super::account_callback::answer(&backend, host, request.method == "GET", query).await?;
    let policy = response.extensions().get::<super::account_callback::Policy>().cloned();
    let answer = web_response(response).await.header("referrer-policy", "no-referrer");
    Some(match policy.as_ref().and_then(|policy| policy.0.to_str().ok()) {
        Some(policy) => answer.header("content-security-policy", policy),
        None => answer,
    })
}

async fn web_response(response: axum::response::Response) -> WebResponse {
    let (parts, body) = response.into_parts();
    let Ok(body) = axum::body::to_bytes(body, MAX_ANSWER_BYTES).await else {
        return WebResponse::empty(502);
    };
    let answer = WebResponse::new(parts.status.as_u16(), body.to_vec());
    parts.headers.iter().fold(answer, |answer, (name, value)| {
        match value.to_str() {
            Ok(value) => answer.header(name.as_str(), value),
            Err(_) => answer,
        }
    })
}

/// Routes of the browser host that a desktop Host serves as well.
const SHARED_PATHS: [&str; 7] = [
    "/api/markdown-image",
    "/api/account/avatar",
    "/api/workspace-file.pdf",
    super::html_preview::INTERACTIVE_PATH,
    super::html_preview::STATIC_PATH,
    super::plugin_index_api::PATH,
    super::office_live_api::PATH,
];

fn routes(state: Arc<WebHostState>) -> Router {
    let [image, avatar, pdf, interactive, fixed, plugin_index, office] = SHARED_PATHS;
    Router::new()
        .route(image, any(super::image_proxy_api::handle))
        .route(avatar, any(super::account_callback::avatar))
        .route(pdf, any(super::pdf_api::handle))
        .route(interactive, any(super::html_preview::handle))
        .route(fixed, any(super::html_preview::handle))
        .route(plugin_index, get(super::plugin_index_api::handle))
        .route(office, any(super::office_live_api::handle))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            super::security::apply,
        ))
        .with_state(state)
}

/// Header rows as the admission code reads them. Rows that are not valid HTTP
/// are left out, which cannot admit a request.
fn header_map(rows: &[(String, String)]) -> HeaderMap {
    rows.iter()
        .filter_map(|(name, value)| {
            Some((
                HeaderName::from_bytes(name.as_bytes()).ok()?,
                HeaderValue::from_str(value).ok()?,
            ))
        })
        .collect()
}

/// Whether the app's own credential is named. The Host checks its value.
fn has_desktop_session(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|cookie| cookie.to_str().ok())
        .flat_map(|cookie| cookie.split(';'))
        .filter_map(|pair| pair.split_once('='))
        .any(|(name, _)| name.trim() == dsh_host::authentication::DESKTOP_SESSION_COOKIE)
}

fn redirect() -> WebResponse {
    redirect_to(APP_PATH)
}

fn redirect_to(path: &str) -> WebResponse {
    WebResponse::empty(303)
        .header("location", path)
        .header("cache-control", "no-store")
        .header("referrer-policy", "no-referrer")
}

/// `page` for a used or expired link or code, or for a missing session.
fn expired(method: &Method, page: impl Into<String>) -> WebResponse {
    let body = if method == Method::HEAD { String::new() } else { page.into() };
    notice(401, body)
}

/// The page that signs a phone in with `code`, by itself the first time.
fn arrival(code: &str, first: bool, setup: bool) -> WebResponse {
    let refresh = format!(
        r#"<meta http-equiv="refresh" content="0;url={}?code={code}&amp;next=1{}">"#,
        phones::PATH,
        if setup { "&amp;setup=1" } else { "" },
    );
    let field = format!(r#"<input type="hidden" name="code" value="{code}">"#);
    let page = ARRIVAL_PAGE.replace("<!--refresh-->", if first { &refresh } else { "" });
    notice(200, page.replace("<!--code-->", &field))
}

/// The page that asks for the app again as this site's own. iOS ends pages in
/// the background, and Safari then loads them without their strict cookie, or
/// as a request from another site. A phone without a key gets the sign-in page.
fn once_more(method: &Method) -> WebResponse {
    let refresh = format!(r#"<meta http-equiv="refresh" content="0;url={}">"#, phones::PATH);
    expired(method, ARRIVAL_PAGE.replace("<!--refresh-->", &refresh))
}

fn notice(status: u16, body: String) -> WebResponse {
    WebResponse::new(status, body)
        .header("content-type", "text/html; charset=utf-8")
        .header("cache-control", "no-store")
        .header("content-security-policy", EXPIRED_PAGE_POLICY)
        .header("referrer-policy", "no-referrer")
        .header("x-content-type-options", "nosniff")
        .header("x-frame-options", "DENY")
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_host_webserver::units::u007c::{WebAdmission, WebPeer};

    const HOST: &str = "127.0.0.1:39427";
    const ORIGIN: &str = "http://127.0.0.1:39427";

    struct Fixture {
        browser: Arc<DesktopBrowser>,
        server: Arc<WebServer>,
        _assets: super::super::assets::InstalledAssetService,
        dist: tempfile::TempDir,
    }

    async fn fixture() -> Fixture {
        fixture_with(None).await
    }

    async fn fixture_with(backend: Option<Arc<BrowserBackend>>) -> Fixture {
        let dist = tempfile::tempdir().unwrap();
        std::fs::create_dir(dist.path().join("gpui")).unwrap();
        std::fs::write(dist.path().join("index.html"), "<html></html>").unwrap();
        std::fs::write(dist.path().join("gpui/index.html"), "<html>app</html>").unwrap();
        let state = WebHostState::isolated(WebHostConfig::default()).unwrap();
        let server = state.webserver().clone();
        let index = dist.path().join("index.html").to_string_lossy().into_owned();
        let installed = AssetService::install(server.clone(), index).unwrap();
        let browser = DesktopBrowser::create(Phones::open(dist.path()).await).await.unwrap();
        browser
            .mount(&server, Some(installed.service.clone()), move || backend.clone())
            .unwrap();
        Fixture { browser, server, _assets: installed, dist }
    }

    fn request(path: &str, headers: &[(&str, &str)]) -> WebResourceRequest {
        let mut rows = vec![("host".to_owned(), HOST.to_owned())];
        rows.extend(headers.iter().map(|(name, value)| ((*name).into(), (*value).into())));
        WebResourceRequest {
            method: "GET".into(),
            url: format!("http://x{path}"),
            headers: rows,
            body: Vec::new(),
            signal: None,
            remote_addr: None,
            local_addr: None,
        }
    }

    fn header<'a>(response: &'a WebResponse, name: &str) -> Option<&'a str> {
        let row = response.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name));
        row.map(|(_, value)| value.as_str())
    }

    /// Opens a fresh link and returns the `Cookie` header of the new session.
    async fn sign_in(fixture: &Fixture) -> String {
        let link = fixture.browser.link(ORIGIN);
        let path = link.strip_prefix(ORIGIN).unwrap();
        let opened = fixture.server.serve_http(request(path, &[])).await;
        assert_eq!((opened.status, header(&opened, "location")), (303, Some(APP_PATH)));
        let cookie = header(&opened, "set-cookie").unwrap();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        cookie.split(';').next().unwrap().to_owned()
    }

    /// DeepSeek Platform sends the browser back from its own site, without a
    /// session of this Host; only the waiting attempt decides.
    #[tokio::test]
    async fn a_sign_in_return_from_another_site_reaches_the_waiting_attempt() {
        let root = tempfile::tempdir().unwrap();
        let backend = BrowserBackend::open(root.path()).await.unwrap();
        let fixture = fixture_with(Some(backend.clone())).await;
        let cross_site = [("sec-fetch-site", "cross-site"), ("sec-fetch-mode", "navigate")];
        let back = |query: &str| {
            let request = request(&format!("{CALLBACK_PATH}?{query}"), &cross_site);
            fixture.server.serve_http(request)
        };
        assert_eq!(back("code=a&state=expected").await.status, 404, "nothing waits");
        backend.account.wait_for_browser(ORIGIN);
        assert_eq!(back("code=a&state=other").await.status, 400);
        // The attempt's own state is accepted; its receiver is gone here.
        assert_eq!(back("code=a&state=expected").await.status, 410);
        let page = fixture.server.serve_http(request(APP_PATH, &cross_site)).await;
        assert_eq!(page.status, 401, "other pages keep their admission");
    }

    fn admits(browser: &DesktopBrowser, rows: &[(&str, &str)]) -> bool {
        let request = request("/api/session/get", rows);
        browser.admits(&Method::POST, "/api/session/get", &header_map(&request.headers))
    }

    #[tokio::test]
    async fn a_link_opens_one_session_and_works_once() {
        let fixture = fixture().await;
        let link = fixture.browser.link(ORIGIN);
        let path = link.strip_prefix(ORIGIN).unwrap();
        assert_eq!(fixture.server.serve_http(request(path, &[])).await.status, 303);
        let again = fixture.server.serve_http(request(path, &[])).await;
        assert_eq!((again.status, header(&again, "set-cookie")), (401, None));
        let guess = fixture.server.serve_http(request("/gpui/open?code=1", &[])).await;
        assert_eq!(guess.status, 401);
    }

    #[tokio::test]
    async fn the_page_needs_a_session_and_carries_the_shell_policy() {
        let fixture = fixture().await;
        for path in ["/gpui/", "/gpui/index.html"] {
            let refused = fixture.server.serve_http(request(path, &[])).await;
            assert_eq!(refused.status, 401);
            assert!(String::from_utf8(refused.body).unwrap().contains("Open in browser"));
        }
        let cookie = sign_in(&fixture).await;
        let page = fixture.server.serve_http(request(APP_PATH, &[("cookie", &cookie)])).await;
        assert_eq!(page.status, 200);
        assert_eq!(header(&page, "content-security-policy"), Some(CONTENT_SECURITY_POLICY));
        assert_eq!(header(&page, "x-frame-options"), Some("DENY"));
        let root = fixture.server.serve_http(request("/", &[("cookie", &cookie)])).await;
        assert_eq!(header(&root, "location"), Some(APP_PATH));
    }

    #[tokio::test]
    async fn a_session_is_refused_for_other_pages_hosts_and_runs() {
        let fixture = fixture().await;
        let cookie = sign_in(&fixture).await;
        let session = ("cookie", cookie.as_str());
        assert!(admits(&fixture.browser, &[session]));
        assert!(admits(&fixture.browser, &[session, ("origin", ORIGIN)]));
        assert!(!admits(&fixture.browser, &[]));
        for foreign in ["http://127.0.0.1:3000", "http://localhost:39427", "https://example.com", "null"] {
            assert!(!admits(&fixture.browser, &[session, ("origin", foreign)]), "{foreign}");
        }
        for site in ["same-site", "cross-site"] {
            assert!(!admits(&fixture.browser, &[session, ("sec-fetch-site", site)]), "{site}");
        }
        let rebound = header_map(&[("host".into(), "evil.example".into()), ("cookie".into(), cookie.clone())]);
        assert!(!fixture.browser.admits(&Method::GET, "/api/x", &rebound));
        let restarted = DesktopBrowser::create(Phones::open(fixture.dist.path()).await).await.unwrap();
        assert!(!admits(&restarted, &[session]));
    }

    #[tokio::test]
    async fn a_phone_is_signed_in_by_its_code_and_outlives_the_app() {
        let fixture = fixture().await;
        let session = |headers: Vec<(&'static str, String)>| {
            let rows: Vec<_> = headers.iter().map(|(name, value)| (*name, value.as_str())).collect();
            fixture.server.serve_http(request(SESSION_PATH, &rows))
        };
        assert_eq!(session(Vec::new()).await.status, 401);
        let path = format!("{}?code={}", phones::PATH, fixture.browser.phones.test_code());
        let foreign = fixture.server.serve_http(request(&path, &[("sec-fetch-site", "cross-site")])).await;
        assert_eq!((foreign.status, header(&foreign, "set-cookie")), (401, None));

        let opened = fixture.server.serve_http(request(&path, &[("x-forwarded-proto", "https")])).await;
        assert_eq!((opened.status, header(&opened, "location")), (303, Some(APP_PATH)));
        let cookie = header(&opened, "set-cookie").unwrap();
        assert!(cookie.ends_with("; HttpOnly; SameSite=Strict; Secure"), "attributes");
        let cookie = cookie.split(';').next().unwrap().to_owned();
        assert_eq!(session(vec![("cookie", cookie.clone())]).await.status, 204);
        let page = fixture.server.serve_http(request(APP_PATH, &[("cookie", &cookie)])).await;
        assert_eq!(page.status, 200);
        let signed_in = fixture.server.serve_http(request(phones::PATH, &[("cookie", &cookie)])).await;
        assert_eq!((signed_in.status, header(&signed_in, "location")), (303, Some(APP_PATH)));
        let again = fixture.server.serve_http(request(&path, &[])).await;
        assert_eq!((again.status, header(&again, "set-cookie")), (401, None));
        assert!(String::from_utf8(again.body).unwrap().contains("Use on phone"));

        let restarted = DesktopBrowser::create(Phones::open(fixture.dist.path()).await).await.unwrap();
        let key = ("cookie", cookie.as_str());
        assert!(admits(&restarted, &[key]) && admits(&restarted, &[key, ("origin", ORIGIN)]));
        assert!(!admits(&restarted, &[key, ("origin", "https://example.com")]));
        assert!(!admits(&restarted, &[key, ("sec-fetch-site", "cross-site")]));
    }

    #[tokio::test]
    async fn a_page_that_safari_loads_again_after_ios_ended_it_stays_signed_in() {
        let fixture = fixture().await;
        let open = |path: &'static str, rows: Vec<(&'static str, String)>| {
            let rows: Vec<_> = rows.iter().map(|(name, value)| (*name, value.as_str())).collect();
            fixture.server.serve_http(request(path, &rows))
        };
        let agent = || ("user-agent", "Mozilla/5.0 (iPhone; CPU iPhone OS 26_2 like Mac OS X)".to_owned());
        let site = |site: &str| ("sec-fetch-site", site.to_owned());
        let signed_in = fixture.browser.phones.sign_in(&HeaderMap::new(), None).await.unwrap();
        let key = || ("cookie", signed_in.split(';').next().unwrap().to_owned());
        let once_more = format!("content=\"0;url={}\"", phones::PATH);

        for rows in [vec![agent(), site("none")], vec![agent(), key(), site("cross-site")]] {
            let page = open(APP_PATH, rows).await;
            assert_eq!((page.status, header(&page, "set-cookie")), (401, None));
            assert!(String::from_utf8(page.body).unwrap().contains(&once_more));
        }
        let there = open(phones::PATH, vec![agent(), key(), site("same-origin")]).await;
        assert_eq!((there.status, header(&there, "location")), (303, Some(APP_PATH)));

        let removed = open(phones::PATH, vec![agent(), site("same-origin")]).await;
        assert_eq!(removed.status, 401);
        let page = String::from_utf8(removed.body).unwrap();
        assert!(page.contains(SIGNED_OUT) && !page.contains("http-equiv=\"refresh"), "but not for ever");
        let computer = open(APP_PATH, vec![site("none")]).await;
        assert!(!String::from_utf8(computer.body).unwrap().contains("http-equiv=\"refresh"));
    }

    /// A browser marks the step from the page on the local network as one from
    /// another site, and sends no cookie with it.
    #[tokio::test]
    async fn a_phone_moves_to_the_encrypted_address_without_a_scan() {
        let fixture = fixture().await;
        let phones = &fixture.browser.phones;
        let local = [("x-dsh-phone-network", "home")];
        let rows = header_map(&request("/", &local).headers);
        let cookie = phones.sign_in(&rows, None).await.unwrap();
        let key = cookie.split(';').next().unwrap();
        let known = header_map(&request("/", &[local[0], ("cookie", key)]).headers);
        let open = |path: String, rows: Vec<(&'static str, String)>| {
            let rows: Vec<_> = rows.iter().map(|(name, value)| (*name, value.as_str())).collect();
            fixture.server.serve_http(request(&path, &rows))
        };
        let site = |site: &str| ("sec-fetch-site", site.to_owned());
        let https = || ("x-forwarded-proto", "https".to_owned());

        let code = phones.test_handover(&known);
        let path = format!("{}?code={code}", phones::PATH);
        let left = open(path.clone(), vec![local[0]].iter().map(|(n, v)| (*n, (*v).to_owned())).collect()).await;
        assert_eq!((left.status, header(&left, "set-cookie")), (401, None), "not on the local network");
        let arrived = open(path.clone(), vec![site("cross-site"), https()]).await;
        assert_eq!((arrived.status, header(&arrived, "set-cookie")), (200, None));
        assert_eq!(header(&arrived, "x-frame-options"), Some("DENY"));
        let page = String::from_utf8(arrived.body).unwrap();
        let next = format!("{path}&next=1");
        assert!(page.contains(&format!("0;url={}\"", next.replace('&', "&amp;"))), "goes on by itself");
        assert!(page.contains(&format!("value=\"{code}\"")), "or with its button");
        let again = open(next.clone(), vec![site("cross-site"), https()]).await;
        assert!(!String::from_utf8(again.body).unwrap().contains("http-equiv=\"refresh"), "but not for ever");

        let signed_in = open(next.clone(), vec![site("same-origin"), https()]).await;
        assert_eq!((signed_in.status, header(&signed_in, "location")), (303, Some(APP_PATH)));
        let cookie = header(&signed_in, "set-cookie").unwrap();
        assert!(cookie.ends_with("; HttpOnly; SameSite=Strict; Secure"));
        let there = cookie.split(';').next().unwrap().to_owned();
        for site_name in ["same-origin", "cross-site"] {
            let used = open(next.clone(), vec![site(site_name), https()]).await;
            assert_eq!((used.status, header(&used, "set-cookie")), (401, None), "{site_name}");
        }

        let code = phones.test_handover(&known);
        let path = format!("{}?code={code}", phones::PATH);
        let back = open(path.clone(), vec![site("same-origin"), https(), ("cookie", there)]).await;
        assert_eq!((back.status, header(&back, "set-cookie")), (303, None), "it keeps the key it has");
        assert_eq!(open(path, vec![site("same-origin"), https()]).await.status, 401);

        let code = phones.test_handover(&known);
        let path = format!("{}?code={code}&setup=1", phones::PATH);
        let arrived = open(path, vec![site("same-site"), https()]).await;
        let next = format!("{}?code={code}&next=1&setup=1", phones::PATH);
        let refresh = format!("0;url={}\"", next.replace('&', "&amp;"));
        assert!(String::from_utf8(arrived.body).unwrap().contains(&refresh));
        let there = open(next, vec![site("same-origin"), https()]).await;
        assert_eq!((there.status, header(&there, "location")), (303, Some("/gpui/#safari-setup")));
    }

    #[tokio::test]
    async fn only_a_signed_in_phone_on_the_local_network_asks_for_the_encrypted_address() {
        let fixture = fixture().await;
        let phones = &fixture.browser.phones;
        let cookie = phones.sign_in(&HeaderMap::new(), None).await.unwrap();
        let through_tailscale = cookie.split(';').next().unwrap();
        for method in ["GET", "POST"] {
            for (rows, reason) in [
                (vec![], "local-phone-only"),
                (vec![("x-dsh-phone-network", "home")], "local-phone-only"),
                (vec![("cookie", through_tailscale)], "local-phone-only"),
                (vec![("sec-fetch-site", "cross-site")], ""),
                (vec![("origin", "https://example.com")], ""),
            ] {
                let mut asked = request(phones::SECURE_PATH, &rows);
                asked.method = method.into();
                let answer = fixture.server.serve_http(asked).await;
                assert_eq!(answer.status, 403, "{method} {rows:?}");
                assert!(String::from_utf8(answer.body).unwrap().contains(reason));
            }
        }
    }

    #[tokio::test]
    async fn only_this_host_answers_its_own_check() {
        let fixture = fixture().await;
        let guess = fixture.server.serve_http(request("/gpui/phone?check=1", &[])).await;
        assert_eq!((guess.status, guess.body.len()), (404, 0));
    }

    #[tokio::test]
    async fn shared_routes_need_admission_and_run_without_a_browser_session() {
        let fixture = fixture().await;
        let path = super::super::html_preview::STATIC_PATH;
        assert_eq!(fixture.server.serve_http(request(path, &[])).await.status, 503);
        let peer = WebPeer { id: "window".into(), signal: Default::default(), principal_kind: Some("owner".into()) };
        let _admit = fixture
            .server
            .on_authorize(Arc::new(move |_, _| Some(WebAdmission::allow(Some(peer.clone())))));
        let preview = fixture.server.serve_http(request(path, &[])).await;
        assert_eq!(preview.status, 200);
        let policy = header(&preview, "content-security-policy").unwrap();
        assert!(policy.starts_with("sandbox allow-scripts;"), "{policy}");
        let avatar = fixture.server.serve_http(request("/api/account/avatar", &[])).await;
        assert_eq!(avatar.status, 404);
    }

    /// The forwarded request carries the owner's session.
    #[tokio::test]
    async fn a_guest_a_plugin_signed_in_gets_no_shared_route() {
        let fixture = fixture().await;
        let peer = WebPeer { id: "guest".into(), signal: Default::default(), principal_kind: Some("guest".into()) };
        let _admit = fixture
            .server
            .on_authorize(Arc::new(move |_, _| Some(WebAdmission::allow(Some(peer.clone())))));
        for path in super::SHARED_PATHS {
            assert_eq!(fixture.server.serve_http(request(path, &[])).await.status, 403, "{path}");
        }
    }

    #[tokio::test]
    async fn an_admitted_browser_gets_the_plugin_index_of_the_profile() {
        let root = tempfile::tempdir().unwrap();
        let backend = BrowserBackend::open(root.path()).await.unwrap();
        let profile = backend.inventory_profile_dir();
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join(dsh_host_plugin_inventory::tier_index::BINARY_FILE), b"index bytes").unwrap();
        let fixture = fixture_with(Some(backend)).await;
        let path = super::super::plugin_index_api::PATH;
        let refused = fixture.server.serve_http(request(path, &[])).await;
        assert!(refused.status != 200 && refused.body != b"index bytes");
        let peer = WebPeer { id: "browser".into(), signal: Default::default(), principal_kind: Some("owner".into()) };
        let _admit = fixture
            .server
            .on_authorize(Arc::new(move |_, _| Some(WebAdmission::allow(Some(peer.clone())))));
        let index = fixture.server.serve_http(request(path, &[])).await;
        assert_eq!((index.status, index.body.as_slice()), (200, b"index bytes".as_slice()));
    }
}
