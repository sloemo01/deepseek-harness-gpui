     1	//! Sandbox-consuming bash executor.
     2	//!
     3	//! The executor wraps the exact local bash argv through the sandbox provider,
     4	//! carries a complete policy per call, and classifies settlement evidence with
     5	//! the dialect returned by that provider. The small compatibility adapter at
     6	//! the bottom preserves the crate's original `ShellExecutor` construction API.
     7	
     8	use dsh_sandbox_sandbox::units::u110b::{
     9	    Enforcement, Policy, SandboxError, SandboxMode, SandboxProvider as ArgvSandbox,
    10	};
    11	use dsh_shell_shell::{ExpiryPolicy, ShellConfig};
    12	use dsh_shell_shell::{SandboxProvider, ShellExecutor};
    13	use dsh_subprocess_subprocess::{
    14	    CancellationToken, ExecutionProvider, OutputRead, OutputStream, ProcessOutcome,
    15	    ProcessOutputHandle, ProcessWait, RunningProcess, SpawnSpec, StopReason,
    16	};
    17	use std::collections::BTreeMap;
    18	use std::ffi::{OsStr, OsString};
    19	use std::fmt;
    20	use std::io;
    21	use std::path::{Path, PathBuf};
    22	use std::sync::atomic::{AtomicBool, Ordering};
    23	use std::sync::{Arc, Mutex};
    24	use std::time::{Duration, Instant};
    25	
    26	pub const SANDBOX_UNAVAILABLE: &str = "SANDBOX_UNAVAILABLE";
    27	
    28	/// Model-friendly terminal overrides inherited from the local bash executor.
    29	/// They merge before caller `env` entries, and managed `dshEnv` entries still
    30	/// merge last.
    31	pub const ENV_OVERRIDES: [(&str, &str); 4] = [
    32	    ("NO_COLOR", "1"),
    33	    ("TERM", "dumb"),
    34	    ("PAGER", "cat"),
    35	    ("GIT_PAGER", "cat"),
    36	];
    37	
    38	/// Plugin configuration: the local executor's knobs, represented by the
    39	/// shared Rust shell configuration. Sandbox policy and runner selection are
    40	/// provider inputs rather than executor configuration.
    41	pub type Config = ShellConfig;
    42	
    43	/// Structured runner-failure evidence returned by a confinement backend.
    44	#[derive(Debug, Clone, Default, PartialEq, Eq)]
    45	pub struct RunnerFailureRule {
    46	    /// Nonzero exit codes on which this rule may match; `None` permits any nonzero exit.
    47	    pub allowed_exit_codes: Option<Vec<i32>>,
    48	    /// Case-insensitive substrings identifying fatal runner diagnostics.
    49	    pub fatal_signatures: Vec<String>,
    50	    /// Benign lines excluded by case-insensitive exact full-line equality.
    51	    pub informational_lines: Option<Vec<String>>,
    52	}
    53	
    54	/// A fatal runner diagnostic retained for the fail-closed error detail.
    55	#[derive(Debug, Clone, PartialEq, Eq)]
    56	pub struct RunnerFailureMatch {
    57	    pub detail: String,
    58	}
    59	
    60	/// Full-fidelity confinement facts. The legacy shared Rust sandbox trait does
    61	/// not yet carry runner-failure rules, so the adapter below conservatively
    62	/// supplies an empty rule set; native providers should implement this shape.
    63	#[derive(Debug, Clone)]
    64	pub struct ConfinedCommand {
    65	    pub argv: Vec<OsString>,
    66	    pub enforcement: Enforcement,
    67	    pub denial_signatures: Vec<String>,
    68	    pub runner_failure_rules: Vec<RunnerFailureRule>,
    69	}
    70	
    71	/// Complete per-call file-effect policy, including the optional session identity.
    72	#[derive(Debug, Clone, PartialEq, Eq)]
    73	pub struct SandboxExecutionPolicy {
    74	    pub mode: SandboxMode,
    75	    pub workspace_root: PathBuf,
    76	    pub additional_writable_roots: Vec<PathBuf>,
    77	    pub session_id: Option<String>,
    78	}
    79	
    80	impl SandboxExecutionPolicy {
    81	    fn legacy_policy(&self) -> Policy {
    82	        Policy {
    83	            mode: self.mode,
    84	            workspace_root: self.workspace_root.clone(),
    85	            additional_writable_roots: self.additional_writable_roots.clone(),
    86	        }
    87	    }
    88	}
    89	
    90	/// Fail-closed sandbox-unavailable error, with the exact oracle message shape.
    91	#[derive(Debug, Clone, PartialEq, Eq)]
    92	pub struct SandboxUnavailableError {
    93	    pub mode: SandboxMode,
    94	    pub detail: Option<String>,
    95	    message: String,
    96	}
    97	
    98	impl SandboxUnavailableError {
    99	    pub fn new(mode: SandboxMode, detail: Option<String>) -> Self {
   100	        let mut message = format!(
   101	            "sandbox mode \"{}\" is requested but no sandbox backend is usable on this host; \
   102	refusing to run the command unconfined. Install bubblewrap or run a Landlock-enforcing \
   103	kernel (Linux), ensure sandbox-exec is usable (macOS), or ensure the ACL \
   104	restricted-token runner can start (Windows) — otherwise switch the consumer to \
   105	danger-full-access.",
   106	            mode.as_str()
   107	        );
   108	        if let Some(detail) = &detail {
   109	            message.push_str(" Runner failure: ");
   110	            message.push_str(detail);
   111	        }
   112	        Self {
   113	            mode,
   114	            detail,
   115	            message,
   116	        }
   117	    }
   118	
   119	    pub fn code(&self) -> &'static str {
   120	        SANDBOX_UNAVAILABLE
   121	    }
   122	}
   123	
   124	impl fmt::Display for SandboxUnavailableError {
   125	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
   126	        f.write_str(&self.message)
   127	    }
   128	}
   129	
   130	impl std::error::Error for SandboxUnavailableError {}
   131	
   132	/// Errors produced by executor resolution, confinement preparation, or result projection.
   133	#[derive(Debug)]
   134	pub enum BashSandboxError {
   135	    /// The caller cancellation token fired before or during launch preparation.
   136	    Cancelled,
   137	    /// A resolved value cannot be represented as a valid launch.
   138	    InvalidInput(String),
   139	    /// A provider confinement failure propagated unchanged from the sandbox seam.
   140	    Confine(SandboxError),
   141	    /// Positive runner evidence proved that confinement itself was broken.
   142	    SandboxUnavailable(SandboxUnavailableError),
   143	    /// Process spawn or settlement failure.
   144	    Io(io::Error),
   145	}
   146	
   147	impl BashSandboxError {
   148	    pub fn code(&self) -> Option<&'static str> {
   149	        match self {
   150	            Self::Confine(error) => Some(error.code()),
   151	            Self::SandboxUnavailable(error) => Some(error.code()),
   152	            _ => None,
   153	        }
   154	    }
   155	}
   156	
   157	impl fmt::Display for BashSandboxError {
   158	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
   159	        match self {
   160	            Self::Cancelled => f.write_str("operation cancelled"),
   161	            Self::InvalidInput(message) | Self::Confine(SandboxError::Preparation(message)) => {
   162	                f.write_str(message)
   163	            }
   164	            Self::Confine(error) => error.fmt(f),
   165	            Self::SandboxUnavailable(error) => error.fmt(f),
   166	            Self::Io(error) => error.fmt(f),
   167	        }
   168	    }
   169	}
   170	
   171	impl std::error::Error for BashSandboxError {
   172	    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
   173	        match self {
   174	            Self::Confine(error) => Some(error),
   175	            Self::SandboxUnavailable(error) => Some(error),
   176	            Self::Io(error) => Some(error),
   177	            _ => None,
   178	        }
   179	    }
   180	}
   181	
   182	impl From<SandboxError> for BashSandboxError {
   183	    fn from(error: SandboxError) -> Self {
   184	        Self::Confine(error)
   185	    }
   186	}
   187	
   188	impl From<io::Error> for BashSandboxError {
   189	    fn from(error: io::Error) -> Self {
   190	        if let Some(error) = error
   191	            .get_ref()
   192	            .and_then(|inner| inner.downcast_ref::<SandboxUnavailableError>())
   193	        {
   194	            return Self::SandboxUnavailable(error.clone());
   195	        }
   196	        Self::Io(error)
   197	    }
   198	}
   199	
   200	/// Synchronous sandbox-provider seam used by the legacy `ShellExecutor`
   201	/// adapter. Cancellation is supplied so implementations can poll it while
   202	/// preparing; new integrations should prefer [`AsyncBashSandboxProvider`].
   203	pub trait BashSandboxProvider: Send + Sync {
   204	    fn confine(
   205	        &self,
   206	        argv: Vec<OsString>,
   207	        policy: &SandboxExecutionPolicy,
   208	        cancellation: &CancellationToken,
   209	    ) -> Result<ConfinedCommand, BashSandboxError>;
   210	}
   211	
   212	/// Full-fidelity asynchronous confinement seam, matching the oracle's
   213	/// cancellable `SandboxProvider.confine` operation.
   214	#[dsh_prelude::async_trait]
   215	pub trait AsyncBashSandboxProvider: Send + Sync {
   216	    async fn confine(
   217	        &self,
   218	        argv: Vec<OsString>,
   219	        policy: &SandboxExecutionPolicy,
   220	        cancellation: &CancellationToken,
   221	    ) -> Result<ConfinedCommand, BashSandboxError>;
   222	}
   223	
   224	struct SyncSandboxProviderAdapter {
   225	    inner: Arc<dyn BashSandboxProvider>,
   226	}
   227	
   228	#[dsh_prelude::async_trait]
   229	impl AsyncBashSandboxProvider for SyncSandboxProviderAdapter {
   230	    async fn confine(
   231	        &self,
   232	        argv: Vec<OsString>,
   233	        policy: &SandboxExecutionPolicy,
   234	        cancellation: &CancellationToken,
   235	    ) -> Result<ConfinedCommand, BashSandboxError> {
   236	        self.inner.confine(argv, policy, cancellation)
   237	    }
   238	}
   239	
   240	/// Adapter for the existing shared Rust sandbox service. That service does not
   241	/// yet expose runner-failure rules, so they are empty rather than invented.
   242	pub struct LegacySandboxAdapter {
   243	    inner: Arc<dyn ArgvSandbox>,
   244	}
   245	
   246	impl LegacySandboxAdapter {
   247	    pub fn new(inner: Arc<dyn ArgvSandbox>) -> Self {
   248	        Self { inner }
   249	    }
   250	}
   251	
   252	impl BashSandboxProvider for LegacySandboxAdapter {
   253	    fn confine(
   254	        &self,
   255	        argv: Vec<OsString>,
   256	        policy: &SandboxExecutionPolicy,
   257	        cancellation: &CancellationToken,
   258	    ) -> Result<ConfinedCommand, BashSandboxError> {
   259	        if cancellation.cancelled_at().is_some() {
   260	            return Err(BashSandboxError::Cancelled);
   261	        }
   262	        let confined = self.inner.confine(argv, &policy.legacy_policy())?;
   263	        if cancellation.cancelled_at().is_some() {
   264	            return Err(BashSandboxError::Cancelled);
   265	        }
   266	        Ok(ConfinedCommand {
   267	            argv: confined.argv,
   268	            enforcement: confined.enforcement,
   269	            denial_signatures: confined
   270	                .denial_signatures
   271	                .iter()
   272	                .map(|signature| (*signature).to_owned())
   273	                .collect(),
   274	            runner_failure_rules: Vec::new(),
   275	        })
   276	    }
   277	}
   278	
   279	/// Match a nonzero exit against case-insensitive stderr signatures.
   280	pub fn matches_signature(exit_code: Option<i32>, stderr: &str, signatures: &[String]) -> bool {
   281	    if matches!(exit_code, None | Some(0)) {
   282	        return false;
   283	    }
   284	    let lowered = stderr.to_lowercase();
   285	    signatures
   286	        .iter()
   287	        .any(|signature| lowered.contains(&signature.to_lowercase()))
   288	}
   289	
   290	/// Classify one settled process against structured runner-failure rules.
   291	pub fn classify_runner_failure(
   292	    exit_code: Option<i32>,
   293	    stderr: &str,
   294	    rules: &[RunnerFailureRule],
   295	) -> Option<RunnerFailureMatch> {
   296	    let exit_code = exit_code?;
   297	    if exit_code == 0 {
   298	        return None;
   299	    }
   300	    // TypeScript splits on /\r?\n/: a CR is part of the delimiter only when
   301	    // it directly precedes LF; a trailing lone CR remains in the final line.
   302	    let bytes = stderr.as_bytes();
   303	    let mut lines = Vec::new();
   304	    let mut start = 0;
   305	    for (index, byte) in bytes.iter().enumerate() {
   306	        if *byte == b'\n' {
   307	            let end = if index > start && bytes[index - 1] == b'\r' {
   308	                index - 1
   309	            } else {
   310	                index
   311	            };
   312	            lines.push(&stderr[start..end]);
   313	            start = index + 1;
   314	        }
   315	    }
   316	    lines.push(&stderr[start..]);
   317	    for rule in rules {
   318	        if rule
   319	            .allowed_exit_codes
   320	            .as_ref()
   321	            .is_some_and(|allowed| !allowed.contains(&exit_code))
   322	        {
   323	            continue;
   324	        }
   325	        let informational: Vec<String> = rule
   326	            .informational_lines
   327	            .iter()
   328	            .flatten()
   329	            .map(|line| line.to_lowercase())
   330	            .collect();
   331	        let fatal: Vec<String> = rule
   332	            .fatal_signatures
   333	            .iter()
   334	            .filter(|signature| !signature.trim().is_empty())
   335	            .map(|signature| signature.to_lowercase())
   336	            .collect();
   337	        for line in &lines {
   338	            let lowered = line.to_lowercase();
   339	            if informational.iter().any(|exact| exact == &lowered) {
   340	                continue;
   341	            }
   342	            if fatal.iter().any(|signature| lowered.contains(signature)) {
   343	                return Some(RunnerFailureMatch {
   344	                    detail: (*line).to_owned(),
   345	                });
   346	            }
   347	        }
   348	    }
   349	    None
   350	}
   351	
   352	/// Classify a failed run against the selected backend's denial dialect.
   353	pub fn classify_denial(result: &BashRunResult, signatures: &[String]) -> bool {
   354	    matches_signature(result.exit_code, &result.stderr.text, signatures)
   355	}
   356	
   357	/// Structured Node-shaped spawn evidence. Custom subprocess providers can wrap
   358	/// this type in an `io::Error` when their platform supplies these fields.
   359	#[derive(Debug, Clone, PartialEq, Eq)]
   360	pub struct SpawnFailureEvidence {
   361	    pub message: String,
   362	    pub code: Option<String>,
   363	    pub path: Option<OsString>,
   364	    pub syscall: Option<String>,
   365	}
   366	
   367	impl fmt::Display for SpawnFailureEvidence {
   368	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
   369	        f.write_str(&self.message)
   370	    }
   371	}
   372	
   373	impl std::error::Error for SpawnFailureEvidence {}
   374	
   375	fn usable_workdir(path: &Path) -> bool {
   376	    let Ok(metadata) = path.metadata() else {
   377	        return false;
   378	    };
   379	    if !metadata.is_dir() {
   380	        return false;
   381	    }
   382	    #[cfg(unix)]
   383	    {
   384	        use std::os::raw::{c_char, c_int};
   385	        use std::os::unix::ffi::OsStrExt;
   386	        unsafe extern "C" {
   387	            fn access(path: *const c_char, mode: c_int) -> c_int;
   388	        }
   389	        const X_OK: c_int = 1;
   390	        let bytes = path.as_os_str().as_bytes();
   391	        if bytes.contains(&0) {
   392	            return false;
   393	        }
   394	        let mut terminated = Vec::with_capacity(bytes.len() + 1);
   395	        terminated.extend_from_slice(bytes);
   396	        terminated.push(0);
   397	        // POSIX access(2) applies the process's effective credentials, the
   398	        // exact independent cwd precondition used by the TypeScript oracle.
   399	        unsafe { access(terminated.as_ptr().cast(), X_OK) == 0 }
   400	    }
   401	    #[cfg(not(unix))]
   402	    {
   403	        true
   404	    }
   405	}
   406	
   407	/// Exact structured-evidence form of the oracle's runner-spawn classifier.
   408	pub fn is_runner_spawn_failure_evidence(
   409	    evidence: &SpawnFailureEvidence,
   410	    runner_program: Option<&OsStr>,
   411	    workdir: &Path,
   412	) -> bool {
   413	    let Some(runner) = runner_program else {
   414	        return false;
   415	    };
   416	    if !usable_workdir(workdir) {
   417	        return false;
   418	    }
   419	    if !matches!(evidence.code.as_deref(), Some("EACCES" | "ENOENT")) {
   420	        return false;
   421	    }
   422	    let Some(syscall) = evidence.syscall.as_deref() else {
   423	        return false;
   424	    };
   425	    let exact_syscall = format!("spawn {}", runner.to_string_lossy());
   426	    match &evidence.path {
   427	        None => syscall == exact_syscall,
   428	        Some(path) => {
   429	            !path.is_empty() && path == runner && (syscall == "spawn" || syscall == exact_syscall)
   430	        }
   431	    }
   432	}
   433	
   434	/// Classify a spawn rejection as runner evidence. With only a plain Rust
   435	/// `io::Error`, the process boundary itself is synchronous: after the caller's
   436	/// cwd is independently ruled out, `NotFound` and `PermissionDenied` are the
   437	/// direct equivalents of Node's ENOENT/EACCES executable-launch failures.
   438	pub fn is_runner_spawn_failure(
   439	    error: &io::Error,
   440	    runner_program: Option<&OsStr>,
   441	    workdir: &Path,
   442	) -> bool {
   443	    if runner_program.is_none() || !usable_workdir(workdir) {
   444	        return false;
   445	    }
   446	    if let Some(evidence) = error
   447	        .get_ref()
   448	        .and_then(|inner| inner.downcast_ref::<SpawnFailureEvidence>())
   449	    {
   450	        return is_runner_spawn_failure_evidence(evidence, runner_program, workdir);
   451	    }
   452	    matches!(
   453	        error.kind(),
   454	        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
   455	    )
   456	}
   457	
   458	fn node_runner_spawn_detail(error: &io::Error, program: &OsString) -> String {
   459	    let program = program.to_string_lossy();
   460	    match error.kind() {
   461	        io::ErrorKind::NotFound => format!("spawn {program} ENOENT"),
   462	        io::ErrorKind::PermissionDenied => format!("spawn {program} EACCES"),
   463	        _ => error.to_string(),
   464	    }
   465	}
   466	
   467	/// Facts retained for exactly one confined process.
   468	#[derive(Debug, Clone)]
   469	struct ProcessFacts {
   470	    mode: SandboxMode,
   471	    enforcement: Enforcement,
   472	    denial_signatures: Vec<String>,
   473	    runner_failure_rules: Vec<RunnerFailureRule>,
   474	    runner_program: OsString,
   475	    workdir: PathBuf,
   476	}
   477	
   478	impl ProcessFacts {
   479	    fn new(command: &ConfinedCommand, mode: SandboxMode, workdir: PathBuf) -> Option<Self> {
   480	        Some(Self {
   481	            mode,
   482	            enforcement: command.enforcement,
   483	            denial_signatures: command.denial_signatures.clone(),
   484	            runner_failure_rules: command.runner_failure_rules.clone(),
   485	            runner_program: command.argv.first()?.clone(),
   486	            workdir,
   487	        })
   488	    }
   489	}
   490	
   491	/// Sandbox facts for one run.
   492	#[derive(Debug, Clone, PartialEq, Eq)]
   493	pub struct ShellSandboxInfo {
   494	    pub mode: SandboxMode,
   495	    pub denied: bool,
   496	    pub enforcement: Option<Enforcement>,
   497	    pub runner_failed: bool,
   498	}
   499	
   500	fn unavailable_io(mode: SandboxMode, detail: String) -> io::Error {
   501	    io::Error::new(
   502	        io::ErrorKind::PermissionDenied,
   503	        SandboxUnavailableError::new(mode, Some(detail)),
   504	    )
   505	}
   506	
   507	struct ClassifiedProcess {
   508	    inner: Option<Box<dyn RunningProcess>>,
   509	    facts: ProcessFacts,
   510	    state: Arc<Mutex<Option<ShellSandboxInfo>>>,
   511	}
   512	
   513	impl ClassifiedProcess {
   514	    fn new(
   515	        inner: Box<dyn RunningProcess>,
   516	        facts: ProcessFacts,
   517	        state: Arc<Mutex<Option<ShellSandboxInfo>>>,
   518	    ) -> Self {
   519	        Self {
   520	            inner: Some(inner),
   521	            facts,
   522	            state,
   523	        }
   524	    }
   525	}
   526	
   527	impl RunningProcess for ClassifiedProcess {
   528	    fn id(&self) -> Option<u32> {
   529	        self.inner.as_ref().and_then(|inner| inner.id())
   530	    }
   531	
   532	    fn kill(&self) {
   533	        if let Some(inner) = &self.inner {
   534	            inner.kill();
   535	        }
   536	    }
   537	
   538	    fn read_output(&self, stream: OutputStream, offset: u64) -> OutputRead {
   539	        self.inner
   540	            .as_ref()
   541	            .map_or_else(OutputRead::default, |inner| {
   542	                inner.read_output(stream, offset)
   543	            })
   544	    }
   545	
   546	    fn take_events(
   547	        &mut self,
   548	    ) -> Option<dsh_prelude::tokio::sync::broadcast::Receiver<dsh_subprocess_subprocess::OutputChunk>>
   549	    {
   550	        self.inner.as_mut().and_then(|inner| inner.take_events())
   551	    }
   552	
   553	    fn wait(mut self: Box<Self>) -> ProcessWait {
   554	        let inner = self
   555	            .inner
   556	            .take()
   557	            .expect("classified process inner is present until wait");
   558	        let facts = self.facts.clone();
   559	        let state = self.state.clone();
   560	        Box::pin(async move {
   561	            match inner.wait().await {
   562	                Ok(outcome) => {
   563	                    let stderr = outcome.stderr.text();
   564	                    let runner_failure = classify_runner_failure(
   565	                        outcome.exit_code,
   566	                        &stderr,
   567	                        &facts.runner_failure_rules,
   568	                    );
   569	                    let runner_failed = runner_failure.is_some();
   570	                    let denied = !runner_failed
   571	                        && matches_signature(outcome.exit_code, &stderr, &facts.denial_signatures);
   572	                    *state.lock().unwrap() = Some(ShellSandboxInfo {
   573	                        mode: facts.mode,
   574	                        denied,
   575	                        enforcement: Some(facts.enforcement),
   576	                        runner_failed,
   577	                    });
   578	                    if let Some(failure) = runner_failure {
   579	                        Err(unavailable_io(facts.mode, failure.detail))
   580	                    } else {
   581	                        Ok(outcome)
   582	                    }
   583	                }
   584	                Err(error) => {
   585	                    let runner_failed = is_runner_spawn_failure(
   586	                        &error,
   587	                        Some(&facts.runner_program),
   588	                        &facts.workdir,
   589	                    );
   590	                    *state.lock().unwrap() = Some(ShellSandboxInfo {
   591	                        mode: facts.mode,
   592	                        denied: false,
   593	                        enforcement: Some(facts.enforcement),
   594	                        runner_failed,
   595	                    });
   596	                    if runner_failed {
   597	                        Err(unavailable_io(
   598	                            facts.mode,
   599	                            node_runner_spawn_detail(&error, &facts.runner_program),
   600	                        ))
   601	                    } else {
   602	                        Err(error)
   603	                    }
   604	                }
   605	            }
   606	        })
   607	    }
   608	}
   609	
   610	/// Caller execution request, resolved by [`SandboxBashExecutor::resolve`].
   611	#[derive(Debug)]
   612	pub struct BashExecRequest {
   613	    pub command: String,
   614	    pub workdir: Option<PathBuf>,
   615	    pub timeout: Option<Duration>,
   616	    pub on_expiry: ExpiryPolicy,
   617	    pub stdout_max_bytes: Option<usize>,
   618	    pub cancellation: CancellationToken,
   619	    pub stdin: Option<Vec<u8>>,
   620	    pub env: BTreeMap<OsString, OsString>,
   621	    /// Harness-owned managed entries; these merge after ordinary `env` entries.
   622	    pub dsh_env: BTreeMap<OsString, OsString>,
   623	    pub sandbox_policy: Option<SandboxExecutionPolicy>,
   624	}
   625	
   626	impl Default for BashExecRequest {
   627	    fn default() -> Self {
   628	        Self {
   629	            command: String::new(),
   630	            workdir: None,
   631	            timeout: None,
   632	            on_expiry: ExpiryPolicy::Kill,
   633	            stdout_max_bytes: None,
   634	            cancellation: CancellationToken::default(),
   635	            stdin: None,
   636	            env: BTreeMap::new(),
   637	            dsh_env: BTreeMap::new(),
   638	            sandbox_policy: None,
   639	        }
   640	    }
   641	}
   642	
   643	/// Fully-resolved execution settings. `sandbox_policy` is always complete.
   644	#[derive(Debug, Clone)]
   645	pub struct BashExecSpec {
   646	    pub command: String,
   647	    pub workdir: PathBuf,
   648	    pub timeout: Duration,
   649	    pub on_expiry: ExpiryPolicy,
   650	    pub stdout_max_bytes: usize,
   651	    pub cancellation: CancellationToken,
   652	    pub stdin: Option<Vec<u8>>,
   653	    pub env: BTreeMap<OsString, OsString>,
   654	    pub sandbox_policy: SandboxExecutionPolicy,
   655	}
   656	
   657	impl BashExecSpec {
   658	    pub fn timeout(&self) -> Duration {
   659	        self.timeout
   660	    }
   661	}
   662	
   663	/// Final captured stream in the model-facing shape.
   664	#[derive(Debug, Clone, Default, PartialEq, Eq)]
   665	pub struct CollectedOutput {
   666	    pub text: String,
   667	    pub truncated: bool,
   668	}
   669	
   670	/// Settled foreground result.
   671	#[derive(Debug, Clone, PartialEq, Eq)]
   672	pub struct BashRunResult {
   673	    pub exit_code: Option<i32>,
   674	    /// Native signal number on Unix.
   675	    pub signal: Option<i32>,
   676	    pub timed_out: bool,
   677	    pub aborted: bool,
   678	    pub timeout: Duration,
   679	    pub stdout: CollectedOutput,
   680	    pub stderr: CollectedOutput,
   681	    pub sandbox: Option<ShellSandboxInfo>,
   682	}
   683	
   684	impl BashRunResult {
   685	    pub fn timeout_ms(&self) -> u128 {
   686	        self.timeout.as_millis()
   687	    }
   688	}
   689	
   690	/// One consuming incremental output read.
   691	#[derive(Debug, Clone, Default, PartialEq, Eq)]
   692	pub struct ShellProcessRead {
   693	    pub delta: String,
   694	    pub lossy: bool,
   695	}
   696	
   697	/// Sandbox-aware bash executor with per-call policies and per-process facts.
   698	pub struct SandboxBashExecutor {
   699	    config: ShellConfig,
   700	    default_policy: SandboxExecutionPolicy,
   701	    sandbox: Arc<dyn AsyncBashSandboxProvider>,
   702	    subprocess: Arc<dyn ExecutionProvider>,
   703	}
   704	
   705	impl SandboxBashExecutor {
   706	    pub fn new(
   707	        config: ShellConfig,
   708	        default_policy: SandboxExecutionPolicy,
   709	        sandbox: Arc<dyn BashSandboxProvider>,
   710	        subprocess: Arc<dyn ExecutionProvider>,
   711	    ) -> Self {
   712	        Self::with_async_provider(
   713	            config,
   714	            default_policy,
   715	            Arc::new(SyncSandboxProviderAdapter { inner: sandbox }),
   716	            subprocess,
   717	        )
   718	    }
   719	
   720	    pub fn with_async_provider(
   721	        config: ShellConfig,
   722	        default_policy: SandboxExecutionPolicy,
   723	        sandbox: Arc<dyn AsyncBashSandboxProvider>,
   724	        subprocess: Arc<dyn ExecutionProvider>,
   725	    ) -> Self {
   726	        Self {
   727	            config,
   728	            default_policy,
   729	            sandbox,
   730	            subprocess,
   731	        }
   732	    }
   733	
   734	    /// The configured default mode — the capability fact read by tool layers.
   735	    pub fn sandbox_mode(&self) -> SandboxMode {
   736	        self.default_policy.mode
   737	    }
   738	
   739	    /// Fill execution defaults, cap the timeout, and stamp a complete policy.
   740	    pub fn resolve(&self, request: BashExecRequest) -> Result<BashExecSpec, BashSandboxError> {
   741	        if self.config.timeout.is_zero()
   742	            || self.config.max_timeout.is_zero()
   743	            || self.config.output_limit == 0
   744	            || self.config.drain_grace.is_zero()
   745	        {
   746	            return Err(BashSandboxError::InvalidInput(
   747	                "bash-local: timeoutMs, maxTimeoutMs, maxOutputBytes and graceMs must be positive finite numbers"
   748	                    .into(),
   749	            ));
   750	        }
   751	        let timeout = request
   752	            .timeout
   753	            .unwrap_or(self.config.timeout)
   754	            .min(self.config.max_timeout);
   755	        if timeout.is_zero() {
   756	            return Err(BashSandboxError::InvalidInput(
   757	                "bash-local: request.timeoutMs must be a positive finite number".into(),
   758	            ));
   759	        }
   760	        let stdout_max_bytes = request.stdout_max_bytes.unwrap_or(self.config.output_limit);
   761	        if stdout_max_bytes == 0 {
   762	            return Err(BashSandboxError::InvalidInput(
   763	                "bash-local: request.stdoutMaxBytes must be a positive finite number".into(),
   764	            ));
   765	        }
   766	        let mut env = self.config.env.clone();
   767	        env.extend(ENV_OVERRIDES.map(|(key, value)| (OsString::from(key), OsString::from(value))));
   768	        for (key, value) in request.env {
   769	            env.insert(key, value);
   770	        }
   771	        for (key, value) in request.dsh_env {
   772	            env.insert(key, value);
   773	        }
   774	        Ok(BashExecSpec {
   775	            command: request.command,
   776	            workdir: request.workdir.unwrap_or_else(|| self.config.cwd.clone()),
   777	            timeout,
   778	            on_expiry: request.on_expiry,
   779	            stdout_max_bytes,
   780	            cancellation: request.cancellation,
   781	            stdin: request.stdin,
   782	            env,
   783	            sandbox_policy: request
   784	                .sandbox_policy
   785	                .unwrap_or_else(|| self.default_policy.clone()),
   786	        })
   787	    }
   788	
   789	    /// Prepare confinement, launch exactly the provider-returned argv, and
   790	    /// contain synchronous spawn failures in the returned execution handle.
   791	    pub async fn execute(
   792	        &self,
   793	        spec: BashExecSpec,
   794	    ) -> Result<SandboxedBashExecution, BashSandboxError> {
   795	        if spec.cancellation.cancelled_at().is_some() {
   796	            return Err(BashSandboxError::Cancelled);
   797	        }
   798	        let policy = spec.sandbox_policy.clone();
   799	        let deadline =
   800	            if spec.on_expiry == ExpiryPolicy::Kill {
   801	                Some(Instant::now().checked_add(spec.timeout).ok_or_else(|| {
   802	                    BashSandboxError::InvalidInput("shell deadline overflow".into())
   803	                })?)
   804	            } else {
   805	                None
   806	            };
   807	        let inner_argv = vec![
   808	            OsString::from("bash"),
   809	            OsString::from("-c"),
   810	            OsString::from(&spec.command),
   811	        ];
   812	        let mut preparation_timed_out = false;
   813	        let confined = if policy.mode == SandboxMode::DangerFullAccess {
   814	            None
   815	        } else {
   816	            enum Preparation {
   817	                Ready(Result<ConfinedCommand, BashSandboxError>),
   818	                Preempted,
   819	            }
   820	            let preemption = || {
   821	                let cancelled_at = spec.cancellation.cancelled_at();
   822	                if cancelled_at.is_some_and(|at| deadline.is_none_or(|limit| at < limit)) {
   823	                    return Err(BashSandboxError::Cancelled);
   824	                }
   825	                if deadline.is_some_and(|limit| limit <= Instant::now()) {
   826	                    return Ok(true);
   827	                }
   828	                Err(BashSandboxError::Cancelled)
   829	            };
   830	            let mut confinement = Box::pin(self.sandbox.confine(
   831	                inner_argv.clone(),
   832	                &policy,
   833	                &spec.cancellation,
   834	            ));
   835	            let mut timeout_wait = Box::pin(async {
   836	                match deadline {
   837	                    Some(limit) => dsh_prelude::tokio::time::sleep_until(limit.into()).await,
   838	                    None => std::future::pending().await,
   839	                }
   840	            });
   841	            let preparation = dsh_prelude::tokio::select! {
   842	                result = &mut confinement => Preparation::Ready(result),
   843	                _ = &mut timeout_wait => Preparation::Preempted,
   844	                _ = spec.cancellation.cancelled() => Preparation::Preempted,
   845	            };
   846	            match preparation {
   847	                Preparation::Ready(result) => {
   848	                    let preempted = spec.cancellation.cancelled_at().is_some()
   849	                        || deadline.is_some_and(|limit| limit <= Instant::now());
   850	                    if preempted {
   851	                        match preemption() {
   852	                            Ok(true) => {
   853	                                preparation_timed_out = true;
   854	                                None
   855	                            }
   856	                            Ok(false) => unreachable!("preparation preemption is binary"),
   857	                            Err(error) => return Err(error),
   858	                        }
   859	                    } else {
   860	                        let command = result?;
   861	                        if command
   862	                            .argv
   863	                            .first()
   864	                            .is_none_or(|program| program.as_os_str().is_empty())
   865	                        {
   866	                            return Err(BashSandboxError::InvalidInput(
   867	                                "sandbox returned empty argv".into(),
   868	                            ));
   869	                        }
   870	                        Some(command)
   871	                    }
   872	                }
   873	                Preparation::Preempted => match preemption() {
   874	                    Ok(true) => {
   875	                        preparation_timed_out = true;
   876	                        None
   877	                    }
   878	                    Ok(false) => unreachable!("preparation preemption is binary"),
   879	                    Err(error) => return Err(error),
   880	                },
   881	            }
   882	        };
   883	        if preparation_timed_out {
   884	            return Ok(SandboxedBashExecution {
   885	                process: Arc::new(Mutex::new(None)),
   886	                output_handle: Arc::new(Mutex::new(None)),
   887	                spawn_error: Arc::new(Mutex::new(None)),
   888	                provider_failure_note: None,
   889	                stdout_offset: Arc::new(Mutex::new(0)),
   890	                stderr_offset: Arc::new(Mutex::new(0)),
   891	                timeout: spec.timeout,
   892	                cancellation: spec.cancellation,
   893	                sandbox_state: None,
   894	                mode: policy.mode,
   895	                facts: None,
   896	                killed: Arc::new(AtomicBool::new(false)),
   897	                preparation_timed_out: true,
   898	                final_output: Arc::new(Mutex::new(FinalProcessOutput::default())),
   899	            });
   900	        }
   901	        if spec.cancellation.cancelled_at().is_some() {
   902	            return Err(BashSandboxError::Cancelled);
   903	        }
   904	        let argv = confined
   905	            .as_ref()
   906	            .map_or(inner_argv, |command| command.argv.clone());
   907	        let mut argv_iter = argv.into_iter();
   908	        let program = argv_iter
   909	            .next()
   910	            .ok_or_else(|| BashSandboxError::InvalidInput("sandbox returned empty argv".into()))?;
   911	        let spawn = SpawnSpec {
   912	            program,
   913	            args: argv_iter.collect(),
   914	            cwd: spec.workdir.clone(),
   915	            env: spec.env.clone(),
   916	            stdin: spec.stdin.clone(),
   917	            stdout_limit: spec.stdout_max_bytes,
   918	            stderr_limit: self.config.output_limit,
   919	            drain_grace: self.config.drain_grace,
   920	            cancellation: spec.cancellation.clone(),
   921	            deadline,
   922	        };
   923	        let facts = confined
   924	            .as_ref()
   925	            .and_then(|command| ProcessFacts::new(command, policy.mode, spec.workdir.clone()));
   926	        let (process, spawn_error, provider_failure_note, state) =
   927	            match self.subprocess.spawn(spawn) {
   928	                Ok(process) => {
   929	                    if let Some(facts) = facts.clone() {
   930	                        let state = Arc::new(Mutex::new(None));
   931	                        (
   932	                            Box::new(ClassifiedProcess::new(process, facts, state.clone()))
   933	                                as Box<dyn RunningProcess>,
   934	                            None,
   935	                            None,
   936	                            Some(state),
   937	                        )
   938	                    } else {
   939	                        (process, None, None, None)
   940	                    }
   941	                }
   942	                Err(error) => {
   943	                    let runner_failed = facts.as_ref().is_some_and(|facts| {
   944	                        is_runner_spawn_failure(&error, Some(&facts.runner_program), &facts.workdir)
   945	                    });
   946	                    let state = facts.clone().map(|facts| {
   947	                        Arc::new(Mutex::new(Some(ShellSandboxInfo {
   948	                            mode: facts.mode,
   949	                            denied: false,
   950	                            enforcement: Some(facts.enforcement),
   951	                            runner_failed,
   952	                        })))
   953	                    });
   954	                    let note = format!("subprocess failed before reporting an outcome: {error}");
   955	                    (
   956	                        Box::new(FailedProcess) as Box<dyn RunningProcess>,
   957	                        Some(error),
   958	                        Some(note),
   959	                        state,
   960	                    )
   961	                }
   962	            };
   963	        Ok(SandboxedBashExecution {
   964	            output_handle: Arc::new(Mutex::new(process.output_handle())),
   965	            process: Arc::new(Mutex::new(Some(process))),
   966	            spawn_error: Arc::new(Mutex::new(spawn_error)),
   967	            provider_failure_note,
   968	            stdout_offset: Arc::new(Mutex::new(0)),
   969	            stderr_offset: Arc::new(Mutex::new(0)),
   970	            timeout: spec.timeout,
   971	            cancellation: spec.cancellation,
   972	            sandbox_state: state,
   973	            mode: policy.mode,
   974	            facts,
   975	            killed: Arc::new(AtomicBool::new(false)),
   976	            preparation_timed_out: false,
   977	            final_output: Arc::new(Mutex::new(FinalProcessOutput::default())),
   978	        })
   979	    }
   980	}
   981	
   982	/// A zero-output process used only to contain a synchronous spawn rejection.
   983	struct FailedProcess;
   984	
   985	impl RunningProcess for FailedProcess {
   986	    fn id(&self) -> Option<u32> {
   987	        None
   988	    }
   989	
   990	    fn kill(&self) {}
   991	
   992	    fn read_output(&self, _stream: OutputStream, _offset: u64) -> OutputRead {
   993	        OutputRead::default()
   994	    }
   995	
   996	    fn take_events(
   997	        &mut self,
   998	    ) -> Option<dsh_prelude::tokio::sync::broadcast::Receiver<dsh_subprocess_subprocess::OutputChunk>>
   999	    {
  1000	        None
  1001	    }
  1002	
  1003	    fn wait(self: Box<Self>) -> ProcessWait {
  1004	        Box::pin(async {
  1005	            Ok(ProcessOutcome {
  1006	                exit_code: None,
  1007	                signal: None,
  1008	                stopped: Some(StopReason::Killed),
  1009	                drain_expired: false,
  1010	                stdout: OutputRead::default(),
  1011	                stderr: OutputRead::default(),
  1012	            })
  1013	        })
  1014	    }
  1015	}
  1016	
  1017	#[derive(Debug, Default)]
  1018	struct FinalProcessOutput {
  1019	    stdout: Option<OutputRead>,
  1020	    stderr: Option<OutputRead>,
  1021	}
  1022	
  1023	fn clone_output_read(read: &OutputRead) -> OutputRead {
  1024	    OutputRead {
  1025	        bytes: read.bytes.clone(),
  1026	        next_offset: read.next_offset,
  1027	        lossy: read.lossy,
  1028	    }
  1029	}
  1030	
  1031	fn read_final_output(read: &OutputRead, offset: u64) -> OutputRead {
  1032	    let total = read.next_offset;
  1033	    let len = read.bytes.len() as u64;
  1034	    let start = total.saturating_sub(len);
  1035	    let index = offset.clamp(start, total).saturating_sub(start);
  1036	    OutputRead {
  1037	        bytes: read.bytes.iter().skip(index as usize).copied().collect(),
  1038	        next_offset: total,
  1039	        lossy: offset < start,
  1040	    }
  1041	}
  1042	
  1043	/// Live execution handle. Clones share the oracle handle's process, output,
  1044	/// cancellation, and settlement state; output and kill operations remain
  1045	/// available while one clone settles the foreground projection [`Self::result`].
  1046	pub struct SandboxedBashExecution {
  1047	    process: Arc<Mutex<Option<Box<dyn RunningProcess>>>>,
  1048	    output_handle: Arc<Mutex<Option<Arc<dyn ProcessOutputHandle>>>>,
  1049	    spawn_error: Arc<Mutex<Option<io::Error>>>,
  1050	    provider_failure_note: Option<String>,
  1051	    stdout_offset: Arc<Mutex<u64>>,
  1052	    stderr_offset: Arc<Mutex<u64>>,
  1053	    timeout: Duration,
  1054	    cancellation: CancellationToken,
  1055	    sandbox_state: Option<Arc<Mutex<Option<ShellSandboxInfo>>>>,
  1056	    mode: SandboxMode,
  1057	    facts: Option<ProcessFacts>,
  1058	    killed: Arc<AtomicBool>,
  1059	    preparation_timed_out: bool,
  1060	    final_output: Arc<Mutex<FinalProcessOutput>>,
  1061	}
  1062	
  1063	impl Clone for SandboxedBashExecution {
  1064	    fn clone(&self) -> Self {
  1065	        Self {
  1066	            process: self.process.clone(),
  1067	            output_handle: self.output_handle.clone(),
  1068	            spawn_error: self.spawn_error.clone(),
  1069	            provider_failure_note: self.provider_failure_note.clone(),
  1070	            stdout_offset: self.stdout_offset.clone(),
  1071	            stderr_offset: self.stderr_offset.clone(),
  1072	            timeout: self.timeout,
  1073	            cancellation: self.cancellation.clone(),
  1074	            sandbox_state: self.sandbox_state.clone(),
  1075	            mode: self.mode,
  1076	            facts: self.facts.clone(),
  1077	            killed: self.killed.clone(),
  1078	            preparation_timed_out: self.preparation_timed_out,
  1079	            final_output: self.final_output.clone(),
  1080	        }
  1081	    }
  1082	}
  1083	
  1084	impl SandboxedBashExecution {
  1085	    pub fn sandbox(&self) -> Option<ShellSandboxInfo> {
  1086	        self.sandbox_state
  1087	            .as_ref()
  1088	            .and_then(|state| state.lock().unwrap().clone())
  1089	    }
  1090	
  1091	    pub fn kill(&self) -> bool {
  1092	        if self.killed.swap(true, Ordering::SeqCst) {
  1093	            return false;
  1094	        }
  1095	        if self
  1096	            .spawn_error
  1097	            .lock()
  1098	            .expect("shell execution spawn error poisoned")
  1099	            .is_some()
  1100	        {
  1101	            return false;
  1102	        }
  1103	        let process = self
  1104	            .process
  1105	            .lock()
  1106	            .expect("shell execution process poisoned");
  1107	        let Some(process) = process.as_ref() else {
  1108	            return false;
  1109	        };
  1110	        process.kill();
  1111	        true
  1112	    }
  1113	
  1114	    /// Non-consuming stream read at an explicit byte offset.
  1115	    pub fn observed_output(&self, stream: OutputStream, offset: u64) -> OutputRead {
  1116	        if self
  1117	            .spawn_error
  1118	            .lock()
  1119	            .expect("shell execution spawn error poisoned")
  1120	            .is_none()
  1121	        {
  1122	            let process = self
  1123	                .process
  1124	                .lock()
  1125	                .expect("shell execution process poisoned");
  1126	            if let Some(process) = process.as_ref() {
  1127	                return process.read_output(stream, offset);
  1128	            }
  1129	        }
  1130	        if let Some(handle) = self
  1131	            .output_handle
  1132	            .lock()
  1133	            .expect("shell output handle poisoned")
  1134	            .as_ref()
  1135	        {
  1136	            return handle.read_output(stream, offset);
  1137	        }
  1138	        let final_output = self
  1139	            .final_output
  1140	            .lock()
  1141	            .expect("shell execution final output poisoned");
  1142	        let final_read = match stream {
  1143	            OutputStream::Stdout => final_output.stdout.as_ref(),
  1144	            OutputStream::Stderr => final_output.stderr.as_ref(),
  1145	        };
  1146	        if let Some(read) = final_read {
  1147	            return read_final_output(read, offset);
  1148	        }
  1149	        drop(final_output);
  1150	        if stream == OutputStream::Stderr
  1151	            && let Some(note) = &self.provider_failure_note
  1152	        {
  1153	            let bytes = note.as_bytes();
  1154	            let start = (offset as usize).min(bytes.len());
  1155	            return OutputRead {
  1156	                bytes: bytes[start..].to_vec(),
  1157	                next_offset: bytes.len() as u64,
  1158	                lossy: false,
  1159	            };
  1160	        }
  1161	        OutputRead::default()
  1162	    }
  1163	
  1164	    /// Consuming incremental read, with stderr in the exact marked section.
  1165	    pub fn read_output(&self) -> ShellProcessRead {
  1166	        let stdout_offset = *self
  1167	            .stdout_offset
  1168	            .lock()
  1169	            .expect("shell execution stdout cursor poisoned");
  1170	        let stderr_offset = *self
  1171	            .stderr_offset
  1172	            .lock()
  1173	            .expect("shell execution stderr cursor poisoned");
  1174	        let out = self.observed_output(OutputStream::Stdout, stdout_offset);
  1175	        let err = self.observed_output(OutputStream::Stderr, stderr_offset);
  1176	        *self
  1177	            .stdout_offset
  1178	            .lock()
  1179	            .expect("shell execution stdout cursor poisoned") = out.next_offset;
  1180	        *self
  1181	            .stderr_offset
  1182	            .lock()
  1183	            .expect("shell execution stderr cursor poisoned") = err.next_offset;
  1184	        let stdout = String::from_utf8_lossy(&out.bytes).into_owned();
  1185	        let stderr = String::from_utf8_lossy(&err.bytes).into_owned();
  1186	        let separator = if !stdout.is_empty() && !stdout.ends_with('\n') {
  1187	            "\n"
  1188	        } else {
  1189	            ""
  1190	        };
  1191	        let delta = if stderr.is_empty() {
  1192	            stdout
  1193	        } else {
  1194	            format!("{stdout}{separator}[stderr]\n{stderr}")
  1195	        };
  1196	        ShellProcessRead {
  1197	            delta,
  1198	            lossy: out.lossy || err.lossy,
  1199	        }
  1200	    }
  1201	
  1202	    /// Settle the process and project the foreground result. Nonzero exits,
  1203	    /// timeout kills, and caller aborts are results; infrastructure failures
  1204	    /// and proven runner failures are errors.
  1205	    pub async fn result(self) -> Result<BashRunResult, BashSandboxError> {
  1206	        if self.preparation_timed_out {
  1207	            return Ok(BashRunResult {
  1208	                exit_code: None,
  1209	                signal: None,
  1210	                timed_out: true,
  1211	                aborted: false,
  1212	                timeout: self.timeout,
  1213	                stdout: CollectedOutput::default(),
  1214	                stderr: CollectedOutput::default(),
  1215	                sandbox: Some(ShellSandboxInfo {
  1216	                    mode: self.mode,
  1217	                    denied: false,
  1218	                    enforcement: None,
  1219	                    runner_failed: false,
  1220	                }),
  1221	            });
  1222	        }
  1223	        if let Some(error) = self
  1224	            .spawn_error
  1225	            .lock()
  1226	            .expect("shell execution spawn error poisoned")
  1227	            .take()
  1228	        {
  1229	            if self.cancellation.cancelled_at().is_some() {
  1230	                return Err(BashSandboxError::Cancelled);
  1231	            }
  1232	            if let Some(facts) = &self.facts
  1233	                && is_runner_spawn_failure(&error, Some(&facts.runner_program), &facts.workdir)
  1234	            {
  1235	                return Err(BashSandboxError::SandboxUnavailable(
  1236	                    SandboxUnavailableError::new(
  1237	                        facts.mode,
  1238	                        Some(node_runner_spawn_detail(&error, &facts.runner_program)),
  1239	                    ),
  1240	                ));
  1241	            }
  1242	            return Err(BashSandboxError::Io(error));
  1243	        }
  1244	        let process = self
  1245	            .process
  1246	            .lock()
  1247	            .expect("shell execution process poisoned")
  1248	            .take()
  1249	            .ok_or_else(|| BashSandboxError::InvalidInput("execution already settled".into()))?;
  1250	        let outcome = match process.wait().await {
  1251	            Ok(outcome) => outcome,
  1252	            Err(error) => return Err(BashSandboxError::from(error)),
  1253	        };
  1254	        *self
  1255	            .final_output
  1256	            .lock()
  1257	            .expect("shell execution final output poisoned") = FinalProcessOutput {
  1258	            stdout: Some(clone_output_read(&outcome.stdout)),
  1259	            stderr: Some(clone_output_read(&outcome.stderr)),
  1260	        };
  1261	        let timed_out = outcome.stopped == Some(StopReason::TimedOut);
  1262	        let aborted = !timed_out
  1263	            && (outcome.stopped == Some(StopReason::Cancelled)
  1264	                || self.cancellation.cancelled_at().is_some());
  1265	        let sandbox = self.sandbox();
  1266	        Ok(BashRunResult {
  1267	            exit_code: outcome.exit_code,
  1268	            signal: outcome.signal,
  1269	            timed_out,
  1270	            aborted,
  1271	            timeout: self.timeout,
  1272	            stdout: collected(outcome.stdout),
  1273	            stderr: collected(outcome.stderr),
  1274	            sandbox: sandbox.or_else(|| {
  1275	                if self.mode == SandboxMode::DangerFullAccess {
  1276	                    Some(ShellSandboxInfo {
  1277	                        mode: self.mode,
  1278	                        denied: false,
  1279	                        enforcement: None,
  1280	                        runner_failed: false,
  1281	                    })
  1282	                } else {
  1283	                    self.facts.as_ref().map(|facts| ShellSandboxInfo {
  1284	                        mode: facts.mode,
  1285	                        denied: false,
  1286	                        enforcement: Some(facts.enforcement),
  1287	                        runner_failed: false,
  1288	                    })
  1289	                }
  1290	            }),
  1291	        })
  1292	    }
  1293	}
  1294	
  1295	fn collected(read: OutputRead) -> CollectedOutput {
  1296	    CollectedOutput {
  1297	        text: String::from_utf8_lossy(&read.bytes).into_owned(),
  1298	        truncated: read.lossy,
  1299	    }
  1300	}
  1301	
  1302	fn parse_mode(mode: &str) -> Option<SandboxMode> {
  1303	    match mode {
  1304	        "read-only" => Some(SandboxMode::ReadOnly),
  1305	        "workspace-write" => Some(SandboxMode::WorkspaceWrite),
  1306	        "danger-full-access" => Some(SandboxMode::DangerFullAccess),
  1307	        _ => None,
  1308	    }
  1309	}
  1310	
  1311	struct ConfinedShell {
  1312	    policy: Policy,
  1313	    sandbox: Arc<dyn BashSandboxProvider>,
  1314	    subprocess: Arc<dyn ExecutionProvider>,
  1315	}
  1316	
  1317	impl ConfinedShell {
  1318	    fn execution_policy(&self, mode: SandboxMode) -> SandboxExecutionPolicy {
  1319	        SandboxExecutionPolicy {
  1320	            mode,
  1321	            workspace_root: self.policy.workspace_root.clone(),
  1322	            additional_writable_roots: self.policy.additional_writable_roots.clone(),
  1323	            session_id: None,
  1324	        }
  1325	    }
  1326	
  1327	    fn spawn_as(
  1328	        &self,
  1329	        mode: SandboxMode,
  1330	        mut spec: SpawnSpec,
  1331	    ) -> io::Result<Box<dyn RunningProcess>> {
  1332	        if mode == SandboxMode::DangerFullAccess {
  1333	            return self.subprocess.spawn(spec);
  1334	        }
  1335	        let argv = std::iter::once(spec.program).chain(spec.args).collect();
  1336	        let policy = self.execution_policy(mode);
  1337	        let confined = self
  1338	            .sandbox
  1339	            .confine(argv, &policy, &spec.cancellation)
  1340	            .map_err(|error| match error {
  1341	                BashSandboxError::Io(error) => error,
  1342	                other => io::Error::new(io::ErrorKind::PermissionDenied, other),
  1343	            })?;
  1344	        let workdir = spec.cwd.clone();
  1345	        let mut argv = confined.argv.clone().into_iter();
  1346	        spec.program = argv
  1347	            .next()
  1348	            .ok_or_else(|| io::Error::other("sandbox returned empty argv"))?;
  1349	        spec.args = argv.collect();
  1350	        let facts = ProcessFacts::new(&confined, mode, workdir);
  1351	        let process = match self.subprocess.spawn(spec) {
  1352	            Ok(process) => process,
  1353	            Err(error) => {
  1354	                if let Some(facts) = &facts
  1355	                    && is_runner_spawn_failure(&error, Some(&facts.runner_program), &facts.workdir)
  1356	                {
  1357	                    return Err(unavailable_io(facts.mode, error.to_string()));
  1358	                }
  1359	                return Err(error);
  1360	            }
  1361	        };
  1362	        if let Some(facts) = facts {
  1363	            Ok(Box::new(ClassifiedProcess::new(
  1364	                process,
  1365	                facts,
  1366	                Arc::new(Mutex::new(None)),
  1367	            )))
  1368	        } else {
  1369	            Ok(process)
  1370	        }
  1371	    }
  1372	}
  1373	
  1374	impl SandboxProvider for ConfinedShell {
  1375	    fn spawn_confined(&self, policy: &str, spec: SpawnSpec) -> io::Result<Box<dyn RunningProcess>> {
  1376	        let mode = parse_mode(policy).ok_or_else(|| {
  1377	            io::Error::new(
  1378	                io::ErrorKind::InvalidInput,
  1379	                format!("unknown sandbox policy mode {policy:?}"),
  1380	            )
  1381	        })?;
  1382	        self.spawn_as(mode, spec)
  1383	    }
  1384	}
  1385	
  1386	impl ExecutionProvider for ConfinedShell {
  1387	    fn spawn(&self, spec: SpawnSpec) -> io::Result<Box<dyn RunningProcess>> {
  1388	        self.spawn_as(self.policy.mode, spec)
  1389	    }
  1390	}
  1391	
  1392	/// Compatibility constructor preserved from the initial migration unit. New
  1393	/// consumers should prefer [`SandboxBashExecutor`], which exposes complete
  1394	/// per-call policies and settlement facts directly.
  1395	pub fn sandboxed_bash(
  1396	    mut config: ShellConfig,
  1397	    policy: Policy,
  1398	    sandbox: Arc<dyn ArgvSandbox>,
  1399	    subprocess: Arc<dyn ExecutionProvider>,
  1400	) -> ShellExecutor {
  1401	    config
  1402	        .env
  1403	        .extend(ENV_OVERRIDES.map(|(key, value)| (OsString::from(key), OsString::from(value))));
  1404	    let executor = Arc::new(ConfinedShell {
  1405	        policy,
  1406	        sandbox: Arc::new(LegacySandboxAdapter::new(sandbox)),
  1407	        subprocess,
  1408	    });
  1409	    ShellExecutor::new(config, executor.clone(), Some(executor))
  1410	}
  1411	
  1412	#[cfg(test)]
  1413	mod tests {
  1414	    use super::*;
  1415	    use dsh_subprocess_subprocess::OutputChunk;
  1416	    use std::sync::Mutex as StdMutex;
  1417	
  1418	    fn output(bytes: &str) -> OutputRead {
  1419	        OutputRead {
  1420	            bytes: bytes.as_bytes().to_vec(),
  1421	            next_offset: bytes.len() as u64,
  1422	            lossy: false,
  1423	        }
  1424	    }
  1425	
  1426	    fn outcome(exit_code: Option<i32>, stdout: &str, stderr: &str) -> ProcessOutcome {
  1427	        ProcessOutcome {
  1428	            exit_code,
  1429	            signal: None,
  1430	            stopped: None,
  1431	            drain_expired: false,
  1432	            stdout: output(stdout),
  1433	            stderr: output(stderr),
  1434	        }
  1435	    }
  1436	
  1437	    fn run_result(exit_code: Option<i32>, stderr: &str) -> BashRunResult {
  1438	        BashRunResult {
  1439	            exit_code,
  1440	            signal: None,
  1441	            timed_out: false,
  1442	            aborted: false,
  1443	            timeout: Duration::from_secs(1),
  1444	            stdout: CollectedOutput::default(),
  1445	            stderr: CollectedOutput {
  1446	                text: stderr.into(),
  1447	                truncated: false,
  1448	            },
  1449	            sandbox: None,
  1450	        }
  1451	    }
  1452	
  1453	    #[test]
  1454	    fn denial_and_runner_classifiers_match_the_oracle_dialect_rules() {
  1455	        let signatures = vec![
  1456	            "read-only file system".to_owned(),
  1457	            "permission denied".to_owned(),
  1458	        ];
  1459	        assert!(!classify_denial(
  1460	            &run_result(Some(0), "Permission denied"),
  1461	            &signatures
  1462	        ));
  1463	        assert!(!classify_denial(
  1464	            &run_result(None, "Permission denied"),
  1465	            &signatures
  1466	        ));
  1467	        assert!(classify_denial(
  1468	            &run_result(Some(1), "touch: x: Read-Only File System"),
  1469	            &signatures
  1470	        ));
  1471	        assert!(!classify_denial(
  1472	            &run_result(Some(1), "mount: Operation not permitted"),
  1473	            &signatures
  1474	        ));
  1475	        assert!(classify_denial(
  1476	            &run_result(Some(1), "bash: /etc/x: Operation not permitted"),
  1477	            &["operation not permitted".to_owned()]
  1478	        ));
  1479	
  1480	        let rule = RunnerFailureRule {
  1481	            allowed_exit_codes: Some(vec![125]),
  1482	            fatal_signatures: vec![" ".into(), "runner:".into()],
  1483	            informational_lines: Some(vec!["Runner: informational".into()]),
  1484	        };
  1485	        assert_eq!(
  1486	            classify_runner_failure(
  1487	                Some(125),
  1488	                "runner: informational\nrunner: ruleset rejected\r\nignored",
  1489	                &[rule.clone()]
  1490	            ),
  1491	            Some(RunnerFailureMatch {
  1492	                detail: "runner: ruleset rejected".into()
  1493	            })
  1494	        );
  1495	        assert_eq!(
  1496	            classify_runner_failure(Some(126), "runner: ruleset rejected", &[rule.clone()]),
  1497	            None
  1498	        );
  1499	        assert_eq!(
  1500	            classify_runner_failure(Some(125), "runner: informational", &[rule.clone()]),
  1501	            None
  1502	        );
  1503	        assert_eq!(
  1504	            classify_runner_failure(Some(125), "runner: fatal", &[rule]),
  1505	            Some(RunnerFailureMatch {
  1506	                detail: "runner: fatal".into()
  1507	            })
  1508	        );
  1509	    }
  1510	
  1511	    #[test]
  1512	    fn structured_runner_spawn_evidence_requires_exact_runner_attribution() {
  1513	        let cwd = std::env::current_dir().unwrap();
  1514	        let runner = OsString::from("sandbox-runner");
  1515	        let exact = SpawnFailureEvidence {
  1516	            message: "spawn ENOENT".into(),
  1517	            code: Some("ENOENT".into()),
  1518	            path: Some(runner.clone()),
  1519	            syscall: Some("spawn".into()),
  1520	        };
  1521	        assert!(is_runner_spawn_failure_evidence(
  1522	            &exact,
  1523	            Some(&runner),
  1524	            &cwd
  1525	        ));
  1526	        let wrong_path = SpawnFailureEvidence {
  1527	            path: Some("other".into()),
  1528	            ..exact.clone()
  1529	        };
  1530	        assert!(!is_runner_spawn_failure_evidence(
  1531	            &wrong_path,
  1532	            Some(&runner),
  1533	            &cwd
  1534	        ));
  1535	        let wrong_code = SpawnFailureEvidence {
  1536	            code: Some("ENOEXEC".into()),
  1537	            ..exact.clone()
  1538	        };
  1539	        assert!(!is_runner_spawn_failure_evidence(
  1540	            &wrong_code,
  1541	            Some(&runner),
  1542	            &cwd
  1543	        ));
  1544	        assert!(!is_runner_spawn_failure_evidence(
  1545	            &exact,
  1546	            Some(&runner),
  1547	            Path::new("/definitely/missing-dsh-workdir")
  1548	        ));
  1549	    }
  1550	
  1551	    fn clone_read(read: &OutputRead) -> OutputRead {
  1552	        OutputRead {
  1553	            bytes: read.bytes.clone(),
  1554	            next_offset: read.next_offset,
  1555	            lossy: read.lossy,
  1556	        }
  1557	    }
  1558	
  1559	    fn clone_outcome(outcome: &ProcessOutcome) -> ProcessOutcome {
  1560	        ProcessOutcome {
  1561	            exit_code: outcome.exit_code,
  1562	            signal: outcome.signal,
  1563	            stopped: outcome.stopped,
  1564	            drain_expired: outcome.drain_expired,
  1565	            stdout: clone_read(&outcome.stdout),
  1566	            stderr: clone_read(&outcome.stderr),
  1567	        }
  1568	    }
  1569	
  1570	    struct FixtureProcess {
  1571	        outcome: ProcessOutcome,
  1572	        killed: StdMutex<bool>,
  1573	    }
  1574	
  1575	    impl FixtureProcess {
  1576	        fn read(bytes: &[u8], offset: u64) -> OutputRead {
  1577	            let start = (offset as usize).min(bytes.len());
  1578	            OutputRead {
  1579	                bytes: bytes[start..].to_vec(),
  1580	                next_offset: bytes.len() as u64,
  1581	                lossy: false,
  1582	            }
  1583	        }
  1584	    }
  1585	
  1586	    impl RunningProcess for FixtureProcess {
  1587	        fn id(&self) -> Option<u32> {
  1588	            Some(123)
  1589	        }
  1590	
  1591	        fn kill(&self) {
  1592	            *self.killed.lock().unwrap() = true;
  1593	        }
  1594	
  1595	        fn read_output(&self, stream: OutputStream, offset: u64) -> OutputRead {
  1596	            match stream {
  1597	                OutputStream::Stdout => Self::read(&self.outcome.stdout.bytes, offset),
  1598	                OutputStream::Stderr => Self::read(&self.outcome.stderr.bytes, offset),
  1599	            }
  1600	        }
  1601	
  1602	        fn take_events(
  1603	            &mut self,
  1604	        ) -> Option<dsh_prelude::tokio::sync::broadcast::Receiver<OutputChunk>> {
  1605	            None
  1606	        }
  1607	
  1608	        fn wait(self: Box<Self>) -> ProcessWait {
  1609	            let outcome = clone_outcome(&self.outcome);
  1610	            Box::pin(async move { Ok(outcome) })
  1611	        }
  1612	    }
  1613	
  1614	    struct FixtureSubprocess {
  1615	        specs: StdMutex<Vec<SpawnSpec>>,
  1616	        outcome: ProcessOutcome,
  1617	        spawn_error: Option<(io::ErrorKind, String)>,
  1618	    }
  1619	
  1620	    impl FixtureSubprocess {
  1621	        fn new(outcome: ProcessOutcome) -> Self {
  1622	            Self {
  1623	                specs: StdMutex::new(Vec::new()),
  1624	                outcome,
  1625	                spawn_error: Arc::new(Mutex::new(None)),
  1626	            }
  1627	        }
  1628	
  1629	        fn failing(kind: io::ErrorKind, message: &str) -> Self {
  1630	            Self {
  1631	                specs: StdMutex::new(Vec::new()),
  1632	                outcome: outcome(None, "", ""),
  1633	                spawn_error: Some((kind, message.into())),
  1634	            }
  1635	        }
  1636	    }
  1637	
  1638	    impl ExecutionProvider for FixtureSubprocess {
  1639	        fn spawn(&self, spec: SpawnSpec) -> io::Result<Box<dyn RunningProcess>> {
  1640	            self.specs.lock().unwrap().push(spec);
  1641	            if let Some((kind, message)) = &self.spawn_error {
  1642	                return Err(io::Error::new(*kind, message.clone()));
  1643	            }
  1644	            Ok(Box::new(FixtureProcess {
  1645	                outcome: clone_outcome(&self.outcome),
  1646	                killed: StdMutex::new(false),
  1647	            }))
  1648	        }
  1649	    }
  1650	
  1651	    struct RecordingSandbox {
  1652	        calls: StdMutex<Vec<(Vec<OsString>, SandboxExecutionPolicy)>>,
  1653	        enforcement: Enforcement,
  1654	        runner_failure_rules: Vec<RunnerFailureRule>,
  1655	    }
  1656	
  1657	    impl RecordingSandbox {
  1658	        fn new(enforcement: Enforcement) -> Self {
  1659	            Self {
  1660	                calls: StdMutex::new(Vec::new()),
  1661	                enforcement,
  1662	                runner_failure_rules: vec![RunnerFailureRule {
  1663	                    allowed_exit_codes: None,
  1664	                    fatal_signatures: vec!["runner:".into()],
  1665	                    informational_lines: None,
  1666	                }],
  1667	            }
  1668	        }
  1669	    }
  1670	
  1671	    #[dsh_prelude::async_trait]
  1672	    impl AsyncBashSandboxProvider for RecordingSandbox {
  1673	        async fn confine(
  1674	            &self,
  1675	            argv: Vec<OsString>,
  1676	            policy: &SandboxExecutionPolicy,
  1677	            cancellation: &CancellationToken,
  1678	        ) -> Result<ConfinedCommand, BashSandboxError> {
  1679	            if cancellation.cancelled_at().is_some() {
  1680	                return Err(BashSandboxError::Cancelled);
  1681	            }
  1682	            self.calls
  1683	                .lock()
  1684	                .unwrap()
  1685	                .push((argv.clone(), policy.clone()));
  1686	            Ok(ConfinedCommand {
  1687	                argv: std::iter::once(OsString::from("sandbox-runner"))
  1688	                    .chain(argv)
  1689	                    .collect(),
  1690	                enforcement: self.enforcement,
  1691	                denial_signatures: vec!["permission denied".into()],
  1692	                runner_failure_rules: self.runner_failure_rules.clone(),
  1693	            })
  1694	        }
  1695	    }
  1696	
  1697	    fn shell_config() -> ShellConfig {
  1698	        ShellConfig {
  1699	            program: "bash".into(),
  1700	            cwd: std::env::current_dir().unwrap(),
  1701	            timeout: Duration::from_millis(100),
  1702	            max_timeout: Duration::from_millis(200),
  1703	            output_limit: 4096,
  1704	            drain_grace: Duration::from_millis(20),
  1705	            env: BTreeMap::from([("BASE".into(), "1".into())]),
  1706	        }
  1707	    }
  1708	
  1709	    fn policy(mode: SandboxMode) -> SandboxExecutionPolicy {
  1710	        SandboxExecutionPolicy {
  1711	            mode,
  1712	            workspace_root: std::env::current_dir().unwrap(),
  1713	            additional_writable_roots: Vec::new(),
  1714	            session_id: None,
  1715	        }
  1716	    }
  1717	
  1718	    fn executor(
  1719	        outcome: ProcessOutcome,
  1720	        enforcement: Enforcement,
  1721	    ) -> (
  1722	        SandboxBashExecutor,
  1723	        Arc<RecordingSandbox>,
  1724	        Arc<FixtureSubprocess>,
  1725	    ) {
  1726	        let sandbox = Arc::new(RecordingSandbox::new(enforcement));
  1727	        let subprocess = Arc::new(FixtureSubprocess::new(outcome));
  1728	        let executor = SandboxBashExecutor::with_async_provider(
  1729	            shell_config(),
  1730	            policy(SandboxMode::ReadOnly),
  1731	            sandbox.clone(),
  1732	            subprocess.clone(),
  1733	        );
  1734	        (executor, sandbox, subprocess)
  1735	    }
  1736	
  1737	    fn block_on<T>(future: impl Future<Output = T>) -> T {
  1738	        dsh_prelude::tokio::runtime::Builder::new_current_thread()
  1739	            .enable_all()
  1740	            .build()
  1741	            .unwrap()
  1742	            .block_on(future)
  1743	    }
  1744	
  1745	    use std::future::Future;
  1746	
  1747	    #[test]
  1748	    fn explicit_policy_rides_the_exact_wrap_and_settles_with_its_own_facts() {
  1749	        let (executor, sandbox, subprocess) = executor(
  1750	            outcome(Some(1), "out", "x: Permission denied"),
  1751	            Enforcement::Partial,
  1752	        );
  1753	        let explicit = SandboxExecutionPolicy {
  1754	            mode: SandboxMode::WorkspaceWrite,
  1755	            workspace_root: PathBuf::from("/session/project"),
  1756	            additional_writable_roots: vec![PathBuf::from("/extra")],
  1757	            session_id: Some("session-1".into()),
  1758	        };
  1759	        let spec = executor
  1760	            .resolve(BashExecRequest {
  1761	                command: "echo hi".into(),
  1762	                timeout: Some(Duration::from_secs(60)),
  1763	                sandbox_policy: Some(explicit.clone()),
  1764	                ..Default::default()
  1765	            })
  1766	            .unwrap();
  1767	        assert_eq!(spec.timeout, Duration::from_millis(200));
  1768	        let result = block_on(async {
  1769	            let mut execution = executor.execute(spec).await.unwrap();
  1770	            assert_eq!(
  1771	                execution.read_output().delta,
  1772	                "out\n[stderr]\nx: Permission denied"
  1773	            );
  1774	            assert_eq!(execution.read_output().delta, "");
  1775	            execution.result().await
  1776	        })
  1777	        .unwrap();
  1778	
  1779	        let calls = sandbox.calls.lock().unwrap();
  1780	        assert_eq!(
  1781	            calls[0].0,
  1782	            vec![
  1783	                OsString::from("bash"),
  1784	                OsString::from("-c"),
  1785	                OsString::from("echo hi")
  1786	            ]
  1787	        );
  1788	        assert_eq!(calls[0].1, explicit);
  1789	        drop(calls);
  1790	        let specs = subprocess.specs.lock().unwrap();
  1791	        assert_eq!(specs[0].program, OsString::from("sandbox-runner"));
  1792	        assert_eq!(
  1793	            specs[0].args,
  1794	            vec![
  1795	                OsString::from("bash"),
  1796	                OsString::from("-c"),
  1797	                OsString::from("echo hi")
  1798	            ]
  1799	        );
  1800	        drop(specs);
  1801	        assert_eq!(
  1802	            result.sandbox,
  1803	            Some(ShellSandboxInfo {
  1804	                mode: SandboxMode::WorkspaceWrite,
  1805	                denied: true,
  1806	                enforcement: Some(Enforcement::Partial),
  1807	                runner_failed: false,
  1808	            })
  1809	        );
  1810	        assert_eq!(result.stdout.text, "out");
  1811	        assert!(!result.timed_out);
  1812	    }
  1813	
  1814	    #[test]
  1815	    fn danger_full_access_bypasses_the_provider_and_reports_no_enforcement() {
  1816	        let (executor, sandbox, subprocess) =
  1817	            executor(outcome(Some(0), "free", ""), Enforcement::Full);
  1818	        let spec = executor
  1819	            .resolve(BashExecRequest {
  1820	                command: "echo free".into(),
  1821	                sandbox_policy: Some(policy(SandboxMode::DangerFullAccess)),
  1822	                ..Default::default()
  1823	            })
  1824	            .unwrap();
  1825	        let result =
  1826	            block_on(async { executor.execute(spec).await.unwrap().result().await }).unwrap();
  1827	        assert!(sandbox.calls.lock().unwrap().is_empty());
  1828	        assert_eq!(
  1829	            subprocess.specs.lock().unwrap()[0].program,
  1830	            OsString::from("bash")
  1831	        );
  1832	        assert_eq!(
  1833	            result.sandbox,
  1834	            Some(ShellSandboxInfo {
  1835	                mode: SandboxMode::DangerFullAccess,
  1836	                denied: false,
  1837	                enforcement: None,
  1838	                runner_failed: false,
  1839	            })
  1840	        );
  1841	    }
  1842	
  1843	    #[test]
  1844	    fn settled_runner_failure_outranks_denial_and_fails_closed_with_the_fatal_line() {
  1845	        let (executor, _, _) = executor(
  1846	            outcome(
  1847	                Some(125),
  1848	                "",
  1849	                "runner: cannot open rule path: /x: Permission denied",
  1850	            ),
  1851	            Enforcement::Full,
  1852	        );
  1853	        let spec = executor
  1854	            .resolve(BashExecRequest {
  1855	                command: "true".into(),
  1856	                ..Default::default()
  1857	            })
  1858	            .unwrap();
  1859	        let error = block_on(async { executor.execute(spec).await.unwrap().result().await })
  1860	            .err()
  1861	            .unwrap();
  1862	        assert_eq!(error.code(), Some(SANDBOX_UNAVAILABLE));
  1863	        assert!(
  1864	            error
  1865	                .to_string()
  1866	                .contains("runner: cannot open rule path: /x: Permission denied")
  1867	        );
  1868	    }
  1869	
  1870	    #[test]
  1871	    fn synchronous_runner_spawn_failure_is_contained_then_fails_closed() {
  1872	        let sandbox = Arc::new(RecordingSandbox::new(Enforcement::Full));
  1873	        let subprocess = Arc::new(FixtureSubprocess::failing(
  1874	            io::ErrorKind::NotFound,
  1875	            "spawn sandbox-runner ENOENT",
  1876	        ));
  1877	        let executor = SandboxBashExecutor::with_async_provider(
  1878	            shell_config(),
  1879	            policy(SandboxMode::ReadOnly),
  1880	            sandbox,
  1881	            subprocess,
  1882	        );
  1883	        let spec = executor
  1884	            .resolve(BashExecRequest {
  1885	                command: "true".into(),
  1886	                ..Default::default()
  1887	            })
  1888	            .unwrap();
  1889	        let mut execution = block_on(executor.execute(spec)).unwrap();
  1890	        assert!(
  1891	            execution
  1892	                .read_output()
  1893	                .delta
  1894	                .contains("subprocess failed before reporting an outcome:")
  1895	        );
  1896	        assert_eq!(
  1897	            execution.sandbox(),
  1898	            Some(ShellSandboxInfo {
  1899	                mode: SandboxMode::ReadOnly,
  1900	                denied: false,
  1901	                enforcement: Some(Enforcement::Full),
  1902	                runner_failed: true,
  1903	            })
  1904	        );
  1905	        let error = block_on(execution.result()).err().unwrap();
  1906	        assert_eq!(error.code(), Some(SANDBOX_UNAVAILABLE));
  1907	    }
  1908	
  1909	    #[test]
  1910	    fn invalid_workdir_spawn_failure_remains_an_ordinary_io_error() {
  1911	        let sandbox = Arc::new(RecordingSandbox::new(Enforcement::Full));
  1912	        let subprocess = Arc::new(FixtureSubprocess::failing(
  1913	            io::ErrorKind::NotFound,
  1914	            "spawn sandbox-runner ENOENT",
  1915	        ));
  1916	        let executor = SandboxBashExecutor::with_async_provider(
  1917	            shell_config(),
  1918	            policy(SandboxMode::ReadOnly),
  1919	            sandbox,
  1920	            subprocess,
  1921	        );
  1922	        let spec = executor
  1923	            .resolve(BashExecRequest {
  1924	                command: "true".into(),
  1925	                workdir: Some(PathBuf::from("/definitely/missing-dsh-workdir")),
  1926	                ..Default::default()
  1927	            })
  1928	            .unwrap();
  1929	        let error = block_on(async { executor.execute(spec).await.unwrap().result().await })
  1930	            .err()
  1931	            .unwrap();
  1932	        assert_ne!(error.code(), Some(SANDBOX_UNAVAILABLE));
  1933	        assert!(matches!(error, BashSandboxError::Io(_)));
  1934	    }
  1935	
  1936	    #[test]
  1937	    fn resolve_defaults_policy_caps_timeout_and_layers_managed_environment() {
  1938	        let (executor, _, _) = executor(outcome(Some(0), "", ""), Enforcement::Full);
  1939	        let spec = executor
  1940	            .resolve(BashExecRequest {
  1941	                command: "true".into(),
  1942	                timeout: Some(Duration::from_secs(10)),
  1943	                env: BTreeMap::from([("BASE".into(), "ordinary".into())]),
  1944	                dsh_env: BTreeMap::from([("BASE".into(), "managed".into())]),
  1945	                ..Default::default()
  1946	            })
  1947	            .unwrap();
  1948	        assert_eq!(spec.timeout, Duration::from_millis(200));
  1949	        assert_eq!(spec.sandbox_policy.mode, SandboxMode::ReadOnly);
  1950	        assert_eq!(
  1951	            spec.env.get(OsStr::new("BASE")),
  1952	            Some(&OsString::from("managed"))
  1953	        );
  1954	        assert_eq!(
  1955	            spec.env.get(OsStr::new("TERM")),
  1956	            Some(&OsString::from("dumb"))
  1957	        );
  1958	        assert!(
  1959	            executor
  1960	                .resolve(BashExecRequest {
  1961	                    stdout_max_bytes: Some(0),
  1962	                    ..Default::default()
  1963	                })
  1964	                .is_err()
  1965	        );
  1966	    }
  1967	
  1968	    #[test]
  1969	    fn already_cancelled_execution_never_consults_the_provider_or_spawns() {
  1970	        let (executor, sandbox, subprocess) = executor(outcome(Some(0), "", ""), Enforcement::Full);
  1971	        let cancellation = CancellationToken::default();
  1972	        cancellation.cancel();
  1973	        let spec = executor
  1974	            .resolve(BashExecRequest {
  1975	                command: "true".into(),
  1976	                cancellation,
  1977	                ..Default::default()
  1978	            })
  1979	            .unwrap();
  1980	        let error = block_on(executor.execute(spec)).err().unwrap();
  1981	        assert!(matches!(error, BashSandboxError::Cancelled));
  1982	        assert!(sandbox.calls.lock().unwrap().is_empty());
  1983	        assert!(subprocess.specs.lock().unwrap().is_empty());
  1984	    }
  1985	    struct PendingSandbox {
  1986	        entered: Arc<StdMutex<usize>>,
  1987	    }
  1988	
  1989	    #[dsh_prelude::async_trait]
  1990	    impl AsyncBashSandboxProvider for PendingSandbox {
  1991	        async fn confine(
  1992	            &self,
  1993	            _argv: Vec<OsString>,
  1994	            _policy: &SandboxExecutionPolicy,
  1995	            _cancellation: &CancellationToken,
  1996	        ) -> Result<ConfinedCommand, BashSandboxError> {
  1997	            *self.entered.lock().unwrap() += 1;
  1998	            std::future::pending().await
  1999	        }
  2000	    }
  2001	
  2002	    #[test]
  2003	    fn preparation_timeout_produces_a_timed_out_result_and_never_spawns() {
  2004	        let sandbox = Arc::new(PendingSandbox {
  2005	            entered: Arc::new(StdMutex::new(0)),
  2006	        });
  2007	        let subprocess = Arc::new(FixtureSubprocess::new(outcome(Some(0), "", "")));
  2008	        let executor = SandboxBashExecutor::with_async_provider(
  2009	            shell_config(),
  2010	            policy(SandboxMode::ReadOnly),
  2011	            sandbox.clone(),
  2012	            subprocess.clone(),
  2013	        );
  2014	        let spec = executor
  2015	            .resolve(BashExecRequest {
  2016	                command: "true".into(),
  2017	                timeout: Some(Duration::from_millis(5)),
  2018	                ..Default::default()
  2019	            })
  2020	            .unwrap();
  2021	        let result = block_on(async {
  2022	            let mut execution = executor.execute(spec).await.unwrap();
  2023	            assert_eq!(execution.read_output().delta, "");
  2024	            assert_eq!(execution.sandbox(), None);
  2025	            execution.result().await
  2026	        })
  2027	        .unwrap();
  2028	        assert_eq!(result.exit_code, None);
  2029	        assert_eq!(result.signal, None);
  2030	        assert!(result.timed_out);
  2031	        assert!(!result.aborted);
  2032	        assert_eq!(result.stdout, CollectedOutput::default());
  2033	        assert_eq!(result.stderr, CollectedOutput::default());
  2034	        assert_eq!(
  2035	            result.sandbox,
  2036	            Some(ShellSandboxInfo {
  2037	                mode: SandboxMode::ReadOnly,
  2038	                denied: false,
  2039	                enforcement: None,
  2040	                runner_failed: false,
  2041	            })
  2042	        );
  2043	        assert_eq!(*sandbox.entered.lock().unwrap(), 1);
  2044	        assert!(subprocess.specs.lock().unwrap().is_empty());
  2045	    }
  2046	
  2047	    #[test]
  2048	    fn cancellation_during_preparation_wins_and_never_spawns() {
  2049	        let sandbox = Arc::new(PendingSandbox {
  2050	            entered: Arc::new(StdMutex::new(0)),
  2051	        });
  2052	        let subprocess = Arc::new(FixtureSubprocess::new(outcome(Some(0), "", "")));
  2053	        let executor = SandboxBashExecutor::with_async_provider(
  2054	            shell_config(),
  2055	            policy(SandboxMode::ReadOnly),
  2056	            sandbox.clone(),
  2057	            subprocess.clone(),
  2058	        );
  2059	        let cancellation = CancellationToken::default();
  2060	        let spec = executor
  2061	            .resolve(BashExecRequest {
  2062	                command: "true".into(),
  2063	                cancellation: cancellation.clone(),
  2064	                ..Default::default()
  2065	            })
  2066	            .unwrap();
  2067	        block_on(async {
  2068	            let entered = sandbox.entered.clone();
  2069	            let task = dsh_prelude::tokio::spawn(async move { executor.execute(spec).await });
  2070	            for _ in 0..100 {
  2071	                if *entered.lock().unwrap() == 1 {
  2072	                    break;
  2073	                }
  2074	                dsh_prelude::tokio::task::yield_now().await;
  2075	            }
  2076	            assert_eq!(*entered.lock().unwrap(), 1);
  2077	            cancellation.cancel();
  2078	            let error = task.await.unwrap().err().unwrap();
  2079	            assert!(matches!(error, BashSandboxError::Cancelled));
  2080	        });
  2081	        assert!(subprocess.specs.lock().unwrap().is_empty());
  2082	    }
  2083	    struct VaryingSandbox;
  2084	
  2085	    #[dsh_prelude::async_trait]
  2086	    impl AsyncBashSandboxProvider for VaryingSandbox {
  2087	        async fn confine(
  2088	            &self,
  2089	            argv: Vec<OsString>,
  2090	            policy: &SandboxExecutionPolicy,
  2091	            _cancellation: &CancellationToken,
  2092	        ) -> Result<ConfinedCommand, BashSandboxError> {
  2093	            let first = policy.session_id.as_deref() == Some("first");
  2094	            Ok(ConfinedCommand {
  2095	                argv,
  2096	                enforcement: if first {
  2097	                    Enforcement::Partial
  2098	                } else {
  2099	                    Enforcement::Full
  2100	                },
  2101	                denial_signatures: if first {
  2102	                    vec!["permission denied".into()]
  2103	                } else {
  2104	                    vec!["read-only file system".into()]
  2105	                },
  2106	                runner_failure_rules: Vec::new(),
  2107	            })
  2108	        }
  2109	    }
  2110	
  2111	    #[test]
  2112	    fn overlapping_executions_keep_their_own_wrap_facts() {
  2113	        let sandbox = Arc::new(VaryingSandbox);
  2114	        let subprocess = Arc::new(FixtureSubprocess::new(outcome(
  2115	            Some(1),
  2116	            "",
  2117	            "x: Permission denied",
  2118	        )));
  2119	        let executor = SandboxBashExecutor::with_async_provider(
  2120	            shell_config(),
  2121	            policy(SandboxMode::ReadOnly),
  2122	            sandbox,
  2123	            subprocess,
  2124	        );
  2125	        let first_policy = SandboxExecutionPolicy {
  2126	            session_id: Some("first".into()),
  2127	            ..policy(SandboxMode::ReadOnly)
  2128	        };
  2129	        let first = executor
  2130	            .resolve(BashExecRequest {
  2131	                command: "slow".into(),
  2132	                sandbox_policy: Some(first_policy),
  2133	                ..Default::default()
  2134	            })
  2135	            .unwrap();
  2136	        let second = executor
  2137	            .resolve(BashExecRequest {
  2138	                command: "quick".into(),
  2139	                ..Default::default()
  2140	            })
  2141	            .unwrap();
  2142	        let (first, second) = block_on(async {
  2143	            let first = executor.execute(first).await.unwrap();
  2144	            let second = executor.execute(second).await.unwrap();
  2145	            (
  2146	                first.result().await.unwrap(),
  2147	                second.result().await.unwrap(),
  2148	            )
  2149	        });
  2150	        assert_eq!(
  2151	            first.sandbox,
  2152	            Some(ShellSandboxInfo {
  2153	                mode: SandboxMode::ReadOnly,
  2154	                denied: true,
  2155	                enforcement: Some(Enforcement::Partial),
  2156	                runner_failed: false,
  2157	            })
  2158	        );
  2159	        assert_eq!(
  2160	            second.sandbox,
  2161	            Some(ShellSandboxInfo {
  2162	                mode: SandboxMode::ReadOnly,
  2163	                denied: false,
  2164	                enforcement: Some(Enforcement::Full),
  2165	                runner_failed: false,
  2166	            })
  2167	        );
  2168	    }
  2169	    struct LegacyRecordingSandbox {
  2170	        calls: StdMutex<Vec<Vec<OsString>>>,
  2171	    }
  2172	
  2173	    impl ArgvSandbox for LegacyRecordingSandbox {
  2174	        fn confine(
  2175	            &self,
  2176	            argv: Vec<OsString>,
  2177	            policy: &Policy,
  2178	        ) -> Result<dsh_sandbox_sandbox::units::u110b::ConfinedArgv, SandboxError> {
  2179	            assert_eq!(policy.mode, SandboxMode::ReadOnly);
  2180	            self.calls.lock().unwrap().push(argv.clone());
  2181	            Ok(dsh_sandbox_sandbox::units::u110b::ConfinedArgv {
  2182	                argv: std::iter::once(OsString::from("legacy-runner"))
  2183	                    .chain(argv)
  2184	                    .collect(),
  2185	                enforcement: Enforcement::Full,
  2186	                denial_signatures: &[],
  2187	            })
  2188	        }
  2189	    }
  2190	
  2191	    #[test]
  2192	    fn compatibility_constructor_still_confines_unlabelled_shell_requests() {
  2193	        let sandbox = Arc::new(LegacyRecordingSandbox {
  2194	            calls: StdMutex::new(Vec::new()),
  2195	        });
  2196	        let subprocess = Arc::new(FixtureSubprocess::new(outcome(Some(0), "ok", "")));
  2197	        let shell = sandboxed_bash(
  2198	            shell_config(),
  2199	            Policy {
  2200	                mode: SandboxMode::ReadOnly,
  2201	                workspace_root: std::env::current_dir().unwrap(),
  2202	                additional_writable_roots: Vec::new(),
  2203	            },
  2204	            sandbox.clone(),
  2205	            subprocess.clone(),
  2206	        );
  2207	        let spec = shell
  2208	            .resolve(dsh_shell_shell::ShellRequest {
  2209	                command: "true".into(),
  2210	                ..Default::default()
  2211	            })
  2212	            .unwrap();
  2213	        let outcome = block_on(async { shell.execute(spec).unwrap().wait().await }).unwrap();
  2214	        assert_eq!(outcome.exit_code, Some(0));
  2215	        assert_eq!(
  2216	            sandbox.calls.lock().unwrap()[0],
  2217	            vec![
  2218	                OsString::from("bash"),
  2219	                OsString::from("-c"),
  2220	                OsString::from("true")
  2221	            ]
  2222	        );
  2223	        let specs = subprocess.specs.lock().unwrap();
  2224	        assert_eq!(specs[0].program, OsString::from("legacy-runner"));
  2225	        assert_eq!(
  2226	            specs[0].env.get(OsStr::new("TERM")),
  2227	            Some(&OsString::from("dumb"))
  2228	        );
  2229	    }
  2230	}
