//! Whether a site lets a page show it in a frame. A browser draws a refused
//! frame as an empty page and tells the page around it nothing, so the Browser
//! tab of DSH's browser version asks the Host.

use std::sync::Arc;
use std::time::Duration;

use dsh_api_gateway::units::u001::gateway::TypertGatewayDispatcher;
use reqwest::header::{CONTENT_SECURITY_POLICY, HeaderMap, X_FRAME_OPTIONS};
use serde::Deserialize;
use serde_json::json;
use url::Url;

use super::{bad_request, decode, register_unary, require_owner};

const WAIT: Duration = Duration::from_secs(8);

#[derive(Deserialize)]
struct Request {
    url: String,
    /// Origin of the page that would hold the frame.
    origin: String,
}

pub(super) fn register(dispatcher: &mut TypertGatewayDispatcher) {
    register_unary(dispatcher, "sidebarBrowser", "refusesFrame", vec!["request"], Arc::new(|args, invocation| {
        Box::pin(async move {
            require_owner(&invocation, "sidebarBrowser/refusesFrame")?;
            let request: Request = decode(&args, 0, "request")?;
            let web = |text: &str| Url::parse(text).ok().filter(|url| matches!(url.scheme(), "http" | "https"));
            let (Some(url), Some(origin)) = (web(&request.url), web(&request.origin)) else {
                return Err(bad_request("only http and https addresses have frames"));
            };
            Ok(json!(asked(url, &origin).await))
        })
    }));
}

/// Only the headers are asked for, without cookies. A site that does not answer
/// counts as willing: the frame itself shows what is wrong.
async fn asked(url: Url, origin: &Url) -> bool {
    let Ok(client) = reqwest::Client::builder().timeout(WAIT).build() else {
        return false;
    };
    match client.head(url).send().await {
        Ok(answer) => refuses(answer.headers(), answer.url(), origin),
        Err(_) => false,
    }
}

/// HTML's frame check: `frame-ancestors` where a policy has it, otherwise
/// `X-Frame-Options`.
fn refuses(headers: &HeaderMap, site: &Url, parent: &Url) -> bool {
    let mut ancestors = headers
        .get_all(CONTENT_SECURITY_POLICY)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .filter_map(|policy| {
            policy.split(';').find_map(|directive| {
                let mut words = directive.split_ascii_whitespace();
                words.next()?.eq_ignore_ascii_case("frame-ancestors").then(|| words.collect::<Vec<_>>())
            })
        })
        .peekable();
    if ancestors.peek().is_some() {
        return ancestors.any(|sources| !sources.iter().any(|source| admits(source, site, parent)));
    }
    headers
        .get_all(X_FRAME_OPTIONS)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|word| match word.trim().to_ascii_lowercase().as_str() {
            "deny" => true,
            "sameorigin" => site.origin() != parent.origin(),
            _ => false,
        })
}

/// Whether one source of `frame-ancestors` names `parent`.
fn admits(source: &str, site: &Url, parent: &Url) -> bool {
    let source = source.to_ascii_lowercase();
    match source.as_str() {
        "*" => return true,
        "'self'" => return site.origin() == parent.origin(),
        "'none'" => return false,
        _ => {}
    }
    // A source for `http` also names `https`.
    let scheme = |named: &str| named == parent.scheme() || (named == "http" && parent.scheme() == "https");
    if let Some(named) = source.strip_suffix(':') {
        return scheme(named);
    }
    let (named, rest) = source.split_once("://").unwrap_or((site.scheme(), &source));
    if !scheme(named) {
        return false;
    }
    let place = rest.split('/').next().unwrap_or_default();
    let (host, port) = match place.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, Some(port)),
        _ => (place, None),
    };
    let parent_host = parent.host_str().unwrap_or_default();
    let host = match host.strip_prefix('*') {
        Some("") => true,
        Some(domain) => parent_host.ends_with(domain),
        None => parent_host == host,
    };
    let port = match port {
        Some("*") => true,
        Some(port) => port.parse().ok() == parent.port_or_known_default(),
        None => parent.port().is_none(),
    };
    host && port
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "http://127.0.0.1:38902";

    fn refused(headers: &[(&'static str, &str)]) -> bool {
        let map = headers.iter().map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap())).collect();
        refuses(&map, &Url::parse("https://site.example/a").unwrap(), &Url::parse(PAGE).unwrap())
    }

    #[test]
    fn a_site_refuses_with_either_header_and_the_policy_wins() {
        const XFO: &str = "x-frame-options";
        const CSP: &str = "content-security-policy";
        assert!(!refused(&[]));
        assert!(refused(&[(XFO, "deny")]));
        assert!(refused(&[(XFO, "SAMEORIGIN")]));
        assert!(!refused(&[(XFO, "ALLOW-FROM https://other.example")]), "browsers ignore it");
        assert!(refused(&[(CSP, "default-src 'none'; Frame-Ancestors 'none'")]));
        assert!(refused(&[(CSP, "frame-ancestors")]), "an empty list names nobody");
        assert!(refused(&[(CSP, "frame-ancestors 'self' https://*.site.example")]));
        assert!(!refused(&[(CSP, "default-src 'self'")]), "a policy without the directive");
        assert!(!refused(&[(CSP, "frame-ancestors *"), (XFO, "DENY")]));
        assert!(refused(&[(CSP, "frame-ancestors *"), (CSP, "frame-ancestors 'none'")]), "every policy counts");
        assert!(!refused(&[(CSP, "frame-ancestors http://127.0.0.1:*")]));
        assert!(!refused(&[(CSP, "frame-ancestors http://127.0.0.1:38902")]));
        assert!(refused(&[(CSP, "frame-ancestors http://127.0.0.1")]), "another port");
        assert!(!refused(&[(CSP, "frame-ancestors http:")]));
        assert!(refused(&[(CSP, "frame-ancestors https:")]));
    }

    /// A server that answers every request with `headers`, and its address.
    async fn site(headers: &'static str) -> Url {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = [0; 4096];
                let read = socket.read(&mut request).await.unwrap_or(0);
                assert!(request[..read].starts_with(b"HEAD "), "only the headers are asked for");
                let answer = format!("HTTP/1.1 200 OK\r\n{headers}content-length: 0\r\nconnection: close\r\n\r\n");
                let _ = socket.write_all(answer.as_bytes()).await;
            }
        });
        Url::parse(&format!("http://{address}/")).unwrap()
    }

    #[tokio::test]
    async fn the_site_itself_is_asked() {
        let page = Url::parse(PAGE).unwrap();
        assert!(asked(site("x-frame-options: DENY\r\n").await, &page).await);
        assert!(!asked(site("").await, &page).await);
        let gone = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
        assert!(!asked(Url::parse(&format!("http://{gone}/")).unwrap(), &page).await, "nobody answers");
    }
}
