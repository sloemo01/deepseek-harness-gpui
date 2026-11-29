//! Sustained memory-load gate for the production desktop Host.
//!
//! The harness boots the real `dsh desktop-host` through the production
//! shell-side supervisor, then combines two real workloads for ten minutes:
//! profile enablement edits that the production HMR service reconciles into
//! plugin disposal/activation, and bounded concurrent unary API traffic. It
//! samples process-tree RSS every second and macOS physical footprint on a
//! coarser cadence, because `footprint` itself is a non-trivial process.
//!
//! Memory decisions: unary responses are capped before parsing, traffic uses a
//! small fixed worker set with awaited responses as backpressure, samples are
//! fixed-size records appended once per second for a bounded ten-minute run,
//! and the harness owns no cache. Child processes are stopped through the
//! production supervisor before evidence is summarized.

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use dsh_host::Generation;
use dsh_host::supervisor::{HostLaunch, HostProcess};
use dsh_memory_rss_harness::{ProcessSample, parse_ps_table, sample_process_tree};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const DEFAULT_MEASURE_SECS: u64 = 600;
const DEFAULT_ACTIVATION_INTERVAL_SECS: u64 = 15;
const DEFAULT_UNARY_WORKERS: usize = 4;
const DEFAULT_GROWTH_BUDGET_MIB: f64 = 16.0;
const DEFAULT_SLOPE_BUDGET_MIB_PER_HOUR: f64 = 8.0;
const MAX_UNARY_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const TARGET_PLUGIN_ID: &str = "harness-dev-context";
const TARGET_PLUGIN_NAME: &str = "@deepseek-ai/dsh-harness-dev-context";

#[derive(Clone, Debug)]
struct LoadConfig {
    host_binary: PathBuf,
    runtime_dir: PathBuf,
    instance_dir: PathBuf,
    startup_timeout: Duration,
    warmup: Duration,
    measurement: Duration,
    activation_interval: Duration,
    unary_workers: usize,
    growth_budget_mib: f64,
    slope_budget_mib_per_hour: f64,
    measure_only: bool,
    payload_cache: Option<PathBuf>,
}

#[derive(Clone, Debug)]
struct MemorySample {
    elapsed_ms: u128,
    rss_kib: u64,
    host_rss_kib: u64,
    process_count: usize,
    footprint_bytes: Option<u64>,
}

#[derive(Debug)]
struct UnaryTotals {
    requests: AtomicU64,
    transport_errors: AtomicU64,
    application_errors: AtomicU64,
    bytes: AtomicU64,
}

impl UnaryTotals {
    fn snapshot(&self) -> (u64, u64, u64, u64) {
        (
            self.requests.load(Ordering::Relaxed),
            self.transport_errors.load(Ordering::Relaxed),
            self.application_errors.load(Ordering::Relaxed),
            self.bytes.load(Ordering::Relaxed),
        )
    }
}

fn usage() -> &'static str {
    "usage: memory-load-harness [--json] [--measure-only] \\\n  --host PATH --runtime-dir DIR [--payload-cache DIR] [--instance DIR] \\\n  [--startup-secs N] [--warmup-secs N] [--measure-secs N] \\\n  [--activation-interval-secs N] [--unary-workers N] [--growth-budget-mib N]\n  [--slope-budget-mib-per-hour N]"
}

fn value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

fn seconds(args: &[String], name: &str, default: u64) -> Duration {
    Duration::from_secs(
        value(args, name)
            .and_then(|value| value.parse().ok())
            .unwrap_or(default),
    )
}

