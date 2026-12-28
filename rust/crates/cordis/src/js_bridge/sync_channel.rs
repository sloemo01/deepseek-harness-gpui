//! Blocking calls from the plugin worker to the Host.
//!
//! rc.3 runs plugins in the Host process, so members such as
//! `ctx.goals.get(agent)` return their value directly. The worker reaches the
//! Host over stdin/stdout and can only await those answers. This socket pair
//! serves the synchronous members: the worker writes one request line and
//! blocks in `read` until the reply line arrives.
//!
//! The worker cannot run anything while it waits. A handler answering here
//! ([`JsHostServiceHandler::call_sync`]) must therefore never wait for the
//! worker, directly or through a lock held by a task that does.
//!
//! Frames are newline-delimited JSON: `{id, service, params}` one way and
//! `{id, ok, result | error}` the other. The worker's end has a receive
//! timeout ([`REPLY_TIMEOUT`]); it skips replies whose id is not the one it is
//! waiting for, so a late answer cannot be taken for the next one. When the
//! Host exits, the read ends and the worker's call fails.

use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Duration;

use dsh_prelude::serde_json::{self, Value, json};
use dsh_prelude::tokio;
use dsh_prelude::tracing;

use super::JsHostServiceHandler;

/// Environment variable naming the worker's descriptor.
pub const CHANNEL_FD_ENV: &str = "DSH_BRIDGE_SYNC_FD";

/// How long the worker waits for one reply before its call throws.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

type Handlers = Arc<dyn Fn() -> Vec<Arc<dyn JsHostServiceHandler>> + Send + Sync>;

/// The Host's end. Dropping it ends the serving thread and fails a worker call
/// that is still waiting.
pub struct SyncChannel(UnixStream);

impl Drop for SyncChannel {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// The worker's end; keep it open until the worker has been spawned.
pub struct WorkerEnd(OwnedFd);

/// Open a channel and let `command`'s child inherit the worker's end.
pub fn attach(command: &mut tokio::process::Command) -> std::io::Result<(UnixStream, WorkerEnd)> {
    let (host, worker) = UnixStream::pair()?;
    worker.set_read_timeout(Some(REPLY_TIMEOUT))?;
    // macOS starts with 8 KiB, a wake-up of both sides for each piece.
    for (end, option) in [(&host, libc::SO_SNDBUF), (&worker, libc::SO_RCVBUF)] {
        let size: libc::c_int = 256 * 1024;
        // SAFETY: the descriptor is open and `size` is a `c_int`, as both
        // options take. A refusal only leaves the smaller buffer.
        unsafe {
            libc::setsockopt(
                end.as_raw_fd(),
                libc::SOL_SOCKET,
                option,
                std::ptr::from_ref(&size).cast(),
                size_of::<libc::c_int>() as libc::socklen_t,
            );
        }
    }
    let worker = OwnedFd::from(worker);
    let fd = worker.as_raw_fd();
    command.env(CHANNEL_FD_ENV, fd.to_string());
    // The descriptor is close-on-exec, so no other child of this process
    // inherits it; only this child clears the flag, after the fork.
    // SAFETY: `fcntl` is async-signal-safe and the closure allocates nothing.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok((host, WorkerEnd(worker)))
}

/// Serve the channel on its own thread until either side closes it.
pub fn serve(host: UnixStream, worker: WorkerEnd, handlers: Handlers) -> std::io::Result<SyncChannel> {
    drop(worker.0);
    let reader = host.try_clone()?;
    let writer = host.try_clone()?;
    let runtime = tokio::runtime::Handle::try_current().ok();
    std::thread::Builder::new()
        .name("dsh-plugin-sync".to_owned())
        .spawn(move || {
            let _runtime = runtime.as_ref().map(|runtime| runtime.enter());
            serve_lines(reader, writer, &handlers);
        })?;
    Ok(SyncChannel(host))
}

fn serve_lines(reader: UnixStream, mut writer: UnixStream, handlers: &Handlers) {
    for line in BufReader::new(reader).lines() {
        let Ok(line) = line else { return };
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            tracing::warn!("plugin worker sent a malformed blocking call");
            return;
        };
        let service = request.get("service").and_then(Value::as_str).unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(Value::Null);
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let reply = match answer(&handlers(), service, &params) {
            Ok(result) => json!({ "id": id, "ok": true, "result": result }),
            Err(message) => json!({ "id": id, "ok": false, "error": { "message": message } }),
        };
        if writer.write_all(format!("{reply}\n").as_bytes()).is_err() {
            return;
        }
    }
}

fn answer(
    handlers: &[Arc<dyn JsHostServiceHandler>],
    service: &str,
    params: &Value,
) -> Result<Value, String> {
    for handler in handlers {
        // A panicking handler fails its own call, not every later one.
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| handler.call_sync(service, params)))
            .unwrap_or_else(|_| Some(Err(format!("{service} failed unexpectedly"))));
        if let Some(outcome) = outcome {
            return outcome;
        }
    }
    Err(super::unknown_service_call(service))
}
