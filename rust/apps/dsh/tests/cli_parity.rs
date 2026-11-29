//! Live CLI-parity checks against the built `dsh` binary.
//!
//! These exercise the oracle-visible launcher surface end to end: version and
//! help output, plugin version-exemption commands against a throwaway
//! `DSH_HOME`, and a real headless boot. They are `#[ignore]`d because the
//! sandbox cannot provide `NVIDIA_NIM_API_KEY` and because they need the
//! compiled binary; the parent agent runs them with the key bound.
//!
//! Run explicitly with:
//! `cargo test -p dsh --test cli_parity -- --ignored`

use std::io::Write as _;
use std::process::{Command, Stdio};

use serde_json::json;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, BufReader};

fn dsh_binary() -> std::path::PathBuf {
    // Cargo places the test binary in the same directory as the app binary.
    let mut path = std::env::current_exe().expect("test binary path");
    path.pop();
    if path.ends_with("deps") {
        path.pop();
    }
    path.push("dsh");
    path
}

fn run(binary: &std::path::Path, home: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(binary)
        .args(args)
        .env("DSH_HOME", home)
        .env_remove("DEEPSEEK_API_KEY")
        .env_remove("NVIDIA_NIM_API_KEY")
        .output()
        .expect("dsh invocation runs")
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn version_flag_prints_the_runtime_version() {
    let home = tempfile::tempdir().unwrap();
    let binary = dsh_binary();
    for flag in ["--version", "-V"] {
        let output = run(&binary, home.path(), &[flag]);
        assert!(output.status.success(), "{flag}: {output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.trim().chars().next().is_some_and(|c| c.is_ascii_digit()),
            "{flag} prints a version, got {stdout:?}"
        );
    }
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn bare_help_prints_launcher_examples() {
    let home = tempfile::tempdir().unwrap();
    let binary = dsh_binary();
    for args in [["-h"].as_slice(), ["--help"].as_slice()] {
        let output = run(&binary, home.path(), args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("Usage: dsh [--profile] <name>"), "{stdout}");
        assert!(stdout.contains("dsh plugin --profile tui add <package>"), "{stdout}");
        assert!(stdout.contains("--dump-config-schema"), "{stdout}");
    }
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn bare_invocation_requires_a_profile() {
    let home = tempfile::tempdir().unwrap();
    let output = run(&dsh_binary(), home.path(), &[]);
    assert!(!output.status.success());
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn repeated_profile_is_a_usage_error() {
    let home = tempfile::tempdir().unwrap();
    let output = run(&dsh_binary(), home.path(), &["web", "--profile", "web"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("select a profile only once"), "{stderr}");
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn plugin_help_and_usage_errors_match_the_oracle() {
    let home = tempfile::tempdir().unwrap();
    let binary = dsh_binary();
    let output = run(&binary, home.path(), &["plugin", "--help"]);
    assert!(output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("pnpm"),
        "plugin help documents the pnpm forwarding"
    );
    // No forwarded pnpm arguments is a usage failure.
    let output = run(&binary, home.path(), &["plugin", "--profile", "scratch"]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("plugin needs pnpm arguments to forward"),
        "{output:?}"
    );
    // Desktop's profile is reserved.
    let output = run(&binary, home.path(), &["plugin", "--profile", "desktop", "add", "x"]);
    assert!(!output.status.success());
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn version_exemptions_round_trip() {
    let home = tempfile::tempdir().unwrap();
    let binary = dsh_binary();
    // version-exemptions initializes the profile and prints an empty object.
    let output = run(&binary, home.path(), &["plugin", "--profile", "scratch", "version-exemptions"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "{}");
    assert!(home.path().join("profiles/scratch/package.json").exists());
    let runtime = String::from_utf8_lossy(
        &run(&binary, home.path(), &["--version"]).stdout,
    )
    .trim()
    .to_owned();
    // allow-version without --accept-risk is refused.
    let output = run(
        &binary,
        home.path(),
        &[
            "plugin",
            "--profile",
            "scratch",
            "allow-version",
            "pkg@1.0.0",
            "--dsh-version",
            &runtime,
        ],
    );
    assert!(!output.status.success(), "allow without --accept-risk must fail: {output:?}");
    // approve, list, revoke, list.
    let output = run(
        &binary,
        home.path(),
        &[
            "plugin", "--profile", "scratch", "allow-version", "pkg@1.0.0",
            "--dsh-version", &runtime, "--accept-risk",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(&format!("allowed pkg@1.0.0 for DSH {runtime}")),
        "{output:?}"
    );
    let output = run(&binary, home.path(), &["plugin", "--profile", "scratch", "version-exemptions"]);
    let listed = String::from_utf8_lossy(&output.stdout);
    assert!(listed.contains("pkg@1.0.0"), "{listed}");
    assert!(listed.contains(&runtime), "{listed}");
    let output = run(
        &binary,
        home.path(),
        &[
            "plugin", "--profile", "scratch", "revoke-version", "pkg@1.0.0",
            "--dsh-version", &runtime,
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(&binary, home.path(), &["plugin", "--profile", "scratch", "version-exemptions"]);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "{}");
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn dump_config_prints_the_shipped_tree_without_booting() {
    let home = tempfile::tempdir().unwrap();
    let output = run(&dsh_binary(), home.path(), &["headless", "--dump-config"]);
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("cordis"), "{stdout}");
    // App arguments are rejected on dumps.
    let output = run(&dsh_binary(), home.path(), &["headless", "--dump-config", "run", "tests"]);
    assert!(!output.status.success());
    // --dump-default-config takes no overlay.
    let output = run(
        &dsh_binary(),
        home.path(),
        &["headless", "--dump-default-config", "--patch", "x.yml"],
    );
    assert!(!output.status.success());
}

#[test]
#[ignore = "needs the compiled dsh binary and NVIDIA_NIM_API_KEY; run explicitly with the key bound"]
fn headless_answer_one_task_and_exit() {
    let home = tempfile::tempdir().unwrap();
    let binary = dsh_binary();
    let mut command = Command::new(&binary);
    command
        .args(["headless", "--json", "reply with the single word: ready"])
        .env("DSH_HOME", home.path())
        .stdin(Stdio::null());
    if let Ok(key) = std::env::var("NVIDIA_NIM_API_KEY") {
        command.env("NVIDIA_NIM_API_KEY", key);
    } else {
        eprintln!("NVIDIA_NIM_API_KEY unavailable; skipping live assertion");
        return;
    }
    let output = command.output().expect("headless invocation runs");
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("ready"), "{stdout}");
}

/// stdin task reading: `echo task | dsh headless -` is oracle surface even
/// without a model key when the keyless boot reaches the model boundary.
#[test]
#[ignore = "needs the compiled dsh binary and NVIDIA_NIM_API_KEY; run explicitly with the key bound"]
fn headless_reads_task_from_stdin_dash() {
    let home = tempfile::tempdir().unwrap();
    let binary = dsh_binary();
    let mut command = Command::new(&binary);
    command
        .args(["headless", "-"])
        .env("DSH_HOME", home.path())
        .stdin(Stdio::piped());
    if let Ok(key) = std::env::var("NVIDIA_NIM_API_KEY") {
        command.env("NVIDIA_NIM_API_KEY", key);
    } else {
        return;
    }
    let mut child = command.spawn().expect("spawn dsh");
    child
        .stdin
        .as_mut()
        .expect("stdin pipe")
        .write_all(b"reply with the single word: ready")
        .expect("write task");
    let output = child.wait_with_output().expect("headless exits");
    assert!(output.status.success(), "{output:?}");
}

/// Bounded stderr capture for the live web boot. The test keeps only the tail
/// needed for failure evidence; the noisy legacy boot cannot grow test memory
/// without bound while the server remains up.
fn spawn_bounded_stderr(
    mut stderr: tokio::process::ChildStderr,
) -> tokio::task::JoinHandle<String> {
    const TAIL_BYTES: usize = 32 * 1024;
    tokio::spawn(async move {
        let mut captured = Vec::with_capacity(TAIL_BYTES);
        let mut chunk = [0u8; 2048];
        loop {
            match stderr.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    captured.extend_from_slice(&chunk[..count]);
                    if captured.len() > TAIL_BYTES {
                        let excess = captured.len() - TAIL_BYTES;
                        captured.drain(..excess);
                    }
                }
            }
        }
        String::from_utf8_lossy(&captured).into_owned()
    })
}

/// Production registry-plugin proof: install billion-context through the real
/// plugin command, boot the real web profile, discover the child proxy through
/// the authenticated host route, then complete one live OpenAI-compatible
/// model call through the plugin's `/bili/<absolute-url>` upstream lane.
///
/// The no-key Anthropic default lane is externally blocked by design: the
/// plugin forwards caller credentials rather than minting or storing them, so
/// `/v1/models` without `x-api-key` is upstream's 401. NVIDIA NIM gives the
/// parent a real OpenAI-compatible credential for the full invocation proof.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "needs the compiled dsh binary, network egress, npm registry access, and NVIDIA_NIM_API_KEY"]
async fn billion_context_registry_install_boots_and_completes_live_proxy_call() {
    let Ok(key) = std::env::var("NVIDIA_NIM_API_KEY") else {
        eprintln!("NVIDIA_NIM_API_KEY unavailable; run with the key bound for the live assertion");
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let binary = dsh_binary();

    let install = tokio::process::Command::new(&binary)
        .args([
            "plugin",
            "--profile",
            "web",
            "add",
            "billion-context@0.1.216",
        ])
        .env("DSH_HOME", home.path())
        .output()
        .await
        .expect("plugin installation runs");
    assert!(
        install.status.success(),
        "plugin install failed: {}",
        String::from_utf8_lossy(&install.stderr)
    );

    // BILI_ZONE_PORT isolates the lane-spawned child proxy from the default
    // 18787 zone and from other local DSH instances. A fresh home has no sticky
    // port-zone record, so the child starts at this base or its collision ladder.
    let zone_port = 20_000 + (std::process::id() % 20_000);
    let mut child = tokio::process::Command::new(&binary)
        .args(["web", "--no-open", "--port", "0"])
        .env("DSH_HOME", home.path())
        .env("NVIDIA_NIM_API_KEY", &key)
        .env("BILI_ZONE_PORT", zone_port.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("web boot spawns");
    let stdout = child.stdout.take().expect("stdout pipe");
    let stderr_task = spawn_bounded_stderr(child.stderr.take().expect("stderr pipe"));
    let mut lines = BufReader::new(stdout).lines();
    let launch_url = tokio::time::timeout(std::time::Duration::from_secs(60), async {
        loop {
            let line = lines
                .next_line()
                .await
                .expect("stdout readable")
                .expect("web boot exits before printing its launch URL");
            if let Some(url) = line.strip_prefix("dsh web: ") {
                if url.contains("/?token=") {
                    break url.trim().to_owned();
                }
            }
        }
    })
    .await
    .expect("timed out waiting for the web launch URL");

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("reqwest client");
    let auth = client
        .get(&launch_url)
        .send()
        .await
        .expect("launch token request");
    assert!(
        auth.status().is_redirection(),
        "launch token did not authenticate: {}",
        auth.status()
    );
    let cookie = auth
        .headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .find_map(|value| {
            let text = value.to_str().ok()?;
            let pair = text.split(';').next()?.trim();
            pair.starts_with("dsh-auth-").then(|| pair.to_owned())
        })
        .expect("launch token response sets the browser-owner cookie");
    let launch = reqwest::Url::parse(&launch_url).expect("launch URL parses");
    let host = launch.host_str().expect("launch host").to_owned();
    let port = launch.port_or_known_default().expect("launch port");
    let host_origin = format!("{}://{host}:{port}", launch.scheme());

    let mut child_origin = None;
    for _ in 0..120 {
        if let Ok(response) = client
            .get(format!("{host_origin}/bili/origin"))
            .header(reqwest::header::COOKIE, &cookie)
            .send()
            .await
            && response.status().is_success()
            && let Ok(value) = response.json::<serde_json::Value>().await
            && let Some(origin) = value.get("origin").and_then(|value| value.as_str())
        {
            child_origin = Some(origin.to_owned());
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    let child_origin = child_origin.expect("billion-context child proxy origin becomes visible");

    let root = client
        .get(format!("{child_origin}/"))
        .send()
        .await
        .expect("child root request");
    assert!(
        root.status().is_success(),
        "child root failed: {}",
        root.status()
    );
    let root_json: serde_json::Value = root.json().await.expect("child root json");
    assert_eq!(root_json.get("ok"), Some(&json!(true)));

    let completion = client
        .post(format!(
            "{child_origin}/bili/https://integrate.api.nvidia.com/v1/chat/completions"
        ))
        .bearer_auth(&key)
        .json(&json!({
            "model": "nvidia/nemotron-3.5-bolt-e4b",
            "messages": [{"role": "user", "content": "reply with the single word: ready"}],
            "max_tokens": 8,
            "stream": false
        }))
        .send()
        .await
        .expect("proxied NIM completion request");
    let completion_status = completion.status();
    let completion_body: serde_json::Value =
        completion.json().await.expect("proxied completion json");
    assert!(
        completion_status.is_success(),
        "proxied completion failed ({completion_status}): {completion_body}"
    );
    let text = completion_body["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    assert!(
        text.contains("ready"),
        "proxied completion content missing ready: {completion_body}"
    );

    // The plugin child is a lane daemon rather than a direct child of dsh. Ask
    // its oracle shutdown endpoint to drain before killing the host, then bound
    // failure evidence to the captured boot stderr tail.
    let _ = client
        .post(format!("{child_origin}/__bili/shutdown"))
        .body("{}")
        .send()
        .await;
    let _ = child.kill().await;
    let _ = child.wait().await;
    let boot_tail = stderr_task.await.unwrap_or_default();
    assert!(
        !boot_tail.contains("plugin `bili-native`") || !boot_tail.contains("failed during apply"),
        "bili-native apply failure in boot tail:\n{boot_tail}"
    );
}
