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
            stdout
                .trim()
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit()),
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
        assert!(
            stdout.contains("dsh plugin --profile tui add <package>"),
            "{stdout}"
        );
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
        String::from_utf8_lossy(&output.stderr).contains("plugin needs pnpm arguments to forward"),
        "{output:?}"
    );
    // Desktop's profile is reserved.
    let output = run(
        &binary,
        home.path(),
        &["plugin", "--profile", "desktop", "add", "x"],
    );
    assert!(!output.status.success());
}

#[test]
#[ignore = "needs the compiled dsh binary; run explicitly"]
fn version_exemptions_round_trip() {
    let home = tempfile::tempdir().unwrap();
    let binary = dsh_binary();
    // version-exemptions initializes the profile and prints an empty object.
    let output = run(
        &binary,
        home.path(),
        &["plugin", "--profile", "scratch", "version-exemptions"],
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "{}");
    assert!(home.path().join("profiles/scratch/package.json").exists());
    let runtime = String::from_utf8_lossy(&run(&binary, home.path(), &["--version"]).stdout)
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
    assert!(
        !output.status.success(),
        "allow without --accept-risk must fail: {output:?}"
    );
    // approve, list, revoke, list.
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
            "--accept-risk",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout)
            .contains(&format!("allowed pkg@1.0.0 for DSH {runtime}")),
        "{output:?}"
    );
    let output = run(
        &binary,
        home.path(),
        &["plugin", "--profile", "scratch", "version-exemptions"],
    );
    let listed = String::from_utf8_lossy(&output.stdout);
    assert!(listed.contains("pkg@1.0.0"), "{listed}");
    assert!(listed.contains(&runtime), "{listed}");
    let output = run(
        &binary,
        home.path(),
        &[
            "plugin",
            "--profile",
            "scratch",
            "revoke-version",
            "pkg@1.0.0",
            "--dsh-version",
            &runtime,
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let output = run(
        &binary,
        home.path(),
        &["plugin", "--profile", "scratch", "version-exemptions"],
    );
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
    let output = run(
        &dsh_binary(),
        home.path(),
        &["headless", "--dump-config", "run", "tests"],
    );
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
