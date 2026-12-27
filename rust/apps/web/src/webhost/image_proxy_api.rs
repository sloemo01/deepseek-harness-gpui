//! `GET /api/markdown-image?url=…`: fetches a remote `http(s)` image that a
//! reply's Markdown names, so the page can draw it without loosening its
//! `img-src` policy.
//!
//! Only the owner may call it. The fetch accepts `http` and `https` URLs
//! without credentials, refuses hosts that resolve to non-public addresses,
//! follows at most [`MAX_REDIRECTS`] redirects whose targets pass the same
//! checks, gives up after [`TIMEOUT`], stops reading past [`MAX_BYTES`] and
//! returns only raster `image/*` bodies.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::{
    body::Body,
    extract::{Query, Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use super::WebHostState;

/// Largest image body the proxy returns.
pub(super) const MAX_BYTES: usize = 10 * 1024 * 1024;
/// Time allowed for the whole fetch, connection through last byte.
pub(super) const TIMEOUT: Duration = Duration::from_secs(10);

/// Redirects followed from one address.
const MAX_REDIRECTS: usize = 5;

#[derive(Deserialize)]
struct ImageQuery {
    url: String,
}

/// Why a fetch was refused.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The URL is not an `http(s)` URL, carries credentials, or has no host.
    BadUrl,
    /// The host resolves to a loopback, private or otherwise non-public address.
    PrivateAddress,
    /// The server did not answer with a 2xx status and an `image/*` body type.
    NotAnImage,
    /// The body exceeded the size cap.
    TooLarge,
    /// The server was unreachable or did not finish in time.
    Unreachable,
}

impl Refusal {
    fn status(&self) -> StatusCode {
        match self {
            Self::BadUrl | Self::PrivateAddress => StatusCode::BAD_REQUEST,
            Self::NotAnImage => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Unreachable => StatusCode::BAD_GATEWAY,
        }
    }
}

/// Limits of one fetch; tests relax the address rule to reach a loopback server.
#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub(super) max_bytes: usize,
    pub(super) timeout: Duration,
    pub(super) allow_private: bool,
}

impl Limits {
    pub(super) const PRODUCT: Self = Self {
        max_bytes: MAX_BYTES,
        timeout: TIMEOUT,
        allow_private: false,
    };
}

/// True for addresses a public image host can have.
fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            !(ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || ip.is_multicast()
                // Carrier-grade NAT, 100.64.0.0/10.
                || (ip.octets()[0] == 100 && (ip.octets()[1] & 0xc0) == 64))
        }
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_public(IpAddr::V4(mapped));
            }
            !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                // Unique local fc00::/7 and link-local fe80::/10.
                || (ip.segments()[0] & 0xfe00) == 0xfc00
                || (ip.segments()[0] & 0xffc0) == 0xfe80)
        }
    }
}

