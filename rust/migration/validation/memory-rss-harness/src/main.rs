use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use dsh_memory_rss_harness::{
    DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB, DEFAULT_TOTAL_RSS_BUDGET_MIB, GateConfig, run_gate,
};

fn usage() -> &'static str {
    "usage: memory-rss-harness [--json] [--measure-only] [--allow-debug] \\\n  [--shell PATH] [--host PATH] [--instance DIR] [--startup-secs N] \\\n  [--warmup-secs N] [--measure-secs N] [--budget-mib N] [--growth-budget-mib N]"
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

fn rust_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("memory harness is below rust/migration/validation")
        .to_path_buf()
}

fn target_candidate(binary: &str, profile: &str) -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Some(target) = env::var_os("CARGO_TARGET_DIR") {
        roots.push(PathBuf::from(target));
    }
    roots.push(rust_root().join("target"));
    roots.into_iter().find_map(|root| {
        let path = root.join(profile).join(binary);
        path.is_file().then_some(path)
    })
}

fn discover(binary: &str, env_name: &str, explicit: Option<String>) -> PathBuf {
    explicit
        .map(PathBuf::from)
        .or_else(|| env::var_os(env_name).map(PathBuf::from))
        .or_else(|| target_candidate(binary, "release"))
        .or_else(|| target_candidate(binary, "debug"))
        .unwrap_or_else(|| rust_root().join("target/release").join(binary))
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help") {
        println!("{}", usage());
        return ExitCode::SUCCESS;
    }
    let instance = value(&args, "--instance")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("dsh-memory-rss-{}", std::process::id())));
    let config = GateConfig {
        shell_binary: discover("dsh-gpui", "DSH_GPUI_BIN", value(&args, "--shell")),
        host_binary: discover("dsh", "DSH_BIN", value(&args, "--host")),
        instance_dir: instance,
        startup_timeout: seconds(&args, "--startup-secs", 20),
        warmup: seconds(&args, "--warmup-secs", 3),
        measurement: seconds(&args, "--measure-secs", 10),
        total_budget_mib: number(&args, "--budget-mib", DEFAULT_TOTAL_RSS_BUDGET_MIB),
        growth_budget_mib: number(
            &args,
            "--growth-budget-mib",
            DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB,
        ),
        allow_debug: args.iter().any(|arg| arg == "--allow-debug"),
    };
    let report = run_gate(&config);
    if args.iter().any(|arg| arg == "--json") {
        print!("{}", report.to_json());
    } else {
        print!("{}", report.to_text());
    }
    if report.passed || args.iter().any(|arg| arg == "--measure-only") {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
