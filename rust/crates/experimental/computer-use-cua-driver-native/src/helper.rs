//! The helper program that holds trycua's Cua Driver SDK
//! (`rust/computer-use`), and the line protocol spoken with it.
//!
//! The helper is a child of DSH, so macOS checks DSH's own Accessibility and
//! Screen Recording permissions. It starts at the first call and stops after
//! [`IDLE`] without one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::oneshot;

use crate::interrupt::{Asked, Interrupt};
use crate::timing::{self, Stage};

/// How long an unused helper stays in memory.
pub const IDLE: Duration = Duration::from_secs(300);

/// Names the helper program during development and in tests.
pub const PROGRAM_VARIABLE: &str = "DSH_COMPUTER_USE_PROGRAM";

const STOPPED: &str = "The computer use helper stopped. Take a new window snapshot before acting again.";

/// Where the packaged application keeps the helper, next to `Contents/MacOS`.
pub fn packaged_program(executable: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    return Some(executable.parent()?.join("dsh-computer-use.exe"));
    #[cfg(not(windows))]
    Some(executable.parent()?.parent()?.join("Helpers/dsh-computer-use"))
}

/// The helper of the running application. A copy of DSH without one reports
/// that at the first call.
pub fn program() -> PathBuf {
    match std::env::var_os(PROGRAM_VARIABLE) {
        Some(program) => program.into(),
        None => std::env::current_exe().ok().and_then(|path| packaged_program(&path)).unwrap_or_default(),
    }
}

fn not_started(error: std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        "This copy of DSH has no computer use helper.".into()
    } else {
        format!("The computer use helper could not start: {error}")
    }
}

type Reply = Result<Value, String>;

/// Calls that wait for an answer. `None` after the helper stopped.
type Pending = Arc<Mutex<Option<HashMap<u64, oneshot::Sender<Reply>>>>>;

struct Connection {
    input: tokio::sync::Mutex<Option<ChildStdin>>,
    pending: Pending,
    used: Mutex<Instant>,
    /// Killed when the connection is dropped.
    _child: Child,
}

impl Connection {
    async fn send(&self, request: &Value) -> Result<(), String> {
        let mut line = request.to_string();
        line.push('\n');
        let mut input = self.input.lock().await;
        let input = input.as_mut().ok_or(STOPPED)?;
        input.write_all(line.as_bytes()).await.map_err(|_| STOPPED.to_owned())
    }

    fn open(&self) -> bool {
        self.pending.lock().unwrap().is_some()
    }

    fn idle(&self) -> bool {
        let free = self.pending.lock().unwrap().as_ref().is_none_or(HashMap::is_empty);
        free && self.used.lock().unwrap().elapsed() >= IDLE
    }
}

/// Starts the helper when it is needed and answers its calls.
pub struct Helper {
    program: PathBuf,
    home: PathBuf,
    connection: Arc<tokio::sync::Mutex<Option<Arc<Connection>>>>,
    next: AtomicU64,
    #[cfg(test)]
    pub(crate) respond: Option<Box<dyn Fn(Value) -> Reply + Send + Sync>>,
}

impl Helper {
    /// `home` is the directory for the driver's own settings, apart from the
    /// settings of a Cua Driver the user installed.
    pub fn new(program: PathBuf, home: PathBuf) -> Self {
        Self {
            program, home, connection: Arc::default(), next: AtomicU64::new(1),
            #[cfg(test)]
            respond: None,
        }
    }

    /// Where DSH keeps a file of its own beside the driver's settings.
    pub(crate) fn beside_home(&self, name: &str) -> Option<PathBuf> {
        Some(self.home.parent()?.join(name))
    }

