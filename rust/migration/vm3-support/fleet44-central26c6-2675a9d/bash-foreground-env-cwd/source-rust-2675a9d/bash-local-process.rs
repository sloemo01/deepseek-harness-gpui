# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/shell/bash-local/src/units/u110b/process.rs lines 1-180
     1	use super::config::{BashError, MAX_TIMER_DELAY_MS, errno_code};
     2	use super::types::{Environment, OutputRead, SubprocessOutcome};
     3	use dsh_prelude::tokio;
     4	use dsh_prelude::uuid;
     5	use dsh_subprocess_subprocess::CancellationToken;
     6	use dsh_subprocess_subprocess::units::u111c::{merge_child_env, scrubbed_parent_env};
     7	use dsh_subprocess_subprocess_local::units::u104a::{OutputCollector, SpillOptions};
     8	use std::ffi::OsString;
     9	use std::fs;
    10	use std::future::Future;
    11	use std::io;
    12	use std::path::PathBuf;
    13	use std::pin::Pin;
    14	use std::process::Stdio;
    15	use std::sync::atomic::{AtomicBool, Ordering};
    16	use std::sync::{Arc, Mutex};
    17	use std::time::Duration;
    18	use tokio::io::{AsyncReadExt, AsyncWriteExt};
    19	use tokio::process::{Child, Command};
    20	use tokio::sync::Notify;
    21	use tokio::task::JoinSet;
    22	
    23	const CHUNK_SIZE: usize = 8192;
    24	const WAIT_TICK: Duration = Duration::from_millis(15);
    25	
    26	/// Offset reader over one captured stream. Clones are independent handles to
    27	/// the same underlying collector, as in the TypeScript subprocess seam.
    28	#[derive(Clone)]
    29	pub struct OutputReader {
    30	    read: Arc<dyn Fn(u64) -> OutputRead + Send + Sync>,
    31	}
    32	
    33	impl OutputReader {
    34	    pub fn new(read: impl Fn(u64) -> OutputRead + Send + Sync + 'static) -> Self {
    35	        Self {
    36	            read: Arc::new(read),
    37	        }
    38	    }
    39	
    40	    pub fn read_from(&self, from_byte: u64) -> OutputRead {
    41	        (self.read)(from_byte)
    42	    }
    43	
    44	    pub fn empty() -> Self {
    45	        Self::new(|_| OutputRead::default())
    46	    }
    47	}
    48	
    49	impl std::fmt::Debug for OutputReader {
    50	    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    51	        f.debug_struct("OutputReader").finish_non_exhaustive()
    52	    }
    53	}
    54	
    55	struct CollectedStream {
    56	    collector: OutputCollector,
    57	    spill: SpillOptions,
    58	}
    59	
    60	type SharedStream = Arc<Mutex<CollectedStream>>;
    61	
    62	fn bytes_to_string(bytes: &[u8]) -> String {
    63	    String::from_utf8_lossy(bytes).into_owned()
    64	}
    65	
    66	fn positive_bytes(value: f64) -> usize {
    67	    if value >= usize::MAX as f64 {
    68	        usize::MAX
    69	    } else {
    70	        value as usize
    71	    }
    72	}
    73	
    74	fn collected_stream(
    75	    max_bytes: f64,
    76	    spill_max_bytes: f64,
    77	    label: &'static str,
    78	    spill_dir: PathBuf,
    79	) -> (OutputReader, SharedStream) {
    80	    let state = Arc::new(Mutex::new(CollectedStream {
    81	        collector: OutputCollector::new(positive_bytes(max_bytes), label),
    82	        spill: SpillOptions {
    83	            max_bytes: spill_max_bytes as u64,
    84	            dir: spill_dir,
    85	            on_failure: Box::new(move |error, label| {
    86	                eprintln!(
    87	                    "dsh-subprocess-local: {label} spill failed; only the in-memory tail is retained: {error}"
    88	                );
    89	            }),
    90	        },
    91	    }));
    92	    let reader_state = state.clone();
    93	    let reader = OutputReader::new(move |from_byte| {
    94	        let read = reader_state
    95	            .lock()
    96	            .expect("output collector poisoned")
    97	            .collector
    98	            .read_from(from_byte);
    99	        OutputRead {
   100	            text: bytes_to_string(&read.bytes),
   101	            next_offset: read.next_offset,
   102	            lossy: read.lossy,
   103	            spill_path: read.spill_path,
   104	        }
   105	    });
   106	    (reader, state)
   107	}
   108	
   109	fn push_output(state: &SharedStream, chunk: &[u8]) {
   110	    let mut guard = state.lock().expect("output collector poisoned");
   111	    let stream = &mut *guard;
   112	    stream.collector.push(chunk, Some(&mut stream.spill));
   113	}
   114	
   115	fn seal_output(state: &SharedStream) {
   116	    state
   117	        .lock()
   118	        .expect("output collector poisoned")
   119	        .collector
   120	        .seal();
   121	}
   122	
   123	/// Fully specified spawn request used by the local bash executor's
   124	/// subprocess provider boundary.
   125	#[derive(Debug, Clone)]
   126	pub struct BashSpawnSpec {
   127	    pub argv: Vec<OsString>,
   128	    pub cwd: PathBuf,
   129	    pub stdin: Option<Vec<u8>>,
   130	    pub stdout_max_bytes: f64,
   131	    pub stderr_max_bytes: f64,
   132	    pub max_spill_bytes: f64,
   133	    pub grace: Duration,
   134	    pub cancellation: CancellationToken,
   135	    pub env: Environment,
   136	}
   137	
   138	pub type DoneFuture = Pin<Box<dyn Future<Output = Result<SubprocessOutcome, BashError>> + Send>>;
   139	
   140	/// One live provider-managed process range.
   141	pub struct SubprocessHandle {
   142	    pub stdout: OutputReader,
   143	    pub stderr: OutputReader,
   144	    pub done: DoneFuture,
   145	    terminate: Arc<dyn Fn() + Send + Sync>,
   146	}
   147	
   148	impl SubprocessHandle {
   149	    pub fn new(
   150	        stdout: OutputReader,
   151	        stderr: OutputReader,
   152	        done: DoneFuture,
   153	        terminate: Arc<dyn Fn() + Send + Sync>,
   154	    ) -> Self {
   155	        Self {
   156	            stdout,
   157	            stderr,
   158	            done,
   159	            terminate,
   160	        }
   161	    }
   162	
   163	    pub fn terminate(&self) {
   164	        (self.terminate)()
   165	    }
   166	
   167	    pub fn terminator(&self) -> Arc<dyn Fn() + Send + Sync> {
   168	        self.terminate.clone()
   169	    }
   170	}
   171	
   172	/// Object-safe subprocess provider seam used by `LocalBashExecutor`.
   173	pub trait BashSubprocessProvider: Send + Sync {
   174	    fn spawn(&self, spec: BashSpawnSpec) -> Result<SubprocessHandle, BashError>;
   175	}
   176	
   177	#[derive(Debug)]
   178	struct Termination {
   179	    requested: AtomicBool,
   180	    notify: Notify,
