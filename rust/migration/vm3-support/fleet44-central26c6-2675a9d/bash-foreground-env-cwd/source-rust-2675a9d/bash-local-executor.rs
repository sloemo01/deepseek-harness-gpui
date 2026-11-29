# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/shell/bash-local/src/units/u110b/executor.rs lines 1-340
     1	use super::config::{
     2	    BashError, Config, MAX_TIMER_DELAY_MS, assert_positive_finite, assert_serviceable_bash_config,
     3	    clamp_timeout, duration_from_ms,
     4	};
     5	use super::process::{
     6	    BashSpawnSpec, BashSubprocessProvider, LocalSubprocessProvider, OutputReader,
     7	};
     8	use super::types::{
     9	    CollectedOutput, ENV_OVERRIDES, Environment, OutputRead, ShellExecRequest, ShellExecSpec,
    10	    ShellExpiryPolicy, ShellProcessRead, ShellProcessStatus, ShellRunResult, SubprocessOutcome,
    11	};
    12	use dsh_prelude::tokio;
    13	use dsh_subprocess_subprocess::CancellationToken;
    14	use std::ffi::OsString;
    15	use std::future::Future;
    16	use std::path::PathBuf;
    17	use std::sync::{Arc, Mutex};
    18	
    19	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
    20	enum DeadlineCause {
    21	    TimedOut,
    22	    Aborted,
    23	}
    24	
    25	/// Fused caller-cancellation/executor-timeout signal. The first cause is
    26	/// retained even when the process or provider outlives the termination grace.
    27	#[derive(Clone)]
    28	struct FusedDeadline {
    29	    token: CancellationToken,
    30	    external: Option<CancellationToken>,
    31	    cause: Arc<Mutex<Option<DeadlineCause>>>,
    32	    timer: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
    33	    policy: ShellExpiryPolicy,
    34	}
    35	
    36	impl FusedDeadline {
    37	    fn arm(spec: &ShellExecSpec) -> Result<Self, BashError> {
    38	        if spec.on_expiry == ShellExpiryPolicy::None {
    39	            return Ok(Self {
    40	                token: spec.signal.clone().unwrap_or_default(),
    41	                external: spec.signal.clone(),
    42	                cause: Arc::new(Mutex::new(None)),
    43	                timer: Arc::new(Mutex::new(None)),
    44	                policy: spec.on_expiry,
    45	            });
    46	        }
    47	        if !spec.timeout_ms.is_finite()
    48	            || spec.timeout_ms <= 0.0
    49	            || spec.timeout_ms > MAX_TIMER_DELAY_MS
    50	        {
    51	            return Err(BashError::new(format!(
    52	                "deadline timeoutMs must be a positive finite number no greater than {}",
    53	                MAX_TIMER_DELAY_MS as u64
    54	            )));
    55	        }
    56	        let token = CancellationToken::default();
    57	        let cause = Arc::new(Mutex::new(None));
    58	        let timer = {
    59	            let token = token.clone();
    60	            let cause = cause.clone();
    61	            let external = spec.signal.clone();
    62	            let timeout = duration_from_ms(spec.timeout_ms);
    63	            tokio::spawn(async move {
    64	                let external_wait = async {
    65	                    match external {
    66	                        Some(signal) => signal.cancelled().await,
    67	                        None => std::future::pending().await,
    68	                    }
    69	                };
    70	                tokio::pin!(external_wait);
    71	                let winner = tokio::select! {
    72	                    _ = &mut external_wait => DeadlineCause::Aborted,
    73	                    _ = tokio::time::sleep(timeout) => DeadlineCause::TimedOut,
    74	                };
    75	                *cause.lock().expect("deadline cause poisoned") = Some(winner);
    76	                token.cancel();
    77	            })
    78	        };
    79	        Ok(Self {
    80	            token,
    81	            external: spec.signal.clone(),
    82	            cause,
    83	            timer: Arc::new(Mutex::new(Some(timer))),
    84	            policy: spec.on_expiry,
    85	        })
    86	    }
    87	
    88	    fn disarm(&self) {
    89	        if let Some(timer) = self.timer.lock().expect("deadline timer poisoned").take() {
    90	            timer.abort();
    91	        }
    92	    }
    93	
    94	    fn timed_out(&self) -> bool {
    95	        *self.cause.lock().expect("deadline cause poisoned") == Some(DeadlineCause::TimedOut)
    96	    }
    97	
    98	    fn classify(&self) -> (bool, bool) {
    99	        if self.policy == ShellExpiryPolicy::None {
   100	            return (
   101	                false,
   102	                self.external
   103	                    .as_ref()
   104	                    .is_some_and(|signal| signal.cancelled_at().is_some()),
   105	            );
   106	        }
   107	        match *self.cause.lock().expect("deadline cause poisoned") {
   108	            Some(DeadlineCause::TimedOut) => (true, false),
   109	            Some(DeadlineCause::Aborted) => (false, true),
   110	            None => (false, false),
   111	        }
   112	    }
   113	}
   114	
   115	/// Project a settled collect-mode reader into the final output shape.
   116	pub fn final_output(reader: &OutputReader) -> CollectedOutput {
   117	    let read = reader.read_from(0);
   118	    CollectedOutput {
   119	        text: read.text,
   120	        truncated: read.lossy,
   121	        spill_path: read.spill_path,
   122	    }
   123	}
   124	
   125	#[derive(Debug, Clone)]
   126	struct ProviderFailure {
   127	    error: BashError,
   128	    note: String,
   129	}
   130	
   131	#[derive(Debug)]
   132	struct ExecutionState {
   133	    status: ShellProcessStatus,
   134	    exit_code: Option<i32>,
   135	    signal: Option<i32>,
   136	    stdout_offset: u64,
   137	    stderr_offset: u64,
   138	    provider_failure: Option<ProviderFailure>,
   139	    provider_failure_reported: bool,
   140	}
   141	
   142	struct ExecutionInner {
   143	    state: Mutex<ExecutionState>,
   144	    stdout: OutputReader,
   145	    stderr: OutputReader,
   146	    terminator: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
   147	    done_sender: tokio::sync::watch::Sender<bool>,
   148	}
   149	
   150	/// Live shell process handle. The handle is cloneable; clones share the same
   151	/// process state and consuming read cursor.
   152	pub struct ShellExecution {
   153	    inner: Arc<ExecutionInner>,
   154	    deadline: FusedDeadline,
   155	    timeout_ms: f64,
   156	}
   157	
   158	impl Clone for ShellExecution {
   159	    fn clone(&self) -> Self {
   160	        Self {
   161	            inner: self.inner.clone(),
   162	            deadline: self.deadline.clone(),
   163	            timeout_ms: self.timeout_ms,
   164	        }
   165	    }
   166	}
   167	
   168	/// Non-consuming readers over captured stdout/stderr.
   169	pub struct ShellObservedStreams {
   170	    pub stdout: OutputReader,
   171	    pub stderr: OutputReader,
   172	}
   173	
   174	impl ShellExecution {
   175	    pub fn status(&self) -> ShellProcessStatus {
   176	        self.inner
   177	            .state
   178	            .lock()
   179	            .expect("shell execution poisoned")
   180	            .status
   181	    }
   182	
   183	    pub fn exit_code(&self) -> Option<i32> {
   184	        self.inner
   185	            .state
   186	            .lock()
   187	            .expect("shell execution poisoned")
   188	            .exit_code
   189	    }
   190	
   191	    pub fn signal(&self) -> Option<i32> {
   192	        self.inner
   193	            .state
   194	            .lock()
   195	            .expect("shell execution poisoned")
   196	            .signal
   197	    }
   198	
   199	    /// Wait for process settlement. This wait never fails: provider failures
   200	    /// settle the process as killed and are carried by `result()`.
   201	    pub async fn done(&self) {
   202	        let mut receiver = self.inner.done_sender.subscribe();
   203	        loop {
   204	            if *receiver.borrow() {
   205	                return;
   206	            }
   207	            if receiver.changed().await.is_err() {
   208	                return;
   209	            }
   210	        }
   211	    }
   212	
   213	    pub fn observed(&self) -> ShellObservedStreams {
   214	        ShellObservedStreams {
   215	            stdout: self.inner.stdout.clone(),
   216	            stderr: self.observed_stderr(),
   217	        }
   218	    }
   219	
   220	    fn observed_stderr(&self) -> OutputReader {
   221	        let inner = self.inner.clone();
   222	        let collected = self.inner.stderr.clone();
   223	        OutputReader::new(move |from_byte| {
   224	            let failure = inner
   225	                .state
   226	                .lock()
   227	                .expect("shell execution poisoned")
   228	                .provider_failure
   229	                .clone();
   230	            if let Some(failure) = failure {
   231	                let note = failure.note.as_bytes();
   232	                let start = (from_byte as usize).min(note.len());
   233	                return OutputRead {
   234	                    text: String::from_utf8_lossy(&note[start..]).into_owned(),
   235	                    next_offset: note.len() as u64,
   236	                    lossy: false,
   237	                    spill_path: None,
   238	                };
   239	            }
   240	            collected.read_from(from_byte)
   241	        })
   242	    }
   243	
   244	    /// Consuming incremental read. Stderr is folded into the stdout delta under
   245	    /// the exact `[stderr]` section contract of the TypeScript executor.
   246	    pub fn read_output(&self) -> ShellProcessRead {
   247	        let (out, err, provider_failure) = {
   248	            let mut state = self.inner.state.lock().expect("shell execution poisoned");
   249	            let out = self.inner.stdout.read_from(state.stdout_offset);
   250	            let err = self.inner.stderr.read_from(state.stderr_offset);
   251	            state.stdout_offset = out.next_offset;
   252	            state.stderr_offset = err.next_offset;
   253	            let provider_failure = if state.provider_failure_reported {
   254	                String::new()
   255	            } else {
   256	                let note = state
   257	                    .provider_failure
   258	                    .as_ref()
   259	                    .map_or_else(String::new, |failure| failure.note.clone());
   260	                if !note.is_empty() {
   261	                    state.provider_failure_reported = true;
   262	                }
   263	                note
   264	            };
   265	            (out, err, provider_failure)
   266	        };
   267	
   268	        let failure_separator = if !err.text.is_empty() && !err.text.ends_with('\n') {
   269	            "\n"
   270	        } else {
   271	            ""
   272	        };
   273	        let err_text = if provider_failure.is_empty() {
   274	            err.text
   275	        } else {
   276	            format!("{}{failure_separator}{provider_failure}", err.text)
   277	        };
   278	        let separator = if !out.text.is_empty() && !out.text.ends_with('\n') {
   279	            "\n"
   280	        } else {
   281	            ""
   282	        };
   283	        let delta = if err_text.is_empty() {
   284	            out.text
   285	        } else {
   286	            format!("{}{separator}[stderr]\n{err_text}", out.text)
   287	        };
   288	        ShellProcessRead {
   289	            delta,
   290	            lossy: out.lossy || err.lossy,
   291	            stdout_spill_path: out.spill_path,
   292	            stderr_spill_path: err.spill_path,
   293	        }
   294	    }
   295	
   296	    /// Terminate the provider-managed range. Returns false after settlement;
   297	    /// repeated calls while the first termination is still underway are idempotent.
   298	    pub fn kill(&self) -> bool {
   299	        {
   300	            let mut state = self.inner.state.lock().expect("shell execution poisoned");
   301	            if state.status != ShellProcessStatus::Running {
   302	                return false;
   303	            }
   304	            state.status = ShellProcessStatus::Killed;
   305	        }
   306	        if let Some(terminate) = self
   307	            .inner
   308	            .terminator
   309	            .lock()
   310	            .expect("shell execution poisoned")
   311	            .as_ref()
   312	        {
   313	            terminate();
   314	        }
   315	        true
   316	    }
   317	
   318	    /// Final foreground projection. Only infrastructure failure rejects;
   319	    /// exit, timeout, abort, and manual kill outcomes resolve descriptively.
   320	    pub async fn result(&self) -> Result<ShellRunResult, BashError> {
   321	        self.done().await;
   322	        let failure = self
   323	            .inner
   324	            .state
   325	            .lock()
   326	            .expect("shell execution poisoned")
   327	            .provider_failure
   328	            .clone();
   329	        if let Some(failure) = failure {
   330	            return Err(failure.error);
   331	        }
   332	        let state = self.inner.state.lock().expect("shell execution poisoned");
   333	        let (timed_out, aborted) = self.deadline.classify();
   334	        Ok(ShellRunResult {
   335	            exit_code: state.exit_code,
   336	            signal: state.signal,
   337	            timed_out,
   338	            aborted,
   339	            timeout_ms: self.timeout_ms,
   340	            stdout: final_output(&self.inner.stdout),
