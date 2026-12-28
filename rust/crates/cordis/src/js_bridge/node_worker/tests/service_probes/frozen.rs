//! A worker whose main thread is stuck is replaced; a busy one is not.
use super::*;

const BLOCKS: &str = r#"
export function apply(ctx) {
  ctx.on('probe/block', (ms) => {
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
    return ms;
  });
}
"#;

/// A bridge that takes three seconds without an answer for a freeze, with a
/// plugin that blocks the worker's main thread on request.
struct Blocking {
    bridge: Arc<NodeJsBridge>,
    directory: PathBuf,
}

impl Blocking {
    async fn new(label: &str) -> Self {
        let bridge = Arc::new(NodeJsBridge::new(NodeJsBridgeConfig {
            frozen_after: Duration::from_secs(3),
            ..NodeJsBridgeConfig::default()
        }));
        let blocking = Self { bridge, directory: probe_dir(label) };
        blocking.activate("blocks", BLOCKS).await;
        blocking
    }

    async fn activate(&self, id: &str, source: &str) {
        let file = self.directory.join(format!("{id}.mjs"));
        fs::write(&file, source).unwrap();
        let spec = JsPluginSpec::new(id, file.to_string_lossy().into_owned());
        self.bridge.activate_plugin(&spec, &EvalScope::new()).await.unwrap();
    }

    async fn block(&self, ms: u64) -> Result<Value, String> {
        let params = json!({ "name": "probe/block", "input": ms, "fallback": null });
        let answer = self.bridge.call_worker_with_timeout("invokeWaterfall", params, None).await;
        answer.map(|answer| answer.result).map_err(|error| error.to_string())
    }

    async fn end(self) {
        self.bridge.shutdown().await.unwrap();
        fs::remove_dir_all(self.directory).unwrap();
    }
}

fn limited<T>(future: impl Future<Output = T>) -> time::Timeout<impl Future<Output = T>> {
    time::timeout(Duration::from_secs(20), future)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_answers_nothing_is_replaced() {
    let f = Blocking::new("frozen").await;
    let generation = f.bridge.worker_generation();
    let error = limited(f.block(600_000)).await.expect("a call into a frozen worker ends").unwrap_err();
    assert!(error.contains("stopped responding"), "{error}");
    assert_ne!(f.bridge.worker_generation(), generation, "its run is over");
    f.activate("blocks", BLOCKS).await;
    assert_eq!(f.block(1).await, Ok(json!(1)), "the next worker answers");
    f.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_input_pipe_holds_up_no_caller_and_keeps_no_core_busy() {
    isolated("frozen::a_full_input_pipe_holds_up_no_caller_and_keeps_no_core_busy", async {
        let f = Blocking::new("full-pipe").await;
        let big = json!({ "text": "x".repeat(4 * 1024 * 1024) });
        let used = || {
            // SAFETY: `getrusage` fills the zeroed struct it is given.
            let usage = unsafe {
                let mut usage = std::mem::zeroed::<libc::rusage>();
                libc::getrusage(libc::RUSAGE_SELF, &mut usage);
                usage
            };
            [usage.ru_utime, usage.ru_stime].iter().map(|at| at.tv_sec as f64 + at.tv_usec as f64 / 1e6).sum::<f64>()
        };
        let (blocked, pushed, called, busy) = dsh_prelude::tokio::join!(
            limited(f.block(600_000)),
            async {
                time::sleep(Duration::from_millis(200)).await;
                limited(f.bridge.push_event("probe/big", big)).await
            },
            async {
                time::sleep(Duration::from_millis(300)).await;
                limited(f.bridge.call_worker("idleCensus", json!({}))).await
            },
            async {
                time::sleep(Duration::from_millis(400)).await;
                let before = used();
                time::sleep(Duration::from_millis(500)).await;
                used() - before
            },
        );
        assert!(blocked.expect("the blocked call ends").is_err());
        pushed.expect("an event does not wait for a frozen worker");
        assert!(called.expect("nor does a call").is_err());
        assert!(busy < 0.25, "waiting for the pipe took {busy} s of 0.5 s");
        f.end().await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_that_gives_up_does_not_hide_the_exit() {
    let f = Blocking::new("given-up").await;
    let generation = f.bridge.worker_generation();
    let pending = f.bridge.worker.lock().await.as_ref().unwrap().pending.clone();
    // Polled once, which ends the process, then dropped while that takes effect.
    let mut retire = Box::pin(f.bridge.retire(&pending));
    let _ = std::future::poll_fn(|context| std::task::Poll::Ready(retire.as_mut().poll(context).is_ready())).await;
    drop(retire);
    assert_ne!(f.bridge.worker_generation(), generation, "its run is over");
    f.activate("blocks", BLOCKS).await;
    assert_eq!(f.block(1).await, Ok(json!(1)), "the next worker answers");
    f.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_or_waiting_worker_is_kept() {
    let f = Blocking::new("busy").await;
    let generation = f.bridge.worker_generation();
    for _ in 0..4 {
        assert_eq!(f.block(600).await, Ok(json!(600)), "blocks for less than the limit");
    }
    f.activate("slow", "export const apply = () => new Promise((resolve) => setTimeout(resolve, 8000));").await;
    assert_eq!(f.bridge.worker_generation(), generation, "one worker ran all of it");
    f.end().await;
}