fn number(args: &[String], name: &str, default: f64) -> f64 {
    value(args, name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn usize_arg(args: &[String], name: &str, default: usize) -> usize {
    value(args, name)
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn rust_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("memory-load harness is below rust/migration/validation")
        .to_path_buf()
}

fn discover_host(explicit: Option<String>) -> PathBuf {
    explicit
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("DSH_BIN").map(PathBuf::from))
        .or_else(|| {
            std::env::var_os("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .map(|root| root.join("debug").join("dsh"))
                .filter(|path| path.is_file())
        })
        .unwrap_or_else(|| rust_root().join("target/debug/dsh"))
}

fn write_file_atomic(path: &Path, text: &str) -> Result<()> {
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, text).with_context(|| format!("write {}", temporary.display()))?;
    fs::rename(&temporary, path).with_context(|| format!("rename {}", path.display()))?;
    Ok(())
}

fn initialize_profile(instance: &Path, payload_cache: Option<&Path>) -> Result<(PathBuf, PathBuf)> {
    let home = instance.join("home");
    let profile = instance.join("profile");
    fs::create_dir_all(&home).with_context(|| format!("create {}", home.display()))?;
    fs::create_dir_all(&profile).with_context(|| format!("create {}", profile.display()))?;
    let manifest = json!({
        "name": "dsh-profile-memory-load",
        "private": true,
        "dependencies": {},
        "dsh": {"profile": {"bundles": ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"]}},
    });
    fs::write(
        profile.join("package.json"),
        format!("{}\n", serde_json::to_string_pretty(&manifest)?),
    )
    .context("write isolated desktop profile manifest")?;
    fs::write(profile.join("cordis.patch.yml"), "[]\n").context("write empty profile patch")?;
    fs::write(profile.join("pnpm-workspace.yaml"), "packages: []\n")
        .context("write isolated pnpm workspace")?;
    if let Some(cache) = payload_cache {
        let destination = home.join("legacy-plugin-payload");
        #[cfg(unix)]
        std::os::unix::fs::symlink(cache, &destination).with_context(|| {
            format!(
                "link payload cache {} to {}",
                cache.display(),
                destination.display()
            )
        })?;
    }
    Ok((home, profile))
}

fn patch_text(disabled: bool) -> String {
    format!("- id: {TARGET_PLUGIN_ID}\n  disabled: {disabled}\n")
}

fn parse_ps_command_table(text: &str) -> Vec<(u32, u32, String)> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?.parse().ok()?;
            let ppid = fields.next()?.parse().ok()?;
            let command = fields.next()?.to_owned();
            Some((pid, ppid, command))
        })
        .collect()
}

fn direct_host_child(host_binary: &Path) -> Result<Option<u32>> {
    let output = Command::new("ps")
        .arg("-axo")
        .arg("pid=,ppid=,comm=")
        .output()
        .context("spawn ps for Host discovery")?;
    ensure!(output.status.success(), "ps failed: {}", output.status);
    let expected = host_binary
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("dsh");
    let parent = std::process::id();
    Ok(
        parse_ps_command_table(&String::from_utf8_lossy(&output.stdout))
            .into_iter()
            .filter(|(_, ppid, command)| {
                *ppid == parent
                    && Path::new(command)
                        .file_name()
                        .and_then(|name| name.to_str())
                        == Some(expected)
            })
            .map(|(pid, _, _)| pid)
            .min(),
    )
}

fn footprint_bytes(pids: &[u32]) -> Option<u64> {
    if pids.is_empty() {
        return Some(0);
    }
    let output = Command::new("footprint")
        .args(pids.iter().map(u32::to_string))
        .arg("-f")
        .arg("bytes")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Summary Footprint:") {
            return rest
                .split_whitespace()
                .next()
                .and_then(|value| value.parse().ok());
        }
    }
    text.lines().find_map(|line| {
        if !line.contains("Footprint:") || line.starts_with("Summary") {
            return None;
        }
        line.split("Footprint:")
            .nth(1)?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    })
}

fn host_process_tree_sample(root: u32, elapsed_ms: u128) -> Result<(ProcessSample, MemorySample)> {
    let process = sample_process_tree(root, elapsed_ms).context("sample Host process tree")?;
    let memory = MemorySample {
        elapsed_ms,
        rss_kib: process.total_rss_kib,
        host_rss_kib: process.shell_rss_kib,
        process_count: process.process_count,
        footprint_bytes: None,
    };
    Ok((process, memory))
}

fn url_authority(url: &str) -> Result<String> {
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        anyhow!("memory-load harness expects a plain loopback http Host URL: {url}")
    })?;
    let authority = rest.split('/').next().unwrap_or_default();
    ensure!(
        !authority.is_empty(),
        "Host URL carries no authority: {url}"
    );
    Ok(authority.to_owned())
}

#[derive(Clone)]
struct UnaryClient {
    authority: Arc<String>,
    cookie: Arc<String>,
    counter: Arc<AtomicUsize>,
}

