//! Loopback launcher for the Rust browser web UI host.

use std::env;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use dsh_api_gateway::units::u001::host_api::TypertGatewayRuntime;
use dsh_api_gateway::units::u001::host_events::RemoteEventBroker;
use dsh_app_web::webhost::admission::AdmissionController;
use dsh_app_web::webhost::remote_events::activate_forwarded_remote_events;
use dsh_app_web::webhost::{
    WebHostConfig, WebHostState, init_tracing, load_web_assets, serve_until,
    validate_index_asset_links, validate_shell_html,
};
use dsh_bundle_web_app::units::u099c::parse_public_url;
use dsh_host_authentication_token::units::u010c::{
    AuthenticationTokenRuntime, Config as AuthenticationConfig, CredentialProviderFacade,
    InMemoryCredentialProvider, ProcessOwner,
};
use dsh_host_webserver::units::u007c::TlsConfig as WebTlsConfig;
use dsh_util_package_manifest::{runtime_primary_anchor, runtime_resolution_anchors};

/// Bounded shell HTML input consumed once during launcher validation.
const MAX_INDEX_HTML_BYTES: u64 = 1024 * 1024;
const REQUIRED_FONT_STEMS: &[&str] = &[
    "montserrat-regular",
    "montserrat-light",
    "montserrat-medium",
];

fn font_asset_present(dist: &Path, stem: &str) -> bool {
    let exact = format!("{stem}.woff2");
    let hashed_prefix = format!("{stem}-");
    let Ok(entries) = std::fs::read_dir(dist) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        entry.file_name().to_str().is_some_and(|name| {
            name == exact || (name.starts_with(&hashed_prefix) && name.ends_with(".woff2"))
        })
    })
}

const HELP: &str = "Usage: dsh-web [options]\n\n\
Serve the DeepSeek Harness Rust/WASM browser UI.\n\n\
Options:\n\
  --host <ipv4-or-ipv6>        bind one concrete local interface address\n\
                                (default: DSH_WEB_HOST or 127.0.0.1)\n\
  --port <port>                listen port; 0 chooses an ephemeral port\n\
                                (default: DSH_WEB_PORT or 3080)\n\
  --dist <directory>           browser dist directory containing index.html\n\
                                (default: DSH_WEB_DIST or apps/web/dist)\n\
  --trusted-host <authority...>\n\
                                additional Host authority accepted by the API\n\
                                trust fence; repeatable\n\
  --public-url <url>           advertise this HTTP(S) root; grants no trust\n\
  --tls-cert <file>            PEM server certificate chain; requires --tls-key\n\
  --tls-key <file>             unencrypted PEM private key; requires --tls-cert\n\
  -h, --help                   show this help\n\n\
Build the browser dist first:\n\
  cargo run -p dsh-app-web --bin dsh-web-build\n\n\
Then launch from the Rust workspace:\n\
  cargo run -p dsh-app-web --bin dsh-web -- --port 0\n";

struct LauncherOptions {
    bind_host: IpAddr,
    port: u16,
    dist: PathBuf,
    trusted_hosts: Vec<String>,
    public_url: Option<String>,
    tls: Option<WebTlsConfig>,
}

fn runtime_root() -> PathBuf {
    for anchor in runtime_resolution_anchors() {
        if anchor.join("apps/web/package.json").is_file()
            || anchor.join("apps/web/dist/index.html").is_file()
        {
            return anchor;
        }
        if anchor.join("rust/apps/web/package.json").is_file()
            || anchor.join("rust/apps/web/dist/index.html").is_file()
        {
            return anchor.join("rust");
        }
        if anchor.join("resources/apps/web/package.json").is_file()
            || anchor.join("resources/apps/web/dist/index.html").is_file()
        {
            return anchor;
        }
    }
    runtime_primary_anchor()
}

fn default_dist(root: &Path) -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        candidates.push(directory.join("dist"));
        candidates.push(directory.join("resources/apps/web/dist"));
    }
    candidates.push(root.join("apps/web/dist"));
    candidates.push(root.join("resources/apps/web/dist"));
    for candidate in &candidates {
        if candidate.join("index.html").is_file() {
            return candidate.clone();
        }
    }
    root.join("apps/web/dist")
}

fn parse_ip(value: &str) -> Result<IpAddr, String> {
    let ip = value
        .parse::<IpAddr>()
        .map_err(|_| format!("--host must be a concrete IPv4 or IPv6 literal, got {value:?}"))?;
    if ip.is_unspecified() {
        return Err(format!(
            "--host {value} is an unspecified (wildcard) address; bind one concrete IPv4 or IPv6 address instead"
        ));
    }
    Ok(ip)
}

