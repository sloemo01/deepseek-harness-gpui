//! Browser security response headers and stylesheet policy.
//!
//! The product shell uses external Rust/WASM, generated wasm-bindgen glue, and
//! compile-time stylesheet assets. Responses therefore permit WebAssembly
//! execution but never inline JavaScript or inline CSS.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, Request, Response, StatusCode, header};
use axum::middleware::Next;

use super::WebHostState;

/// Content-Security-Policy for the product shell document. The sidebar Browser
/// frames any HTTP(S) page the user opens; `frame-src` admits nothing else.
pub const CONTENT_SECURITY_POLICY: &str = concat!(
    "default-src 'none'; ",
    "script-src 'self' 'wasm-unsafe-eval'; ",
    "style-src 'self'; ",
    "img-src 'self' data: blob:; ",
    "media-src data:; ",
    "font-src 'self' data:; ",
    "connect-src 'self' ws: wss:; ",
    "worker-src 'self' blob:; ",
    "frame-src http: https:; ",
    "manifest-src 'self'; ",
    "object-src 'none'; ",
    "base-uri 'self'; ",
    "form-action 'none'; ",
    "frame-ancestors 'none'"
);

/// Path of the plugin runtime document the GPUI shell frames.
pub const PLUGIN_RUNTIME_PATH: &str = "/gpui/plugin-runtime.html";

/// Path of the script-free surface document the GPUI shell frames once per
/// plugin surface; the runtime renders into it and copies its styles in.
pub const PLUGIN_SURFACE_PATH: &str = "/gpui/plugin-surface.html";

/// Content-Security-Policy for the plugin runtime document. Plugins' browser
/// halves are the original Web client's modules: the Cordis loader compiles
/// configuration expressions at runtime and plugin bundles inject stylesheets,
/// so this document admits JavaScript eval and inline styles, which the shell
/// document never does. It is framed only by this origin.
pub const PLUGIN_RUNTIME_CSP: &str = concat!(
    "default-src 'none'; ",
    "script-src 'self' 'unsafe-eval'; ",
    "style-src 'self' 'unsafe-inline'; ",
    "img-src 'self' data: blob: https:; ",
    "media-src 'self' data: blob: https:; ",
    "font-src 'self' data:; ",
    "connect-src 'self' ws: wss:; ",
    "worker-src 'self' blob:; ",
    "frame-src http: https:; ",
    "object-src 'none'; ",
    "base-uri 'self'; ",
    "form-action 'none'; ",
    "frame-ancestors 'self'"
);

/// Alias used by the browser-shell security contract.
pub const WEB_SHELL_CSP: &str = CONTENT_SECURITY_POLICY;

macro_rules! permissions_policy {
    ($page:literal) => {
        concat!(
            "accelerometer=(), ambient-light-sensor=(), autoplay=", $page,
            ", battery=(), bluetooth=(), camera=", $page, ", display-capture=", $page,
            ", document-domain=(), encrypted-media=(), fullscreen=", $page,
            ", geolocation=", $page, ", gyroscope=(), hid=(), idle-detection=(), local-fonts=", $page,
            ", magnetometer=(), microphone=", $page,
            ", midi=(), payment=(), picture-in-picture=(), publickey-credentials-create=(), ",
            "screen-wake-lock=", $page, ", serial=(), usb=(), web-share=", $page,
            ", xr-spatial-tracking=()"
        )
    };
}

pub const PERMISSIONS_POLICY: &str = permissions_policy!("()");
/// For the app's own pages and the frames plugins draw in: what plugins' pages
/// use. The browser itself asks the person before it hands out the camera, the
/// microphone, the screen, the place or the fonts.
pub(super) const APP_PERMISSIONS_POLICY: &str = permissions_policy!("(self)");

/// Security headers emitted with the shell HTML document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebSecurityHeaders {
    pub content_security_policy: &'static str,
    pub x_content_type_options: &'static str,
    pub referrer_policy: &'static str,
}

pub const WEB_SHELL_SECURITY_HEADERS: WebSecurityHeaders = WebSecurityHeaders {
    content_security_policy: WEB_SHELL_CSP,
    x_content_type_options: "nosniff",
    referrer_policy: "no-referrer",
};

fn overwrite(headers: &mut axum::http::HeaderMap, name: header::HeaderName, value: &'static str) {
    headers.insert(name, HeaderValue::from_static(value));
}

