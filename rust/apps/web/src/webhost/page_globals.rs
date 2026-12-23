//! What the original's client reads from its page before it starts: which
//! folder dialog the Host offers, and what the reader of the page may do.
use std::sync::Arc;

use dsh_host_webserver::units::u007c::{IndexInjection, RegistrationGuard, WebServer};
use serde_json::json;

/// Without it the client shows no way to add a workspace.
const DIRECTORY_PICKER_BACKEND: &str = "__DSH_DIRECTORY_PICKER_BACKEND__";
/// Without it the client offers nothing that needs a right until its first
/// `remoteAccess/follow` frame.
const REMOTE_ACCESS: &str = "__DSH_REMOTE_ACCESS__";

/// Add both to every page `server` renders while the guard lives.
/// `directory_picker` is the kind of dialog, once the backend runs.
pub fn register(
    server: &WebServer,
    directory_picker: impl Fn() -> Option<&'static str> + Send + Sync + 'static,
) -> RegistrationGuard {
    server.on_index_inject(Arc::new(move |rows, peer| {
        if let Some(kind) = directory_picker() {
            rows.push(IndexInjection::Global {
                name: DIRECTORY_PICKER_BACKEND.to_owned(),
                value: json!({ "kind": kind }),
            });
        }
        rows.push(IndexInjection::Global {
            name: REMOTE_ACCESS.to_owned(),
            value: crate::backend::remote_access_baseline(
                peer.principal_kind.as_deref() == Some("owner"),
            ),
        });
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_host_webserver::units::u007c::{WebCompression, WebPeer, WebServerConfig};

    #[test]
    fn the_page_learns_its_folder_dialog_and_its_rights() {
        let server = WebServer::new(WebServerConfig {
            host: "127.0.0.1".into(),
            port: 0,
            tls: None,
            compression: WebCompression::None,
            compression_level: 1,
            compression_threshold_bytes: 1024,
        })
        .unwrap();
        let guard = register(&server, || Some("native"));
        let globals = |kind: Option<&str>| {
            let peer = WebPeer {
                id: "page".into(),
                signal: Default::default(),
                principal_kind: kind.map(str::to_owned),
            };
            server
                .collect_index_injections(&peer)
                .into_iter()
                .map(|row| match row {
                    IndexInjection::Global { name, value } => (name, value),
                    other => panic!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        let picker = (
            DIRECTORY_PICKER_BACKEND.to_owned(),
            json!({ "kind": "native" }),
        );
        let rights = |value| (REMOTE_ACCESS.to_owned(), value);
        assert_eq!(
            globals(Some("owner")),
            [
                picker.clone(),
                rights(json!({ "type": "baseline", "owner": true }))
            ]
        );
        assert_eq!(
            globals(Some("guest")),
            [
                picker,
                rights(json!({ "type": "baseline", "owner": false, "grants": [] }))
            ]
        );
        guard.dispose();
        assert!(globals(Some("owner")).is_empty());
    }
}