impl UnaryClient {
    async fn call(&self, endpoint: &str, args: Value) -> Result<(bool, usize, String)> {
        let rpc_id = format!(
            "memory-load-{}",
            self.counter.fetch_add(1, Ordering::Relaxed)
        );
        let body = json!({
            "type": "client-request",
            "rpcId": rpc_id,
            "method": endpoint,
            "payload": {"args": args},
        })
        .to_string();
        let request = format!(
            "POST /api/{endpoint} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nCookie: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.authority,
            self.cookie,
            body.len(),
            body
        );
        let io = async {
            let mut stream = TcpStream::connect(self.authority.as_str()).await?;
            stream.write_all(request.as_bytes()).await?;
            let mut bytes = Vec::with_capacity(8192);
            let mut chunk = [0u8; 8192];
            loop {
                let read = stream.read(&mut chunk).await?;
                if read == 0 {
                    break;
                }
                if bytes.len() + read > MAX_UNARY_RESPONSE_BYTES {
                    return Err(std::io::Error::other(format!(
                        "unary response exceeded {MAX_UNARY_RESPONSE_BYTES} bytes"
                    )));
                }
                bytes.extend_from_slice(&chunk[..read]);
            }
            Ok::<_, std::io::Error>(bytes)
        };
        let bytes = tokio::time::timeout(Duration::from_secs(10), io)
            .await
            .map_err(|_| anyhow!("unary {endpoint} timed out"))??;
        let header_end = bytes
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .ok_or_else(|| anyhow!("unary {endpoint} response has no header terminator"))?;
        let header = String::from_utf8_lossy(&bytes[..header_end]);
        let status = header
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|status| status.parse::<u16>().ok())
            .ok_or_else(|| anyhow!("unary {endpoint} response has no status"))?;
        ensure!(
            status == 200,
            "unary {endpoint} returned HTTP {status}: {}",
            String::from_utf8_lossy(&bytes[..header_end.min(1024)])
        );
        let body = &bytes[header_end + 4..];
        let parsed: Value = serde_json::from_slice(body)
            .with_context(|| format!("unary {endpoint} returned non-JSON success body"))?;
        let ok = parsed
            .pointer("/result/ok")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let detail = if ok {
            String::new()
        } else {
            parsed
                .pointer("/result/error/message")
                .and_then(Value::as_str)
                .unwrap_or("application error")
                .chars()
                .take(240)
                .collect()
        };
        Ok((ok, bytes.len(), detail))
    }
}

async fn unary_worker(
    client: UnaryClient,
    endpoints: Arc<Vec<(&'static str, Value)>>,
    stop: Arc<AtomicBool>,
    totals: Arc<UnaryTotals>,
    worker: usize,
) {
    let mut index = worker;
    while !stop.load(Ordering::Relaxed) {
        let (endpoint, args) = &endpoints[index % endpoints.len()];
        index = index.wrapping_add(1);
        totals.requests.fetch_add(1, Ordering::Relaxed);
        match client.call(endpoint, args.clone()).await {
            Ok((true, bytes, _)) => {
                totals.bytes.fetch_add(bytes as u64, Ordering::Relaxed);
            }
            Ok((false, bytes, detail)) => {
                totals.bytes.fetch_add(bytes as u64, Ordering::Relaxed);
                totals.application_errors.fetch_add(1, Ordering::Relaxed);
                if !detail.is_empty() {
                    eprintln!("memory-load unary application error at {endpoint}: {detail}");
                }
            }
            Err(error) => {
                totals.transport_errors.fetch_add(1, Ordering::Relaxed);
                eprintln!("memory-load unary transport error at {endpoint}: {error}");
            }
        }
    }
}

async fn activation_loop(
    patch_path: PathBuf,
    interval: Duration,
    stop: Arc<AtomicBool>,
    writes: Arc<AtomicU64>,
    enable_activations: Arc<AtomicU64>,
) {
    let mut disabled = true;
    while !stop.load(Ordering::Relaxed) {
        if let Err(error) = write_file_atomic(&patch_path, &patch_text(disabled)) {
            eprintln!("memory-load activation patch write failed: {error}");
        } else {
            writes.fetch_add(1, Ordering::Relaxed);
            if !disabled {
                enable_activations.fetch_add(1, Ordering::Relaxed);
            }
        }
        disabled = !disabled;
        let mut waited = Duration::ZERO;
        while waited < interval && !stop.load(Ordering::Relaxed) {
            let step = (interval - waited).min(Duration::from_millis(250));
            tokio::time::sleep(step).await;
            waited += step;
        }
    }
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).expect("string serialization")
}