    /// The helper's environment holds no values of DSH's own: applications
    /// that the agent opens inherit it.
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.env_clear().env("CUA_DRIVER_RS_HOME", &self.home);
        for name in ["HOME", "USER", "LOGNAME", "LANG", "TMPDIR"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        #[cfg(not(windows))]
        command.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        #[cfg(windows)]
        {
            for name in ["SystemRoot", "TEMP", "TMP", "USERPROFILE"] {
                if let Some(value) = std::env::var_os(name) {
                    command.env(name, value);
                }
            }
            if let Some(root) = std::env::var_os("SystemRoot") {
                command.env("PATH", PathBuf::from(root).join("System32"));
            }
            command.creation_flags(0x08000000);
        }
        for (name, value) in crate::rollout::rollout().helper_env() {
            command.env(name, value);
        }
        command.kill_on_drop(true).stderr(Stdio::inherit());
        command
    }

    /// Run one of the helper's single commands and read its JSON answer. Each
    /// runs in a new process: macOS caches a denied Screen Recording answer
    /// for the life of a process.
    pub async fn once(&self, arguments: &[&str]) -> Result<Value, String> {
        let output = self
            .command()
            .args(arguments)
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(not_started)?;
        if !output.status.success() {
            return Err(format!("The computer use helper failed: {}", output.status));
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|_| "The computer use helper gave an unreadable answer.".to_owned())
    }

    async fn connect(&self) -> Result<Arc<Connection>, String> {
        let mut slot = self.connection.lock().await;
        if let Some(connection) = slot.as_ref().filter(|connection| connection.open()) {
            return Ok(connection.clone());
        }
        let mut child = self
            .command()
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(not_started)?;
        let input = child.stdin.take().expect("a piped input");
        let output = child.stdout.take().expect("a piped output");
        let pending: Pending = Arc::new(Mutex::new(Some(HashMap::new())));
        tokio::spawn(read(output, pending.clone()));
        let connection = Arc::new(Connection {
            input: tokio::sync::Mutex::new(Some(input)),
            pending,
            used: Mutex::new(Instant::now()),
            _child: child,
        });
        tokio::spawn(release_when_idle(
            Arc::downgrade(&self.connection),
            Arc::downgrade(&connection),
        ));
        *slot = Some(connection.clone());
        Ok(connection)
    }

    /// Send one request and wait for its answer. Dropping the future cancels
    /// the call in the helper; input that already reached an application is
    /// not undone.
    pub async fn request(&self, request: Value) -> Reply {
        self.request_checked(request, || Ok::<_, std::convert::Infallible>(())).await.unwrap()
    }

    /// Check after connection startup and the stdin queue, not before either
    /// wait. No pending entry or cancellation packet exists for a refusal.
    pub(crate) async fn request_checked<E>(
        &self,
        request: Value,
        check: impl FnOnce() -> Result<(), E>,
    ) -> Result<Reply, E> {
        let reply = timing::stage(Stage::Helper, self.sent(request, check)).await?;
        if let Ok(answer) = &reply {
            timing::from_helper(answer);
        }
        Ok(reply)
    }

    async fn sent<E>(
        &self,
        mut request: Value,
        check: impl FnOnce() -> Result<(), E>,
    ) -> Result<Reply, E> {
        #[cfg(test)]
        if let Some(respond) = &self.respond {
            check()?;
            let reply = respond(request);
            if reply == Err("hang".into()) {
                std::future::pending::<()>().await;
            }
            return Ok(reply);
        }
        let connection = match self.connect().await {
            Ok(connection) => connection,
            Err(error) => return Ok(Err(error)),
        };
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        request["id"] = json!(id);
        let mut line = request.to_string();
        line.push('\n');
        let (sender, receiver) = oneshot::channel();
        let mut input = connection.input.lock().await;
        let Some(stdin) = input.as_mut() else { return Ok(Err(STOPPED.into())) };
        check()?;
        {
            let mut pending = connection.pending.lock().unwrap();
            let Some(waiting) = pending.as_mut() else { return Ok(Err(STOPPED.into())) };
            waiting.insert(id, sender);
        }
        let mut call = Call { id, connection: connection.clone(), settled: false };
        if stdin.write_all(line.as_bytes()).await.is_err() {
            return Ok(Err(STOPPED.into()));
        }
        drop(input);
        let (interrupt, mut receiver, mut told) =
            (Interrupt::current(), receiver, Asked::Nothing);
        let reply = loop {
            tokio::select! {
                biased;
                reply = &mut receiver => break reply.unwrap_or_else(|_| Err(STOPPED.into())),
                asked = interrupt.more_than(told) => {
                    told = asked;
                    // A helper that is gone also ends the wait above.
                    _ = connection
                        .send(&json!({ "id": id, "method": "stop", "now": asked == Asked::Now }))
                        .await;
                }
            }
        };
        call.settled = true;
        Ok(reply)
    }

