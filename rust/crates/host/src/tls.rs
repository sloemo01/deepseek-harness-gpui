//! HTTPS listener transport for the Rust Host.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use axum::serve::Listener;
use futures::stream::{FuturesUnordered, StreamExt};
use rustls::ServerConfig;
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;

const MAX_PENDING_TLS_HANDSHAKES: usize = 128;
/// Node's TLS server default (`tls.createServer` without `handshakeTimeout`).
const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(120);

/// Certificate chain and unencrypted private key configured for one HTTPS listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsConfig {
    pub cert_file: String,
    pub key_file: String,
}

/// Resolve like Node's `path.resolve`: relative input is rooted at the process
/// working directory and lexical `.`/`..` segments are folded without touching
/// symlinks. Resolution is diagnostic-visible because oracle TLS errors name
/// this resolved path rather than the spelling supplied in configuration.
fn resolve_tls_path(path: &str) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(Path::new(path))?;
    let mut resolved = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => resolved.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = resolved.pop();
            }
            Component::Normal(part) => resolved.push(part),
        }
    }
    Ok(resolved)
}

fn read_tls_file(field: &str, path: &Path) -> io::Result<Vec<u8>> {
    let bytes = std::fs::read(path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "webserver: cannot read tls.{field} {}: {error}",
                path.display()
            ),
        )
    })?;
    if bytes.is_empty() || std::str::from_utf8(&bytes).is_ok_and(|text| text.trim().is_empty()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("webserver: tls.{field} {} is empty", path.display()),
        ));
    }
    Ok(bytes)
}

fn unusable_pair_error(
    cert_file: &Path,
    key_file: &Path,
    reason: impl std::fmt::Display,
) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "webserver: tls.certFile {} and tls.keyFile {} are not a usable certificate and key pair: {reason}",
            cert_file.display(),
            key_file.display()
        ),
    )
}

/// Load and validate TLS material before a port is bound. Invalid or mismatched
/// material is fatal; the listener never falls back to plain HTTP. The PEM
/// bytes are immutable in the returned configuration: replacing either file is
/// deliberately invisible until the listener is reloaded or the process restarts.
pub fn load_tls_server_config(config: &TlsConfig) -> io::Result<ServerConfig> {
    let cert_file = resolve_tls_path(&config.cert_file)?;
    let key_file = resolve_tls_path(&config.key_file)?;
    let cert_bytes = read_tls_file("certFile", &cert_file)?;
    let key_bytes = read_tls_file("keyFile", &key_file)?;
    let pair_error =
        |reason: &dyn std::fmt::Display| unusable_pair_error(&cert_file, &key_file, reason);
    let certs = rustls_pemfile::certs(&mut cert_bytes.as_slice())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| pair_error(&error))?;
    if certs.is_empty() {
        return Err(pair_error(
            &"the certificate chain contains no certificates",
        ));
    }
    let key = rustls_pemfile::private_key(&mut key_bytes.as_slice())
        .map_err(|error| pair_error(&error))?
        .ok_or_else(|| pair_error(&"the key file contains no supported unencrypted private key"))?;
    ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|error| pair_error(&error))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|error| pair_error(&error))
}

type Handshake =
    Pin<Box<dyn Future<Output = (io::Result<TlsStream<TcpStream>>, SocketAddr)> + Send + 'static>>;

/// TCP listener whose accepted IO is an established TLS server stream. TCP
/// accepts and TLS handshakes overlap so one stalled handshake cannot stop the
/// listener from accepting later connections. Pending handshakes are bounded to
/// 128 sockets and each is dropped by RAII when it fails, times out, or the
/// listener is shut down; beyond that bound the kernel accept queue supplies
/// backpressure instead of unbounded host memory growth.
pub struct TlsListener {
    listener: TcpListener,
    acceptor: TlsAcceptor,
    handshakes: FuturesUnordered<Handshake>,
    handshake_timeout: Duration,
}

impl TlsListener {
    pub fn new(listener: TcpListener, config: ServerConfig) -> Self {
        Self::with_handshake_timeout(listener, config, TLS_HANDSHAKE_TIMEOUT)
    }

    /// Test-constructible form of the fixed production timeout. The timeout is
    /// a Node TLS protocol constant, not deployment configuration.
    pub(crate) fn with_handshake_timeout(
        listener: TcpListener,
        config: ServerConfig,
        handshake_timeout: Duration,
    ) -> Self {
        Self {
            listener,
            acceptor: TlsAcceptor::from(Arc::new(config)),
            handshakes: FuturesUnordered::new(),
            handshake_timeout,
        }
    }

    fn accept_tcp(&mut self, result: io::Result<(TcpStream, SocketAddr)>) -> bool {
        match result {
            Ok((stream, address)) => {
                let acceptor = self.acceptor.clone();
                let timeout = self.handshake_timeout;
                self.handshakes.push(Box::pin(async move {
                    let result = match tokio::time::timeout(timeout, acceptor.accept(stream)).await
                    {
                        Ok(result) => result,
                        Err(_) => Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "TLS handshake timed out",
                        )),
                    };
                    (result, address)
                }));
                true
            }
            Err(error) => {
                tracing::warn!(error = %error, "dsh host TLS TCP accept failed");
                false
            }
        }
    }

    fn handshake_result(
        &mut self,
        result: (io::Result<TlsStream<TcpStream>>, SocketAddr),
    ) -> Option<(TlsStream<TcpStream>, SocketAddr)> {
        match result {
            (Ok(stream), address) => Some((stream, address)),
            (Err(error), address) => {
                tracing::debug!(peer = %address, error = %error, "dsh host TLS handshake failed");
                None
            }
        }
    }
}

impl Listener for TlsListener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            if self.handshakes.len() >= MAX_PENDING_TLS_HANDSHAKES {
                if let Some(result) = self.handshakes.next().await
                    && let Some(established) = self.handshake_result(result)
                {
                    return established;
                }
                continue;
            }
            if self.handshakes.is_empty() {
                if !self.accept_tcp(self.listener.accept().await) {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
                continue;
            }
            tokio::select! {
                result = self.listener.accept() => {
                    if !self.accept_tcp(result) {
                        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    }
                }
                result = self.handshakes.next() => {
                    if let Some(result) = result
                        && let Some(established) = self.handshake_result(result)
                    {
                        return established;
                    }
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.listener.local_addr()
    }
}
