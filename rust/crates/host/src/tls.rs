//! TLS listener material loading and the HTTPS accept loop.
//!
//! Oracle: `packages/host/webserver/src/index.ts` — `node:https` when `tls`
//! names a certificate and key. Both files resolve against the process working
//! directory, hold PEM text, and are read once before the listener binds; the
//! material is never re-read, so replacing a certificate takes a reload.

use axum::Router;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};

/// TLS material for the HTTPS listener: one certificate chain file and the
/// private key file it pairs with.
#[derive(Debug, Clone)]
pub struct TlsFiles {
    /// Certificate chain file, leaf certificate first, PEM, no passphrase.
    pub cert_file: PathBuf,
    /// Private key file for the chain's leaf certificate; unencrypted PEM.
    pub key_file: PathBuf,
}

fn resolve(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

/// Read one TLS material file for activation. The error names the config field
/// and the resolved path; empty content is rejected because rustls would
/// silently accept it, which would bind a listener that can never complete a
/// handshake.
fn read_tls_file(field: &'static str, path: &Path) -> io::Result<Vec<u8>> {
    let content = std::fs::read(path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "webserver: cannot read tls.{field} {}: {error}",
                path.display()
            ),
        )
    })?;
    if content.iter().all(|byte| byte.is_ascii_whitespace()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("webserver: tls.{field} {} is empty", path.display()),
        ));
    }
    Ok(content)
}

fn invalid_pair(cert_file: &Path, key_file: &Path, message: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "webserver: tls.certFile {} and tls.keyFile {} are not a usable certificate and key pair: {message}",
            cert_file.display(),
            key_file.display()
        ),
    )
}

/// Load the certificate chain and private key into a rustls acceptor. Any
/// failure rejects startup; the listener never falls back to plain HTTP.
pub fn tls_acceptor(tls: &TlsFiles) -> io::Result<TlsAcceptor> {
    let cert_file = resolve(&tls.cert_file);
    let key_file = resolve(&tls.key_file);
    let cert_pem = read_tls_file("certFile", &cert_file)?;
    let key_pem = read_tls_file("keyFile", &key_file)?;
    let mut cert_reader = &cert_pem[..];
    let mut key_reader = &key_pem[..];
    let (certs_result, key_result) = (
        rustls_pemfile::certs(&mut cert_reader).collect::<Vec<_>>(),
        rustls_pemfile::private_key(&mut key_reader),
    );
    let build = (|| -> Result<ServerConfig, io::Error> {
        let certs: Vec<CertificateDer<'static>> = certs_result
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| invalid_pair(&cert_file, &key_file, error))?;
        let key: PrivateKeyDer<'static> = key_result
            .map_err(|error| invalid_pair(&cert_file, &key_file, error))?
            .ok_or_else(|| invalid_pair(&cert_file, &key_file, "no private key in PEM"))?;
        ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .map_err(|error| invalid_pair(&cert_file, &key_file, error))
    })();
    Ok(TlsAcceptor::from(Arc::new(build?)))
}