    /// Send one request without waiting for its answer, also from a
    /// destructor. Nothing is sent when the helper is not running or no async
    /// runtime is current.
    pub fn send_detached(&self, mut request: Value) {
        #[cfg(test)]
        if let Some(respond) = &self.respond {
            _ = respond(request);
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        request["id"] = json!(self.next.fetch_add(1, Ordering::Relaxed));
        let slot = self.connection.clone();
        runtime.spawn(async move {
            let connection = slot.lock().await.clone();
            if let Some(connection) = connection {
                _ = connection.send(&request).await;
            }
        });
    }

    /// Stop the helper. Calls in progress fail, and element tokens it gave
    /// out stop working.
    pub async fn stop(&self) {
        let connection = self.connection.lock().await.take();
        if let Some(connection) = connection {
            connection.pending.lock().unwrap().take();
            // Its end of input ends the helper; a busy one is killed when the
            // last call lets go of the connection.
            connection.input.lock().await.take();
        }
    }
}

/// One call in progress.
struct Call {
    id: u64,
    connection: Arc<Connection>,
    settled: bool,
}

impl Drop for Call {
    fn drop(&mut self) {
        *self.connection.used.lock().unwrap() = Instant::now();
        if self.settled {
            return;
        }
        let waiting = self
            .connection
            .pending
            .lock()
            .unwrap()
            .as_mut()
            .and_then(|pending| pending.remove(&self.id))
            .is_some();
        if let (true, Ok(runtime)) = (waiting, tokio::runtime::Handle::try_current()) {
            let (id, connection) = (self.id, self.connection.clone());
            runtime.spawn(async move {
                // A helper that is gone has nothing left to cancel.
                _ = connection.send(&json!({ "id": id, "method": "cancel" })).await;
            });
        }
    }
}

async fn read(output: tokio::process::ChildStdout, pending: Pending) {
    let mut lines = BufReader::new(output).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(mut answer) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = answer["id"].as_u64() else { continue };
        let reply = match answer["error"].take() {
            Value::String(error) => Err(error),
            _ => Ok(answer["result"].take()),
        };
        let waiting = pending.lock().unwrap().as_mut().and_then(|pending| pending.remove(&id));
        if let Some(waiting) = waiting {
            _ = waiting.send(reply);
        }
    }
    pending.lock().unwrap().take();
}

