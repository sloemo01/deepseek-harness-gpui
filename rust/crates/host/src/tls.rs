//! HTTPS listener transport for the Rust Host.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use axum::serve::Listener;
use futures::stream::{FuturesUnordered, StreamExt};
use rustls::ServerConfig;
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;

const MAX_PENDING_TLS_HANDSHAKES: usize = 128;

/// Certificate chain and unencrypted private key configured for one HTTPS listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsConfig {
    pub cert_file: String,
    pub key_file: String,
}

fn read_tls_file(field: &str, path: &str) -> io::Result<Vec<u8>> {
    let bytes = std::fs::read(path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("webserver: cannot read tls.{field} {path}: {error}"),
        )
    })?;
    if bytes.is_empty() || std::str::from_utf8(&bytes).is_ok_and(|text| text.trim().is_empty()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("webserver: tls.{field} {path} is empty"),
        ));
    }
    Ok(bytes)
}

/// Load and validate TLS material before a port is bound. Invalid or mismatched
/// material is fatal; the listener never falls back to plain HTTP.
pub fn load_tls_server_config(config: &TlsConfig) -> io::Result<ServerConfig> {
    let cert_bytes = read_tls_file("certFile", &config.cert_file)?;
    let key_bytes = read_tls_file("keyFile", &config.key_file)?;
    let certs = rustls_pemfile::certs(&mut cert_bytes.as_slice())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "webserver: cannot parse tls.certFile {}: {error}",
                    config.cert_file
                ),
            )
        })?;
    if certs.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "webserver: tls.certFile {} contains no certificate",
                config.cert_file
            ),
        ));
    }
    let key = rustls_pemfile::private_key(&mut key_bytes.as_slice())
        .map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "webserver: cannot parse tls.keyFile {}: {error}",
                    config.key_file
                ),
            )
        })?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "webserver: tls.keyFile {} contains no private key",
                    config.key_file
                ),
            )
        })?;
    ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("webserver: TLS protocol versions are unavailable: {error}"),
            )
        })?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "webserver: TLS certificate and private key are invalid or mismatched: {error}"
                ),
            )
        })
}

type Handshake =
    Pin<Box<dyn Future<Output = (io::Result<TlsStream<TcpStream>>, SocketAddr)> + Send + 'static>>;

/// TCP listener whose accepted IO is an established TLS server stream. TCP
/// accepts and TLS handshakes overlap so one stalled handshake cannot stop the
/// listener from accepting later connections.
pub struct TlsListener {
    listener: TcpListener,
    acceptor: TlsAcceptor,
    handshakes: FuturesUnordered<Handshake>,
}

impl TlsListener {
    pub fn new(listener: TcpListener, config: ServerConfig) -> Self {
        Self {
            listener,
            acceptor: TlsAcceptor::from(Arc::new(config)),
            handshakes: FuturesUnordered::new(),
        }
    }

    fn accept_tcp(&mut self, result: io::Result<(TcpStream, SocketAddr)>) -> bool {
        match result {
            Ok((stream, address)) => {
                let acceptor = self.acceptor.clone();
                self.handshakes.push(Box::pin(
                    async move { (acceptor.accept(stream).await, address) },
                ));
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
