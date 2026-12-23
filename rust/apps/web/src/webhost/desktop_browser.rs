//! Lets a browser on this Mac use the Host of the running desktop app.
//!
//! The app asks for a link, which holds a code that works once and for
//! [`LINK_LIFETIME`]. The browser exchanges the code for its own session
//! cookie. The key that signs the cookie stays in memory, so every browser
//! session ends with the app, and no session exists before a link was asked
//! for. The app's own credential never reaches a browser.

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
    WebRouteKind, WebServer, WebServerError, resource,
};
use tower::ServiceExt as _;

use super::admission::{AdmissionController, auth_request};
use super::assets::AssetService;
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

const EXPIRED_PAGE: &str = include_str!("desktop_browser_expired.html");
const EXPIRED_PAGE_POLICY: &str = concat!(
    "default-src 'none'; style-src 'unsafe-inline'; ",
    "form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
);

/// Browser sessions of one running desktop Host.
pub struct DesktopBrowser {
    auth: BrowserAuth,
    admission: Arc<AdmissionController>,
    links: Mutex<VecDeque<(String, Instant)>>,
}

impl DesktopBrowser {
    pub async fn create() -> Result<Arc<Self>, WebHostError> {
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

    /// Whether the request carries a browser session and comes from this
    /// Host's own page.
    pub fn admits(&self, method: &Method, target: &str, headers: &HeaderMap) -> bool {
        self.is_own_page(method, target, headers)
            && self
                .auth
                .is_authenticated(&auth_request(method, target, headers), false)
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
                resource: resource(move |request, _| {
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
        if !app && !matches!(path, "/" | "/index.html" | "/gpui" | LINK_PATH) {
            return None;
        }
        let headers = header_map(&request.headers);
        if has_desktop_session(&headers) {
            return None;
        }
        let method = Method::from_bytes(request.method.as_bytes()).ok()?;
        if !matches!(method, Method::GET | Method::HEAD) {
            return Some(WebResponse::empty(405).header("allow", "GET, HEAD"));
        }
        let target = match url.query() {
            Some(query) => format!("{path}?{query}"),
            None => path.to_owned(),
        };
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
                None => expired(&method),
            });
        }
        if !app {
            return Some(redirect());
        }
        if !self.admits(&method, &target, &headers) {
            return Some(expired(&method));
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

    /// Run a route of the browser host for a request the Host has admitted.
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
const SHARED_PATHS: [&str; 6] = [
    "/api/markdown-image",
    "/api/account/avatar",
    "/api/workspace-file.pdf",
    super::html_preview::INTERACTIVE_PATH,
    super::html_preview::STATIC_PATH,
    super::plugin_index_api::PATH,
];

fn routes(state: Arc<WebHostState>) -> Router {
    let [image, avatar, pdf, interactive, fixed, plugin_index] = SHARED_PATHS;
    Router::new()
        .route(image, any(super::image_proxy_api::handle))
        .route(avatar, any(super::account_callback::avatar))
        .route(pdf, any(super::pdf_api::handle))
        .route(interactive, any(super::html_preview::handle))
        .route(fixed, any(super::html_preview::handle))
        .route(plugin_index, get(super::plugin_index_api::handle))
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
    WebResponse::empty(303)
        .header("location", APP_PATH)
        .header("cache-control", "no-store")
        .header("referrer-policy", "no-referrer")
}

/// The page for a used or expired link and for a missing session.
fn expired(method: &Method) -> WebResponse {
    let body = if method == Method::HEAD { "" } else { EXPIRED_PAGE };
    WebResponse::new(401, body)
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
        _dist: tempfile::TempDir,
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
        let browser = DesktopBrowser::create().await.unwrap();
        browser
            .mount(&server, Some(installed.service.clone()), move || backend.clone())
            .unwrap();
        Fixture { browser, server, _assets: installed, _dist: dist }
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
        let restarted = DesktopBrowser::create().await.unwrap();
        assert!(!admits(&restarted, &[session]));
    }

    #[tokio::test]
    async fn shared_routes_need_admission_and_run_without_a_browser_session() {
        let fixture = fixture().await;
        let path = super::super::html_preview::STATIC_PATH;
        assert_eq!(fixture.server.serve_http(request(path, &[])).await.status, 503);
        let peer = WebPeer { id: "window".into(), signal: Default::default(), principal_kind: None };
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
        let peer = WebPeer { id: "browser".into(), signal: Default::default(), principal_kind: None };
        let _admit = fixture
            .server
            .on_authorize(Arc::new(move |_, _| Some(WebAdmission::allow(Some(peer.clone())))));
        let index = fixture.server.serve_http(request(path, &[])).await;
        assert_eq!((index.status, index.body.as_slice()), (200, b"index bytes".as_slice()));
    }
}