/// True when the environment routes this scheme through an egress proxy.
fn proxy_configured(scheme: &str) -> bool {
    let names: &[&str] = if scheme == "https" {
        &["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
    } else {
        &["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
    };
    names
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// Parse and check a requested URL.
pub(super) fn parse(raw: &str) -> Result<url::Url, Refusal> {
    let url = url::Url::parse(raw).map_err(|_| Refusal::BadUrl)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(Refusal::BadUrl);
    }
    Ok(url)
}

/// A client that can only reach the public addresses of `url`'s host, and
/// follows no redirects by itself.
async fn client_for(
    url: &url::Url,
    limits: Limits,
    deadline: tokio::time::Instant,
) -> Result<reqwest::Client, Refusal> {
    let host = url.host_str().ok_or(Refusal::BadUrl)?.to_owned();
    let port = url.port_or_known_default().ok_or(Refusal::BadUrl)?;
    let literal = host.trim_matches(['[', ']']).parse::<IpAddr>().ok();
    let lookup = tokio::time::timeout_at(
        deadline,
        tokio::net::lookup_host((host.trim_matches(['[', ']']), port)),
    )
    .await
    .map_err(|_| Refusal::Unreachable)?;
    let mut builder = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
    match lookup {
        Ok(found) => {
            let addresses: Vec<SocketAddr> = found.collect();
            if addresses.is_empty() {
                return Err(Refusal::Unreachable);
            }
            if !limits.allow_private && addresses.iter().any(|address| !is_public(address.ip())) {
                return Err(Refusal::PrivateAddress);
            }
            // The connection uses the addresses checked above, so a second
            // lookup cannot move the request to a private host.
            builder = builder.resolve_to_addrs(&host, &addresses);
        }
        // Behind an egress proxy the proxy resolves names. Literal addresses
        // and `localhost` names are still refused here.
        Err(_) if proxy_configured(url.scheme()) => {
            let lowered = host.to_ascii_lowercase();
            if !limits.allow_private
                && (literal.is_some_and(|address| !is_public(address))
                    || lowered == "localhost"
                    || lowered.ends_with(".localhost")
                    || lowered.ends_with(".local")
                    || lowered.ends_with(".internal"))
            {
                return Err(Refusal::PrivateAddress);
            }
        }
        Err(_) => return Err(Refusal::Unreachable),
    }
    builder.build().map_err(|_| Refusal::Unreachable)
}

/// The answer at `url`, or at the address it redirects to.
async fn answer(
    mut url: url::Url,
    limits: Limits,
    deadline: tokio::time::Instant,
) -> Result<reqwest::Response, Refusal> {
    for _ in 0..=MAX_REDIRECTS {
        let response = client_for(&url, limits, deadline)
            .await?
            .get(url.clone())
            .header(header::ACCEPT, "image/*")
            .send()
            .await
            .map_err(|_| Refusal::Unreachable)?;
        if !response.status().is_redirection() {
            return Ok(response);
        }
        let next = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| url.join(value).ok())
            .ok_or(Refusal::NotAnImage)?;
        url = parse(next.as_str())?;
    }
    Err(Refusal::NotAnImage)
}

/// Fetch one image: `(content type, bytes)`.
pub(super) async fn fetch(raw: &str, limits: Limits) -> Result<(String, Vec<u8>), Refusal> {
    let url = parse(raw)?;
    let deadline = tokio::time::Instant::now() + limits.timeout;
    let read = async {
        let mut response = answer(url, limits, deadline).await?;
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
            .unwrap_or_default();
        // SVG documents can carry scripts and links; only raster types pass.
        if !response.status().is_success()
            || !content_type.starts_with("image/")
            || content_type.contains("svg")
        {
            return Err(Refusal::NotAnImage);
        }
        if response
            .content_length()
            .is_some_and(|length| length > limits.max_bytes as u64)
        {
            return Err(Refusal::TooLarge);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| Refusal::Unreachable)? {
            if body.len() + chunk.len() > limits.max_bytes {
                return Err(Refusal::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok((content_type, body))
    };
    tokio::time::timeout_at(deadline, read)
        .await
        .map_err(|_| Refusal::Unreachable)?
}

pub(super) async fn handle(State(state): State<Arc<WebHostState>>, request: Request) -> Response {
    let (parts, _) = request.into_parts();
    let target = parts
        .uri
        .path_and_query()
        .map_or(parts.uri.path(), |value| value.as_str());
    let Some(admission) = state.admission() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !admission.is_trusted(&parts.method, target, &parts.headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let peer = match admission
        .authenticate_api(&parts.method, target, &parts.headers)
        .await
    {
        Ok(peer) => peer,
        Err(response) => return response,
    };
    if peer.gateway.principal.kind != dsh_api_gateway::units::u001::types::PrincipalKind::Owner {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(Query(query)) = Query::<ImageQuery>::try_from_uri(&parts.uri) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match fetch(&query.url, Limits::PRODUCT).await {
        Ok((media, body)) => Response::builder()
            .header(header::CONTENT_TYPE, media)
            .header(header::CACHE_CONTROL, "private, max-age=300")
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CONTENT_SECURITY_POLICY, "sandbox")
            .body(Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(refusal) => refusal.status().into_response(),
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    const RELAXED: Limits = Limits {
        max_bytes: 1024,
        timeout: Duration::from_secs(10),
        allow_private: true,
    };

    /// Serves one canned HTTP response per connection on a loopback port.
    async fn serve(head: &'static str, body: Vec<u8>, stall: bool) -> u16 {
        // The first client of a process reads the system's settings, which can
        // take longer than the whole time limit of a test.
        drop(reqwest::Client::new());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let body = body.clone();
                tokio::spawn(async move {
                    let mut request = [0u8; 1024];
                    let _ = socket.read(&mut request).await;
                    if stall {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        return;
                    }
                    let response = format!(
                        "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                });
            }
        });
        port
    }

    #[test]
    fn only_http_and_https_urls_without_credentials_pass() {
        assert!(parse("https://example.com/a.png").is_ok());
        assert!(parse("http://example.com:8080/a.png").is_ok());
        for raw in [
            "file:///etc/passwd",
            "ftp://example.com/a.png",
            "data:image/png;base64,AAAA",
            "javascript:alert(1)",
            "https://user:secret@example.com/a.png",
            "not a url",
        ] {
            assert_eq!(parse(raw).unwrap_err(), Refusal::BadUrl, "{raw}");
        }
    }

    #[test]
    fn private_and_loopback_addresses_are_not_public() {
        for ip in ["127.0.0.1", "10.0.0.1", "192.168.1.1", "172.16.0.1", "169.254.1.1", "100.64.0.1", "0.0.0.0", "::1", "fc00::1", "fe80::1", "::ffff:127.0.0.1"] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "2606:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn a_loopback_host_is_refused_by_the_product_limits() {
        let port = serve("200 OK", vec![1, 2, 3], false).await;
        let refusal = fetch(&format!("http://127.0.0.1:{port}/a.png"), Limits::PRODUCT)
            .await
            .unwrap_err();
        assert_eq!(refusal, Refusal::PrivateAddress);
    }

    #[tokio::test]
    async fn an_image_body_is_returned_with_its_content_type() {
        let port = serve("200 OK\r\nContent-Type: image/png", vec![7; 64], false).await;
        let (media, body) = fetch(&format!("http://127.0.0.1:{port}/a.png"), RELAXED)
            .await
            .unwrap();
        assert_eq!(media, "image/png");
        assert_eq!(body, vec![7; 64]);
    }

    #[tokio::test]
    async fn redirects_are_followed_to_a_limit_and_checked() {
        let picture = serve("200 OK\r\nContent-Type: image/png", vec![7; 64], false).await;
        let head: &'static str =
            format!("302 Found\r\nLocation: http://127.0.0.1:{picture}/a.png").leak();
        let moved = serve(head, Vec::new(), false).await;
        let (_, body) = fetch(&format!("http://127.0.0.1:{moved}/old"), RELAXED).await.unwrap();
        assert_eq!(body, vec![7; 64]);

        let circle = serve("302 Found\r\nLocation: /again", Vec::new(), false).await;
        let refusal = fetch(&format!("http://127.0.0.1:{circle}/x"), RELAXED).await.unwrap_err();
        assert_eq!(refusal, Refusal::NotAnImage);

        let file = serve("302 Found\r\nLocation: file:///etc/passwd", Vec::new(), false).await;
        let refusal = fetch(&format!("http://127.0.0.1:{file}/x"), RELAXED).await.unwrap_err();
        assert_eq!(refusal, Refusal::BadUrl);
    }

    #[tokio::test]
    async fn non_image_error_and_svg_responses_are_refused() {
        for head in [
            "200 OK\r\nContent-Type: text/html",
            "200 OK\r\nContent-Type: image/svg+xml",
            "404 Not Found\r\nContent-Type: image/png",
            "200 OK",
        ] {
            let port = serve(head, vec![1; 8], false).await;
            let refusal = fetch(&format!("http://127.0.0.1:{port}/x"), RELAXED)
                .await
                .unwrap_err();
            assert_eq!(refusal, Refusal::NotAnImage, "{head}");
        }
    }

    #[tokio::test]
    async fn a_body_past_the_cap_is_refused() {
        let port = serve("200 OK\r\nContent-Type: image/png", vec![0; 4096], false).await;
        let refusal = fetch(&format!("http://127.0.0.1:{port}/big.png"), RELAXED)
            .await
            .unwrap_err();
        assert_eq!(refusal, Refusal::TooLarge);
    }

    #[tokio::test]
    async fn a_server_that_never_answers_times_out() {
        let port = serve("200 OK", Vec::new(), true).await;
        let started = std::time::Instant::now();
        let short = Limits { timeout: Duration::from_millis(400), ..RELAXED };
        let refusal = fetch(&format!("http://127.0.0.1:{port}/slow.png"), short)
            .await
            .unwrap_err();
        assert_eq!(refusal, Refusal::Unreachable);
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
