     1	//! Process-local in-memory job registry.
     2	//!
     3	//! This is the Rust port of `packages/jobs/jobs-local/src/index.ts`. Cordis
     4	//! fibers and the real Agent/Session objects are cross-lane integration
     5	//! surfaces; this unit exposes narrow owner/session/scope facades while
     6	//! implementing the complete registry state machine locally.
     7	
     8	use std::collections::{HashMap, HashSet};
     9	use std::sync::atomic::{AtomicU64, Ordering};
    10	use std::sync::{Arc, Mutex};
    11	use std::time::{SystemTime, UNIX_EPOCH};
    12	
    13	use dsh_prelude::futures::FutureExt;
    14	use dsh_prelude::serde::{Deserialize, Serialize};
    15	use dsh_prelude::serde_json::{Map, Value, json};
    16	use dsh_prelude::tokio::{self, sync::watch};
    17	use dsh_prelude::uuid::Uuid;
    18	
    19	use super::events::{
    20	    ControllerRegistration, EventSubscription, JobEventHub, JobEventListener, JobScopeLayers,
    21	    ScopeGraph, ScopeKey, WarnSink, attach_controller,
    22	};
    23	use super::pump::{PumpHandle, PumpSink, start_pump};
    24	use super::ring::OutputRing;
    25	use super::types::{
    26	    JobAppendOptions, JobDoneFuture, JobError, JobErrorCode, JobEvent, JobEventFilter, JobHooks,
    27	    JobId, JobOutcome, JobOutputRead, JobOutputSource, JobRead, JobSettleCause, JobStatus,
    28	    JobToolCall, JobView, MAX_SAFE_INTEGER, SessionId, json_number,
    29	};
    30	
    31	/// Timeout code that distinguishes a bounded wait from caller cancellation.
    32	pub const TASK_WAIT_TIMEOUT: &str = "TASK_WAIT_TIMEOUT";
    33	
    34	const DEFAULT_MAX_CONCURRENT_JOBS_PER_OWNER: u64 = 10;
    35	const DEFAULT_RETAIN_BYTES: u64 = 256 * 1024;
    36	const DEFAULT_SETTLED_RETAIN_BYTES: u64 = 16 * 1024;
    37	const DEFAULT_PUMP_POLL_MS: u64 = 150;
    38	const MAX_TIMER_DELAY_MS: f64 = 2_147_483_647.0;
    39	
    40	/// Configuration for the process-local job registry.
    41	#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
    42	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
    43	pub struct Config {
    44	    pub max_concurrent_jobs_per_owner: Option<f64>,
    45	    pub retain_bytes: Option<f64>,
    46	    pub settled_retain_bytes: Option<f64>,
    47	    pub pump_poll_ms: Option<f64>,
    48	}
    49	
    50	#[derive(Debug, Clone, Copy)]
    51	struct ResolvedConfig {
    52	    max_concurrent_jobs_per_owner: u64,
    53	    retain_bytes: u64,
    54	    settled_retain_bytes: u64,
    55	    pump_poll_ms: u64,
    56	}
    57	
    58	fn positive_safe_integer(name: &str, value: f64) -> Result<u64, JobError> {
    59	    if !value.is_finite() || value.fract() != 0.0 || value <= 0.0 || value > MAX_SAFE_INTEGER as f64
    60	    {
    61	        return Err(JobError::plain(format!(
    62	            "invalid {name}: expected a positive safe integer, got {}",
    63	            json_number(value)
    64	        )));
    65	    }
    66	    Ok(value as u64)
    67	}
    68	
    69	impl Config {
    70	    fn resolve(self) -> Result<ResolvedConfig, JobError> {
    71	        Ok(ResolvedConfig {
    72	            max_concurrent_jobs_per_owner: self
    73	                .max_concurrent_jobs_per_owner
    74	                .map(|value| positive_safe_integer("maxConcurrentJobsPerOwner", value))
    75	                .transpose()?
    76	                .unwrap_or(DEFAULT_MAX_CONCURRENT_JOBS_PER_OWNER),
    77	            retain_bytes: self
    78	                .retain_bytes
    79	                .map(|value| positive_safe_integer("retainBytes", value))
    80	                .transpose()?
    81	                .unwrap_or(DEFAULT_RETAIN_BYTES),
    82	            settled_retain_bytes: self
    83	                .settled_retain_bytes
    84	                .map(|value| positive_safe_integer("settledRetainBytes", value))
    85	                .transpose()?
    86	                .unwrap_or(DEFAULT_SETTLED_RETAIN_BYTES),
    87	            pump_poll_ms: self
    88	                .pump_poll_ms
    89	                .map(|value| positive_safe_integer("pumpPollMs", value))
    90	                .transpose()?
    91	                .unwrap_or(DEFAULT_PUMP_POLL_MS),
    92	        })
    93	    }
    94	}
    95	
    96	fn epoch_ms() -> u64 {
    97	    SystemTime::now()
    98	        .duration_since(UNIX_EPOCH)
    99	        .unwrap_or_default()
   100	        .as_millis()
   101	        .min(u128::from(MAX_SAFE_INTEGER)) as u64
   102	}
   103	
   104	/// Session lifecycle appender adaptation point. The integration lane binds
   105	/// this to `Session.append`; this unit supplies exact event names and payloads.
   106	pub type SessionEventAppender = Arc<dyn Fn(&str, Value) -> Result<(), String> + Send + Sync>;
   107	
   108	/// Exact live owner instance. Reusing a session id after owner replacement
   109	/// deliberately creates a different `instance`, so old cleanup cannot cancel
   110	/// replacement work.
   111	#[derive(Clone)]
   112	pub struct JobOwner {
   113	    id: SessionId,
   114	    instance: Uuid,
   115	    scope: Option<ScopeKey>,
   116	    append_event: SessionEventAppender,
   117	}
   118	
   119	impl JobOwner {
   120	    pub fn new(id: SessionId, scope: Option<ScopeKey>, append_event: SessionEventAppender) -> Self {
   121	        Self {
   122	            id,
   123	            instance: Uuid::new_v4(),
   124	            scope,
   125	            append_event,
   126	        }
   127	    }
   128	
   129	    pub fn id(&self) -> &SessionId {
   130	        &self.id
   131	    }
   132	
   133	    pub fn scope(&self) -> Option<ScopeKey> {
   134	        self.scope
   135	    }
   136	
   137	    fn same_instance(&self, other: &Self) -> bool {
   138	        self.instance == other.instance
   139	    }
   140	}
   141	
   142	impl std::fmt::Debug for JobOwner {
   143	    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
   144	        f.debug_struct("JobOwner")
   145	            .field("id", &self.id)
   146	            .field("instance", &self.instance)
   147	            .field("scope", &self.scope)
   148	            .finish_non_exhaustive()
   149	    }
   150	}
   151	
   152	/// Narrow owner registry facade mirroring the live-agent lookup contract.
   153	#[derive(Clone, Default)]
   154	pub struct OwnerDirectory {
   155	    owners: Arc<Mutex<HashMap<SessionId, JobOwner>>>,
   156	}
   157	
   158	impl OwnerDirectory {
   159	    pub fn new() -> Self {
   160	        Self::default()
   161	    }
   162	
   163	    pub fn register(&self, owner: JobOwner) -> Result<(), JobError> {
   164	        let mut owners = self.owners.lock().expect("owner directory lock poisoned");
   165	        if owners.contains_key(&owner.id) {
   166	            return Err(JobError::plain(format!(
   167	                "agent already registered: {}",
   168	                owner.id
   169	            )));
   170	        }
   171	        owners.insert(owner.id.clone(), owner);
   172	        Ok(())
   173	    }
   174	
   175	    /// Remove only the exact owner instance, never a same-session replacement.
   176	    pub fn unregister(&self, owner: &JobOwner) -> bool {
   177	        let mut owners = self.owners.lock().expect("owner directory lock poisoned");
   178	        if owners
   179	            .get(&owner.id)
   180	            .is_some_and(|live| live.same_instance(owner))
   181	        {
   182	            owners.remove(&owner.id);
   183	            true
   184	        } else {
   185	            false
   186	        }
   187	    }
   188	
   189	    pub fn get(&self, id: &SessionId) -> Option<JobOwner> {
   190	        self.owners
   191	            .lock()
   192	            .expect("owner directory lock poisoned")
   193	            .get(id)
   194	            .cloned()
   195	    }
   196	
   197	    fn clear(&self) {
   198	        self.owners
   199	            .lock()
   200	            .expect("owner directory lock poisoned")
   201	            .clear();
   202	    }
   203	}
   204	
   205	/// Producer declaration passed to `LocalJobRegistry::start`.
   206	pub struct JobSpec {
   207	    pub kind: String,
   208	    pub label: String,
   209	    pub owner: Option<SessionId>,
   210	    pub tool_call: Option<JobToolCall>,
   211	    pub output_limit_bytes: Option<u64>,
   212	    pub output: Vec<JobOutputSource>,
   213	    pub run: Box<dyn FnOnce(JobHandle) -> Result<JobHooks, String> + Send>,
   214	}
   215	
   216	impl JobSpec {
   217	    pub fn new(
   218	        kind: impl Into<String>,
   219	        label: impl Into<String>,
   220	        run: impl FnOnce(JobHandle) -> Result<JobHooks, String> + Send + 'static,
   221	    ) -> Self {
   222	        Self {
   223	            kind: kind.into(),
   224	            label: label.into(),
   225	            owner: None,
   226	            tool_call: None,
   227	            output_limit_bytes: None,
   228	            output: Vec::new(),
   229	            run: Box::new(run),
   230	        }
   231	    }
   232	}
   233	
   234	#[derive(Debug)]
   235	struct JobShared {
   236	    id: JobId,
   237	    tool_call: Option<JobToolCall>,
   238	    kind: String,
   239	    label: String,
   240	    output_limit_bytes: Option<u64>,
   241	    owner: Option<JobOwner>,
   242	    status: JobStatus,
   243	    ring: OutputRing,
   244	    model_cursor: u64,
   245	    result_delivered: bool,
   246	    progress: Option<String>,
   247	    detail: Option<String>,
   248	    exit_code: Option<f64>,
   249	    result: Option<String>,
   250	    started_at: u64,
   251	    finished_at: Option<u64>,
   252	    kill_reason: Option<String>,
   253	    settle_cause: Option<JobSettleCause>,
   254	    waiter_ids: HashSet<u64>,
   255	    spill_paths: Vec<Option<String>>,
   256	    registered: bool,
   257	}
   258	
   259	struct TrackedJob {
   260	    shared: Arc<Mutex<JobShared>>,
   261	    cancel: super::types::JobCancelHook,
   262	    settled_tx: watch::Sender<bool>,
   263	    pump: Mutex<Option<PumpHandle>>,
   264	}
   265	
   266	fn lock_shared(shared: &Arc<Mutex<JobShared>>) -> std::sync::MutexGuard<'_, JobShared> {
   267	    shared.lock().expect("job state lock poisoned")
   268	}
   269	
   270	fn job_view(job: &JobShared) -> JobView {
   271	    let mut seen = HashSet::new();
   272	    let mut spill_paths = Vec::new();
   273	    for path in job.spill_paths.iter().flatten() {
   274	        if seen.insert(path.clone()) {
   275	            spill_paths.push(path.clone());
   276	        }
   277	    }
   278	    JobView {
   279	        id: job.id.clone(),
   280	        kind: job.kind.clone(),
   281	        label: job.label.clone(),
   282	        owner: job.owner.as_ref().map(|owner| owner.id.clone()),
   283	        output_limit_bytes: job.output_limit_bytes,
   284	        status: job.status,
   285	        progress: job.progress.clone(),
   286	        detail: job.detail.clone(),
   287	        exit_code: job.exit_code,
   288	        started_at: job.started_at,
   289	        finished_at: job.finished_at,
   290	        output: super::types::JobOutputCoordinates {
   291	            total: job.ring.total,
   292	            earliest: job.ring.earliest,
   293	            spill_paths: (!spill_paths.is_empty()).then_some(spill_paths),
   294	        },
   295	    }
   296	}
   297	
   298	#[derive(Clone, Copy, PartialEq, Eq)]
   299	enum Writer {
   300	    Producer,
   301	    Pump,
   302	}
   303	
   304	/// Producer face of one registered job.
   305	#[derive(Clone)]
   306	pub struct JobHandle {
   307	    id: JobId,
   308	    shared: Arc<Mutex<JobShared>>,
   309	    hub: JobEventHub,
   310	    retain_bytes: u64,
   311	    warn: WarnSink,
   312	}
   313	
   314	impl JobHandle {
   315	    pub fn id(&self) -> &JobId {
   316	        &self.id
   317	    }
   318	
   319	    /// Append one chunk to the output ring. Empty chunks are dropped without
   320	    /// waking observers; post-settlement producer writes warn and drop.
   321	    pub fn append(&self, text: impl Into<String>, options: Option<JobAppendOptions>) {
   322	        self.append_with_writer(text.into(), options, Writer::Producer);
   323	    }
   324	
   325	    /// Replace the live progress line. Settlement clears it.
   326	    pub fn update_progress(&self, line: impl Into<String>) {
   327	        let line = line.into();
   328	        let emission = {
   329	            let mut job = lock_shared(&self.shared);
   330	            if job.status.is_terminal() {
   331	                (self.warn)(format!(
   332	                    "jobs: progress update on settled job {} dropped",
   333	                    job.id
   334	                ));
   335	                None
   336	            } else {
   337	                job.progress = Some(line);
   338	                job.registered.then(|| (job_view(&job), job.owner.clone()))
   339	            }
   340	        };
   341	        if let Some((view, owner)) = emission {
   342	            emit_job_event(&self.hub, JobEvent::Progress { job: view }, owner.as_ref());
   343	        }
   344	    }
   345	
   346	    fn append_with_writer(&self, text: String, options: Option<JobAppendOptions>, writer: Writer) {
   347	        let emission = {
   348	            let mut job = lock_shared(&self.shared);
   349	            if job.status.is_terminal() {
   350	                if writer == Writer::Producer {
   351	                    (self.warn)(format!("jobs: append to settled job {} dropped", job.id));
   352	                }
   353	                None
   354	            } else if !job.ring.append(&text, options, self.retain_bytes) {
   355	                None
   356	            } else if job.registered {
   357	                Some((job.id.clone(), job.owner.clone(), job.ring.total))
   358	            } else {
   359	                None
   360	            }
   361	        };
   362	        if let Some((id, owner, total)) = emission {
   363	            emit_output_event(&self.hub, id, owner.as_ref(), total);
   364	        }
   365	    }
   366	}
   367	
   368	fn emit_job_event(hub: &JobEventHub, event: JobEvent, owner: Option<&JobOwner>) {
   369	    hub.emit(
   370	        event,
   371	        owner.map(JobOwner::id),
   372	        owner.and_then(JobOwner::scope),
   373	    );
   374	}
   375	
   376	fn emit_output_event(hub: &JobEventHub, id: JobId, owner: Option<&JobOwner>, total: u64) {
   377	    let event = JobEvent::Output {
   378	        id,
   379	        owner: owner.map(|owner| owner.id.clone()),
   380	        total,
   381	    };
   382	    hub.emit(
   383	        event,
   384	        owner.map(JobOwner::id),
   385	        owner.and_then(JobOwner::scope),
   386	    );
   387	}
   388	
   389	#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
   390	enum OwnerBucketKey {
   391	    Unowned,
   392	    Instance(Uuid),
   393	}
   394	
   395	fn owner_bucket_key(owner: Option<&JobOwner>) -> OwnerBucketKey {
   396	    owner.map_or(OwnerBucketKey::Unowned, |owner| {
   397	        OwnerBucketKey::Instance(owner.instance)
   398	    })
   399	}
   400	
   401	#[derive(Default)]
   402	struct RegistryState {
   403	    order: Vec<JobId>,
   404	    jobs: HashMap<JobId, Arc<TrackedJob>>,
   405	    // Starting a producer is observable but does not commit its row until the
   406	    // starter returns. Reserve an active slot across that window so concurrent
   407	    // Rust callers cannot overrun a limit that was atomic in JavaScript.
   408	    pending_active: HashMap<OwnerBucketKey, u64>,
   409	}
   410	
   411	impl RegistryState {
   412	    fn insert(&mut self, job: Arc<TrackedJob>) {
   413	        let id = lock_shared(&job.shared).id.clone();
   414	        self.order.push(id.clone());
   415	        self.jobs.insert(id, job);
   416	    }
   417	
   418	    fn remove(&mut self, id: &JobId) -> Option<Arc<TrackedJob>> {
   419	        let removed = self.jobs.remove(id);
   420	        if removed.is_some() {
   421	            self.order.retain(|candidate| candidate != id);
   422	        }
   423	        removed
   424	    }
   425	}
   426	
   427	static NEXT_WAITER_ID: AtomicU64 = AtomicU64::new(1);
   428	
   429	/// The in-memory `jobs` registry.
   430	#[derive(Clone)]
   431	pub struct LocalJobRegistry {
   432	    state: Arc<Mutex<RegistryState>>,
   433	    layers: JobScopeLayers,
   434	    hub: JobEventHub,
   435	    owners: Option<OwnerDirectory>,
   436	    config: ResolvedConfig,
   437	    warn: WarnSink,
   438	}
   439	
   440	impl LocalJobRegistry {
   441	    /// Construct with an owner directory and a fresh scope graph.
   442	    pub fn new(config: Config) -> Result<Self, JobError> {
   443	        Self::with_owner_directory(
   444	            config,
   445	            Some(OwnerDirectory::new()),
   446	            ScopeGraph::new(),
   447	            Arc::new(|message| dsh_prelude::tracing::warn!("{message}")),
   448	        )
   449	    }
   450	
   451	    /// Construct against explicit integration facades. Passing `None` for the
   452	    /// owner directory preserves the `JOB_OWNER_REGISTRY_UNAVAILABLE` seam.
   453	    pub fn with_owner_directory(
   454	        config: Config,
   455	        owners: Option<OwnerDirectory>,
   456	        graph: ScopeGraph,
   457	        warn: WarnSink,
   458	    ) -> Result<Self, JobError> {
   459	        let config = config.resolve()?;
   460	        let layers = JobScopeLayers::new(graph);
   461	        let hub = JobEventHub::new(layers.clone(), warn.clone());
   462	        Ok(Self {
   463	            state: Arc::new(Mutex::new(RegistryState::default())),
   464	            layers,
   465	            hub,
   466	            owners,
   467	            config,
   468	            warn,
   469	        })
   470	    }
   471	
   472	    pub fn scope_graph(&self) -> ScopeGraph {
   473	        self.layers.graph()
   474	    }
   475	
   476	    pub fn owner_directory(&self) -> Option<OwnerDirectory> {
   477	        self.owners.clone()
   478	    }
   479	
   480	    /// Subscribe to lifecycle and output events. `scope` is the subscribing
   481	    /// composition scope; use `None` for an unscoped registration.
   482	    pub fn subscribe(
   483	        &self,
   484	        scope: Option<ScopeKey>,
   485	        filter: JobEventFilter,
   486	        listener: JobEventListener,
   487	    ) -> EventSubscription {
   488	        self.hub.subscribe(scope, filter, listener)
   489	    }
   490	
   491	    /// Attach a controller token in `scope`. A global (`None`) controller
   492	    /// serves every owner; a scoped controller serves its composition chain.
   493	    pub fn attach_controller(
   494	        &self,
   495	        scope: Option<ScopeKey>,
   496	        name: impl Into<String>,
   497	    ) -> ControllerRegistration {
   498	        attach_controller(&self.layers, scope, name)
   499	    }
   500	
   501	    /// Register the live owner instance used for session-id resolution.
   502	    pub fn register_owner(&self, owner: JobOwner) -> Result<(), JobError> {
   503	        self.owners
   504	            .as_ref()
   505	            .ok_or_else(|| {
   506	                JobError::coded(
   507	                    JobErrorCode::OwnerRegistryUnavailable,
   508	                    "background job ownership requires the agent registry (load @deepseek-ai/dsh-agent)",
   509	                )
   510	            })?
   511	            .register(owner)
   512	    }
   513	
   514	    /// Preflight, start producer work, atomically register it, and return its id.
   515	    pub fn start(&self, spec: JobSpec) -> Result<JobId, JobError> {
   516	        let owner = self.resolve_owner(spec.owner.as_ref())?;
   517	        if !self.serves_owner(owner.as_ref()) {
   518	            return Err(JobError::coded(
   519	                JobErrorCode::ControllerUnavailable,
   520	                "background jobs unavailable: no job controller serves this agent (load @deepseek-ai/dsh-tool-jobs in its composition)",
   521	            ));
   522	        }
   523	        if spec.kind.is_empty() {
   524	            return Err(JobError::plain(
   525	                "invalid job kind: expected a non-empty string",
   526	            ));
   527	        }
   528	        if spec.label.is_empty() {
   529	            return Err(JobError::plain(
   530	                "invalid job label: expected a non-empty string",
   531	            ));
   532	        }
   533	        if let Some(limit) = spec.output_limit_bytes
   534	            && (limit == 0 || limit > MAX_SAFE_INTEGER)
   535	        {
   536	            return Err(JobError::plain(format!(
   537	                "invalid outputLimitBytes: expected a positive safe integer, got {limit}"
   538	            )));
   539	        }
   540	
   541	        let reservation = owner_bucket_key(owner.as_ref());
   542	        if !self.reserve_active_slot(reservation, owner.as_ref()) {
   543	            return Err(JobError::coded(
   544	                JobErrorCode::LimitReached,
   545	                format!(
   546	                    "background job limit reached for this owner (limit: {}); use job_kill to stop an unneeded job, wait for it to finish, then retry",
   547	                    self.config.max_concurrent_jobs_per_owner
   548	                ),
   549	            ));
   550	        }
   551	
   552	        let id = self.allocate_id(&spec.kind);
   553	        let shared = Arc::new(Mutex::new(JobShared {
   554	            id: id.clone(),
   555	            tool_call: spec.tool_call.clone(),
   556	            kind: spec.kind.clone(),
   557	            label: spec.label.clone(),
   558	            output_limit_bytes: spec.output_limit_bytes,
   559	            owner: owner.clone(),
   560	            status: JobStatus::Running,
   561	            ring: OutputRing::new(),
   562	            model_cursor: 0,
   563	            result_delivered: false,
   564	            progress: None,
   565	            detail: None,
   566	            exit_code: None,
   567	            result: None,
   568	            started_at: epoch_ms(),
   569	            finished_at: None,
   570	            kill_reason: None,
   571	            settle_cause: None,
   572	            waiter_ids: HashSet::new(),
   573	            spill_paths: Vec::new(),
   574	            registered: false,
   575	        }));
   576	        let handle = JobHandle {
   577	            id: id.clone(),
   578	            shared: shared.clone(),
   579	            hub: self.hub.clone(),
   580	            retain_bytes: self.config.retain_bytes,
   581	            warn: self.warn.clone(),
   582	        };
   583	
   584	        let hooks = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
   585	            (spec.run)(handle.clone()).map_err(JobError::plain)
   586	        }));
   587	        let hooks = match hooks {
   588	            Ok(Ok(hooks)) => hooks,
   589	            Ok(Err(error)) => {
   590	                self.release_active_slot(reservation);
   591	                return Err(error);
   592	            }
   593	            Err(payload) => {
   594	                self.release_active_slot(reservation);
   595	                std::panic::resume_unwind(payload);
   596	            }
   597	        };
   598	        let (settled_tx, _) = watch::channel(false);
   599	        let tracked = Arc::new(TrackedJob {
   600	            shared: shared.clone(),
   601	            cancel: hooks.cancel.clone(),
   602	            settled_tx,
   603	            pump: Mutex::new(None),
   604	        });
   605	
   606	        // Binding registration is the commit: writes staged inside the starter
   607	        // are already present and later handle calls emit normally.
   608	        lock_shared(&shared).registered = true;
   609	        {
   610	            let mut state = self.state.lock().expect("job registry lock poisoned");
   611	            state.insert(tracked.clone());
   612	            Self::release_active_slot_in(&mut state, reservation);
   613	        }
   614	        self.record_session_event(&tracked, None);
   615	        self.emit(
   616	            JobEvent::Registered {
   617	                job: self.view_tracked(&tracked),
   618	            },
   619	            owner.as_ref(),
   620	        );
   621	
   622	        let done_for_settlement: JobDoneFuture = hooks.done.clone();
   623	        if !spec.output.is_empty() {
   624	            let guarded = spec
   625	                .output
   626	                .into_iter()
   627	                .map(|source| self.guard_source(id.clone(), source))
   628	                .collect();
   629	            let spill_shared = shared.clone();
   630	            let pump_handle_for_sink = handle.clone();
   631	            let sink = PumpSink::new(
   632	                move |text, options| {
   633	                    pump_handle_for_sink.append_with_writer(text, options, Writer::Pump);
   634	                },
   635	                move |index, path| {
   636	                    let mut job = lock_shared(&spill_shared);
   637	                    if job.spill_paths.len() <= index {
   638	                        job.spill_paths.resize(index + 1, None);
   639	                    }
   640	                    job.spill_paths[index] = path;
   641	                },
   642	            );
   643	            let done_for_until = hooks.done.clone();
   644	            let terminal_rx = tracked.settled_tx.subscribe();
   645	            let until = async move {
   646	                tokio::select! {
   647	                    biased;
   648	                    _ = done_for_until => {}
   649	                    _ = wait_for_terminal_signal(terminal_rx) => {}
   650	                }
   651	            };
   652	            match start_pump(guarded, sink, self.config.pump_poll_ms as f64, until) {
   653	                Ok(pump) => {
   654	                    *tracked.pump.lock().expect("job pump lock poisoned") = Some(pump);
   655	                }
   656	                Err(error) => {
   657	                    (self.warn)(format!(
   658	                        "jobs: failed to start output pump for {id}: {error}"
   659	                    ));
   660	                }
   661	            }
   662	        }
   663	
   664	        let registry = self.clone();
   665	        let tracked_for_settlement = tracked.clone();
   666	        tokio::spawn(async move {
   667	            let producer_result = done_for_settlement.await;
   668	            let pump = tracked_for_settlement
   669	                .pump
   670	                .lock()
   671	                .expect("job pump lock poisoned")
   672	                .clone();
   673	            if let Some(pump) = pump {
   674	                let _ = pump.done().await;
   675	            }
   676	            let (outcome, producer_reported) = match producer_result {
   677	                Ok(outcome) => (outcome, true),
   678	                Err(error) => {
   679	                    let id = lock_shared(&tracked_for_settlement.shared).id.clone();
   680	                    (registry.warn)(format!(
   681	                        "jobs: job {id} producer done promise rejected (producer contract violation): {error}"
   682	                    ));
   683	                    (
   684	                        JobOutcome {
   685	                            status: super::types::JobOutcomeStatus::Failed,
   686	                            detail: Some(error),
   687	                            exit_code: None,
   688	                            result: None,
   689	                        },
   690	                        false,
   691	                    )
   692	                }
   693	            };
   694	            let cause = lock_shared(&tracked_for_settlement.shared)
   695	                .settle_cause
   696	                .unwrap_or(JobSettleCause::Producer);
   697	            registry.settle(&tracked_for_settlement, outcome, cause, producer_reported);
   698	        });
   699	        Ok(id)
   700	    }
   701	
   702	    /// List caller-owned and unowned jobs in registration order.
   703	    pub fn list(&self, caller: Option<&SessionId>) -> Vec<JobView> {
   704	        let jobs = {
   705	            let state = self.state.lock().expect("job registry lock poisoned");
   706	            state
   707	                .order
   708	                .iter()
   709	                .filter_map(|id| state.jobs.get(id).cloned())
   710	                .collect::<Vec<_>>()
   711	        };
   712	        jobs.into_iter()
   713	            .filter(|job| {
   714	                let shared = lock_shared(&job.shared);
   715	                shared
   716	                    .owner
   717	                    .as_ref()
   718	                    .is_none_or(|owner| Some(owner.id()) == caller)
   719	            })
   720	            .map(|job| self.view_tracked(&job))
   721	            .collect()
   722	    }
   723	
   724	    /// Project one job without changing its cursor.
   725	    pub fn get(&self, id: &JobId, caller: Option<&SessionId>) -> Result<JobView, JobError> {
   726	        Ok(self.view_tracked(&self.expect(id, caller)?))
   727	    }
   728	
   729	    /// Consume output from the model cursor and advance it to the current total.
   730	    pub fn read(&self, id: &JobId, caller: Option<&SessionId>) -> Result<JobRead, JobError> {
   731	        let tracked = self.expect(id, caller)?;
   732	        let mut job = lock_shared(&tracked.shared);
   733	        let read = job.ring.read_from(job.model_cursor);
   734	        job.model_cursor = job.ring.total;
   735	        let result = if job.status.is_terminal() && !job.result_delivered {
   736	            job.result.clone()
   737	        } else {
   738	            None
   739	        };
   740	        if result.is_some() {
   741	            job.result_delivered = true;
   742	        }
   743	        if job.status.is_terminal() {
   744	            job.ring.trim(self.config.settled_retain_bytes);
   745	        }
   746	        Ok(JobRead {
   747	            chunks: read.chunks,
   748	            lossy: read.lossy,
   749	            result,
   750	            job: job_view(&job),
   751	        })
   752	    }
   753	
   754	    /// Read retained output at an absolute offset without moving the model cursor.
   755	    pub fn read_at(
   756	        &self,
   757	        id: &JobId,
   758	        from: u64,
   759	        caller: Option<&SessionId>,
   760	    ) -> Result<JobOutputRead, JobError> {
   761	        let tracked = self.expect(id, caller)?;
   762	        if from > MAX_SAFE_INTEGER {
   763	            return Err(JobError::plain(format!(
   764	                "invalid output read offset: expected a non-negative safe integer, got {from}"
   765	            )));
   766	        }
   767	        Ok(lock_shared(&tracked.shared).ring.read_from(from))
   768	    }
   769	
   770	    /// Request cancellation and mark the job stopping.
   771	    pub fn kill(
   772	        &self,
   773	        id: &JobId,
   774	        caller: Option<&SessionId>,
   775	        reason: Option<String>,
   776	    ) -> Result<KillResult, JobError> {
   777	        let tracked = self.expect(id, caller)?;
   778	        if lock_shared(&tracked.shared).status.is_terminal() {
   779	            return Ok(KillResult::AlreadyFinished);
   780	        }
   781	        // Cancel first so a producer error leaves lifecycle state unchanged.
   782	        call_cancel(&tracked.cancel, reason.clone()).map_err(JobError::plain)?;
   783	        let emission = {
   784	            let mut job = lock_shared(&tracked.shared);
   785	            if job.status.is_terminal() {
   786	                None
   787	            } else {
   788	                job.status = JobStatus::Stopping;
   789	                if let Some(reason) = reason {
   790	                    job.kill_reason = Some(reason);
   791	                }
   792	                job.settle_cause = Some(JobSettleCause::Kill);
   793	                Some((job_view(&job), job.owner.clone()))
   794	            }
   795	        };
   796	        if let Some((view, owner)) = emission {
   797	            emit_job_event(&self.hub, JobEvent::Stopping { job: view }, owner.as_ref());
   798	        }
   799	        Ok(KillResult::Requested)
   800	    }
   801	
   802	    /// Wait for settlement or timeout without cancelling the job.
   803	    pub async fn wait(
   804	        &self,
   805	        id: &JobId,
   806	        timeout_ms: f64,
   807	        caller: Option<&SessionId>,
   808	    ) -> Result<JobView, JobError> {
   809	        self.wait_with_cancellation(id, timeout_ms, caller, std::future::pending::<()>())
   810	            .await
   811	    }
   812	
   813	    /// Wait with an explicit cancellation future. Cancellation rejects only
   814	    /// the wait; after settlement the terminal projection wins.
   815	    pub async fn wait_with_cancellation<F>(
   816	        &self,
   817	        id: &JobId,
   818	        timeout_ms: f64,
   819	        caller: Option<&SessionId>,
   820	        cancellation: F,
   821	    ) -> Result<JobView, JobError>
   822	    where
   823	        F: std::future::Future + Send,
   824	    {
   825	        let tracked = self.expect(id, caller)?;
   826	        if !timeout_ms.is_finite() || timeout_ms <= 0.0 {
   827	            return Err(JobError::plain(format!(
   828	                "invalid wait timeout: expected a positive number of milliseconds, got {}",
   829	                json_number(timeout_ms)
   830	            )));
   831	        }
   832	        if timeout_ms > MAX_TIMER_DELAY_MS {
   833	            return Err(JobError::plain(
   834	                "deadline timeoutMs must be a positive finite number no greater than 2147483647",
   835	            ));
   836	        }
   837	        let mut settled_rx = tracked.settled_tx.subscribe();
   838	        let waiter_id = NEXT_WAITER_ID.fetch_add(1, Ordering::Relaxed);
   839	        {
   840	            let mut job = lock_shared(&tracked.shared);
   841	            if job.status.is_terminal() {
   842	                return Ok(job_view(&job));
   843	            }
   844	            job.waiter_ids.insert(waiter_id);
   845	        }
   846	        let duration = std::time::Duration::from_secs_f64(timeout_ms / 1000.0);
   847	        let mut cancellation = cancellation.boxed();
   848	        enum Wake {
   849	            Settled,
   850	            Timeout,
   851	            Cancelled,
   852	        }
   853	        let wake = tokio::select! {
   854	            biased;
   855	            _ = &mut cancellation => Wake::Cancelled,
   856	            result = settled_rx.changed() => {
   857	                if result.is_ok() { Wake::Settled } else { Wake::Settled }
   858	            }
   859	            _ = tokio::time::sleep(duration) => Wake::Timeout,
   860	        };
   861	        let terminal = {
   862	            let mut job = lock_shared(&tracked.shared);
   863	            job.waiter_ids.remove(&waiter_id);
   864	            job.status.is_terminal()
   865	        };
   866	        match wake {
   867	            Wake::Settled | Wake::Timeout => Ok(self.view_tracked(&tracked)),
   868	            // The oracle settlement synchronously releases every waiter before
   869	            // anything else can react, so a wait whose job has already settled
   870	            // resolves even when the caller's cancellation lands in the same
   871	            // window; only a genuinely unsettled wait reports the abort.
   872	            Wake::Cancelled if terminal => Ok(self.view_tracked(&tracked)),
   873	            Wake::Cancelled => Err(JobError::wait_aborted()),
   874	        }
   875	    }
   876	
   877	    /// Drop one settled job's record from the visible set and announce removal.
   878	    pub fn remove(&self, id: &JobId, caller: Option<&SessionId>) -> Result<(), JobError> {
   879	        let tracked = self.expect(id, caller)?;
   880	        let status = lock_shared(&tracked.shared).status;
   881	        if !status.is_terminal() {
   882	            return Err(JobError::plain(format!(
   883	                "job {id} is still {}; kill it and wait for settlement before removing it",
   884	                status.as_str()
   885	            )));
   886	        }
   887	        self.drop_jobs(vec![tracked]);
   888	        Ok(())
   889	    }
   890	
   891	    /// Drain one exact owner instance: cancel live jobs, await settlement,
   892	    /// and remove every owned record. Old cleanup cannot affect a same-session
   893	    /// replacement because instance identity must match exactly.
   894	    pub async fn dispose_owner(&self, owner: &JobOwner) {
   895	        if let Some(directory) = &self.owners {
   896	            directory.unregister(owner);
   897	        }
   898	        let owned = self.jobs_matching(|job| {
   899	            job.owner
   900	                .as_ref()
   901	                .is_some_and(|candidate| candidate.same_instance(owner))
   902	        });
   903	        self.cancel_for_teardown(&owned, "owner disposed");
   904	        for job in &owned {
   905	            wait_for_terminal(job).await;
   906	        }
   907	        self.drop_jobs(owned);
   908	    }
   909	
   910	    /// Cancel live jobs, await settlement, drop every record, and detach the
   911	    /// owner directory facade. Throwing cancels force-fail only their records.
   912	    pub async fn dispose_all(&self) {
   913	        let all = {
   914	            let state = self.state.lock().expect("job registry lock poisoned");
   915	            state.jobs.values().cloned().collect::<Vec<_>>()
   916	        };
   917	        self.cancel_for_teardown(&all, "jobs service disposed");
   918	        for job in &all {
   919	            wait_for_terminal(job).await;
   920	        }
   921	        self.drop_jobs(all);
   922	        if let Some(directory) = &self.owners {
   923	            directory.clear();
   924	        }
   925	    }
   926	
   927	    fn resolve_owner(&self, session: Option<&SessionId>) -> Result<Option<JobOwner>, JobError> {
   928	        let Some(session) = session else {
   929	            return Ok(None);
   930	        };
   931	        let Some(directory) = &self.owners else {
   932	            return Err(JobError::coded(
   933	                JobErrorCode::OwnerRegistryUnavailable,
   934	                "background job ownership requires the agent registry (load @deepseek-ai/dsh-agent)",
   935	            ));
   936	        };
   937	        let Some(owner) = directory.get(session) else {
   938	            return Err(JobError::coded(
   939	                JobErrorCode::OwnerNotLive,
   940	                format!(
   941	                    "session \"{session}\" has no live agent (background job owner must be live)"
   942	                ),
   943	            ));
   944	        };
   945	        Ok(Some(owner))
   946	    }
   947	
   948	    fn serves_owner(&self, owner: Option<&JobOwner>) -> bool {
   949	        self.layers.serves(owner.and_then(JobOwner::scope))
   950	    }
   951	
   952	    fn release_active_slot_in(state: &mut RegistryState, key: OwnerBucketKey) {
   953	        if let Some(count) = state.pending_active.get_mut(&key) {
   954	            *count = count.saturating_sub(1);
   955	            if *count == 0 {
   956	                state.pending_active.remove(&key);
   957	            }
   958	        }
   959	    }
   960	
   961	    fn release_active_slot(&self, key: OwnerBucketKey) {
   962	        let mut state = self.state.lock().expect("job registry lock poisoned");
   963	        Self::release_active_slot_in(&mut state, key);
   964	    }
   965	
   966	    fn reserve_active_slot(&self, key: OwnerBucketKey, owner: Option<&JobOwner>) -> bool {
   967	        let mut state = self.state.lock().expect("job registry lock poisoned");
   968	        let active = state
   969	            .jobs
   970	            .values()
   971	            .filter(|job| {
   972	                let shared = lock_shared(&job.shared);
   973	                let same_owner = match (&shared.owner, owner) {
   974	                    (None, None) => true,
   975	                    (Some(actual), Some(expected)) => actual.same_instance(expected),
   976	                    _ => false,
   977	                };
   978	                same_owner && matches!(shared.status, JobStatus::Running | JobStatus::Stopping)
   979	            })
   980	            .count() as u64;
   981	        let pending = state.pending_active.get(&key).copied().unwrap_or(0);
   982	        if active + pending >= self.config.max_concurrent_jobs_per_owner {
   983	            return false;
   984	        }
   985	        *state.pending_active.entry(key).or_insert(0) += 1;
   986	        true
   987	    }
   988	
   989	    fn allocate_id(&self, kind: &str) -> JobId {
   990	        loop {
   991	            let raw = Uuid::new_v4().simple().to_string();
   992	            let id = JobId::new(format!("{kind}-{}", &raw[..16]));
   993	            if !self
   994	                .state
   995	                .lock()
   996	                .expect("job registry lock poisoned")
   997	                .jobs
   998	                .contains_key(&id)
   999	            {
  1000	                return id;
  1001	            }
  1002	        }
  1003	    }
  1004	
  1005	    fn expect(&self, id: &JobId, caller: Option<&SessionId>) -> Result<Arc<TrackedJob>, JobError> {
  1006	        let job = self
  1007	            .state
  1008	            .lock()
  1009	            .expect("job registry lock poisoned")
  1010	            .jobs
  1011	            .get(id)
  1012	            .cloned()
  1013	            .ok_or_else(|| JobError::coded(JobErrorCode::NotFound, format!("unknown job {id}")))?;
  1014	        let owner_id = lock_shared(&job.shared)
  1015	            .owner
  1016	            .as_ref()
  1017	            .map(|owner| owner.id.clone());
  1018	        if let Some(owner_id) = owner_id
  1019	            && Some(&owner_id) != caller
  1020	        {
  1021	            return Err(JobError::coded(
  1022	                JobErrorCode::ForeignSession,
  1023	                format!(
  1024	                    "job {} belongs to another session",
  1025	                    lock_shared(&job.shared).id
  1026	                ),
  1027	            ));
  1028	        }
  1029	        Ok(job)
  1030	    }
  1031	
  1032	    fn view_tracked(&self, tracked: &Arc<TrackedJob>) -> JobView {
  1033	        job_view(&lock_shared(&tracked.shared))
  1034	    }
  1035	
  1036	    fn emit(&self, event: JobEvent, owner: Option<&JobOwner>) {
  1037	        emit_job_event(&self.hub, event, owner);
  1038	    }
  1039	
  1040	    fn record_session_event(
  1041	        &self,
  1042	        tracked: &Arc<TrackedJob>,
  1043	        settlement: Option<SettlementRecord>,
  1044	    ) {
  1045	        let settled = settlement.is_some();
  1046	        let (owner, data) = {
  1047	            let job = lock_shared(&tracked.shared);
  1048	            let Some(owner) = job.owner.clone() else {
  1049	                return;
  1050	            };
  1051	            let mut data = Map::new();
  1052	            data.insert("jobId".to_owned(), json!(job.id));
  1053	            data.insert("owner".to_owned(), json!(owner.id));
  1054	            data.insert("kind".to_owned(), json!(job.kind));
  1055	            data.insert("label".to_owned(), json!(job.label));
  1056	            data.insert("startedAt".to_owned(), json!(job.started_at));
  1057	            if let Some(tool_call) = &job.tool_call {
  1058	                data.insert("toolCall".to_owned(), json!(tool_call));
  1059	            }
  1060	            if let Some(settlement) = settlement {
  1061	                data.insert("finishedAt".to_owned(), json!(settlement.finished_at));
  1062	                data.insert("status".to_owned(), json!(settlement.status));
  1063	                data.insert("cause".to_owned(), json!(settlement.cause.as_str()));
  1064	                data.insert(
  1065	                    "producerReported".to_owned(),
  1066	                    json!(settlement.producer_reported),
  1067	                );
  1068	                if let Some(detail) = settlement.detail {
  1069	                    data.insert("detail".to_owned(), json!(detail));
  1070	                }
  1071	            }
  1072	            (owner, Value::Object(data))
  1073	        };
  1074	        let kind = if settled {
  1075	            "job/settled"
  1076	        } else {
  1077	            "job/registered"
  1078	        };
  1079	        let id = lock_shared(&tracked.shared).id.clone();
  1080	        if let Err(error) = (owner.append_event)(kind, data) {
  1081	            (self.warn)(format!(
  1082	                "jobs: failed to record lifecycle for {id}: {error}"
  1083	            ));
  1084	        }
  1085	    }
  1086	
  1087	    fn guard_source(&self, id: JobId, source: JobOutputSource) -> JobOutputSource {
  1088	        let channel = source.channel;
  1089	        let mut read = source.read;
  1090	        let mut failed = false;
  1091	        let warn = self.warn.clone();
  1092	        JobOutputSource::new(channel, move |from_byte| {
  1093	            if failed {
  1094	                return Ok(super::types::JobSourceRead {
  1095	                    text: String::new(),
  1096	                    next_offset: from_byte,
  1097	                    lossy: false,
  1098	                    spill_path: None,
  1099	                });
  1100	            }
  1101	            match read(from_byte) {
  1102	                Ok(value) => Ok(value),
  1103	                Err(error) => {
  1104	                    failed = true;
  1105	                    (warn)(format!(
  1106	                        "jobs: output source for {id} failed; its stream stops here: {error}"
  1107	                    ));
  1108	                    Ok(super::types::JobSourceRead {
  1109	                        text: String::new(),
  1110	                        next_offset: from_byte,
  1111	                        lossy: false,
  1112	                        spill_path: None,
  1113	                    })
  1114	                }
  1115	            }
  1116	        })
  1117	    }
  1118	
  1119	    fn settle(
  1120	        &self,
  1121	        tracked: &Arc<TrackedJob>,
  1122	        outcome: JobOutcome,
  1123	        cause: JobSettleCause,
  1124	        producer_reported: bool,
  1125	    ) {
  1126	        let (owner, settlement_record) = {
  1127	            let mut job = lock_shared(&tracked.shared);
  1128	            if job.status.is_terminal() {
  1129	                return;
  1130	            }
  1131	            let status = outcome.status.as_job_status();
  1132	            job.status = status;
  1133	            if outcome.status == super::types::JobOutcomeStatus::Killed && job.kill_reason.is_some()
  1134	            {
  1135	                let kill_reason = job.kill_reason.clone().expect("checked kill reason");
  1136	                job.detail = Some(match outcome.detail.clone() {
  1137	                    Some(detail) => format!("{detail}; {kill_reason}"),
  1138	                    None => kill_reason,
  1139	                });
  1140	            } else if outcome.detail.is_some() {
  1141	                job.detail = outcome.detail.clone();
  1142	            }
  1143	            job.progress = None;
  1144	            job.exit_code = outcome.exit_code;
  1145	            job.result = outcome.result.clone();
  1146	            job.finished_at = Some(epoch_ms());
  1147	            let settlement_record = SettlementRecord {
  1148	                finished_at: job.finished_at.expect("settlement assigned"),
  1149	                status: outcome.status,
  1150	                cause,
  1151	                producer_reported,
  1152	                detail: job.detail.clone(),
  1153	            };
  1154	            (job.owner.clone(), settlement_record)
  1155	        };
  1156	        // The durable settlement sees the terminal record before the ring is
  1157	        // reduced; the ring trim is the next synchronous mutation after the
  1158	        // append attempt, matching the TypeScript operation order.
  1159	        self.record_session_event(tracked, Some(settlement_record));
  1160	
  1161	        let (view, owner, awaited) = {
  1162	            let mut job = lock_shared(&tracked.shared);
  1163	            let trim_to = self
  1164	                .config
  1165	                .settled_retain_bytes
  1166	                .max(job.ring.total.saturating_sub(job.model_cursor));
  1167	            job.ring.trim(trim_to);
  1168	            let awaited = !job.waiter_ids.is_empty();
  1169	            job.waiter_ids.clear();
  1170	            (job_view(&job), job.owner.clone().or(owner), awaited)
  1171	        };
  1172	        let _ = tracked.settled_tx.send(true);
  1173	        let owner_for_event = owner.clone();
  1174	        self.emit(
  1175	            JobEvent::Settled {
  1176	                job: view.clone(),
  1177	                cause,
  1178	                awaited,
  1179	            },
  1180	            owner_for_event.as_ref(),
  1181	        );
  1182	        let (id, total) = {
  1183	            let job = lock_shared(&tracked.shared);
  1184	            (job.id.clone(), job.ring.total)
  1185	        };
  1186	        emit_output_event(&self.hub, id, owner.as_ref(), total);
  1187	    }
  1188	
  1189	    fn jobs_matching(&self, predicate: impl Fn(&JobShared) -> bool) -> Vec<Arc<TrackedJob>> {
  1190	        let jobs = {
  1191	            let state = self.state.lock().expect("job registry lock poisoned");
  1192	            state.jobs.values().cloned().collect::<Vec<_>>()
  1193	        };
  1194	        jobs.into_iter()
  1195	            .filter(|job| predicate(&lock_shared(&job.shared)))
  1196	            .collect()
  1197	    }
  1198	
  1199	    fn drop_jobs(&self, jobs: Vec<Arc<TrackedJob>>) {
  1200	        for job in jobs {
  1201	            let removed = self
  1202	                .state
  1203	                .lock()
  1204	                .expect("job registry lock poisoned")
  1205	                .remove(&lock_shared(&job.shared).id);
  1206	            if let Some(removed) = removed {
  1207	                let view = self.view_tracked(&removed);
  1208	                let owner = lock_shared(&removed.shared).owner.clone();
  1209	                self.emit(JobEvent::Removed { job: view }, owner.as_ref());
  1210	            }
  1211	        }
  1212	    }
  1213	
  1214	    fn cancel_for_teardown(&self, jobs: &[Arc<TrackedJob>], reason: &str) {
  1215	        for job in jobs {
  1216	            {
  1217	                let mut shared = lock_shared(&job.shared);
  1218	                if shared.status.is_terminal() {
  1219	                    continue;
  1220	                }
  1221	                shared.settle_cause = Some(JobSettleCause::Teardown);
  1222	            }
  1223	            match call_cancel(&job.cancel, Some(reason.to_owned())) {
  1224	                Ok(()) => {
  1225	                    let emission = {
  1226	                        let mut shared = lock_shared(&job.shared);
  1227	                        if shared.status.is_terminal() {
  1228	                            None
  1229	                        } else {
  1230	                            shared.status = JobStatus::Stopping;
  1231	                            Some((job_view(&shared), shared.owner.clone()))
  1232	                        }
  1233	                    };
  1234	                    if let Some((view, owner)) = emission {
  1235	                        emit_job_event(&self.hub, JobEvent::Stopping { job: view }, owner.as_ref());
  1236	                    }
  1237	                }
  1238	                Err(error) => {
  1239	                    let id = lock_shared(&job.shared).id.clone();
  1240	                    let detail =
  1241	                        format!("cancel threw during teardown; work may be orphaned: {error}");
  1242	                    (self.warn)(format!(
  1243	                        "jobs: cancel of {id} threw during teardown; job record forced failed and work may be orphaned: {error}"
  1244	                    ));
  1245	                    self.settle(
  1246	                        job,
  1247	                        JobOutcome {
  1248	                            status: super::types::JobOutcomeStatus::Failed,
  1249	                            detail: Some(detail),
  1250	                            exit_code: None,
  1251	                            result: None,
  1252	                        },
  1253	                        JobSettleCause::Teardown,
  1254	                        false,
  1255	                    );
  1256	                }
  1257	            }
  1258	        }
  1259	    }
  1260	}
  1261	
  1262	#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
  1263	#[serde(crate = "dsh_prelude::serde", rename_all = "kebab-case")]
  1264	pub enum KillResult {
  1265	    Requested,
  1266	    AlreadyFinished,
  1267	}
  1268	
  1269	struct SettlementRecord {
  1270	    finished_at: u64,
  1271	    status: super::types::JobOutcomeStatus,
  1272	    cause: JobSettleCause,
  1273	    producer_reported: bool,
  1274	    detail: Option<String>,
  1275	}
  1276	
  1277	fn call_cancel(cancel: &super::types::JobCancelHook, reason: Option<String>) -> Result<(), String> {
  1278	    let mut guard = cancel
  1279	        .lock()
  1280	        .unwrap_or_else(|poisoned| poisoned.into_inner());
  1281	    (guard)(reason)
  1282	}
  1283	
  1284	async fn wait_for_terminal_signal(mut receiver: watch::Receiver<bool>) {
  1285	    if *receiver.borrow() {
  1286	        return;
  1287	    }
  1288	    while receiver.changed().await.is_ok() {
  1289	        if *receiver.borrow() {
  1290	            return;
  1291	        }
  1292	    }
  1293	}
  1294	
  1295	async fn wait_for_terminal(tracked: &Arc<TrackedJob>) {
  1296	    if lock_shared(&tracked.shared).status.is_terminal() {
  1297	        return;
  1298	    }
  1299	    wait_for_terminal_signal(tracked.settled_tx.subscribe()).await;
  1300	}
  1301	
  1302	#[cfg(test)]
  1303	mod tests {
  1304	    use super::*;
  1305	    use dsh_prelude::tokio::sync::oneshot;
  1306	    use std::time::Duration;
  1307	
  1308	    struct ProducerParts {
  1309	        spec: JobSpec,
  1310	        settle: oneshot::Sender<JobOutcome>,
  1311	        cancels: Arc<Mutex<Vec<Option<String>>>>,
  1312	    }
  1313	
  1314	    fn build_producer(
  1315	        mut cancel: impl FnMut(Option<String>) -> Result<(), String> + Send + 'static,
  1316	    ) -> ProducerParts {
  1317	        let (settle, done) = oneshot::channel::<JobOutcome>();
  1318	        let hooks = JobHooks::new(move |reason| cancel(reason), async move {
  1319	            match done.await {
  1320	                Ok(outcome) => Ok(outcome),
  1321	                Err(error) => Err(error.to_string()),
  1322	            }
  1323	        });
  1324	        let spec = JobSpec::new("bash", "sleep 60", move |_| Ok(hooks));
  1325	        ProducerParts {
  1326	            spec,
  1327	            settle,
  1328	            cancels: Arc::new(Mutex::new(Vec::new())),
  1329	        }
  1330	    }
  1331	
  1332	    fn producer() -> ProducerParts {
  1333	        let cancels = Arc::new(Mutex::new(Vec::new()));
  1334	        let cancel_log = cancels.clone();
  1335	        let mut parts = build_producer(move |reason| {
  1336	            cancel_log.lock().unwrap().push(reason);
  1337	            Ok(())
  1338	        });
  1339	        parts.cancels = cancels;
  1340	        parts
  1341	    }
  1342	
  1343	    fn harness(config: Config) -> LocalJobRegistry {
  1344	        let registry = LocalJobRegistry::new(config).unwrap();
  1345	        registry.attach_controller(None, "test-controller");
  1346	        registry
  1347	    }
  1348	
  1349	    fn collect_events(
  1350	        registry: &LocalJobRegistry,
  1351	    ) -> (Arc<Mutex<Vec<JobEvent>>>, EventSubscription) {
  1352	        let events = Arc::new(Mutex::new(Vec::new()));
  1353	        let writer = events.clone();
  1354	        let subscription = registry.subscribe(
  1355	            None,
  1356	            JobEventFilter::OwnersAll,
  1357	            Arc::new(move |event| writer.lock().unwrap().push(event)),
  1358	        );
  1359	        (events, subscription)
  1360	    }
  1361	
  1362	    fn register_owner(
  1363	        registry: &LocalJobRegistry,
  1364	        id: &str,
  1365	        scope: Option<ScopeKey>,
  1366	    ) -> (JobOwner, Arc<Mutex<Vec<(String, Value)>>>) {
  1367	        let records = Arc::new(Mutex::new(Vec::new()));
  1368	        let recorder = records.clone();
  1369	        let owner = JobOwner::new(
  1370	            SessionId::from(id),
  1371	            scope,
  1372	            Arc::new(move |kind, data| {
  1373	                recorder.lock().unwrap().push((kind.to_owned(), data));
  1374	                Ok(())
  1375	            }),
  1376	        );
  1377	        registry.register_owner(owner.clone()).unwrap();
  1378	        (owner, records)
  1379	    }
  1380	
  1381	    fn outcome(status: super::super::types::JobOutcomeStatus) -> JobOutcome {
  1382	        JobOutcome {
  1383	            status,
  1384	            detail: None,
  1385	            exit_code: None,
  1386	            result: None,
  1387	        }
  1388	    }
  1389	
  1390	    #[tokio::test]
  1391	    async fn start_refuses_when_no_controller_and_validates_identity() {
  1392	        let registry = LocalJobRegistry::new(Config::default()).unwrap();
  1393	        let err = registry.start(producer().spec).unwrap_err();
  1394	        assert_eq!(err.code, Some(JobErrorCode::ControllerUnavailable));
  1395	        assert!(
  1396	            err.message
  1397	                .contains("background jobs unavailable: no job controller serves this agent")
  1398	        );
  1399	
  1400	        let registry = harness(Config::default());
  1401	        let mut empty_kind = producer();
  1402	        empty_kind.spec.kind.clear();
  1403	        assert!(
  1404	            registry
  1405	                .start(empty_kind.spec)
  1406	                .unwrap_err()
  1407	                .message
  1408	                .contains("invalid job kind")
  1409	        );
  1410	        let mut empty_label = producer();
  1411	        empty_label.spec.label.clear();
  1412	        assert!(
  1413	            registry
  1414	                .start(empty_label.spec)
  1415	                .unwrap_err()
  1416	                .message
  1417	                .contains("invalid job label")
  1418	        );
  1419	        let mut bad_limit = producer();
  1420	        bad_limit.spec.output_limit_bytes = Some(0);
  1421	        assert!(
  1422	            registry
  1423	                .start(bad_limit.spec)
  1424	                .unwrap_err()
  1425	                .message
  1426	                .contains("invalid outputLimitBytes")
  1427	        );
  1428	    }
  1429	
  1430	    #[tokio::test]
  1431	    async fn staged_writes_settlement_result_and_events_match_lifecycle() {
  1432	        let registry = harness(Config::default());
  1433	        let (events, _subscription) = collect_events(&registry);
  1434	        let mut parts = producer();
  1435	        let run = std::mem::replace(
  1436	            &mut parts.spec.run,
  1437	            Box::new(|_| unreachable!("replaced twice")),
  1438	        );
  1439	        parts.spec.run = Box::new(move |handle| {
  1440	            handle.append("staged", None);
  1441	            handle.update_progress("half");
  1442	            run(handle)
  1443	        });
  1444	        let id = registry.start(parts.spec).unwrap();
  1445	        assert!(id.as_str().starts_with("bash-"));
  1446	        assert_eq!(id.as_str().len(), "bash-".len() + 16);
  1447	        assert_eq!(registry.read_at(&id, 0, None).unwrap().chunks.len(), 1);
  1448	        assert!(
  1449	            events
  1450	                .lock()
  1451	                .unwrap()
  1452	                .iter()
  1453	                .all(|event| event.event_type() == "registered")
  1454	        );
  1455	
  1456	        parts
  1457	            .settle
  1458	            .send(JobOutcome {
  1459	                status: super::super::types::JobOutcomeStatus::Completed,
  1460	                detail: Some("done".to_owned()),
  1461	                exit_code: Some(0.0),
  1462	                result: Some("result text".to_owned()),
  1463	            })
  1464	            .unwrap();
  1465	        let view = registry.wait(&id, 1000.0, None).await.unwrap();
  1466	        assert_eq!(view.status, JobStatus::Completed);
  1467	        assert_eq!(view.detail.as_deref(), Some("done"));
  1468	        assert!(view.progress.is_none());
  1469	
  1470	        let first = registry.read(&id, None).unwrap();
  1471	        assert_eq!(first.result.as_deref(), Some("result text"));
  1472	        let second = registry.read(&id, None).unwrap();
  1473	        assert!(second.result.is_none());
  1474	
  1475	        let kinds: Vec<&'static str> = events
  1476	            .lock()
  1477	            .unwrap()
  1478	            .iter()
  1479	            .map(JobEvent::event_type)
  1480	            .collect();
  1481	        assert_eq!(kinds, vec!["registered", "settled", "output"]);
  1482	    }
  1483	
  1484	    #[tokio::test]
  1485	    async fn exact_owner_buckets_and_access_fencing() {
  1486	        let registry = harness(Config {
  1487	            max_concurrent_jobs_per_owner: Some(1.0),
  1488	            ..Config::default()
  1489	        });
  1490	        let (alice, _) = register_owner(&registry, "alice", None);
  1491	        let mut owned = producer();
  1492	        owned.spec.owner = Some(alice.id().clone());
  1493	        let owned_id = registry.start(owned.spec).unwrap();
  1494	
  1495	        let foreign = registry
  1496	            .get(&owned_id, Some(&SessionId::from("bob")))
  1497	            .unwrap_err();
  1498	        assert_eq!(foreign.code, Some(JobErrorCode::ForeignSession));
  1499	        assert!(registry.get(&owned_id, None).is_err());
  1500	        assert!(
  1501	            registry
  1502	                .get(&owned_id, Some(&SessionId::from("alice")))
  1503	                .is_ok()
  1504	        );
  1505	
  1506	        let mut replacement = producer();
  1507	        replacement.spec.owner = Some(alice.id().clone());
  1508	        let limited = registry.start(replacement.spec).unwrap_err();
  1509	        assert_eq!(limited.code, Some(JobErrorCode::LimitReached));
  1510	
  1511	        // The unowned bucket is separate from every exact-owner bucket.
  1512	        let unowned = producer();
  1513	        assert!(registry.start(unowned.spec).is_ok());
  1514	        assert_eq!(registry.list(None).len(), 1);
  1515	        assert_eq!(registry.list(Some(&SessionId::from("alice"))).len(), 2);
  1516	
  1517	        owned
  1518	            .settle
  1519	            .send(outcome(super::super::types::JobOutcomeStatus::Completed))
  1520	            .unwrap();
  1521	        registry
  1522	            .wait(&owned_id, 1000.0, Some(&SessionId::from("alice")))
  1523	            .await
  1524	            .unwrap();
  1525	        let replacement = producer();
  1526	        let mut replacement = replacement;
  1527	        replacement.spec.owner = Some(alice.id().clone());
  1528	        assert!(registry.start(replacement.spec).is_ok());
  1529	    }
  1530	
  1531	    #[tokio::test]
  1532	    async fn dynamic_scope_parent_routes_controllers_and_events_after_recomposition() {
  1533	        let registry = LocalJobRegistry::new(Config::default()).unwrap();
  1534	        let generation_one = ScopeKey::new();
  1535	        let generation_two = ScopeKey::new();
  1536	        let owner_scope = ScopeKey::new();
  1537	        let current = Arc::new(Mutex::new(Some(generation_one)));
  1538	        let resolve_current = current.clone();
  1539	        registry
  1540	            .scope_graph()
  1541	            .bind_dynamic_scope_parent(
  1542	                owner_scope,
  1543	                Arc::new(move || *resolve_current.lock().unwrap()),
  1544	            )
  1545	            .unwrap();
  1546	        let heard_one = Arc::new(Mutex::new(0usize));
  1547	        let heard_two = Arc::new(Mutex::new(0usize));
  1548	        let write_one = heard_one.clone();
  1549	        let write_two = heard_two.clone();
  1550	        let _one = registry.subscribe(
  1551	            Some(generation_one),
  1552	            JobEventFilter::OwnersScope,
  1553	            Arc::new(move |_| *write_one.lock().unwrap() += 1),
  1554	        );
  1555	        let _two = registry.subscribe(
  1556	            Some(generation_two),
  1557	            JobEventFilter::OwnersScope,
  1558	            Arc::new(move |_| *write_two.lock().unwrap() += 1),
  1559	        );
  1560	        registry.attach_controller(Some(generation_one), "preset-one");
  1561	        let (owner, _) = register_owner(&registry, "alice", Some(owner_scope));
  1562	        let mut first = producer();
  1563	        first.spec.owner = Some(owner.id().clone());
  1564	        registry.start(first.spec).unwrap();
  1565	        assert_eq!(*heard_one.lock().unwrap(), 1);
  1566	        assert_eq!(*heard_two.lock().unwrap(), 0);
  1567	
  1568	        *current.lock().unwrap() = Some(generation_two);
  1569	        let mut refused = producer();
  1570	        refused.spec.owner = Some(owner.id().clone());
  1571	        assert_eq!(
  1572	            registry.start(refused.spec).unwrap_err().code,
  1573	            Some(JobErrorCode::ControllerUnavailable)
  1574	        );
  1575	        registry.attach_controller(Some(generation_two), "preset-two");
  1576	        let mut second = producer();
  1577	        second.spec.owner = Some(owner.id().clone());
  1578	        registry.start(second.spec).unwrap();
  1579	        assert_eq!(*heard_one.lock().unwrap(), 1);
  1580	        assert_eq!(*heard_two.lock().unwrap(), 1);
  1581	    }
  1582	
  1583	    #[tokio::test]
  1584	    async fn kill_merges_reason_only_into_killed_settlement() {
  1585	        let registry = harness(Config::default());
  1586	        let (events, _subscription) = collect_events(&registry);
  1587	        let parts = producer();
  1588	        let id = registry.start(parts.spec).unwrap();
  1589	        assert_eq!(
  1590	            registry
  1591	                .kill(&id, None, Some("cancelled by the user".to_owned()))
  1592	                .unwrap(),
  1593	            KillResult::Requested
  1594	        );
  1595	        assert_eq!(
  1596	            *parts.cancels.lock().unwrap(),
  1597	            vec![Some("cancelled by the user".to_owned())]
  1598	        );
  1599	        parts
  1600	            .settle
  1601	            .send(JobOutcome {
  1602	                status: super::super::types::JobOutcomeStatus::Killed,
  1603	                detail: Some("signal: SIGTERM".to_owned()),
  1604	                exit_code: None,
  1605	                result: None,
  1606	            })
  1607	            .unwrap();
  1608	        let view = registry.wait(&id, 1000.0, None).await.unwrap();
  1609	        assert_eq!(
  1610	            view.detail.as_deref(),
  1611	            Some("signal: SIGTERM; cancelled by the user")
  1612	        );
  1613	        assert!(events.lock().unwrap().iter().any(|event| matches!(
  1614	            event,
  1615	            JobEvent::Settled {
  1616	                cause: JobSettleCause::Kill,
  1617	                ..
  1618	            }
  1619	        )));
  1620	    }
  1621	
  1622	    #[tokio::test]
  1623	    async fn wait_releases_before_settled_event_and_reports_awaited() {
  1624	        let registry = harness(Config::default());
  1625	        let (events, _subscription) = collect_events(&registry);
  1626	        let parts = producer();
  1627	        let id = registry.start(parts.spec).unwrap();
  1628	        let waiter_registry = registry.clone();
  1629	        let waiter_id = id.clone();
  1630	        let waiter =
  1631	            tokio::spawn(async move { waiter_registry.wait(&waiter_id, 1000.0, None).await });
  1632	        tokio::task::yield_now().await;
  1633	        parts
  1634	            .settle
  1635	            .send(outcome(super::super::types::JobOutcomeStatus::Completed))
  1636	            .unwrap();
  1637	        let view = waiter.await.unwrap().unwrap();
  1638	        assert_eq!(view.status, JobStatus::Completed);
  1639	        assert!(
  1640	            events
  1641	                .lock()
  1642	                .unwrap()
  1643	                .iter()
  1644	                .any(|event| matches!(event, JobEvent::Settled { awaited: true, .. }))
  1645	        );
  1646	
  1647	        let timeout_parts = producer();
  1648	        let timeout_id = registry.start(timeout_parts.spec).unwrap();
  1649	        let live = registry.wait(&timeout_id, 1.0, None).await.unwrap();
  1650	        assert_eq!(live.status, JobStatus::Running);
  1651	    }
  1652	
  1653	    #[tokio::test]
  1654	    async fn cancellation_after_settlement_still_delivers_the_terminal_projection() {
  1655	        let registry = harness(Config::default());
  1656	        let parts = producer();
  1657	        let id = registry.start(parts.spec).unwrap();
  1658	        let (release_tx, release_rx) = oneshot::channel::<()>();
  1659	        let waiter_registry = registry.clone();
  1660	        let waiter_id = id.clone();
  1661	        let waiter = tokio::spawn(async move {
  1662	            waiter_registry
  1663	                .wait_with_cancellation(&waiter_id, 5_000.0, None, async {
  1664	                    let _ = release_rx.await;
  1665	                })
  1666	                .await
  1667	        });
  1668	        tokio::task::yield_now().await;
  1669	        parts
  1670	            .settle
  1671	            .send(outcome(super::super::types::JobOutcomeStatus::Completed))
  1672	            .unwrap();
  1673	        // Wait for the settlement to commit before the cancellation lands:
  1674	        // the oracle releases waiters inside settlement, so the terminal
  1675	        // projection is owed however the caller's cancellation then fires.
  1676	        registry.wait(&id, 1000.0, None).await.unwrap();
  1677	        // The settlement already released the waiter, so this cancellation
  1678	        // typically lands after the waiter future completed; either way the
  1679	        // terminal projection is what the waiter observes.
  1680	        let _ = release_tx.send(());
  1681	        let view = waiter.await.unwrap().unwrap();
  1682	        assert_eq!(view.status, JobStatus::Completed);
  1683	    }
  1684	
  1685	    #[tokio::test]
  1686	    async fn cancellation_before_settlement_rejects_the_wait_only() {
  1687	        let registry = harness(Config::default());
  1688	        let parts = producer();
  1689	        let id = registry.start(parts.spec).unwrap();
  1690	        let (release_tx, release_rx) = oneshot::channel::<()>();
  1691	        let waiter_registry = registry.clone();
  1692	        let waiter_id = id.clone();
  1693	        let waiter = tokio::spawn(async move {
  1694	            waiter_registry
  1695	                .wait_with_cancellation(&waiter_id, 5_000.0, None, async {
  1696	                    let _ = release_rx.await;
  1697	                })
  1698	                .await
  1699	        });
  1700	        tokio::task::yield_now().await;
  1701	        release_tx.send(()).unwrap();
  1702	        let error = waiter.await.unwrap().unwrap_err();
  1703	        assert_eq!(error.name, "AbortError");
  1704	        // The job itself is untouched by the caller's cancellation.
  1705	        assert_eq!(registry.get(&id, None).unwrap().status, JobStatus::Running);
  1706	    }
  1707	
  1708	    #[tokio::test]
  1709	    async fn owner_disposal_cancels_awaits_and_removes_owned_rows() {
  1710	        let registry = harness(Config::default());
  1711	        let (events, _subscription) = collect_events(&registry);
  1712	        let (owner, _) = register_owner(&registry, "alice", None);
  1713	        let mut parts = producer();
  1714	        parts.spec.owner = Some(owner.id().clone());
  1715	        let id = registry.start(parts.spec).unwrap();
  1716	
  1717	        let disposal_registry = registry.clone();
  1718	        let disposal_owner = owner.clone();
  1719	        let disposal =
  1720	            tokio::spawn(async move { disposal_registry.dispose_owner(&disposal_owner).await });
  1721	        tokio::task::yield_now().await;
  1722	        assert_eq!(
  1723	            *parts.cancels.lock().unwrap(),
  1724	            vec![Some("owner disposed".to_owned())]
  1725	        );
  1726	        parts
  1727	            .settle
  1728	            .send(outcome(super::super::types::JobOutcomeStatus::Killed))
  1729	            .unwrap();
  1730	        disposal.await.unwrap();
  1731	        assert!(registry.list(Some(owner.id())).is_empty());
  1732	        assert!(events.lock().unwrap().iter().any(|event| matches!(
  1733	            event,
  1734	            JobEvent::Settled {
  1735	                cause: JobSettleCause::Teardown,
  1736	                ..
  1737	            }
  1738	        )));
  1739	        assert!(events.lock().unwrap().iter().any(|event| matches!(
  1740	            event,
  1741	            JobEvent::Removed { job } if job.id == id
  1742	        )));
  1743	    }
  1744	
  1745	    #[tokio::test]
  1746	    async fn throwing_teardown_cancel_force_fails_without_waiting_for_producer() {
  1747	        let warnings = Arc::new(Mutex::new(Vec::new()));
  1748	        let warning_writer = warnings.clone();
  1749	        let registry = LocalJobRegistry::with_owner_directory(
  1750	            Config::default(),
  1751	            Some(OwnerDirectory::new()),
  1752	            ScopeGraph::new(),
  1753	            Arc::new(move |message| warning_writer.lock().unwrap().push(message)),
  1754	        )
  1755	        .unwrap();
  1756	        registry.attach_controller(None, "test-controller");
  1757	        let (events, _subscription) = collect_events(&registry);
  1758	        let parts = build_producer(|_| Err("cancel boom".to_owned()));
  1759	        registry.start(parts.spec).unwrap();
  1760	        registry.dispose_all().await;
  1761	        assert!(warnings.lock().unwrap().iter().any(|message| {
  1762	            message.contains("job record forced failed and work may be orphaned")
  1763	        }));
  1764	        assert!(events.lock().unwrap().iter().any(|event| matches!(
  1765	            event,
  1766	            JobEvent::Settled { cause: JobSettleCause::Teardown, job, .. }
  1767	                if job.status == JobStatus::Failed
  1768	                    && job.detail.as_deref().is_some_and(|detail| detail.contains("cancel threw during teardown"))
  1769	        )));
  1770	    }
  1771	
  1772	    #[tokio::test]
  1773	    async fn pull_sources_pump_spill_and_final_drain_before_settlement() {
  1774	        let registry = harness(Config {
  1775	            pump_poll_ms: Some(1.0),
  1776	            ..Config::default()
  1777	        });
  1778	        let reads = Arc::new(Mutex::new(std::collections::VecDeque::from([
  1779	            ("first".to_owned(), Some("/spill/out.log".to_owned())),
  1780	            ("last".to_owned(), Some("/spill/out.log".to_owned())),
  1781	        ])));
  1782	        let read_state = reads.clone();
  1783	        let source = JobOutputSource::new(None, move |_| {
  1784	            let next = read_state.lock().unwrap().pop_front();
  1785	            let (text, spill_path) = next.unwrap_or((String::new(), None));
  1786	            Ok(super::super::types::JobSourceRead {
  1787	                text,
  1788	                next_offset: 0,
  1789	                lossy: false,
  1790	                spill_path,
  1791	            })
  1792	        });
  1793	        let mut parts = producer();
  1794	        parts.spec.output = vec![source];
  1795	        let id = registry.start(parts.spec).unwrap();
  1796	        for _ in 0..20 {
  1797	            if registry.read_at(&id, 0, None).unwrap().next > 0 {
  1798	                break;
  1799	            }
  1800	            tokio::time::sleep(Duration::from_millis(1)).await;
  1801	        }
  1802	        assert!(registry.read_at(&id, 0, None).unwrap().next > 0);
  1803	        parts
  1804	            .settle
  1805	            .send(outcome(super::super::types::JobOutcomeStatus::Completed))
  1806	            .unwrap();
  1807	        registry.wait(&id, 1000.0, None).await.unwrap();
  1808	        let read = registry.read_at(&id, 0, None).unwrap();
  1809	        let text: String = read
  1810	            .chunks
  1811	            .iter()
  1812	            .map(|chunk| chunk.text.as_str())
  1813	            .collect();
  1814	        assert!(text.contains("first"));
  1815	        assert!(text.contains("last"));
  1816	        assert_eq!(
  1817	            registry.get(&id, None).unwrap().output.spill_paths,
  1818	            Some(vec!["/spill/out.log".to_owned()])
  1819	        );
  1820	    }
  1821	
  1822	    #[tokio::test]
  1823	    async fn owned_lifecycle_records_precede_live_events() {
  1824	        let registry = harness(Config::default());
  1825	        let (owner, records) = register_owner(&registry, "alice", None);
  1826	        let mut parts = producer();
  1827	        parts.spec.owner = Some(owner.id().clone());
  1828	        parts.spec.tool_call = Some(JobToolCall {
  1829	            call_id: "call-1".to_owned(),
  1830	            root_call_id: "root-1".to_owned(),
  1831	        });
  1832	        let id = registry.start(parts.spec).unwrap();
  1833	        parts
  1834	            .settle
  1835	            .send(outcome(super::super::types::JobOutcomeStatus::Failed))
  1836	            .unwrap();
  1837	        registry.wait(&id, 1000.0, Some(owner.id())).await.unwrap();
  1838	        let records = records.lock().unwrap();
  1839	        assert_eq!(records.len(), 2);
  1840	        assert_eq!(records[0].0, "job/registered");
  1841	        assert_eq!(records[1].0, "job/settled");
  1842	        assert_eq!(records[0].1["jobId"], json!(id));
  1843	        assert_eq!(records[0].1["toolCall"]["callId"], json!("call-1"));
  1844	        assert_eq!(records[1].1["cause"], json!("producer"));
  1845	        assert_eq!(records[1].1["producerReported"], json!(true));
  1846	    }
  1847	}
