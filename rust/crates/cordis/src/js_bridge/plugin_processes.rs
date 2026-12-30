//! Who owns the plugin worker processes, so that a worker which has to be ended
//! by force takes along what it started.

use std::{
    io,
    ops::{Deref, DerefMut},
    process::ExitStatus,
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use dsh_prelude::tokio::{
    self,
    process::{Child, Command},
};

static SHARED: LazyLock<Arc<PluginProcesses>> = LazyLock::new(Arc::default);

/// The owner every bridge of this program uses.
pub(super) fn shared() -> Arc<PluginProcesses> {
    SHARED.clone()
}

/// For the program that runs the Host inside itself, before the Host starts:
/// each worker leads a process group of its own. A Host in a process of its own
/// keeps its worker in its group, which its supervisor signals.
pub fn own_plugin_process_groups() {
    SHARED.own_groups.store(true, Ordering::SeqCst);
}

/// End every plugin worker that is still there, with what it started, and start
/// no further one. For a program that is about to exit.
pub fn end_plugin_processes() {
    SHARED.end();
}

#[derive(Default)]
pub(super) struct PluginProcesses {
    pub(super) own_groups: AtomicBool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    closed: bool,
    /// Workers whose exit has not been collected, so their numbers are still
    /// theirs: the process, and whether it leads a group of its own.
    live: Vec<(u32, bool)>,
}

impl State {
    fn take(&mut self, pid: Option<u32>) -> Option<(u32, bool)> {
        let at = self.live.iter().position(|(live, _)| Some(*live) == pid)?;
        Some(self.live.swap_remove(at))
    }
}

impl PluginProcesses {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn spawn(self: &Arc<Self>, command: &mut Command) -> io::Result<OwnedWorker> {
        let group = cfg!(unix) && self.own_groups.load(Ordering::SeqCst);
        #[cfg(unix)]
        if group {
            command.process_group(0);
        }
        // Held over the start, so that `end` sees this worker or forbids it.
        let mut state = self.state();
        if state.closed {
            return Err(io::Error::other("DSH is quitting"));
        }
        let child = command.spawn()?;
        let pid = child.id();
        if let Some(pid) = pid {
            state.live.push((pid, group));
        }
        Ok(OwnedWorker { child, pid, owner: self.clone() })
    }

    pub(super) fn end(&self) {
        let mut state = self.state();
        state.closed = true;
        for (pid, group) in state.live.drain(..) {
            end_tree(pid, group);
        }
    }
}

/// A worker process. Its exit is collected only under the owner's lock, so no
/// signal goes to a number the system has given to someone else.
pub(super) struct OwnedWorker {
    child: Child,
    pid: Option<u32>,
    owner: Arc<PluginProcesses>,
}

impl OwnedWorker {
    /// End the worker and what it started by force; nothing once its exit has
    /// been collected.
    pub(super) fn end_tree(&mut self) {
        let mut state = self.owner.state();
        if let Some((pid, group)) = state.take(self.pid) {
            end_tree(pid, group);
        }
    }

    /// Takes the place of `Child::wait`.
    pub(super) async fn wait(&mut self) -> io::Result<ExitStatus> {
        loop {
            {
                let mut state = self.owner.state();
                if let Some(status) = self.child.try_wait()? {
                    state.take(self.pid);
                    // The number is free from here on.
                    self.pid = None;
                    return Ok(status);
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

impl Deref for OwnedWorker {
    type Target = Child;

    fn deref(&self) -> &Child {
        &self.child
    }
}

impl DerefMut for OwnedWorker {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}

impl Drop for OwnedWorker {
    fn drop(&mut self) {
        // The runtime collects a dropped child at a time of its own.
        self.owner.state().take(self.pid);
    }
}

/// SIGKILL `root`, its group if it leads one, and its descendants, also those
/// in groups of their own. Each process is stopped before its children are
/// listed: a stopped parent collects no exit, so the listed numbers stay theirs.
/// `root`'s exit must not have been collected.
#[cfg(unix)]
fn end_tree(root: u32, group: bool) {
    let Ok(root) = libc::pid_t::try_from(root) else { return };
    if root <= 1 {
        return;
    }
    let signal = |target: libc::pid_t, number: libc::c_int| {
        // SAFETY: kill(2) takes no memory; the targets are this worker, its
        // descendants and the groups they lead.
        unsafe { libc::kill(target, number) };
    };
    signal(root, libc::SIGSTOP);
    let mut found = vec![root];
    let mut next = 0;
    while next < found.len() {
        for child in children(found[next]) {
            if !found.contains(&child) {
                signal(child, libc::SIGSTOP);
                found.push(child);
            }
        }
        next += 1;
    }
    // Also reaches members of the group whose parent is already gone.
    if group {
        signal(-root, libc::SIGKILL);
    }
    for &pid in &found {
        // SAFETY: getpgid(2) takes no memory.
        if pid != root && unsafe { libc::getpgid(pid) } == pid {
            signal(-pid, libc::SIGKILL);
        }
        signal(pid, libc::SIGKILL);
    }
}

/// The worker dies with its handle's `start_kill`.
#[cfg(not(unix))]
fn end_tree(_root: u32, _group: bool) {}

#[cfg(target_os = "macos")]
fn children(parent: libc::pid_t) -> Vec<libc::pid_t> {
    let mut pids: [libc::pid_t; 1024] = [0; 1024];
    // SAFETY: the buffer is writable and its size in bytes is passed. Unused
    // places stay zero, so the returned count isn't needed.
    unsafe {
        libc::proc_listchildpids(parent, pids.as_mut_ptr().cast(), size_of_val(&pids) as libc::c_int);
    }
    pids.into_iter().filter(|pid| *pid > 1).collect()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn children(parent: libc::pid_t) -> Vec<libc::pid_t> {
    let Ok(threads) = std::fs::read_dir(format!("/proc/{parent}/task")) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for thread in threads.flatten() {
        if let Ok(list) = std::fs::read_to_string(thread.path().join("children")) {
            found.extend(list.split_whitespace().filter_map(|pid| pid.parse::<libc::pid_t>().ok()));
        }
    }
    found
}