fn parse_port(value: &str) -> Result<u16, String> {
    value
        .parse::<u16>()
        .map_err(|_| format!("--port must be an integer between 0 and 65535, got {value:?}"))
}

fn parse_args() -> Result<Option<LauncherOptions>, String> {
    let root = runtime_root();
    let mut host_text = env::var("DSH_WEB_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mut port_text = env::var("DSH_WEB_PORT").unwrap_or_else(|_| "3080".into());
    let mut dist = env::var_os("DSH_WEB_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| default_dist(&root));
    let mut trusted_hosts = Vec::new();
    let mut public_url = None;
    let mut tls_cert = None;
    let mut tls_key = None;
    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => return Ok(None),
            "--host" => {
                index += 1;
                host_text = args
                    .get(index)
                    .ok_or("option '--host <ipv4-or-ipv6>' argument missing")?
                    .clone();
            }
            "--port" => {
                index += 1;
                port_text = args
                    .get(index)
                    .ok_or("option '--port <port>' argument missing")?
                    .clone();
            }
            "--dist" => {
                index += 1;
                dist = args
                    .get(index)
                    .ok_or("option '--dist <directory>' argument missing")?
                    .into();
            }
            "--trusted-host" => {
                index += 1;
                let start = index;
                while index < args.len() && !args[index].starts_with('-') {
                    trusted_hosts.push(args[index].clone());
                    index += 1;
                }
                if start == index {
                    return Err(
                        "option '--trusted-host <authority...>' argument missing".to_owned()
                    );
                }
                index -= 1;
            }
            "--public-url" => {
                index += 1;
                public_url = Some(
                    args.get(index)
                        .ok_or("option '--public-url <url>' argument missing")?
                        .clone(),
                );
            }
            "--tls-cert" => {
                index += 1;
                tls_cert = Some(
                    args.get(index)
                        .ok_or("option '--tls-cert <file>' argument missing")?
                        .clone(),
                );
            }
            "--tls-key" => {
                index += 1;
                tls_key = Some(
                    args.get(index)
                        .ok_or("option '--tls-key <file>' argument missing")?
                        .clone(),
                );
            }
            unknown if unknown.starts_with('-') => {
                return Err(format!("unknown option '{unknown}'"));
            }
            positional => return Err(format!("unexpected argument '{positional}'")),
        }
        index += 1;
    }
    if dist.is_relative() {
        dist = root.join(dist);
    }
    let tls = match (tls_cert, tls_key) {
        (Some(cert_file), Some(key_file)) => Some(WebTlsConfig {
            cert_file,
            key_file,
        }),
        (None, None) => None,
        _ => return Err("--tls-cert and --tls-key must be supplied together".to_owned()),
    };
    let public_url = public_url
        .as_deref()
        .map(|value| parse_public_url(value, "--public-url").map(|url| url.href))
        .transpose()?;
    Ok(Some(LauncherOptions {
        bind_host: parse_ip(&host_text)?,
        port: parse_port(&port_text)?,
        dist,
        trusted_hosts,
        public_url,
        tls,
    }))
}

