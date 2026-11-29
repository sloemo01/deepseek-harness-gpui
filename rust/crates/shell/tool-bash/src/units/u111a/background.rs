//! Generic-job adaptation for bash process handles: the terminal outcome the
//! registry records, the pull sources it pumps, and the ring read a
//! foreground call renders when it stops waiting.
//!
//! Port of `packages/shell/tool-bash/src/background.ts`. The process face is
//! a narrow facade over the oracle `ShellProcess` surface this module reads;
//! the integration layer binds it to a live executor handle.
//!
//! Memory decisions: the adaptation holds constant state per job — one
//! shared `ProcessJobState` (three small fields) and two boxed pull sources;
//! output volume is bounded downstream by the registry ring caps, never
//! accumulated here. The completion task is exactly one spawned future whose
//! RAII drop releases the process face and closure captures; cancellation is
//! idempotent and allocation-free after the first call.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use dsh_jobs_jobs::units::u042b::{
    JobChannel, JobChunk, JobOutcome, JobOutcomeStatus, JobSourceRead,
};
use dsh_subprocess_subprocess::CancellationToken;

use super::{escalation_hint_marker, sandbox_denial_marker};

/// Process lifecycle states the oracle `ShellProcess` reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessLifecycle {
    Running,
    Completed,
    Killed,
}

/// Sandbox facts worth the terminal detail, stamped once a confined process
/// settles. Mirrors the oracle `ShellSandboxInfo` fields the adaptation reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSandboxFacts {
    pub mode: String,
    pub denied: bool,
    pub runner_failed: bool,
}

/// Non-consuming offset reader over one captured stream. A read before the
/// spawn yields nothing, exactly as the oracle lazy binding does.
#[derive(Clone)]
pub struct ObservedStreamReader(pub Arc<dyn Fn(u64) -> JobSourceRead + Send + Sync>);

impl ObservedStreamReader {
    pub fn new(read: impl Fn(u64) -> JobSourceRead + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }

    pub fn read_from(&self, from_byte: u64) -> JobSourceRead {
        (self.0)(from_byte)
    }
}

/// Both captured streams a background process exposes, stdout first.
#[derive(Clone)]
pub struct ObservedStreams {
    pub stdout: ObservedStreamReader,
    pub stderr: ObservedStreamReader,
}

/// The oracle `ShellProcess` surface the background adaptation reads. The
/// integration layer implements it over a live execution handle; `kill` is
/// idempotent and reports whether the range had not already finished.
pub trait ShellProcessFace: Send + Sync {
    fn lifecycle(&self) -> ProcessLifecycle;
    /// Exit code once finished (`None` = killed by signal / still running).
    fn exit_code(&self) -> Option<i32>;
    /// Terminating signal name (`"SIGTERM"`, …) when signal-killed.
    fn signal_name(&self) -> Option<String>;
    /// Settled sandbox facts, when this was a confined process.
    fn sandbox(&self) -> Option<ProcessSandboxFacts>;
    /// Non-consuming readers over the same captured streams.
    fn observed(&self) -> ObservedStreams;
    /// Resolves when the underlying process settles. The oracle `done` never
    /// rejects — a provider rejection settles as `killed` with the error on
    /// stderr — so `Err` here is a facade violation the adaptation reports
    /// as a failed job rather than a process outcome.
    fn done(&self) -> std::pin::Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
    /// Terminate the provider-managed range; idempotent.
    fn kill(&self) -> bool;
}

/// Sandbox facts worth the terminal detail: a runner that never ran the
/// command, or a denial (with the escalation hint this composition offers).
/// Markers are ordered oldest first.
pub fn sandbox_notes(
    sandbox: Option<&ProcessSandboxFacts>,
    escalation_modes: &[&str],
) -> Vec<String> {
    let Some(sandbox) = sandbox else {
        return Vec::new();
    };
    if sandbox.runner_failed {
        return vec![format!(
            "[sandbox: the sandbox runner itself failed under {} mode — the command did not run; this is a sandbox problem, not a command failure]",
            sandbox.mode
        )];
    }
    if sandbox.denied {
        let mut notes = vec![sandbox_denial_marker(&sandbox.mode)];
        if !escalation_modes.is_empty() {
            notes.push(escalation_hint_marker("command"));
        }
        return notes;
    }
    Vec::new()
}

