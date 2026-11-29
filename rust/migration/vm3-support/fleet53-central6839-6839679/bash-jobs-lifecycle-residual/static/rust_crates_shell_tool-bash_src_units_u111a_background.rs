     1	//! Generic-job adaptation for bash process handles: the terminal outcome the
     2	//! registry records, the pull sources it pumps, and the ring read a
     3	//! foreground call renders when it stops waiting.
     4	//!
     5	//! Port of `packages/shell/tool-bash/src/background.ts`. The process face is
     6	//! a narrow facade over the oracle `ShellProcess` surface this module reads;
     7	//! the integration layer binds it to a live executor handle.
     8	//!
     9	//! Memory decisions: the adaptation holds constant state per job — one
    10	//! shared `ProcessJobState` (three small fields) and two boxed pull sources;
    11	//! output volume is bounded downstream by the registry ring caps, never
    12	//! accumulated here. The completion task is exactly one spawned future whose
    13	//! RAII drop releases the process face and closure captures; cancellation is
    14	//! idempotent and allocation-free after the first call.
    15	
    16	use std::future::Future;
    17	use std::sync::atomic::{AtomicBool, Ordering};
    18	use std::sync::{Arc, Mutex};
    19	
    20	use dsh_jobs_jobs::units::u042b::{JobChannel, JobChunk, JobOutcome, JobOutcomeStatus, JobSourceRead};
    21	use dsh_subprocess_subprocess::CancellationToken;
    22	
    23	use super::{escalation_hint_marker, sandbox_denial_marker};
    24	
    25	/// Process lifecycle states the oracle `ShellProcess` reports.
    26	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
    27	pub enum ProcessLifecycle {
    28	    Running,
    29	    Completed,
    30	    Killed,
    31	}
    32	
    33	/// Sandbox facts worth the terminal detail, stamped once a confined process
    34	/// settles. Mirrors the oracle `ShellSandboxInfo` fields the adaptation reads.
    35	#[derive(Debug, Clone, PartialEq, Eq)]
    36	pub struct ProcessSandboxFacts {
    37	    pub mode: String,
    38	    pub denied: bool,
    39	    pub runner_failed: bool,
    40	}
    41	
    42	/// Non-consuming offset reader over one captured stream. A read before the
    43	/// spawn yields nothing, exactly as the oracle lazy binding does.
    44	#[derive(Clone)]
    45	pub struct ObservedStreamReader(pub Arc<dyn Fn(u64) -> JobSourceRead + Send + Sync>);
    46	
    47	impl ObservedStreamReader {
    48	    pub fn new(read: impl Fn(u64) -> JobSourceRead + Send + Sync + 'static) -> Self {
    49	        Self(Arc::new(read))
    50	    }
    51	
    52	    pub fn read_from(&self, from_byte: u64) -> JobSourceRead {
    53	        (self.0)(from_byte)
    54	    }
    55	}
    56	
    57	/// Both captured streams a background process exposes, stdout first.
    58	#[derive(Clone)]
    59	pub struct ObservedStreams {
    60	    pub stdout: ObservedStreamReader,
    61	    pub stderr: ObservedStreamReader,
    62	}
    63	
    64	/// The oracle `ShellProcess` surface the background adaptation reads. The
    65	/// integration layer implements it over a live execution handle; `kill` is
    66	/// idempotent and reports whether the range had not already finished.
    67	pub trait ShellProcessFace: Send + Sync {
    68	    fn lifecycle(&self) -> ProcessLifecycle;
    69	    /// Exit code once finished (`None` = killed by signal / still running).
    70	    fn exit_code(&self) -> Option<i32>;
    71	    /// Terminating signal name (`"SIGTERM"`, …) when signal-killed.
    72	    fn signal_name(&self) -> Option<String>;
    73	    /// Settled sandbox facts, when this was a confined process.
    74	    fn sandbox(&self) -> Option<ProcessSandboxFacts>;
    75	    /// Non-consuming readers over the same captured streams.
    76	    fn observed(&self) -> ObservedStreams;
    77	    /// Resolves when the underlying process settles. The oracle `done` never
    78	    /// rejects — a provider rejection settles as `killed` with the error on
    79	    /// stderr — so `Err` here is a facade violation the adaptation reports
    80	    /// as a failed job rather than a process outcome.
    81	    fn done(&self) -> std::pin::Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
    82	    /// Terminate the provider-managed range; idempotent.
    83	    fn kill(&self) -> bool;
    84	}
    85	
    86	/// Sandbox facts worth the terminal detail: a runner that never ran the
    87	/// command, or a denial (with the escalation hint this composition offers).
    88	/// Markers are ordered oldest first.
    89	pub fn sandbox_notes(
    90	    sandbox: Option<&ProcessSandboxFacts>,
    91	    escalation_modes: &[&str],
    92	) -> Vec<String> {
    93	    let Some(sandbox) = sandbox else {
    94	        return Vec::new();
    95	    };
    96	    if sandbox.runner_failed {
    97	        return vec![format!(
    98	            "[sandbox: the sandbox runner itself failed under {} mode — the command did not run; this is a sandbox problem, not a command failure]",
    99	            sandbox.mode
   100	        )];
   101	    }
   102	    if sandbox.denied {
   103	        let mut notes = vec![sandbox_denial_marker(&sandbox.mode)];
   104	        if !escalation_modes.is_empty() {
   105	            notes.push(escalation_hint_marker("command"));
   106	        }
   107	        return notes;
   108	    }
   109	    Vec::new()
   110	}
   111	
   112	/// Map a settled background process onto the generic job-outcome vocabulary:
   113	/// `killed` stays `killed` (detail: the signal when one is known), everything
   114	/// else is `completed` with the exit code as detail. A nonzero command exit
   115	/// is reported, not failed, exactly like the foreground rendering. Sandbox
   116	/// facts join the detail, since a job's terminal reason is the one line
   117	/// every reader shows.
   118	pub fn process_outcome(
   119	    process: &dyn ShellProcessFace,
   120	    escalation_modes: &[&str],
   121	) -> JobOutcome {
   122	    let base = if process.lifecycle() == ProcessLifecycle::Killed {
   123	        JobOutcome {
   124	            status: JobOutcomeStatus::Killed,
   125	            detail: Some(match process.signal_name() {
   126	                Some(signal) => format!("signal: {signal}"),
   127	                None => "killed before exit".to_owned(),
   128	            }),
   129	            exit_code: None,
   130	            result: None,
   131	        }
   132	    } else {
   133	        let code = process.exit_code().unwrap_or(0);
   134	        JobOutcome {
   135	            status: JobOutcomeStatus::Completed,
   136	            detail: Some(format!("exit code: {code}")),
   137	            exit_code: Some(f64::from(code)),
   138	            result: None,
   139	        }
   140	    };
   141	    let notes = sandbox_notes(process.sandbox().as_ref(), escalation_modes);
   142	    if notes.is_empty() {
   143	        return base;
   144	    }
   145	    JobOutcome {
   146	        detail: Some(format!(
   147	            "{}; {}",
   148	            base.detail.expect("base outcome always details"),
   149	            notes.join(" ")
   150	        )),
   151	        ..base
   152	    }
   153	}
   154	
   155	/// One lazily bound pull source over a process stream. Reads before the
   156	/// spawn yield nothing; the pump keeps the model's consuming cursor
   157	/// untouched.
   158	struct ProcessStreamSource {
   159	    channel: JobChannel,
   160	    proc: Arc<dyn Fn() -> Option<ObservedStreams> + Send + Sync>,
   161	}
   162	
   163	impl dsh_jobs_jobs::units::u042b::JobOutputSource for ProcessStreamSource {
   164	    fn channel(&self) -> Option<JobChannel> {
   165	        Some(self.channel)
   166	    }
   167	
   168	    fn read(&self, from_byte: u64) -> JobSourceRead {
   169	        let Some(live) = (self.proc)() else {
   170	            return JobSourceRead {
   171	                text: String::new(),
   172	                next_offset: from_byte,
   173	                lossy: false,
   174	                spill_path: None,
   175	            };
   176	        };
   177	        let reader = match self.channel {
   178	            JobChannel::Stdout => live.stdout,
   179	            _ => live.stderr,
   180	        };
   181	        reader.read_from(from_byte)
   182	    }
   183	}
   184	
   185	/// The process's non-consuming stream readers as registry pull sources,
   186	/// stdout first. They bind lazily because the process is spawned inside the
   187	/// starter, after the registry admitted the job.
   188	pub fn process_sources(
   189	    proc: Arc<dyn Fn() -> Option<ObservedStreams> + Send + Sync>,
   190	) -> Vec<Box<dyn dsh_jobs_jobs::units::u042b::JobOutputSource>> {
   191	    vec![
   192	        Box::new(ProcessStreamSource {
   193	            channel: JobChannel::Stdout,
   194	            proc: proc.clone(),
   195	        }),
   196	        Box::new(ProcessStreamSource {
   197	            channel: JobChannel::Stderr,
   198	            proc,
   199	        }),
   200	    ]
   201	}
   202	
   203	/// The ring chunks of one consuming registry read as the shell tools render
   204	/// a process read: stdout chunks in order, then every stderr chunk in one
   205	/// `[stderr]` section, so the output a foreground call hands over when it
   206	/// stops waiting reads exactly like the `job_output` reads that follow it.
   207	pub fn ring_delta(chunks: &[JobChunk]) -> String {
   208	    let out: String = chunks
   209	        .iter()
   210	        .filter(|chunk| chunk.channel != Some(JobChannel::Stderr))
   211	        .map(|chunk| chunk.text.as_str())
   212	        .collect();
   213	    let err: String = chunks
   214	        .iter()
   215	        .filter(|chunk| chunk.channel == Some(JobChannel::Stderr))
   216	        .map(|chunk| chunk.text.as_str())
   217	        .collect();
   218	    let separator = if !out.is_empty() && !out.ends_with('\n') {
   219	        "\n"
   220	    } else {
   221	        ""
   222	    };
   223	    if err.is_empty() {
   224	        out
   225	    } else {
   226	        format!("{out}{separator}[stderr]\n{err}")
   227	    }
   228	}
   229	
   230	/// Shared state between the cancel hook and the completion future: the
   231	/// abort fact, the process once the spawn publishes it, and the original
   232	/// error of a job that failed before its process produced an outcome.
   233	struct ProcessJobState {
   234	    aborted: AtomicBool,
   235	    process: Mutex<Option<Arc<dyn ShellProcessFace>>>,
   236	    failure: Mutex<Option<Arc<dyn std::error::Error + Send + Sync>>>,
   237	}
   238	
   239	/// Job hooks plus the original error of a job that failed before its process
   240	/// produced an outcome. Mirrors the oracle `ProcessJobHooks`.
   241	pub struct ProcessJobHooks {
   242	    /// Request termination; synchronous and idempotent. A kill from outside
   243	    /// the call reaches the process here.
   244	    pub cancel: dsh_jobs_jobs::units::u042b::JobCancel,
   245	    /// Resolves with the terminal outcome after preparation and settlement.
   246	    pub done: dsh_jobs_jobs::units::u042b::JobDoneFuture,
   247	    failure: Arc<ProcessJobState>,
   248	}
   249	
   250	impl ProcessJobHooks {
   251	    /// The error that ended a `failed` job, kept with its class; `None` while
   252	    /// the job runs and for a completed or killed job.
   253	    pub fn failure(&self) -> Option<Arc<dyn std::error::Error + Send + Sync>> {
   254	        self.failure
   255	            .failure
   256	            .lock()
   257	            .expect("process job failure lock poisoned")
   258	            .clone()
   259	    }
   260	}
   261	
   262	/// Adapt asynchronous shell preparation after job admission without exposing
   263	/// a partial process.
   264	///
   265	/// `start` begins the process with job-owned cancellation; `outcome`
   266	/// projects the settled process into the job outcome. The returned hooks
   267	/// cancel like the oracle: the abort fact is recorded first, then a live
   268	/// process is killed, so a producer error leaves lifecycle state unchanged.
   269	pub fn process_job<S, Fut, E, O>(start: S, outcome: O) -> ProcessJobHooks
   270	where
   271	    S: FnOnce(CancellationToken) -> Fut + Send + 'static,
   272	    Fut: Future<Output = Result<Arc<dyn ShellProcessFace>, E>> + Send + 'static,
   273	    E: std::error::Error + Send + Sync + 'static,
   274	    O: FnOnce(&dyn ShellProcessFace) -> JobOutcome + Send + 'static,
   275	{
   276	    let state = Arc::new(ProcessJobState {
   277	        aborted: AtomicBool::new(false),
   278	        process: Mutex::new(None),
   279	        failure: Mutex::new(None),
   280	    });
   281	    let cancellation = CancellationToken::default();
   282	    let done_state = state.clone();
   283	    let done_cancellation = cancellation.clone();
   284	    // The oracle `done` is a running promise: preparation begins when the
   285	    // starter creates the hooks, not when a consumer first awaits. Spawn
   286	    // eagerly so a cancel lands on work that is genuinely in flight.
   287	    let preparation = async move {
   288	        let started = start(done_cancellation).await;
   289	        let process = match started {
   290	            Ok(process) => {
   291	                // Publishing the handle is what lets a cancel that already ran
   292	                // — or one landing during settlement — reach the process.
   293	                *done_state
   294	                    .process
   295	                    .lock()
   296	                    .expect("process job process lock poisoned") = Some(process.clone());
   297	                if done_state.aborted.load(Ordering::SeqCst) {
   298	                    process.kill();
   299	                }
   300	                process
   301	            }
   302	            Err(error) => {
   303	                // The oracle's catch: a kill that landed before the spawn
   304	                // finished classifies the settlement `killed` and records no
   305	                // failure; anything else is `failed` with its original error.
   306	                let killed = done_state.aborted.load(Ordering::SeqCst);
   307	                let detail = error.to_string();
   308	                if !killed {
   309	                    *done_state
   310	                        .failure
   311	                        .lock()
   312	                        .expect("process job failure lock poisoned") = Some(Arc::new(error));
   313	                }
   314	                return JobOutcome {
   315	                    status: if killed {
   316	                        JobOutcomeStatus::Killed
   317	                    } else {
   318	                        JobOutcomeStatus::Failed
   319	                    },
   320	                    detail: Some(detail),
   321	                    exit_code: None,
   322	                    result: None,
   323	                };
   324	            }
   325	        };
   326	        if let Err(error) = process.done().await {
   327	            // Facade violation (the oracle `done` never rejects): the process
   328	            // exists, so this is `failed` with the violation recorded.
   329	            *done_state
   330	                .failure
   331	                .lock()
   332	                .expect("process job failure lock poisoned") =
   333	                Some(Arc::new(std::io::Error::other(error.clone())));
   334	            return JobOutcome {
   335	                status: JobOutcomeStatus::Failed,
   336	                detail: Some(error),
   337	                exit_code: None,
   338	                result: None,
   339	            };
   340	        }
   341	        outcome(process.as_ref())
   342	    };
   343	    let join = dsh_prelude::tokio::spawn(preparation);
   344	    let done: dsh_jobs_jobs::units::u042b::JobDoneFuture = Box::pin(async move {
   345	        join.await.map_err(|error| {
   346	            Box::new(std::io::Error::other(format!("process job task failed: {error}")))
   347	                as dsh_jobs_jobs::units::u042b::JobBoxedError
   348	        })
   349	    });
   350	    let cancel_state = state.clone();
   351	    let cancel: dsh_jobs_jobs::units::u042b::JobCancel = Box::new(move |_reason| {
   352	        if cancel_state.aborted.swap(true, Ordering::SeqCst) {
   353	            return Ok::<(), dsh_jobs_jobs::units::u042b::JobBoxedError>(());
   354	        }
   355	        cancellation.cancel();
   356	        if let Some(process) = cancel_state
   357	            .process
   358	            .lock()
   359	            .expect("process job process lock poisoned")
   360	            .as_ref()
   361	        {
   362	            process.kill();
   363	        }
   364	        Ok(())
   365	    });
   366	    ProcessJobHooks {
   367	        cancel,
   368	        done,
   369	        failure: state,
   370	    }
   371	}
   372	
   373	#[cfg(test)]
   374	mod tests {
   375	    use super::*;
   376	
   377	    struct ScriptedProcess {
   378	        lifecycle: ProcessLifecycle,
   379	        exit_code: Option<i32>,
   380	        signal_name: Option<String>,
   381	        sandbox: Option<ProcessSandboxFacts>,
   382	        streams: ObservedStreams,
   383	        kills: Arc<Mutex<u32>>,
   384	    }
   385	
   386	    impl ShellProcessFace for ScriptedProcess {
   387	        fn lifecycle(&self) -> ProcessLifecycle {
   388	            self.lifecycle
   389	        }
   390	        fn exit_code(&self) -> Option<i32> {
   391	            self.exit_code
   392	        }
   393	        fn signal_name(&self) -> Option<String> {
   394	            self.signal_name.clone()
   395	        }
   396	        fn sandbox(&self) -> Option<ProcessSandboxFacts> {
   397	            self.sandbox.clone()
   398	        }
   399	        fn observed(&self) -> ObservedStreams {
   400	            self.streams.clone()
   401	        }
   402	        fn done(&self) -> std::pin::Pin<Box<dyn Future<Output = Result<(), String>> + Send>> {
   403	            Box::pin(async { Ok(()) })
   404	        }
   405	        fn kill(&self) -> bool {
   406	            *self.kills.lock().unwrap() += 1;
   407	            true
   408	        }
   409	    }
   410	
   411	    fn empty_streams() -> ObservedStreams {
   412	        ObservedStreams {
   413	            stdout: ObservedStreamReader::new(|from| JobSourceRead {
   414	                text: String::new(),
   415	                next_offset: from,
   416	                lossy: false,
   417	                spill_path: None,
   418	            }),
   419	            stderr: ObservedStreamReader::new(|from| JobSourceRead {
   420	                text: String::new(),
   421	                next_offset: from,
   422	                lossy: false,
   423	                spill_path: None,
   424	            }),
   425	        }
   426	    }
   427	
   428	    fn process(
   429	        lifecycle: ProcessLifecycle,
   430	        exit_code: Option<i32>,
   431	        signal_name: Option<&str>,
   432	        sandbox: Option<ProcessSandboxFacts>,
   433	    ) -> ScriptedProcess {
   434	        ScriptedProcess {
   435	            lifecycle,
   436	            exit_code,
   437	            signal_name: signal_name.map(str::to_owned),
   438	            sandbox,
   439	            streams: empty_streams(),
   440	            kills: Arc::new(Mutex::new(0)),
   441	        }
   442	    }
   443	
   444	    #[test]
   445	    fn completed_outcome_reports_exit_code() {
   446	        let proc = process(ProcessLifecycle::Completed, Some(0), None, None);
   447	        let outcome = process_outcome(&proc, &[]);
   448	        assert_eq!(outcome.status, JobOutcomeStatus::Completed);
   449	        assert_eq!(outcome.detail.as_deref(), Some("exit code: 0"));
   450	        assert_eq!(outcome.exit_code, Some(0.0));
   451	
   452	        let nonzero = process(ProcessLifecycle::Completed, Some(7), None, None);
   453	        let outcome = process_outcome(&nonzero, &[]);
   454	        assert_eq!(outcome.status, JobOutcomeStatus::Completed);
   455	        assert_eq!(outcome.detail.as_deref(), Some("exit code: 7"));
   456	        assert_eq!(outcome.exit_code, Some(7.0));
   457	    }
   458	
   459	    #[test]
   460	    fn killed_outcome_names_signal_or_bare_kill() {
   461	        let signaled = process(ProcessLifecycle::Killed, None, Some("SIGTERM"), None);
   462	        let outcome = process_outcome(&signaled, &[]);
   463	        assert_eq!(outcome.status, JobOutcomeStatus::Killed);
   464	        assert_eq!(outcome.detail.as_deref(), Some("signal: SIGTERM"));
   465	        assert_eq!(outcome.exit_code, None);
   466	
   467	        let bare = process(ProcessLifecycle::Killed, None, None, None);
   468	        let outcome = process_outcome(&bare, &[]);
   469	        assert_eq!(outcome.detail.as_deref(), Some("killed before exit"));
   470	    }
   471	
   472	    #[test]
   473	    fn sandbox_notes_join_the_detail() {
   474	        let denied = process(
   475	            ProcessLifecycle::Completed,
   476	            Some(1),
   477	            None,
   478	            Some(ProcessSandboxFacts {
   479	                mode: "read-only".to_owned(),
   480	                denied: true,
   481	                runner_failed: false,
   482	            }),
   483	        );
   484	        let outcome = process_outcome(&denied, &["workspace-write"]);
   485	        assert_eq!(
   486	            outcome.detail.as_deref(),
   487	            Some(
   488	                "exit code: 1; [sandbox: file access denied under read-only mode] [sandbox: escalation available — retry this exact command once with sandbox_permissions (the narrowest wider mode that suffices) + justification; the approval prompt asks the user]"
   489	            )
   490	        );
   491	        // Without advertised escalation the hint is absent.
   492	        let outcome = process_outcome(&denied, &[]);
   493	        assert_eq!(
   494	            outcome.detail.as_deref(),
   495	            Some("exit code: 1; [sandbox: file access denied under read-only mode]")
   496	        );
   497	
   498	        let runner = process(
   499	            ProcessLifecycle::Killed,
   500	            None,
   501	            None,
   502	            Some(ProcessSandboxFacts {
   503	                mode: "workspace-write".to_owned(),
   504	                denied: false,
   505	                runner_failed: true,
   506	            }),
   507	        );
   508	        let outcome = process_outcome(&runner, &["danger-full-access"]);
   509	        assert_eq!(
   510	            outcome.detail.as_deref(),
   511	            Some(
   512	                "killed before exit; [sandbox: the sandbox runner itself failed under workspace-write mode — the command did not run; this is a sandbox problem, not a command failure]"
   513	            )
   514	        );
   515	    }
   516	
   517	    #[test]
   518	    fn sources_yield_nothing_before_spawn_then_forward_reads() {
   519	        let streams = Arc::new(Mutex::new(None));
   520	        let reader = streams.clone();
   521	        let proc: Arc<dyn Fn() -> Option<ObservedStreams> + Send + Sync> =
   522	            Arc::new(move || reader.lock().unwrap().clone());
   523	        let sources = process_sources(proc);
   524	        assert_eq!(sources.len(), 2);
   525	        assert_eq!(sources[0].channel(), Some(JobChannel::Stdout));
   526	        assert_eq!(sources[1].channel(), Some(JobChannel::Stderr));
   527	        let early = sources[0].read(12);
   528	        assert_eq!(early.text, "");
   529	        assert_eq!(early.next_offset, 12);
   530	        assert!(!early.lossy);
   531	
   532	        *streams.lock().unwrap() = Some(ObservedStreams {
   533	            stdout: ObservedStreamReader::new(|from| JobSourceRead {
   534	                text: "out".to_owned(),
   535	                next_offset: from + 3,
   536	                lossy: false,
   537	                spill_path: Some("/tmp/stdout-spill".to_owned()),
   538	            }),
   539	            stderr: ObservedStreamReader::new(|from| JobSourceRead {
   540	                text: "err".to_owned(),
   541	                next_offset: from + 3,
   542	                lossy: true,
   543	                spill_path: None,
   544	            }),
   545	        });
   546	        let stdout = sources[0].read(0);
   547	        assert_eq!(stdout.text, "out");
   548	        assert_eq!(stdout.spill_path.as_deref(), Some("/tmp/stdout-spill"));
   549	        let stderr = sources[1].read(4);
   550	        assert_eq!(stderr.text, "err");
   551	        assert!(stderr.lossy);
   552	        assert_eq!(stderr.next_offset, 7);
   553	    }
   554	
   555	    /// Controllable process for the process_job lifecycle tests: `done`
   556	    /// parks on the receiver until the test settles or kills it.
   557	    struct LiveProcess {
   558	        streams: ObservedStreams,
   559	        kills: Arc<Mutex<u32>>,
   560	        done_rx: Arc<Mutex<Option<dsh_prelude::tokio::sync::oneshot::Receiver<()>>>>,
   561	        exit_code: Option<i32>,
   562	    }
   563	
   564	    impl ShellProcessFace for LiveProcess {
   565	        fn lifecycle(&self) -> ProcessLifecycle {
   566	            if self.kills.lock().unwrap().gt(&0) {
   567	                ProcessLifecycle::Killed
   568	            } else {
   569	                ProcessLifecycle::Completed
   570	            }
   571	        }
   572	        fn exit_code(&self) -> Option<i32> {
   573	            self.exit_code
   574	        }
   575	        fn signal_name(&self) -> Option<String> {
   576	            self.kills
   577	                .lock()
   578	                .unwrap()
   579	                .gt(&0)
   580	                .then(|| "SIGTERM".to_owned())
   581	        }
   582	        fn sandbox(&self) -> Option<ProcessSandboxFacts> {
   583	            None
   584	        }
   585	        fn observed(&self) -> ObservedStreams {
   586	            self.streams.clone()
   587	        }
   588	        fn done(&self) -> std::pin::Pin<Box<dyn Future<Output = Result<(), String>> + Send>> {
   589	            let receiver = self
   590	                .done_rx
   591	                .lock()
   592	                .unwrap()
   593	                .take()
   594	                .expect("done awaited once");
   595	            Box::pin(async move {
   596	                let _ = receiver.await;
   597	                Ok(())
   598	            })
   599	        }
   600	        fn kill(&self) -> bool {
   601	            *self.kills.lock().unwrap() += 1;
   602	            true
   603	        }
   604	    }
   605	
   606	    fn live_process() -> (
   607	        Arc<LiveProcess>,
   608	        dsh_prelude::tokio::sync::oneshot::Sender<()>,
   609	    ) {
   610	        let (settle_tx, settle_rx) = dsh_prelude::tokio::sync::oneshot::channel();
   611	        (
   612	            Arc::new(LiveProcess {
   613	                streams: empty_streams(),
   614	                kills: Arc::new(Mutex::new(0)),
   615	                done_rx: Arc::new(Mutex::new(Some(settle_rx))),
   616	                exit_code: Some(0),
   617	            }),
   618	            settle_tx,
   619	        )
   620	    }
   621	
   622	    #[tokio::test]
   623	    async fn cancel_before_spawn_completion_kills_once_started() {
   624	        let (process, settle) = live_process();
   625	        let killed_flag = process.kills.clone();
   626	        let started = process.clone();
   627	        let hooks = process_job(
   628	            move |_signal| async move { Ok::<Arc<dyn ShellProcessFace>, std::io::Error>(started) },
   629	            |process| process_outcome(process, &[]),
   630	        );
   631	        let failure_state = hooks.failure.clone();
   632	        let mut hooks = hooks;
   633	        (hooks.cancel)(Some("cancelled by the user".to_owned())).unwrap();
   634	        // Idempotent: a repeated cancel is a no-op success.
   635	        (hooks.cancel)(None).unwrap();
   636	        // The abort preceded the spawn's completion, so the continuation kills.
   637	        settle.send(()).unwrap();
   638	        let outcome = hooks.done.await.unwrap();
   639	        // The oracle kill path is idempotent: exactly one of the cancel hook
   640	        // or the post-spawn abort check may fire, or both, never zero.
   641	        assert!(*killed_flag.lock().unwrap() >= 1);
   642	        assert_eq!(outcome.status, JobOutcomeStatus::Killed);
   643	        assert_eq!(outcome.detail.as_deref(), Some("signal: SIGTERM"));
   644	        assert!(failure_state.failure.lock().unwrap().is_none());
   645	    }
   646	
   647	    #[tokio::test]
   648	    async fn cancel_during_settlement_reaches_the_live_process() {
   649	        let (process, settle) = live_process();
   650	        let killed_flag = process.kills.clone();
   651	        let started = process.clone();
   652	        let hooks = process_job(
   653	            move |_signal| async move { Ok::<Arc<dyn ShellProcessFace>, std::io::Error>(started) },
   654	            |process| process_outcome(process, &[]),
   655	        );
   656	        let done = hooks.done;
   657	        let mut cancel = hooks.cancel;
   658	        let driver = dsh_prelude::tokio::spawn(async move { done.await });
   659	        // Let the spawn complete and publish the process before cancelling.
   660	        dsh_prelude::tokio::task::yield_now().await;
   661	        dsh_prelude::tokio::task::yield_now().await;
   662	        cancel(Some("stop".to_owned())).unwrap();
   663	        assert!(*killed_flag.lock().unwrap() >= 1);
   664	        settle.send(()).unwrap();
   665	        let outcome = driver.await.unwrap().unwrap();
   666	        assert_eq!(outcome.status, JobOutcomeStatus::Killed);
   667	        let _ = &mut cancel;
   668	    }
   669	
   670	    #[tokio::test]
   671	    async fn completed_process_projects_outcome_without_failure() {
   672	        let (process, settle) = live_process();
   673	        let started = process.clone();
   674	        let hooks = process_job(
   675	            move |_signal| async move { Ok::<Arc<dyn ShellProcessFace>, std::io::Error>(started) },
   676	            |process| process_outcome(process, &[]),
   677	        );
   678	        let failure_state = hooks.failure.clone();
   679	        settle.send(()).unwrap();
   680	        let outcome = hooks.done.await.unwrap();
   681	        assert_eq!(outcome.status, JobOutcomeStatus::Completed);
   682	        assert_eq!(outcome.detail.as_deref(), Some("exit code: 0"));
   683	        assert!(failure_state.failure.lock().unwrap().is_none());
   684	    }
   685	
   686	    #[tokio::test]
   687	    async fn spawn_failure_records_failure_and_fails_unless_killed() {
   688	        let hooks = process_job(
   689	            move |_signal| async move {
   690	                Err::<Arc<dyn ShellProcessFace>, std::io::Error>(std::io::Error::other("spawn boom"))
   691	            },
   692	            |process| process_outcome(process, &[]),
   693	        );
   694	        let failure_state = hooks.failure.clone();
   695	        let outcome = hooks.done.await.unwrap();
   696	        assert_eq!(outcome.status, JobOutcomeStatus::Failed);
   697	        assert_eq!(outcome.detail.as_deref(), Some("spawn boom"));
   698	        assert_eq!(
   699	            failure_state
   700	                .failure
   701	                .lock()
   702	                .unwrap()
   703	                .as_ref()
   704	                .expect("failure recorded")
   705	                .to_string(),
   706	            "spawn boom"
   707	        );
   708	
   709	        let killed = process_job(
   710	            move |_signal| async move {
   711	                Err::<Arc<dyn ShellProcessFace>, std::io::Error>(std::io::Error::other("spawn boom"))
   712	            },
   713	            |process| process_outcome(process, &[]),
   714	        );
   715	        let failure_state = killed.failure.clone();
   716	        let mut killed = killed;
   717	        (killed.cancel)(None).unwrap();
   718	        let outcome = killed.done.await.unwrap();
   719	        assert_eq!(outcome.status, JobOutcomeStatus::Killed);
   720	        assert!(failure_state.failure.lock().unwrap().is_none());
   721	    }
   722	
   723	    #[test]
   724	    fn ring_delta_splits_streams_like_the_shell_tools() {
   725	        let chunk = |text: &str, channel: Option<JobChannel>| JobChunk {
   726	            at: 0,
   727	            text: text.to_owned(),
   728	            channel,
   729	            gap_before: false,
   730	        };
   731	        assert_eq!(ring_delta(&[]), "");
   732	        assert_eq!(ring_delta(&[chunk("out", None)]), "out");
   733	        assert_eq!(
   734	            ring_delta(&[chunk("out", Some(JobChannel::Stdout)), chunk("err", Some(JobChannel::Stderr))]),
   735	            "out\n[stderr]\nerr"
   736	        );
   737	        // A trailing newline needs no separator.
   738	        assert_eq!(
   739	            ring_delta(&[chunk("out\n", None), chunk("err", Some(JobChannel::Stderr))]),
   740	            "out\n[stderr]\nerr"
   741	        );
   742	        assert_eq!(
   743	            ring_delta(&[chunk("err-only", Some(JobChannel::Stderr))]),
   744	            "[stderr]\nerr-only"
   745	        );
   746	    }
   747	}