async fn wait_for_shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let interrupt = signal(SignalKind::interrupt());
        let terminate = signal(SignalKind::terminate());
        match (interrupt, terminate) {
            (Ok(mut interrupt), Ok(mut terminate)) => {
                tokio::select! {
                    _ = interrupt.recv() => {},
                    _ = terminate.recv() => {},
                }
            }
            _ => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Join a server whose lifecycle can never become ready and preserve the
/// listener/TLS failure in the user-facing launcher diagnostic.
async fn pre_readiness_server_failure(
    server: tokio::task::JoinHandle<std::io::Result<()>>,
) -> String {
    match server.await {
        Ok(Err(error)) => format!("web host failed: {error}"),
        Ok(Ok(())) => "web host stopped before publishing readiness".to_owned(),
        Err(error) => format!("web host task failed to join: {error}"),
    }
}

async fn run(options: LauncherOptions) -> Result<(), String> {
    init_tracing();
    let dist = options.dist.canonicalize().map_err(|error| {
        format!(
            "dist directory {} is unavailable: {error}",
            options.dist.display()
        )
    })?;
    let index = dist.join("index.html");
    if !index.is_file() {
        return Err(format!(
            "dist directory {} does not contain index.html; build it with `cargo run -p dsh-app-web --bin dsh-web-build`",
            dist.display()
        ));
    }
    let index_metadata = std::fs::metadata(&index)
        .map_err(|error| format!("cannot inspect {}: {error}", index.display()))?;
    if index_metadata.len() > MAX_INDEX_HTML_BYTES {
        return Err(format!(
            "{} is {} bytes, above the {MAX_INDEX_HTML_BYTES} byte shell HTML validation budget",
            index.display(),
            index_metadata.len()
        ));
    }
    let index_html = std::fs::read_to_string(&index)
        .map_err(|error| format!("cannot read {}: {error}", index.display()))?;
    validate_shell_html(&index_html).map_err(|error| error.to_string())?;
    validate_index_asset_links(&index_html).map_err(|error| error.to_string())?;
    let web_assets = load_web_assets(&dist)
        .await
        .map_err(|error| error.to_string())?;
    for required in web_assets.required_dist_files() {
        if !dist.join(&required).is_file() {
            return Err(format!(
                "dist directory {} is missing required install asset {required}",
                dist.display()
            ));
        }
    }
    if !dist.join("Montserrat-OFL.txt").is_file() {
        return Err(format!(
            "dist directory {} is missing required font license Montserrat-OFL.txt",
            dist.display()
        ));
    }
    for stem in REQUIRED_FONT_STEMS {
        if !font_asset_present(&dist, stem) {
            return Err(format!(
                "dist directory {} is missing required font asset {stem}.woff2 or its hashed build artifact",
                dist.display()
            ));
        }
    }

    let mut config = WebHostConfig {
        bind: SocketAddr::new(options.bind_host, options.port),
        dist_index: Some(index.to_string_lossy().into_owned()),
        trusted_hosts: options.trusted_hosts,
        tls: options.tls,
        ..WebHostConfig::default()
    };
    config.app.public_url = options.public_url.clone();

    let credentials = InMemoryCredentialProvider::default();
    let authentication = AuthenticationTokenRuntime::create(
        &ProcessOwner::new(),
        &credentials as &dyn CredentialProviderFacade,
        AuthenticationConfig::resolve(Some(config.cookie_max_age_days))
            .map_err(|error| error.to_string())?,
    )
    .await
    .map_err(|error| error.to_string())?;
    let template = authentication
        .entry_url("http://dsh.invalid/")
        .map_err(|error| error.to_string())?
        .url;
    let query = template
        .split_once('?')
        .map(|(_, query)| query)
        .ok_or_else(|| "authentication runtime did not produce a launch token".to_owned())?;
    let tls_enabled = config.tls.is_some();
    let admission = AdmissionController::from_runtime(&config, authentication);
    let (dispatcher, backend) = dsh_app_web::backend::compose_dispatcher_for_host(
        &config.bind.ip().to_string(),
        config
            .trusted_hosts
            .iter()
            .any(|entry| dsh_client_connection::units::u139a::trust::is_remote_authority(entry)),
    )
    .await?;
    let events = RemoteEventBroker::new(None);
    backend.install_settings_event_broker(events.clone());
    let gateway = Arc::new(TypertGatewayRuntime::new(dispatcher, events));
    let state = WebHostState::with_admission(config, Some(gateway.clone()), Some(admission))
        .map_err(|error| error.to_string())?;
    let forwarded_events = activate_forwarded_remote_events(gateway).await?;

    let server_state = state.clone();
    let server = tokio::spawn(serve_until(server_state, async move {
        wait_for_shutdown().await;
    }));
    let address = match state.lifecycle().ready().await {
        Ok(address) => address,
        Err(_) => {
            let failure = pre_readiness_server_failure(server).await;
            forwarded_events.shutdown().await;
            return Err(failure);
        }
    };
    let advertised = options.public_url.unwrap_or_else(|| {
        let protocol = if tls_enabled { "https:" } else { "http:" };
        format!("{protocol}//{address}/")
    });
    println!("dsh web: {advertised}?{query}");
    println!("dsh web: press Ctrl+C to stop");
    let result = match server.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(format!("web host failed: {error}")),
        Err(error) => Err(format!("web host task failed to join: {error}")),
    };
    forwarded_events.shutdown().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pre_readiness_join_preserves_tls_material_error() {
        let mut config = WebHostConfig::ephemeral();
        config.tls = Some(WebTlsConfig {
            cert_file: "/definitely/missing/dsh-web-launcher-cert.pem".to_owned(),
            key_file: "/definitely/missing/dsh-web-launcher-key.pem".to_owned(),
        });
        let state = WebHostState::isolated(config).unwrap();
        let server = tokio::spawn(serve_until(state, async {}));
        let message = pre_readiness_server_failure(server).await;
        assert!(
            message.contains(
                "webserver: cannot read tls.certFile /definitely/missing/dsh-web-launcher-cert.pem: "
            ),
            "{message}"
        );
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    match parse_args() {
        Ok(None) => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Ok(Some(options)) => match run(options).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("dsh-web: error: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("dsh-web: error: {error}\n\n{HELP}");
            ExitCode::FAILURE
        }
    }
}
