//! Whole-app RSS measurement gate for the native GPUI desktop product.
//!
//! The harness launches the real `dsh-gpui` shell with its real `dsh` Host in
//! an isolated profile, samples the externally visible process-tree RSS with
//! `ps`, waits for backend readiness, measures quiescent growth, and checks
//! that the owned tree exits. It intentionally uses process boundaries rather
//! than in-process heap estimates: the 150 MiB product budget is whole-app RSS.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const DEFAULT_TOTAL_RSS_BUDGET_MIB: f64 = 150.0;
pub const DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB: f64 = 16.0;

#[derive(Clone, Debug)]
pub struct GateConfig {
    pub shell_binary: PathBuf,
    pub host_binary: PathBuf,
    pub instance_dir: PathBuf,
    pub startup_timeout: Duration,
    pub warmup: Duration,
    pub measurement: Duration,
    pub total_budget_mib: f64,
    pub growth_budget_mib: f64,
    pub allow_debug: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessRow {
    pub pid: u32,
    pub ppid: u32,
    pub rss_kib: u64,
}

/// Parse `ps -axo pid=,ppid=,rss=` output.
pub fn parse_ps_table(text: &str) -> Vec<ProcessRow> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?.parse().ok()?;
            let ppid = fields.next()?.parse().ok()?;
            let rss_kib = fields.next()?.parse().ok()?;
            Some(ProcessRow { pid, ppid, rss_kib })
        })
        .collect()
}

/// Select one root process and every descendant visible in one process table.
pub fn process_tree(rows: &[ProcessRow], root: u32) -> Vec<ProcessRow> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let by_pid: HashMap<u32, &ProcessRow> = rows.iter().map(|row| (row.pid, row)).collect();
    for row in rows {
        children.entry(row.ppid).or_default().push(row.pid);
    }
    let mut selected = Vec::new();
    let mut seen = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(pid) = stack.pop() {
        if !seen.insert(pid) {
            continue;
        }
        if let Some(row) = by_pid.get(&pid) {
            selected.push((*row).clone());
        }
        if let Some(child_pids) = children.get(&pid) {
            stack.extend(child_pids.iter().copied());
        }
    }
    selected.sort_by_key(|row| row.pid);
    selected
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessSample {
    pub elapsed_ms: u128,
    pub shell_rss_kib: u64,
    pub descendant_rss_kib: u64,
    pub total_rss_kib: u64,
    pub process_count: usize,
    pub pids: Vec<u32>,
}

