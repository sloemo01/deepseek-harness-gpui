//! Ending a worker that hangs, with what it started. `/bin/sh` stands in for Node.
#![cfg(unix)]

use super::*;
use std::path::Path;

/// Starts a child in its group and one in a group of its own, both holding the
/// worker's output pipes, then never reads a request.
const HANGS: &str = r#"sleep 600 & a=$!; set -m; sleep 600 & b=$!; echo "$a $b" > "$1.tmp"; mv "$1.tmp" "$1"; wait"#;
/// Starts a child that lets go of the pipes, then answers the first request and
/// ends.
const ENDS: &str = r#"sleep 600 >/dev/null 2>&1 & echo "$!" > "$1.tmp"; mv "$1.tmp" "$1"; read line; echo '{"id":1,"ok":true,"result":null}'"#;

/// Ends on drop what a failed test left behind.
struct Leftovers(Vec<libc::pid_t>);

impl Drop for Leftovers {
    fn drop(&mut self) {
        for &pid in &self.0 {
            if alive(pid) {
                // SAFETY: a process this test started and has just seen.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        }
    }
}

fn alive(pid: libc::pid_t) -> bool {
    // SAFETY: signal 0 only asks whether the process is there.
    unsafe { libc::kill(pid, 0) == 0 }
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn stand_in(script: &str, pids: &Path) -> (NodeJsBridge, Vec<libc::pid_t>) {
    let mut bridge = NodeJsBridge::new(NodeJsBridgeConfig {
        node_bin: PathBuf::from("/bin/sh"),
        node_args: ["-c", script, "sh", pids.to_str().unwrap()].map(String::from).to_vec(),
        ..NodeJsBridgeConfig::default()
    });
    // An owner of its own: ending it leaves the other tests alone.
    let processes: Arc<crate::js_bridge::plugin_processes::PluginProcesses> = Arc::default();
    processes.own_groups.store(true, Ordering::SeqCst);
    bridge.processes = processes;
    bridge.start_ahead().await;
    until("the stand-in did not start", || pids.is_file()).await;
    let started = fs::read_to_string(pids)
        .unwrap()
        .split_whitespace()
        .map(|pid| pid.parse().unwrap())
        .collect();
    (bridge, started)
}

#[tokio::test]
async fn a_hung_worker_and_what_it_started_end_at_the_quit_deadline() {
    let directory = probe_dir("hung-worker");
    let (bridge, started) = stand_in(HANGS, &directory.join("pids")).await;
    let mut leftovers = Leftovers(started.clone());
    // SAFETY: getpgid(2) takes no memory.
    assert_eq!(unsafe { libc::getpgid(started[1]) }, started[1], "the second child has its own group");
    let mut unrelated = std::process::Command::new("/bin/sleep").arg("600").spawn().unwrap();
    leftovers.0.push(unrelated.id() as libc::pid_t);

    assert!(tokio::time::timeout(Duration::from_millis(200), bridge.shutdown()).await.is_err());
    assert!(started.iter().all(|&pid| alive(pid)));
    bridge.processes.end();

    let mut worker = bridge.worker.lock().await.take().expect("the worker was not collected yet");
    time::timeout(Duration::from_secs(30), worker.child.wait()).await.expect("the worker ends").unwrap();
    until("a program the worker started is still running", || {
        started.iter().all(|&pid| !alive(pid))
    })
    .await;
    assert!(unrelated.try_wait().unwrap().is_none());
    bridge.start_ahead().await;
    assert!(bridge.worker.lock().await.is_none(), "no worker starts after the end");

    unrelated.kill().unwrap();
    unrelated.wait().unwrap();
    leftovers.0.clear();
    fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
async fn a_worker_that_ends_by_itself_leaves_its_programs_alone() {
    let directory = probe_dir("ending-worker");
    let (bridge, started) = stand_in(ENDS, &directory.join("pids")).await;
    let _leftovers = Leftovers(started.clone());

    time::timeout(Duration::from_secs(30), bridge.shutdown()).await.expect("shutdown ends").unwrap();
    bridge.processes.end();

    assert!(started.iter().all(|&pid| alive(pid)));
    fs::remove_dir_all(directory).unwrap();
}