/// Map a settled background process onto the generic job-outcome vocabulary:
/// `killed` stays `killed` (detail: the signal when one is known), everything
/// else is `completed` with the exit code as detail. A nonzero command exit
/// is reported, not failed, exactly like the foreground rendering. Sandbox
/// facts join the detail, since a job's terminal reason is the one line
/// every reader shows.
pub fn process_outcome(process: &dyn ShellProcessFace, escalation_modes: &[&str]) -> JobOutcome {
    let base = if process.lifecycle() == ProcessLifecycle::Killed {
        JobOutcome {
            status: JobOutcomeStatus::Killed,
            detail: Some(match process.signal_name() {
                Some(signal) => format!("signal: {signal}"),
                None => "killed before exit".to_owned(),
            }),
            exit_code: None,
            result: None,
        }
    } else {
        let code = process.exit_code().unwrap_or(0);
        JobOutcome {
            status: JobOutcomeStatus::Completed,
            detail: Some(format!("exit code: {code}")),
            exit_code: Some(f64::from(code)),
            result: None,
        }
    };
    let notes = sandbox_notes(process.sandbox().as_ref(), escalation_modes);
    if notes.is_empty() {
        return base;
    }
    JobOutcome {
        detail: Some(format!(
            "{}; {}",
            base.detail.expect("base outcome always details"),
            notes.join(" ")
        )),
        ..base
    }
}

/// One lazily bound pull source over a process stream. Reads before the
/// spawn yield nothing; the pump keeps the model's consuming cursor
/// untouched.
struct ProcessStreamSource {
    channel: JobChannel,
    proc: Arc<dyn Fn() -> Option<ObservedStreams> + Send + Sync>,
}

impl dsh_jobs_jobs::units::u042b::JobOutputSource for ProcessStreamSource {
    fn channel(&self) -> Option<JobChannel> {
        Some(self.channel)
    }

    fn read(&self, from_byte: u64) -> JobSourceRead {
        let Some(live) = (self.proc)() else {
            return JobSourceRead {
                text: String::new(),
                next_offset: from_byte,
                lossy: false,
                spill_path: None,
            };
        };
        let reader = match self.channel {
            JobChannel::Stdout => live.stdout,
            _ => live.stderr,
        };
        reader.read_from(from_byte)
    }
}

/// The process's non-consuming stream readers as registry pull sources,
/// stdout first. They bind lazily because the process is spawned inside the
/// starter, after the registry admitted the job.
pub fn process_sources(
    proc: Arc<dyn Fn() -> Option<ObservedStreams> + Send + Sync>,
) -> Vec<Box<dyn dsh_jobs_jobs::units::u042b::JobOutputSource>> {
    vec![
        Box::new(ProcessStreamSource {
            channel: JobChannel::Stdout,
            proc: proc.clone(),
        }),
        Box::new(ProcessStreamSource {
            channel: JobChannel::Stderr,
            proc,
        }),
    ]
}

/// The ring chunks of one consuming registry read as the shell tools render
/// a process read: stdout chunks in order, then every stderr chunk in one
/// `[stderr]` section, so the output a foreground call hands over when it
/// stops waiting reads exactly like the `job_output` reads that follow it.
pub fn ring_delta(chunks: &[JobChunk]) -> String {
    let out: String = chunks
        .iter()
        .filter(|chunk| chunk.channel != Some(JobChannel::Stderr))
        .map(|chunk| chunk.text.as_str())
        .collect();
    let err: String = chunks
        .iter()
        .filter(|chunk| chunk.channel == Some(JobChannel::Stderr))
        .map(|chunk| chunk.text.as_str())
        .collect();
    let separator = if !out.is_empty() && !out.ends_with('\n') {
        "\n"
    } else {
        ""
    };
    if err.is_empty() {
        out
    } else {
        format!("{out}{separator}[stderr]\n{err}")
    }
}

/// Shared state between the cancel hook and the completion future: the
/// abort fact, the process once the spawn publishes it, and the original
/// error of a job that failed before its process produced an outcome.
struct ProcessJobState {
    aborted: AtomicBool,
    process: Mutex<Option<Arc<dyn ShellProcessFace>>>,
    failure: Mutex<Option<Arc<dyn std::error::Error + Send + Sync>>>,
}

/// Job hooks plus the original error of a job that failed before its process
/// produced an outcome. Mirrors the oracle `ProcessJobHooks`.
pub struct ProcessJobHooks {
    /// Request termination; synchronous and idempotent. A kill from outside
    /// the call reaches the process here.
    pub cancel: dsh_jobs_jobs::units::u042b::JobCancel,
    /// Resolves with the terminal outcome after preparation and settlement.
    pub done: dsh_jobs_jobs::units::u042b::JobDoneFuture,
    failure: Arc<ProcessJobState>,
}

