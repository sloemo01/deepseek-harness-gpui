use std::sync::Arc;

use dsh_cordis::js_bridge::JsCompatFacade;
use dsh_host_webserver::units::u007c::{
    IndexInjection, RegistrationGuard, WebAuthPolicy, WebAuthenticationRule, WebResourceRoute,
    WebResponse, WebRouteKind, WebServer, WebServerError, render_index_injections, resource,
};

const PATH: &str = "/gpui/index-overlay.html";
const DOCUMENT: &str = concat!(
    "<!doctype html><html><head><meta charset=utf-8>",
    "<style>html,body{margin:0;background:transparent;overflow:hidden;pointer-events:none}",
    "body>*{pointer-events:auto}#root{pointer-events:none}</style>",
    "</head><body><div id=root><div hidden data-composer-seat></div></div></body></html>",
);
const POLICY: &str = concat!(
    "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; ",
    "img-src 'self' data: blob: https:; media-src 'self' data: blob: https:; ",
    "font-src 'self' data:; connect-src 'self' ws: wss:; ",
    "base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
);

pub(super) fn install(
    server: &Arc<WebServer>,
    bridge: Option<Arc<JsCompatFacade>>,
) -> Result<RegistrationGuard, WebServerError> {
    server.register(WebResourceRoute {
        kind: WebRouteKind::Exact,
        path: PATH.to_owned(),
        auth: WebAuthenticationRule::Fixed(WebAuthPolicy::Required),
        resource: resource(move |request, peer| {
            let bridge = bridge.clone();
            async move {
                let Some(peer) = peer else {
                    return WebResponse::empty(401);
                };
                let mut rows = Vec::new();
                if let Some(bridge) = bridge {
                    match bridge.bridge().collect_desktop_index_injections(&peer.id).await {
                        Ok(injections) => rows.extend(injections.into_iter().filter_map(|row| {
                            match serde_json::from_value(row) {
                                Ok(row) => Some(row),
                                Err(error) => {
                                    tracing::warn!("invalid desktop index injection: {error}");
                                    None
                                }
                            }
                        })),
                        Err(error) => {
                            tracing::warn!("desktop index injections unavailable: {error}");
                            return WebResponse::empty(500);
                        }
                    }
                }
                respond(&request.method, &rows)
            }
        }),
    })
}

fn respond(method: &str, rows: &[IndexInjection]) -> WebResponse {
    let response = if !rows.iter().any(|row| {
        !matches!(row, IndexInjection::Global { .. } | IndexInjection::ScriptPreload { .. })
    }) {
        WebResponse::empty(204)
    } else if method == "HEAD" {
        WebResponse::empty(200)
    } else {
        WebResponse::new(200, render_index_injections(DOCUMENT, rows).into_bytes())
    };
    response
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Content-Security-Policy", POLICY)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_host_webserver::units::u007c::IndexInjectionPlacement;

    #[test]
    fn boots_only_for_renderable_rows_and_probes_without_document_bytes() {
        assert_eq!(respond("GET", &[]).status, 204);
        assert_eq!(
            respond("HEAD", &[IndexInjection::Global {
                name: "config".to_owned(),
                value: serde_json::json!({ "enabled": true }),
            }]).status,
            204,
        );
        let rows = [IndexInjection::Script {
            placement: IndexInjectionPlacement::Body,
            text: "window.widget = true".to_owned(),
        }];
        let probe = respond("HEAD", &rows);
        assert_eq!(probe.status, 200);
        assert!(probe.body.is_empty());
        let document = respond("GET", &rows);
        assert_eq!(document.status, 200);
        let html = String::from_utf8(document.body).unwrap();
        assert!(html.contains("<script>window.widget = true</script>"));
        assert!(html.contains("<div id=root><div hidden data-composer-seat>"));
        assert!(!html.contains("plugin-runtime.js"));
    }
}