fn mib_from_kib(kib: u64) -> f64 {
    kib as f64 / 1024.0
}

fn mib_from_bytes(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn linear_slope_per_hour(
    samples: &[MemorySample],
    value: impl Fn(&MemorySample) -> Option<f64>,
) -> Option<f64> {
    let rows: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|sample| {
            value(sample).map(|value| (sample.elapsed_ms as f64 / 3_600_000.0, value))
        })
        .collect();
    if rows.len() < 2 {
        return None;
    }
    let mean_x = rows.iter().map(|row| row.0).sum::<f64>() / rows.len() as f64;
    let mean_y = rows.iter().map(|row| row.1).sum::<f64>() / rows.len() as f64;
    let denominator = rows
        .iter()
        .map(|row| (row.0 - mean_x) * (row.0 - mean_x))
        .sum::<f64>();
    if denominator == 0.0 {
        return Some(0.0);
    }
    let numerator = rows
        .iter()
        .map(|row| (row.0 - mean_x) * (row.1 - mean_y))
        .sum::<f64>();
    Some(numerator / denominator)
}

fn report_json(
    config: &LoadConfig,
    samples: &[MemorySample],
    checks: &[(&'static str, bool, String)],
    unary: (u64, u64, u64, u64),
    patch_writes: u64,
    enable_activations: u64,
    endpoints: &[(&'static str, Value)],
    passed: bool,
    log_path: &Path,
    host_stderr_tail: &str,
) -> String {
    let sample_rows = samples
        .iter()
        .map(|sample| {
            format!(
                "{{\"elapsedMs\":{},\"totalRssKib\":{},\"hostRssKib\":{},\"processCount\":{},\"footprintBytes\":{}}}",
                sample.elapsed_ms,
                sample.rss_kib,
                sample.host_rss_kib,
                sample.process_count,
                sample
                    .footprint_bytes
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "null".into())
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let check_rows = checks
        .iter()
        .map(|(name, passed_check, detail)| {
            format!(
                "{{\"name\":{},\"passed\":{},\"detail\":{}}}",
                json_string(name),
                passed_check,
                json_string(detail)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let endpoint_rows = endpoints
        .iter()
        .map(|(endpoint, _)| json_string(endpoint))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"passed\":{},\"hostBinary\":{},\"runtimeDir\":{},\"instanceDir\":{},\"logPath\":{},\"measurementSecs\":{},\"measureOnly\":{},\"unary\":{{\"requests\":{},\"transportErrors\":{},\"applicationErrors\":{},\"responseBytes\":{},\"endpoints\":[{}]}},\"activation\":{{\"patchWrites\":{},\"enableActivations\":{},\"targetPluginId\":{},\"targetPluginName\":{}}},\"samples\":[{}],\"checks\":[{}],\"hostStderrTail\":{}}}\n",
        passed,
        json_string(&config.host_binary.display().to_string()),
        json_string(&config.runtime_dir.display().to_string()),
        json_string(&config.instance_dir.display().to_string()),
        json_string(&log_path.display().to_string()),
        config.measurement.as_secs(),
        config.measure_only,
        unary.0,
        unary.1,
        unary.2,
        unary.3,
        endpoint_rows,
        patch_writes,
        enable_activations,
        json_string(TARGET_PLUGIN_ID),
        json_string(TARGET_PLUGIN_NAME),
        sample_rows,
        check_rows,
        json_string(host_stderr_tail)
    )
}

async fn run(config: LoadConfig) -> Result<(String, bool)> {
    ensure!(
        config.host_binary.is_file(),
        "Host binary missing: {}",
        config.host_binary.display()
    );
    ensure!(
        config.runtime_dir.is_dir(),
        "runtime directory missing: {}",
        config.runtime_dir.display()
    );
    fs::create_dir_all(&config.instance_dir)
        .with_context(|| format!("create {}", config.instance_dir.display()))?;
    let log_path = config.instance_dir.join("memory-load-report.json");
    let (home, profile) =
        initialize_profile(&config.instance_dir, config.payload_cache.as_deref())?;
    let patch_path = profile.join("cordis.patch.yml");

    let launch = HostLaunch {
        program: config.host_binary.clone(),
        args: vec![
            OsString::from("desktop-host"),
            config.runtime_dir.clone().into_os_string(),
            profile.clone().into_os_string(),
        ],
        env: vec![
            (OsString::from("DSH_HOME"), home.clone().into_os_string()),
            (
                OsString::from("DSH_TELEMETRY_DISABLED"),
                OsString::from("1"),
            ),
        ],
        cwd: Some(profile.clone()),
    };
    let host = HostProcess::spawn(&launch, Generation::FIRST, None)
        .map_err(|error| anyhow!("spawn production desktop Host: {error}"))?;
    let ready = tokio::time::timeout(config.startup_timeout, host.ready())
        .await
      .map_err(|_| anyhow!("production desktop Host did not become ready in {:?}; run `{}` manually for boot diagnostics", config.startup_timeout, config.host_binary.display()))?
        .map_err(|error| anyhow!("production desktop Host failed during boot: {error}"))?;

    let mut root_pid = None;
    for _ in 0..50 {
        root_pid = direct_host_child(&config.host_binary)?;
        if root_pid.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let root_pid =
        root_pid.ok_or_else(|| anyhow!("could not identify the direct desktop-host child pid"))?;

    let client = UnaryClient {
        authority: Arc::new(url_authority(&ready.url)?),
        cookie: Arc::new(ready.authentication_cookie.clone()),
        counter: Arc::new(AtomicUsize::new(1)),
    };
    let candidates: Vec<(&'static str, Value)> = vec![
        ("settings/describe", json!({})),
        ("session/list", json!({"_request":{"limit":20}})),
        ("terminal/shells", json!({})),
        ("llm/listProviders", json!({})),
        ("pluginManager/listVersionExemptions", json!({})),
    ];
    let mut endpoints = Vec::new();
    let mut probe_details = Vec::new();
    for (endpoint, args) in candidates {
        match client.call(endpoint, args.clone()).await {
            Ok((true, _, _)) => endpoints.push((endpoint, args)),
            Ok((false, _, detail)) => probe_details.push(format!("{endpoint}: {detail}")),
            Err(error) => probe_details.push(format!("{endpoint}: {error}")),
        }
    }
    if !(endpoints
        .iter()
        .any(|(endpoint, _)| *endpoint == "settings/describe")
        && endpoints
            .iter()
            .any(|(endpoint, _)| *endpoint == "session/list"))
    {
        let _ = host.stop(false).await;
        bail!(
            "required unary probes failed: {}\nhost stderr (bounded):\n{}",
            probe_details.join("; "),
            host.stderr_snapshot()
        );
    }

    let stop = Arc::new(AtomicBool::new(false));
    let totals = Arc::new(UnaryTotals {
        requests: AtomicU64::new(0),
        transport_errors: AtomicU64::new(0),
        application_errors: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
    });
    let endpoints = Arc::new(endpoints);
    let mut workers = Vec::new();
    for worker in 0..config.unary_workers {
        workers.push(tokio::spawn(unary_worker(
            client.clone(),
            endpoints.clone(),
            stop.clone(),
            totals.clone(),
            worker,
        )));
    }
    let patch_writes = Arc::new(AtomicU64::new(0));
    let enable_activations = Arc::new(AtomicU64::new(0));
    let activation = tokio::spawn(activation_loop(
        patch_path.clone(),
        config.activation_interval,
        stop.clone(),
        patch_writes.clone(),
        enable_activations.clone(),
    ));

    let started = Instant::now();
    tokio::time::sleep(config.warmup).await;
    let measurement_started = Instant::now();
    let mut samples = Vec::with_capacity(config.measurement.as_secs() as usize + 8);
    let mut last_footprint = None;
    while measurement_started.elapsed() < config.measurement {
        match host_process_tree_sample(root_pid, started.elapsed().as_millis()) {
            Ok((process, mut sample)) => {
                let footprint_bucket = sample.elapsed_ms / 10_000;
                if last_footprint != Some(footprint_bucket) {
                    let footprint_pids = process.pids.clone();
                    sample.footprint_bytes =
                        tokio::task::spawn_blocking(move || footprint_bytes(&footprint_pids))
                            .await
                            .ok()
                            .flatten();
                    last_footprint = Some(footprint_bucket);
                }
                samples.push(sample);
            }
            Err(error) => eprintln!("memory-load sample failed: {error}"),
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    stop.store(true, Ordering::Relaxed);
    for worker in workers {
        let _ = worker.await;
    }
    let _ = activation.await;
    // Leave the target enabled and give HMR a bounded opportunity to settle the
    // final activation before shutdown; teardown coverage stays production-real.
    let _ = write_file_atomic(&patch_path, &patch_text(false));
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mut watched_pids = vec![root_pid];
    if let Ok((process, mut sample)) =
        host_process_tree_sample(root_pid, started.elapsed().as_millis())
    {
        sample.footprint_bytes = footprint_bytes(&process.pids);
        watched_pids = process.pids.clone();
        samples.push(sample);
    }

    let stop_result = host.stop(false).await;
    let mut cleanup_remaining: Vec<u32> = Vec::new();
    let cleanup_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < cleanup_deadline {
        let output = Command::new("ps")
            .arg("-axo")
            .arg("pid=,ppid=,rss=")
            .output();
        if let Ok(output) = output {
            let rows = parse_ps_table(&String::from_utf8_lossy(&output.stdout));
            let live: BTreeSet<u32> = rows.into_iter().map(|row| row.pid).collect();
            cleanup_remaining = watched_pids
                .iter()
                .copied()
                .filter(|pid| live.contains(pid))
                .collect();
        }
        if cleanup_remaining.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let unary_snapshot = totals.snapshot();
    let patch_write_count = patch_writes.load(Ordering::Relaxed);
    let enable_count = enable_activations.load(Ordering::Relaxed);
    let first = samples.first().map(|sample| sample.rss_kib).unwrap_or(0);
    let last = samples.last().map(|sample| sample.rss_kib).unwrap_or(0);
    let peak = samples
        .iter()
        .map(|sample| sample.rss_kib)
        .max()
        .unwrap_or(0);
    let rss_growth = mib_from_kib(last) - mib_from_kib(first);
    let rss_slope =
        linear_slope_per_hour(&samples, |sample| Some(mib_from_kib(sample.rss_kib))).unwrap_or(0.0);
    let footprint_rows: Vec<u64> = samples
        .iter()
        .filter_map(|sample| sample.footprint_bytes)
        .collect();
    let footprint_first = footprint_rows.first().copied().unwrap_or(0);
    let footprint_last = footprint_rows.last().copied().unwrap_or(0);
    let footprint_growth = mib_from_bytes(footprint_last) - mib_from_bytes(footprint_first);
    let footprint_slope = linear_slope_per_hour(&samples, |sample| {
        sample.footprint_bytes.map(mib_from_bytes)
    })
    .unwrap_or(0.0);
    let error_rate = if unary_snapshot.0 == 0 {
        1.0
    } else {
        (unary_snapshot.1 + unary_snapshot.2) as f64 / unary_snapshot.0 as f64
    };

    let mut checks: Vec<(&'static str, bool, String)> = vec![
        (
            "backend_ready",
            true,
            format!(
                "production desktop Host ready at {}; root pid {}",
                ready.url, root_pid
            ),
        ),
        (
            "unary_traffic",
            unary_snapshot.0 > 0 && error_rate <= 0.005,
            format!(
                "{} requests, {} transport errors, {} application errors, {:.1} MiB response bytes across {} workers/endpoints",
                unary_snapshot.0,
                unary_snapshot.1,
                unary_snapshot.2,
                unary_snapshot.3 as f64 / (1024.0 * 1024.0),
                config.unary_workers,
            ),
        ),
        (
            "activation_load",
            patch_write_count >= 2 && enable_count > 0,
            format!(
                "{} profile patch writes ({} enable activations) targeting {} every {} s",
                patch_write_count,
                enable_count,
                TARGET_PLUGIN_ID,
                config.activation_interval.as_secs()
            ),
        ),
        (
            "bounded_rss_growth",
            rss_growth <= config.growth_budget_mib && rss_slope <= config.slope_budget_mib_per_hour,
            format!(
                "RSS first {:.1} MiB last {:.1} MiB peak {:.1} MiB net {:+.1} MiB slope {:+.2} MiB/h over {} samples",
                mib_from_kib(first),
                mib_from_kib(last),
                mib_from_kib(peak),
                rss_growth,
                rss_slope,
                samples.len()
            ),
        ),
        (
            "bounded_footprint_growth",
            footprint_rows.len() >= 2
                && footprint_growth <= config.growth_budget_mib
                && footprint_slope <= config.slope_budget_mib_per_hour,
            format!(
                "physical footprint first {:.1} MiB last {:.1} MiB net {:+.1} MiB slope {:+.2} MiB/h over {} footprint samples",
                mib_from_bytes(footprint_first),
                mib_from_bytes(footprint_last),
                footprint_growth,
                footprint_slope,
                footprint_rows.len()
            ),
        ),
        (
            "process_tree_cleanup",
            stop_result.is_ok() && cleanup_remaining.is_empty(),
            match stop_result {
                Ok(()) if cleanup_remaining.is_empty() => {
                    "production supervisor stopped the Host tree".into()
                }
                Ok(()) => format!("remaining pids: {cleanup_remaining:?}"),
                Err(error) => format!("Host stop failed: {error}"),
            },
        ),
    ];
    if !probe_details.is_empty() {
        checks.push((
            "unary_probe_exclusions",
            true,
            probe_details.join("; ").chars().take(1024).collect(),
        ));
    }
    let passed = checks.iter().all(|(_, passed, _)| *passed);
    // Bounded tail of the Host stderr pipe: activation evidence for reviewers.
    // Production behavior never depends on these retained diagnostics bytes.
    let stderr = host.stderr_snapshot();
    let stderr_tail: String = stderr
        .chars()
        .rev()
        .take(6000)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let report = report_json(
        &config,
        &samples,
        &checks,
        unary_snapshot,
        patch_write_count,
        enable_count,
        endpoints.as_slice(),
        passed,
        &log_path,
        &stderr_tail,
    );
    fs::write(&log_path, &report).with_context(|| format!("write {}", log_path.display()))?;
    Ok((report, passed))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help") {
        println!("{}", usage());
        return Ok(());
    }
    let instance = value(&args, "--instance")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("dsh-memory-load-{}", std::process::id()))
        });
    let config = LoadConfig {
        host_binary: discover_host(value(&args, "--host")),
        runtime_dir: value(&args, "--runtime-dir")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("DSH_RUNTIME_DIR").map(PathBuf::from))
            .expect("memory-load-harness requires --runtime-dir or DSH_RUNTIME_DIR"),
        instance_dir: instance,
        startup_timeout: seconds(&args, "--startup-secs", 120),
        warmup: seconds(&args, "--warmup-secs", 5),
        measurement: seconds(&args, "--measure-secs", DEFAULT_MEASURE_SECS),
        activation_interval: seconds(
            &args,
            "--activation-interval-secs",
            DEFAULT_ACTIVATION_INTERVAL_SECS,
        ),
        unary_workers: usize_arg(&args, "--unary-workers", DEFAULT_UNARY_WORKERS),
        growth_budget_mib: number(&args, "--growth-budget-mib", DEFAULT_GROWTH_BUDGET_MIB),
        slope_budget_mib_per_hour: number(
            &args,
            "--slope-budget-mib-per-hour",
            DEFAULT_SLOPE_BUDGET_MIB_PER_HOUR,
        ),
        measure_only: args.iter().any(|arg| arg == "--measure-only"),
        payload_cache: value(&args, "--payload-cache").map(PathBuf::from),
    };
    let (report, passed) = run(config).await?;
    if args.iter().any(|arg| arg == "--json") {
        print!("{report}");
    } else {
        let parsed: Value = serde_json::from_str(&report)?;
        println!("memory-load-gate: {}", if passed { "pass" } else { "fail" });
        if let Some(checks) = parsed.get("checks").and_then(Value::as_array) {
            for check in checks {
                println!(
                    "{}: {} — {}",
                    check.get("name").and_then(Value::as_str).unwrap_or("check"),
                    if check.get("passed").and_then(Value::as_bool) == Some(true) {
                        "pass"
                    } else {
                        "fail"
                    },
                    check.get("detail").and_then(Value::as_str).unwrap_or("")
                );
            }
        }
    }
    if passed || args.iter().any(|arg| arg == "--measure-only") {
        Ok(())
    } else {
        bail!("memory-load gate failed")
    }
}