/// Serve HTTPS until shutdown. Handshakes run concurrently per connection, so
/// one peer that never sends a ClientHello cannot stall acceptance; connection
/// tasks are tracked in a bounded set joined at shutdown, mirroring the
/// oracle's tracked-and-destroyed TLS sockets. Shutdown stops acceptance and
/// aborts in-flight connections, matching node `closeAllConnections` plus the
/// explicit socket destruction of the oracle's disposal.
pub async fn serve_tls(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    app: Router,
    shutdown: impl Future<Output = ()> + Send,
) -> io::Result<()> {
    use axum::body::Body;
    use hyper::service::service_fn;
    use hyper_util::rt::{TokioExecutor, TokioIo};
    use hyper_util::server::conn::auto::Builder;
    use tower::ServiceExt;

    let mut shutdown = Box::pin(shutdown);
    let mut connections = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = &mut shutdown => break,
            accepted = listener.accept() => {
                let (stream, _remote) = match accepted {
                    Ok(pair) => pair,
                    Err(error) => {
                        tracing::warn!(%error, "dsh host TLS accept failed");
                        continue;
                    }
                };
                let acceptor = acceptor.clone();
                let tower_service = app.clone();
                connections.spawn(async move {
                    let tls_stream = match acceptor.accept(stream).await {
                        Ok(tls_stream) => tls_stream,
                        Err(error) => {
                            tracing::debug!(%error, "dsh host TLS handshake failed");
                            return;
                        }
                    };
                    let hyper_service = service_fn(move |request: hyper::Request<hyper::body::Incoming>| {
                        tower_service.clone().oneshot(request.map(Body::new))
                    });
                    if let Err(error) = Builder::new(TokioExecutor::new())
                        .serve_connection_with_upgrades(TokioIo::new(tls_stream), hyper_service)
                        .await
                    {
                        tracing::debug!(%error, "dsh host TLS connection ended with an error");
                    }
                });
            }
        }
    }
    // Stop accepting first, then close live connections: the oracle destroys
    // tracked TLS sockets rather than waiting out in-flight requests.
    connections.abort_all();
    while connections.join_next().await.is_some() {}
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HostOptions, HostState, serve_until};
    use std::sync::Arc;
    use tokio_rustls::rustls;

    // A static self-signed test pair (openssl-generated, test-only); written
    // to a temp directory per test so path resolution and one-shot loading
    // exercise the production path.
    const TEST_CERT: &str = include_str!("../testdata/server-chain.pem");
    const TEST_KEY: &str = include_str!("../testdata/server-key.pem");

    fn write_pair() -> (tempfile::TempDir, TlsFiles) {
        let dir = tempfile::tempdir().unwrap();
        let cert = dir.path().join("server-chain.pem");
        let key = dir.path().join("server-key.pem");
        std::fs::write(&cert, TEST_CERT).unwrap();
        std::fs::write(&key, TEST_KEY).unwrap();
        (
            dir,
            TlsFiles {
                cert_file: cert,
                key_file: key,
            },
        )
    }

    #[tokio::test]
    async fn tls_listener_serves_https_requests() {
        let (_dir, files) = write_pair();
        let state = Arc::new(HostState::default());
        let (stop, shutdown) = tokio::sync::oneshot::channel::<()>();
        let mut options = HostOptions::desktop();
        options.tls = Some(files);
        let host = tokio::spawn(serve_until(options, state.clone(), async move {
            let _ = shutdown.await;
        }));
        let address =
            tokio::time::timeout(std::time::Duration::from_secs(5), state.lifecycle().ready())
                .await
                .unwrap()
                .unwrap();
        // The test certificate is self-signed; the client trusts it explicitly,
        // as a browser trusts a deployment certificate through its own store.
        let mut roots = rustls::RootCertStore::empty();
        for cert in rustls_pemfile::certs(&mut TEST_CERT.as_bytes()) {
            roots.add(cert.unwrap()).unwrap();
        }
        let client_config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(client_config));
        let stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let tls = connector
            .connect(
                rustls::pki_types::ServerName::try_from("localhost").unwrap(),
                stream,
            )
            .await
            .unwrap();
        let request = b"GET /health HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n";
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut tls = tls;
        tls.write_all(request).await.unwrap();
        let mut response = Vec::new();
        tls.read_to_end(&mut response).await.unwrap();
        let response = String::from_utf8_lossy(&response);
        assert!(
            response.starts_with("HTTP/1.1 200"),
            "missing 200 status: {response}"
        );
        assert!(response.contains(r#""ok":true"#), "{response}");
        stop.send(()).unwrap();
        host.await.unwrap().unwrap();
    }

    #[test]
    fn unusable_pairs_and_empty_files_reject_startup_material() {
        let dir = tempfile::tempdir().unwrap();
        let missing = TlsFiles {
            cert_file: dir.path().join("absent.pem"),
            key_file: dir.path().join("absent-key.pem"),
        };
        let error = tls_acceptor(&missing).err().unwrap();
        assert!(error.to_string().contains("cannot read tls.certFile"));

        let empty = dir.path().join("empty.pem");
        std::fs::write(&empty, "  \n").unwrap();
        let files = TlsFiles {
            cert_file: empty.clone(),
            key_file: empty.clone(),
        };
        let error = tls_acceptor(&files).err().unwrap();
        assert!(error.to_string().contains("is empty"));

        // A certificate without its matching key is a pair failure, never a
        // plain-HTTP fallback.
        let (_pair_dir, files) = write_pair();
        std::fs::write(&files.key_file, TEST_CERT).unwrap();
        let error = tls_acceptor(&files).err().unwrap();
        assert!(
            error
                .to_string()
                .contains("not a usable certificate and key pair")
        );
    }
}