/// Apply the browser security headers. Only the anonymous pairing document and
/// the HTML preview frames use their own content security policy.
pub async fn apply(
    State(_state): State<Arc<WebHostState>>,
    request: Request<Body>,
    next: Next,
) -> Response<Body> {
    let app_route = matches!(
        request.uri().path(),
        "/" | "/index.html" | "/gpui/" | "/gpui/index.html"
    );
    let plugin_runtime_route = matches!(
        request.uri().path(),
        PLUGIN_RUNTIME_PATH | PLUGIN_SURFACE_PATH
    );
    let mut response = next.run(request).await;
    // A revalidated page answers 304 without a content type; it keeps the framed policy.
    let plugin_runtime = plugin_runtime_route
        && (response.status() == StatusCode::NOT_MODIFIED
            || response
                .headers()
                .get(header::CONTENT_TYPE)
                .is_some_and(|value| value.as_bytes().starts_with(b"text/html")));
    let app_document = app_route
        && (response.status() == StatusCode::NOT_MODIFIED
            || response.status().is_success()
                && response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .is_some_and(|value| value.as_bytes().starts_with(b"text/html;")));
    let preview = response
        .extensions()
        .get::<super::html_preview::Policy>()
        .map(|policy| policy.0.clone());
    let callback = response
        .extensions()
        .get::<super::account_callback::Policy>()
        .map(|policy| policy.0.clone());
    let voice = response.extensions().get::<super::voice_page::Document>().is_some();
    let framed = preview.is_some() || plugin_runtime;
    let policy = if let Some(policy) = preview {
        policy
    } else if let Some(policy) = callback {
        policy
    } else if plugin_runtime {
        HeaderValue::from_static(PLUGIN_RUNTIME_CSP)
    } else if voice {
        HeaderValue::from_static(super::voice_page::CONTENT_SECURITY_POLICY)
    } else if response
        .extensions()
        .get::<super::pairing_page::Document>()
        .is_some()
    {
        HeaderValue::from_static(super::pairing_page::CONTENT_SECURITY_POLICY)
    } else {
        HeaderValue::from_static(CONTENT_SECURITY_POLICY)
    };
    let headers = response.headers_mut();
    headers.append(header::CONTENT_SECURITY_POLICY, policy);
    overwrite(
        headers,
        header::HeaderName::from_static("x-frame-options"),
        if framed { "SAMEORIGIN" } else { "DENY" },
    );
    overwrite(
        headers,
        header::HeaderName::from_static("x-content-type-options"),
        "nosniff",
    );
    overwrite(headers, header::REFERRER_POLICY, "no-referrer");
    overwrite(
        headers,
        header::HeaderName::from_static("permissions-policy"),
        if app_document || voice || plugin_runtime {
            APP_PERMISSIONS_POLICY
        } else {
            PERMISSIONS_POLICY
        },
    );
    response
}

/// Validate that no emitted policy reopens inline script or style execution.
pub fn validate_no_unsafe_inline(policy: &str) -> Result<(), String> {
    for directive in policy.split(';') {
        let mut parts = directive.split_whitespace();
        let Some(name) = parts.next() else { continue };
        if (name == "script-src" || name == "style-src" || name == "default-src")
            && parts.any(|source| source == "'unsafe-inline'")
        {
            return Err(format!("web security: {name} must not allow unsafe-inline"));
        }
    }
    Ok(())
}

/// Validate the static HTML shell shape inherited from `apps/web/index.html`.
pub fn validate_shell_html(html: &str) -> Result<(), String> {
    let lower = html.to_ascii_lowercase();
    if lower.contains("<style") {
        return Err("web security: shell HTML must not contain inline <style>".into());
    }
    if lower.contains(" style=") {
        return Err("web security: shell HTML must not contain inline style attributes".into());
    }
    if lower.contains("unsafe-inline") {
        return Err("web security: shell HTML must not permit unsafe-inline".into());
    }
    if !lower.contains("<div id=\"root\"></div>") {
        return Err("web security: shell HTML is missing #root".into());
    }
    Ok(())
}

/// Exact product-boot error when a legacy inline style row reaches the gate.
pub fn inline_style_boot_error(row: usize, bytes: usize) -> String {
    format!(
        "web boot: inline style injection row {row} is forbidden ({bytes} bytes); declare the stylesheet in the external CSS artifact"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_csp_has_no_inline_script_or_style_escape() {
        validate_no_unsafe_inline(CONTENT_SECURITY_POLICY).unwrap();
        assert!(CONTENT_SECURITY_POLICY.contains("script-src 'self' 'wasm-unsafe-eval'"));
        assert!(CONTENT_SECURITY_POLICY.contains("style-src 'self'"));
        assert!(!CONTENT_SECURITY_POLICY.contains("unsafe-inline"));
        assert!(CONTENT_SECURITY_POLICY.contains("frame-ancestors 'none'"));
        assert!(CONTENT_SECURITY_POLICY.contains("object-src 'none'"));
        assert!(CONTENT_SECURITY_POLICY.contains("frame-src http: https:;"));
        assert_eq!(WEB_SHELL_SECURITY_HEADERS.x_content_type_options, "nosniff");
    }

    #[test]
    fn plugin_runtime_csp_admits_eval_only_for_its_framed_document() {
        assert!(PLUGIN_RUNTIME_CSP.contains("script-src 'self' 'unsafe-eval';"));
        assert!(PLUGIN_RUNTIME_CSP.contains("style-src 'self' 'unsafe-inline';"));
        assert!(PLUGIN_RUNTIME_CSP.contains("frame-ancestors 'self'"));
        assert!(PLUGIN_RUNTIME_CSP.contains("object-src 'none'"));
        assert!(!PLUGIN_RUNTIME_CSP.contains("script-src 'self' 'unsafe-eval' 'unsafe-inline'"));
        assert_eq!(PLUGIN_RUNTIME_PATH, "/gpui/plugin-runtime.html");
        assert_ne!(PLUGIN_RUNTIME_CSP, CONTENT_SECURITY_POLICY);
    }

    #[test]
    fn wasm_eval_is_not_javascript_eval() {
        assert!(CONTENT_SECURITY_POLICY.contains("'wasm-unsafe-eval'"));
        assert!(!CONTENT_SECURITY_POLICY.contains("'unsafe-eval'"));
    }

    #[test]
    fn shell_html_accepts_the_oracle_shape_and_rejects_inline_css() {
        validate_shell_html(
            "<!doctype html><html><body><div id=\"root\"></div><script type=\"module\" src=\"/src/main.ts\"></script></body></html>",
        )
        .unwrap();
        assert!(validate_shell_html("<div id=\"root\" style=\"color:red\"></div>").is_err());
        assert!(validate_shell_html("<style>body{}</style><div id=\"root\"></div>").is_err());
    }
}