pub fn sample_process_tree(root: u32, elapsed_ms: u128) -> io::Result<ProcessSample> {
    let output = Command::new("ps")
        .arg("-axo")
        .arg("pid=,ppid=,rss=")
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "ps exited with {}",
            output.status
        )));
    }
    let rows = parse_ps_table(&String::from_utf8_lossy(&output.stdout));
    let tree = process_tree(&rows, root);
    let shell_rss_kib = tree
        .iter()
        .find(|row| row.pid == root)
        .map_or(0, |row| row.rss_kib);
    let descendant_rss_kib = tree
        .iter()
        .filter(|row| row.pid != root)
        .map(|row| row.rss_kib)
        .sum();
    Ok(ProcessSample {
        elapsed_ms,
        shell_rss_kib,
        descendant_rss_kib,
        total_rss_kib: shell_rss_kib + descendant_rss_kib,
        process_count: tree.len(),
        pids: tree.into_iter().map(|row| row.pid).collect(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateCheck {
    pub name: &'static str,
    pub passed: bool,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateReport {
    pub shell_binary: PathBuf,
    pub host_binary: PathBuf,
    pub instance_dir: PathBuf,
    pub log_path: PathBuf,
    pub build_profile: String,
    pub backend_ready: bool,
    pub backend_error: Option<String>,
    pub samples: Vec<ProcessSample>,
    pub cleanup_remaining_pids: Vec<u32>,
    pub checks: Vec<GateCheck>,
    pub passed: bool,
}

fn mib(kib: u64) -> f64 {
    kib as f64 / 1024.0
}

fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('\"');
    out
}

fn json_path(path: &Path) -> String {
    json_string(&path.display().to_string())
}

impl GateReport {
    pub fn to_json(&self) -> String {
        let samples = self
            .samples
            .iter()
            .map(|sample| {
                format!(
                    "{{\"elapsedMs\":{},\"shellRssKib\":{},\"descendantRssKib\":{},\"totalRssKib\":{},\"processCount\":{},\"pids\":[{}]}}",
                    sample.elapsed_ms,
                    sample.shell_rss_kib,
                    sample.descendant_rss_kib,
                    sample.total_rss_kib,
                    sample.process_count,
                    sample
                        .pids
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let checks = self
            .checks
            .iter()
            .map(|check| {
                format!(
                    "{{\"name\":{},\"passed\":{},\"detail\":{}}}",
                    json_string(check.name),
                    check.passed,
                    json_string(&check.detail)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let backend_error = self
            .backend_error
            .as_deref()
            .map(json_string)
            .unwrap_or_else(|| "null".into());
        format!(
            "{{\"passed\":{},\"shellBinary\":{},\"hostBinary\":{},\"instanceDir\":{},\"logPath\":{},\"buildProfile\":{},\"backendReady\":{},\"backendError\":{},\"cleanupRemainingPids\":[{}],\"samples\":[{}],\"checks\":[{}]}}\n",
            self.passed,
            json_path(&self.shell_binary),
            json_path(&self.host_binary),
            json_path(&self.instance_dir),
            json_path(&self.log_path),
            json_string(&self.build_profile),
            self.backend_ready,
            backend_error,
            self.cleanup_remaining_pids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(","),
            samples,
            checks
        )
    }

    pub fn to_text(&self) -> String {
        let mut out = format!(
            "memory-rss-gate: {}\nprofile: {}\nlog: {}\n",
            if self.passed { "pass" } else { "fail" },
            self.build_profile,
            self.log_path.display()
        );
        for sample in &self.samples {
            out.push_str(&format!(
                "memsample elapsed_ms={} shell_mib={:.1} descendants_mib={:.1} total_mib={:.1} processes={}\n",
                sample.elapsed_ms,
                mib(sample.shell_rss_kib),
                mib(sample.descendant_rss_kib),
                mib(sample.total_rss_kib),
                sample.process_count
            ));
        }
        for check in &self.checks {
            out.push_str(&format!(
                "{}: {} — {}\n",
                check.name,
                if check.passed { "pass" } else { "fail" },
                check.detail
            ));
        }
        out
    }
}

fn build_profile(path: &Path) -> &'static str {
    if path.components().any(|part| part.as_os_str() == "release") {
        "release"
    } else if path.components().any(|part| part.as_os_str() == "debug") {
        "debug"
    } else {
        "unknown"
    }
}

fn extract_backend_error(log: &str) -> Option<String> {
    log.lines()
        .find(|line| line.contains("backend Error"))
        .map(|line| line.chars().take(2048).collect())
}

fn terminate(child: &mut Child) {
    #[cfg(unix)]
    {
        let _ = Command::new("kill").arg(child.id().to_string()).status();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            sleep(Duration::from_millis(100));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Run the whole-app gate. The flow is the real desktop base/light-use boot:
/// single-instance shell launch, supervised Host startup, profile/workspace
/// initialization, idle settling, then process-tree teardown.
pub fn run_gate(config: &GateConfig) -> GateReport {
    let log_path = config.instance_dir.join("memory-rss-shell.log");
    let mut checks = Vec::new();
    let mut samples = Vec::new();
    let mut backend_ready = false;
    let mut backend_error = None;
    let mut cleanup_remaining_pids = Vec::new();
    let mut quiescent_first_kib = None;
    let profile = build_profile(&config.shell_binary);

    let shell_exists = config.shell_binary.is_file();
    let host_exists = config.host_binary.is_file();
    checks.push(GateCheck {
        name: "binaries",
        passed: shell_exists && host_exists,
        detail: format!(
            "shell={} host={}",
            config.shell_binary.display(),
            config.host_binary.display()
        ),
    });
    checks.push(GateCheck {
        name: "release_build",
        passed: config.allow_debug || profile == "release",
        detail: if config.allow_debug {
            format!("{profile} binary accepted by --allow-debug")
        } else {
            format!("{profile} binary; the product memory budget applies to release builds")
        },
    });

    if shell_exists && host_exists && fs::create_dir_all(&config.instance_dir).is_ok() {
        if let Ok(log) = fs::File::create(&log_path) {
            let spawn = Command::new(&config.shell_binary)
                .env("DSH_DESKTOP_INSTANCE_DIR", &config.instance_dir)
                .env("DSH_DESKTOP_HOST", &config.host_binary)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(log)
                .spawn();
            match spawn {
                Ok(mut child) => {
                    let started = Instant::now();
                    let startup_deadline = started + config.startup_timeout;
                    while Instant::now() < startup_deadline && !backend_ready {
                        if let Ok(sample) =
                            sample_process_tree(child.id(), started.elapsed().as_millis())
                        {
                            samples.push(sample);
                        }
                        if let Ok(log_text) = fs::read_to_string(&log_path) {
                            backend_ready = log_text.contains("backend Ready");
                            backend_error =
                                backend_error.or_else(|| extract_backend_error(&log_text));
                        }
                        if backend_ready || matches!(child.try_wait(), Ok(Some(_))) {
                            break;
                        }
                        sleep(Duration::from_millis(250));
                    }
                    checks.push(GateCheck {
                        name: "backend_ready",
                        passed: backend_ready,
                        detail: backend_error.clone().unwrap_or_else(|| {
                            if backend_ready {
                                "desktop Host reported Ready".into()
                            } else {
                                format!(
                                    "desktop Host did not report Ready within {} s",
                                    config.startup_timeout.as_secs()
                                )
                            }
                        }),
                    });

                    sleep(config.warmup);
                    let measurement_started = Instant::now();
                    while measurement_started.elapsed() < config.measurement {
                        if let Ok(sample) =
                            sample_process_tree(child.id(), started.elapsed().as_millis())
                        {
                            if quiescent_first_kib.is_none() {
                                quiescent_first_kib = Some(sample.total_rss_kib);
                            }
                            samples.push(sample);
                        }
                        sleep(Duration::from_secs(1));
                    }
                    if let Ok(sample) =
                        sample_process_tree(child.id(), started.elapsed().as_millis())
                    {
                        if quiescent_first_kib.is_none() {
                            quiescent_first_kib = Some(sample.total_rss_kib);
                        }
                        samples.push(sample);
                    }
                    let watched_pids = samples
                        .last()
                        .map(|sample| sample.pids.clone())
                        .unwrap_or_default();
                    terminate(&mut child);

                    let cleanup_deadline = Instant::now() + Duration::from_secs(5);
                    loop {
                        let output = Command::new("ps")
                            .arg("-axo")
                            .arg("pid=,ppid=,rss=")
                            .output();
                        let remaining = output.ok().map_or_else(Vec::new, |output| {
                            let rows = parse_ps_table(&String::from_utf8_lossy(&output.stdout));
                            let live: BTreeSet<u32> = rows.into_iter().map(|row| row.pid).collect();
                            watched_pids
                                .iter()
                                .copied()
                                .filter(|pid| live.contains(pid))
                                .collect()
                        });
                        cleanup_remaining_pids = remaining;
                        if cleanup_remaining_pids.is_empty() || Instant::now() >= cleanup_deadline {
                            break;
                        }
                        sleep(Duration::from_millis(200));
                    }
                }
                Err(error) => checks.push(GateCheck {
                    name: "launch",
                    passed: false,
                    detail: format!("failed to spawn shell: {error}"),
                }),
            }
        }
    }

    if !samples.is_empty() {
        let peak = samples
            .iter()
            .map(|sample| sample.total_rss_kib)
            .max()
            .unwrap_or(0);
        let first = quiescent_first_kib
            .unwrap_or_else(|| samples.first().map_or(0, |sample| sample.total_rss_kib));
        let last = samples.last().map_or(0, |sample| sample.total_rss_kib);
        let growth_mib = mib(last) - mib(first);
        checks.push(GateCheck {
            name: "whole_app_rss",
            passed: mib(peak) <= config.total_budget_mib,
            detail: format!(
                "peak total {:.1} MiB against {:.1} MiB budget",
                mib(peak),
                config.total_budget_mib
            ),
        });
        checks.push(GateCheck {
            name: "quiescent_growth",
            passed: growth_mib <= config.growth_budget_mib,
            detail: format!(
                "growth {growth_mib:.1} MiB across {} measurement samples against {:.1} MiB budget",
                samples.len(),
                config.growth_budget_mib
            ),
        });
    } else {
        checks.push(GateCheck {
            name: "whole_app_rss",
            passed: false,
            detail: "no process-tree RSS samples were collected".into(),
        });
    }
    checks.push(GateCheck {
        name: "process_tree_cleanup",
        passed: cleanup_remaining_pids.is_empty(),
        detail: if cleanup_remaining_pids.is_empty() {
            "no observed shell/Host process remained after teardown".into()
        } else {
            format!("remaining pids: {cleanup_remaining_pids:?}")
        },
    });

    let passed = checks.iter().all(|check| check.passed);
    GateReport {
        shell_binary: config.shell_binary.clone(),
        host_binary: config.host_binary.clone(),
        instance_dir: config.instance_dir.clone(),
        log_path,
        build_profile: profile.into(),
        backend_ready,
        backend_error,
        samples,
        cleanup_remaining_pids,
        checks,
        passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_table_and_tree_include_transitive_descendants() {
        let rows =
            parse_ps_table("  1   0 100\n  10  1 200\n  11 10 300\n  12 11 400\n  20  1 500\n");
        let tree = process_tree(&rows, 10);
        assert_eq!(
            tree.iter().map(|row| row.pid).collect::<Vec<_>>(),
            vec![10, 11, 12]
        );
        assert_eq!(tree.iter().map(|row| row.rss_kib).sum::<u64>(), 900);
    }

    #[test]
    fn json_escapes_report_text() {
        assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }
}