impl ProcessJobHooks {
    /// The error that ended a `failed` job, kept with its class; `None` while
    /// the job runs and for a completed or killed job.
    pub fn failure(&self) -> Option<Arc<dyn std::error::Error + Send + Sync>> {
        self.failure
            .failure
            .lock()
            .expect("process job failure lock poisoned")
            .clone()
    }
}

/// Adapt asynchronous shell preparation after job admission without exposing
/// a partial process.
///
/// `start` begins the process with job-owned cancellation; `outcome`
/// projects the settled process into the job outcome. The returned hooks
/// cancel like the oracle: the abort fact is recorded first, then a live
/// process is killed, so a producer error leaves lifecycle state unchanged.
pub fn process_job<S, Fut, E, O>(start: S, outcome: O) -> ProcessJobHooks
where
    S: FnOnce(CancellationToken) -> Fut + Send + 'static,
    Fut: Future<Output = Result<Arc<dyn ShellProcessFace>, E>> + Send + 'static,
    E: std::error::Error + Send + Sync + 'static,
    O: FnOnce(&dyn ShellProcessFace) -> JobOutcome + Send + 'static,
{
    let state = Arc::new(ProcessJobState {
        aborted: AtomicBool::new(false),
        process: Mutex::new(None),
        failure: Mutex::new(None),
    });
    let cancellation = CancellationToken::default();
    let done_state = state.clone();
    let done_cancellation = cancellation.clone();
    // The oracle `done` is a running promise: preparation begins when the
    // starter creates the hooks, not when a consumer first awaits. Spawn
    // eagerly so a cancel lands on work that is genuinely in flight.
    let preparation = async move {
        let started = start(done_cancellation).await;
        let process = match started {
            Ok(process) => {
                // Publishing the handle is what lets a cancel that already ran
                // — or one landing during settlement — reach the process.
                *done_state
                    .process
                    .lock()
                    .expect("process job process lock poisoned") = Some(process.clone());
                if done_state.aborted.load(Ordering::SeqCst) {
                    process.kill();
                }
                process
            }
            Err(error) => {
                // The oracle's catch: a kill that landed before the spawn
                // finished classifies the settlement `killed` and records no
                // failure; anything else is `failed` with its original error.
                let killed = done_state.aborted.load(Ordering::SeqCst);
                let detail = error.to_string();
                if !killed {
                    *done_state
                        .failure
                        .lock()
                        .expect("process job failure lock poisoned") = Some(Arc::new(error));
                }
                return JobOutcome {
                    status: if killed {
                        JobOutcomeStatus::Killed
                    } else {
                        JobOutcomeStatus::Failed
                    },
                    detail: Some(detail),
                    exit_code: None,
                    result: None,
                };
            }
        };
        if let Err(error) = process.done().await {
            // Facade violation (the oracle `done` never rejects): the process
            // exists, so this is `failed` with the violation recorded.
            *done_state
                .failure
                .lock()
                .expect("process job failure lock poisoned") =
                Some(Arc::new(std::io::Error::other(error.clone())));
            return JobOutcome {
                status: JobOutcomeStatus::Failed,
                detail: Some(error),
                exit_code: None,
                result: None,
            };
        }
        outcome(process.as_ref())
    };
    let join = dsh_prelude::tokio::spawn(preparation);
    let done: dsh_jobs_jobs::units::u042b::JobDoneFuture = Box::pin(async move {
        join.await.map_err(|error| {
            Box::new(std::io::Error::other(format!(
                "process job task failed: {error}"
            ))) as dsh_jobs_jobs::units::u042b::JobBoxedError
        })
    });
    let cancel_state = state.clone();
    let cancel: dsh_jobs_jobs::units::u042b::JobCancel = Box::new(move |_reason| {
        if cancel_state.aborted.swap(true, Ordering::SeqCst) {
            return Ok::<(), dsh_jobs_jobs::units::u042b::JobBoxedError>(());
        }
        cancellation.cancel();
        if let Some(process) = cancel_state
            .process
            .lock()
            .expect("process job process lock poisoned")
            .as_ref()
        {
            process.kill();
        }
        Ok(())
    });
    ProcessJobHooks {
        cancel,
        done,
        failure: state,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ScriptedProcess {
        lifecycle: ProcessLifecycle,
        exit_code: Option<i32>,
        signal_name: Option<String>,
        sandbox: Option<ProcessSandboxFacts>,
        streams: ObservedStreams,
        kills: Arc<Mutex<u32>>,
    }

    impl ShellProcessFace for ScriptedProcess {
        fn lifecycle(&self) -> ProcessLifecycle {
            self.lifecycle
        }
        fn exit_code(&self) -> Option<i32> {
            self.exit_code
        }
        fn signal_name(&self) -> Option<String> {
            self.signal_name.clone()
        }
        fn sandbox(&self) -> Option<ProcessSandboxFacts> {
            self.sandbox.clone()
        }
        fn observed(&self) -> ObservedStreams {
            self.streams.clone()
        }
        fn done(&self) -> std::pin::Pin<Box<dyn Future<Output = Result<(), String>> + Send>> {
            Box::pin(async { Ok(()) })
        }
        fn kill(&self) -> bool {
            *self.kills.lock().unwrap() += 1;
            true
        }
    }

    fn empty_streams() -> ObservedStreams {
        ObservedStreams {
            stdout: ObservedStreamReader::new(|from| JobSourceRead {
                text: String::new(),
                next_offset: from,
                lossy: false,
                spill_path: None,
            }),
            stderr: ObservedStreamReader::new(|from| JobSourceRead {
                text: String::new(),
                next_offset: from,
                lossy: false,
                spill_path: None,
            }),
        }
    }

    fn process(
        lifecycle: ProcessLifecycle,
        exit_code: Option<i32>,
        signal_name: Option<&str>,
        sandbox: Option<ProcessSandboxFacts>,
    ) -> ScriptedProcess {
        ScriptedProcess {
            lifecycle,
            exit_code,
            signal_name: signal_name.map(str::to_owned),
            sandbox,
            streams: empty_streams(),
            kills: Arc::new(Mutex::new(0)),
        }
    }

    #[test]
    fn completed_outcome_reports_exit_code() {
        let proc = process(ProcessLifecycle::Completed, Some(0), None, None);
        let outcome = process_outcome(&proc, &[]);
        assert_eq!(outcome.status, JobOutcomeStatus::Completed);
        assert_eq!(outcome.detail.as_deref(), Some("exit code: 0"));
        assert_eq!(outcome.exit_code, Some(0.0));

        let nonzero = process(ProcessLifecycle::Completed, Some(7), None, None);
        let outcome = process_outcome(&nonzero, &[]);
        assert_eq!(outcome.status, JobOutcomeStatus::Completed);
        assert_eq!(outcome.detail.as_deref(), Some("exit code: 7"));
        assert_eq!(outcome.exit_code, Some(7.0));
    }

    #[test]
    fn killed_outcome_names_signal_or_bare_kill() {
        let signaled = process(ProcessLifecycle::Killed, None, Some("SIGTERM"), None);
        let outcome = process_outcome(&signaled, &[]);
        assert_eq!(outcome.status, JobOutcomeStatus::Killed);
        assert_eq!(outcome.detail.as_deref(), Some("signal: SIGTERM"));
        assert_eq!(outcome.exit_code, None);

        let bare = process(ProcessLifecycle::Killed, None, None, None);
        let outcome = process_outcome(&bare, &[]);
        assert_eq!(outcome.detail.as_deref(), Some("killed before exit"));
    }

    #[test]
    fn sandbox_notes_join_the_detail() {
        let denied = process(
            ProcessLifecycle::Completed,
            Some(1),
            None,
            Some(ProcessSandboxFacts {
                mode: "read-only".to_owned(),
                denied: true,
                runner_failed: false,
            }),
        );
        let outcome = process_outcome(&denied, &["workspace-write"]);
        assert_eq!(
            outcome.detail.as_deref(),
            Some(
                "exit code: 1; [sandbox: file access denied under read-only mode] [sandbox: escalation available — retry this exact command once with sandbox_permissions (the narrowest wider mode that suffices) + justification; the approval prompt asks the user]"
            )
        );
        // Without advertised escalation the hint is absent.
        let outcome = process_outcome(&denied, &[]);
        assert_eq!(
            outcome.detail.as_deref(),
            Some("exit code: 1; [sandbox: file access denied under read-only mode]")
        );

        let runner = process(
            ProcessLifecycle::Killed,
            None,
            None,
            Some(ProcessSandboxFacts {
                mode: "workspace-write".to_owned(),
                denied: false,
                runner_failed: true,
            }),
        );
        let outcome = process_outcome(&runner, &["danger-full-access"]);
        assert_eq!(
            outcome.detail.as_deref(),
            Some(
                "killed before exit; [sandbox: the sandbox runner itself failed under workspace-write mode — the command did not run; this is a sandbox problem, not a command failure]"
            )
        );
    }

    #[test]
    fn sources_yield_nothing_before_spawn_then_forward_reads() {
        let streams = Arc::new(Mutex::new(None));
        let reader = streams.clone();
        let proc: Arc<dyn Fn() -> Option<ObservedStreams> + Send + Sync> =
            Arc::new(move || reader.lock().unwrap().clone());
        let sources = process_sources(proc);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].channel(), Some(JobChannel::Stdout));
        assert_eq!(sources[1].channel(), Some(JobChannel::Stderr));
        let early = sources[0].read(12);
        assert_eq!(early.text, "");
        assert_eq!(early.next_offset, 12);
        assert!(!early.lossy);

        *streams.lock().unwrap() = Some(ObservedStreams {
            stdout: ObservedStreamReader::new(|from| JobSourceRead {
                text: "out".to_owned(),
                next_offset: from + 3,
                lossy: false,
                spill_path: Some("/tmp/stdout-spill".to_owned()),
            }),
            stderr: ObservedStreamReader::new(|from| JobSourceRead {
                text: "err".to_owned(),
                next_offset: from + 3,
                lossy: true,
                spill_path: None,
            }),
        });
        let stdout = sources[0].read(0);
        assert_eq!(stdout.text, "out");
        assert_eq!(stdout.spill_path.as_deref(), Some("/tmp/stdout-spill"));
        let stderr = sources[1].read(4);
        assert_eq!(stderr.text, "err");
        assert!(stderr.lossy);
        assert_eq!(stderr.next_offset, 7);
    }

    /// Controllable process for the process_job lifecycle tests: `done`
    /// parks on the receiver until the test settles or kills it.
    struct LiveProcess {
        streams: ObservedStreams,
        kills: Arc<Mutex<u32>>,
        done_rx: Arc<Mutex<Option<dsh_prelude::tokio::sync::oneshot::Receiver<()>>>>,
        exit_code: Option<i32>,
    }

    impl ShellProcessFace for LiveProcess {
        fn lifecycle(&self) -> ProcessLifecycle {
            if self.kills.lock().unwrap().gt(&0) {
                ProcessLifecycle::Killed
            } else {
                ProcessLifecycle::Completed
            }
        }
        fn exit_code(&self) -> Option<i32> {
            self.exit_code
        }
        fn signal_name(&self) -> Option<String> {
            self.kills
                .lock()
                .unwrap()
                .gt(&0)
                .then(|| "SIGTERM".to_owned())
        }
        fn sandbox(&self) -> Option<ProcessSandboxFacts> {
            None
        }
        fn observed(&self) -> ObservedStreams {
            self.streams.clone()
        }
        fn done(&self) -> std::pin::Pin<Box<dyn Future<Output = Result<(), String>> + Send>> {
            let receiver = self
                .done_rx
                .lock()
                .unwrap()
                .take()
                .expect("done awaited once");
            Box::pin(async move {
                let _ = receiver.await;
                Ok(())
            })
        }
        fn kill(&self) -> bool {
            *self.kills.lock().unwrap() += 1;
            true
        }
    }

    fn live_process() -> (
        Arc<LiveProcess>,
        dsh_prelude::tokio::sync::oneshot::Sender<()>,
    ) {
        let (settle_tx, settle_rx) = dsh_prelude::tokio::sync::oneshot::channel();
        (
            Arc::new(LiveProcess {
                streams: empty_streams(),
                kills: Arc::new(Mutex::new(0)),
                done_rx: Arc::new(Mutex::new(Some(settle_rx))),
                exit_code: Some(0),
            }),
            settle_tx,
        )
    }

    #[tokio::test]
    async fn cancel_before_spawn_completion_kills_once_started() {
        let (process, settle) = live_process();
        let killed_flag = process.kills.clone();
        let started = process.clone();
        let hooks = process_job(
            move |_signal| async move { Ok::<Arc<dyn ShellProcessFace>, std::io::Error>(started) },
            |process| process_outcome(process, &[]),
        );
        let failure_state = hooks.failure.clone();
        let mut hooks = hooks;
        (hooks.cancel)(Some("cancelled by the user".to_owned())).unwrap();
        // Idempotent: a repeated cancel is a no-op success.
        (hooks.cancel)(None).unwrap();
        // The abort preceded the spawn's completion, so the continuation kills.
        settle.send(()).unwrap();
        let outcome = hooks.done.await.unwrap();
        // The oracle kill path is idempotent: exactly one of the cancel hook
        // or the post-spawn abort check may fire, or both, never zero.
        assert!(*killed_flag.lock().unwrap() >= 1);
        assert_eq!(outcome.status, JobOutcomeStatus::Killed);
        assert_eq!(outcome.detail.as_deref(), Some("signal: SIGTERM"));
        assert!(failure_state.failure.lock().unwrap().is_none());
    }

    #[tokio::test]
    async fn cancel_during_settlement_reaches_the_live_process() {
        let (process, settle) = live_process();
        let killed_flag = process.kills.clone();
        let started = process.clone();
        let hooks = process_job(
            move |_signal| async move { Ok::<Arc<dyn ShellProcessFace>, std::io::Error>(started) },
            |process| process_outcome(process, &[]),
        );
        let done = hooks.done;
        let mut cancel = hooks.cancel;
        let driver = dsh_prelude::tokio::spawn(async move { done.await });
        // Let the spawn complete and publish the process before cancelling.
        dsh_prelude::tokio::task::yield_now().await;
        dsh_prelude::tokio::task::yield_now().await;
        cancel(Some("stop".to_owned())).unwrap();
        assert!(*killed_flag.lock().unwrap() >= 1);
        settle.send(()).unwrap();
        let outcome = driver.await.unwrap().unwrap();
        assert_eq!(outcome.status, JobOutcomeStatus::Killed);
        let _ = &mut cancel;
    }

    #[tokio::test]
    async fn completed_process_projects_outcome_without_failure() {
        let (process, settle) = live_process();
        let started = process.clone();
        let hooks = process_job(
            move |_signal| async move { Ok::<Arc<dyn ShellProcessFace>, std::io::Error>(started) },
            |process| process_outcome(process, &[]),
        );
        let failure_state = hooks.failure.clone();
        settle.send(()).unwrap();
        let outcome = hooks.done.await.unwrap();
        assert_eq!(outcome.status, JobOutcomeStatus::Completed);
        assert_eq!(outcome.detail.as_deref(), Some("exit code: 0"));
        assert!(failure_state.failure.lock().unwrap().is_none());
    }

    #[tokio::test]
    async fn spawn_failure_records_failure_and_fails_unless_killed() {
        let hooks = process_job(
            move |_signal| async move {
                Err::<Arc<dyn ShellProcessFace>, std::io::Error>(std::io::Error::other(
                    "spawn boom",
                ))
            },
            |process| process_outcome(process, &[]),
        );
        let failure_state = hooks.failure.clone();
        let outcome = hooks.done.await.unwrap();
        assert_eq!(outcome.status, JobOutcomeStatus::Failed);
        assert_eq!(outcome.detail.as_deref(), Some("spawn boom"));
        assert_eq!(
            failure_state
                .failure
                .lock()
                .unwrap()
                .as_ref()
                .expect("failure recorded")
                .to_string(),
            "spawn boom"
        );

        let killed = process_job(
            move |_signal| async move {
                Err::<Arc<dyn ShellProcessFace>, std::io::Error>(std::io::Error::other(
                    "spawn boom",
                ))
            },
            |process| process_outcome(process, &[]),
        );
        let failure_state = killed.failure.clone();
        let mut killed = killed;
        (killed.cancel)(None).unwrap();
        let outcome = killed.done.await.unwrap();
        assert_eq!(outcome.status, JobOutcomeStatus::Killed);
        assert!(failure_state.failure.lock().unwrap().is_none());
    }

    #[test]
    fn ring_delta_splits_streams_like_the_shell_tools() {
        let chunk = |text: &str, channel: Option<JobChannel>| JobChunk {
            at: 0,
            text: text.to_owned(),
            channel,
            gap_before: false,
        };
        assert_eq!(ring_delta(&[]), "");
        assert_eq!(ring_delta(&[chunk("out", None)]), "out");
        assert_eq!(
            ring_delta(&[
                chunk("out", Some(JobChannel::Stdout)),
                chunk("err", Some(JobChannel::Stderr))
            ]),
            "out\n[stderr]\nerr"
        );
        // A trailing newline needs no separator.
        assert_eq!(
            ring_delta(&[chunk("out\n", None), chunk("err", Some(JobChannel::Stderr))]),
            "out\n[stderr]\nerr"
        );
        assert_eq!(
            ring_delta(&[chunk("err-only", Some(JobChannel::Stderr))]),
            "[stderr]\nerr-only"
        );
    }
}