async fn release_when_idle(
    slot: Weak<tokio::sync::Mutex<Option<Arc<Connection>>>>,
    connection: Weak<Connection>,
) {
    loop {
        tokio::time::sleep(IDLE / 5).await;
        let (Some(slot), Some(connection)) = (slot.upgrade(), connection.upgrade()) else { return };
        // Holding the slot keeps a new call from starting on this connection.
        let mut slot = slot.lock().await;
        if !connection.open() || connection.idle() {
            slot.take_if(|current| Arc::ptr_eq(current, &connection));
            return;
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn packaged_helper_is_beside_the_host() {
    assert_eq!(
        packaged_program(Path::new(r"C:\Program Files\DSH\dsh.exe")),
        Some(PathBuf::from(r"C:\Program Files\DSH\dsh-computer-use.exe"))
    );
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A helper in shell: `echo` answers, `hang` waits for its cancellation,
    /// and `exit` stops the program.
    fn helper(log: &Path) -> Helper {
        use std::os::unix::fs::PermissionsExt as _;
        let program = log.with_extension("sh");
        std::fs::write(
            &program,
            format!(
                r#"#!/bin/sh
if [ "$1" != serve ]; then echo "{{\"ran\":\"$*\",\"secret\":\"$DSH_SECRET\"}}"; exit 0; fi
while read -r line; do
  echo "$line" >> '{}'
  id=$(echo "$line" | sed 's/.*"id":\([0-9]*\).*/\1/')
  case "$line" in
    *exit*) exit 0 ;;
    *'"now":true'*) echo "{{\"id\":$id,\"result\":{{\"stopped\":true}}}}" ;;
    *echo*) echo "{{\"id\":$id,\"result\":{{\"ok\":true}}}}" ;;
    *fail*) echo "{{\"id\":$id,\"error\":\"no\"}}" ;;
  esac
done
"#,
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Helper::new(program, log.with_extension("home"))
    }

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("dsh-cua-{}-{name}", std::process::id()));
        _ = std::fs::remove_file(&path);
        path
    }

    async fn logged(log: &Path, text: &str) {
        for _ in 0..200 {
            if std::fs::read_to_string(log).is_ok_and(|log| log.contains(text)) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the helper never read {text}");
    }

    #[test]
    fn the_packaged_helper_sits_inside_the_application() {
        assert_eq!(
            packaged_program(Path::new("/Applications/DSH.app/Contents/MacOS/dsh")),
            Some(PathBuf::from("/Applications/DSH.app/Contents/Helpers/dsh-computer-use"))
        );
    }

    #[tokio::test]
    async fn answers_failures_and_single_commands() {
        let helper = helper(&scratch("answers"));
        assert_eq!(helper.request(json!({"method": "echo"})).await, Ok(json!({"ok": true})));
        assert_eq!(helper.request(json!({"method": "fail"})).await, Err("no".into()));
        let answer = helper.once(&["permissions"]).await.unwrap();
        assert_eq!(answer, json!({"ran": "permissions", "secret": ""}));
    }

    #[tokio::test]
    async fn a_missing_helper_is_named() {
        let helper = Helper::new("/nope/dsh-computer-use".into(), "/tmp".into());
        let missing = Err("This copy of DSH has no computer use helper.".to_owned());
        assert_eq!(helper.request(json!({"method": "echo"})).await, missing);
        assert_eq!(helper.once(&["permissions"]).await, missing);
    }

    #[tokio::test]
    async fn dropping_a_call_cancels_it_and_keeps_the_helper() {
        let log = scratch("cancel");
        let helper = helper(&log);
        let call = helper.request(json!({"method": "hang"}));
        assert!(tokio::time::timeout(Duration::from_millis(300), call).await.is_err());
        logged(&log, "cancel").await;
        assert_eq!(helper.request(json!({"method": "echo"})).await, Ok(json!({"ok": true})));
    }

    #[tokio::test]
    async fn an_interrupted_call_is_told_and_still_hears_its_answer() {
        let log = scratch("interrupt");
        let helper = helper(&log);
        let interrupt = Interrupt::default();
        let call = interrupt.scope(helper.request(json!({"method": "hang"})));
        let (reply, ()) = tokio::join!(call, async {
            logged(&log, "hang").await;
            interrupt.raise(Asked::AfterStep);
            logged(&log, r#""now":false"#).await;
            interrupt.raise(Asked::Now);
        });
        assert_eq!(reply, Ok(json!({"stopped": true})));
        assert!(!std::fs::read_to_string(&log).unwrap().contains("cancel"));
    }

    #[tokio::test]
    async fn a_helper_that_stops_fails_its_calls_and_starts_again() {
        let helper = helper(&scratch("stop"));
        assert_eq!(helper.request(json!({"method": "exit"})).await, Err(STOPPED.into()));
        assert_eq!(helper.request(json!({"method": "echo"})).await, Ok(json!({"ok": true})));
    }

    #[tokio::test]
    async fn stopping_ends_calls_in_progress() {
        let log = scratch("revoke");
        let helper = Arc::new(helper(&log));
        let call = tokio::spawn({
            let helper = helper.clone();
            async move { helper.request(json!({"method": "hang"})).await }
        });
        logged(&log, "hang").await;
        helper.stop().await;
        assert_eq!(call.await.unwrap(), Err(STOPPED.into()));
    }
}
