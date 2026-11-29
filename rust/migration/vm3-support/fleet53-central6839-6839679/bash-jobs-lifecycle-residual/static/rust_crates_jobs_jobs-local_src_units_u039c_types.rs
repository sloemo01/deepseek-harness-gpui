     1	//! Shared job vocabulary mirrored from `@deepseek-ai/dsh-jobs`.
     2	//!
     3	//! The `dsh-jobs` migration unit is owned by another lane. These definitions
     4	//! keep this lane's implementation complete and independently compilable while
     5	//! preserving the same wire field names and lifecycle vocabulary.
     6	
     7	use std::fmt;
     8	use std::future::Future;
     9	use std::sync::{Arc, Mutex};
    10	
    11	use dsh_prelude::futures::future::{BoxFuture, Shared};
    12	use dsh_prelude::serde::{Deserialize, Serialize};
    13	
    14	/// Maximum exact integer representable by the JavaScript wire format.
    15	pub const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;
    16	
    17	/// Session identifier brand used by owner fencing and wire projections.
    18	///
    19	/// The canonical identity type belongs to the core-session migration lane;
    20	/// this transparent copy preserves the same wire representation without
    21	/// imposing a cross-lane dependency during independent implementation.
    22	#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
    23	#[serde(crate = "dsh_prelude::serde", transparent)]
    24	pub struct SessionId(pub String);
    25	
    26	impl SessionId {
    27	    pub fn new(value: impl Into<String>) -> Self {
    28	        Self(value.into())
    29	    }
    30	
    31	    pub fn as_str(&self) -> &str {
    32	        &self.0
    33	    }
    34	}
    35	
    36	impl fmt::Display for SessionId {
    37	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    38	        f.write_str(&self.0)
    39	    }
    40	}
    41	
    42	impl From<String> for SessionId {
    43	    fn from(value: String) -> Self {
    44	        Self(value)
    45	    }
    46	}
    47	
    48	impl From<&str> for SessionId {
    49	    fn from(value: &str) -> Self {
    50	        Self(value.to_owned())
    51	    }
    52	}
    53	
    54	/// Registry-issued opaque job id (`<kind>-<short-uuid>`).
    55	#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
    56	#[serde(crate = "dsh_prelude::serde", transparent)]
    57	pub struct JobId(pub String);
    58	
    59	impl JobId {
    60	    pub fn new(value: impl Into<String>) -> Self {
    61	        Self(value.into())
    62	    }
    63	
    64	    pub fn as_str(&self) -> &str {
    65	        &self.0
    66	    }
    67	}
    68	
    69	impl fmt::Display for JobId {
    70	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    71	        f.write_str(&self.0)
    72	    }
    73	}
    74	
    75	impl From<String> for JobId {
    76	    fn from(value: String) -> Self {
    77	        Self(value)
    78	    }
    79	}
    80	
    81	impl From<&str> for JobId {
    82	    fn from(value: &str) -> Self {
    83	        Self(value.to_owned())
    84	    }
    85	}
    86	
    87	/// Producer kind namespace. Kinds are opaque strings at this layer.
    88	pub type JobKind = String;
    89	
    90	/// Job lifecycle: `running`, optionally `stopping`, then exactly one terminal state.
    91	#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    92	#[serde(crate = "dsh_prelude::serde", rename_all = "lowercase")]
    93	pub enum JobStatus {
    94	    Running,
    95	    Stopping,
    96	    Completed,
    97	    Killed,
    98	    Failed,
    99	}
   100	
   101	impl JobStatus {
   102	    pub fn is_terminal(self) -> bool {
   103	        matches!(self, Self::Completed | Self::Killed | Self::Failed)
   104	    }
   105	
   106	    pub fn as_str(self) -> &'static str {
   107	        match self {
   108	            Self::Running => "running",
   109	            Self::Stopping => "stopping",
   110	            Self::Completed => "completed",
   111	            Self::Killed => "killed",
   112	            Self::Failed => "failed",
   113	        }
   114	    }
   115	}
   116	
   117	/// Terminal outcome status supplied by a producer.
   118	#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
   119	#[serde(crate = "dsh_prelude::serde", rename_all = "lowercase")]
   120	pub enum JobOutcomeStatus {
   121	    Completed,
   122	    Killed,
   123	    Failed,
   124	}
   125	
   126	impl JobOutcomeStatus {
   127	    pub fn as_job_status(self) -> JobStatus {
   128	        match self {
   129	            Self::Completed => JobStatus::Completed,
   130	            Self::Killed => JobStatus::Killed,
   131	            Self::Failed => JobStatus::Failed,
   132	        }
   133	    }
   134	
   135	    pub fn as_str(self) -> &'static str {
   136	        match self {
   137	            Self::Completed => "completed",
   138	            Self::Killed => "killed",
   139	            Self::Failed => "failed",
   140	        }
   141	    }
   142	}
   143	
   144	/// Stream label of one output chunk.
   145	#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
   146	#[serde(crate = "dsh_prelude::serde", rename_all = "lowercase")]
   147	pub enum JobChannel {
   148	    Stdout,
   149	    Stderr,
   150	    Log,
   151	}
   152	
   153	fn skip_false(value: &bool) -> bool {
   154	    !*value
   155	}
   156	
   157	/// One retained output chunk at an absolute byte offset.
   158	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   159	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   160	pub struct JobChunk {
   161	    pub at: u64,
   162	    pub text: String,
   163	    #[serde(default, skip_serializing_if = "Option::is_none")]
   164	    pub channel: Option<JobChannel>,
   165	    #[serde(default, skip_serializing_if = "skip_false")]
   166	    pub gap_before: bool,
   167	}
   168	
   169	/// Absolute output-ring coordinates projected with every job view.
   170	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   171	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   172	pub struct JobOutputCoordinates {
   173	    pub total: u64,
   174	    pub earliest: u64,
   175	    #[serde(default, skip_serializing_if = "Option::is_none")]
   176	    pub spill_paths: Option<Vec<String>>,
   177	}
   178	
   179	/// Fresh read-only projection of one job.
   180	#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   181	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   182	pub struct JobView {
   183	    pub id: JobId,
   184	    pub kind: String,
   185	    pub label: String,
   186	    #[serde(default, skip_serializing_if = "Option::is_none")]
   187	    pub owner: Option<SessionId>,
   188	    #[serde(default, skip_serializing_if = "Option::is_none")]
   189	    pub output_limit_bytes: Option<u64>,
   190	    pub status: JobStatus,
   191	    #[serde(default, skip_serializing_if = "Option::is_none")]
   192	    pub progress: Option<String>,
   193	    #[serde(default, skip_serializing_if = "Option::is_none")]
   194	    pub detail: Option<String>,
   195	    #[serde(default, skip_serializing_if = "Option::is_none")]
   196	    pub exit_code: Option<f64>,
   197	    pub started_at: u64,
   198	    #[serde(default, skip_serializing_if = "Option::is_none")]
   199	    pub finished_at: Option<u64>,
   200	    pub output: JobOutputCoordinates,
   201	}
   202	
   203	/// Tool dispatch that created a job.
   204	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   205	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   206	pub struct JobToolCall {
   207	    pub call_id: String,
   208	    pub root_call_id: String,
   209	}
   210	
   211	/// Durable identity and registration time of one owned job execution.
   212	#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   213	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   214	pub struct JobRegisteredData {
   215	    pub job_id: JobId,
   216	    pub owner: SessionId,
   217	    pub kind: String,
   218	    pub label: String,
   219	    pub started_at: u64,
   220	    #[serde(default, skip_serializing_if = "Option::is_none")]
   221	    pub tool_call: Option<JobToolCall>,
   222	}
   223	
   224	/// Durable terminal job record.
   225	#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   226	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   227	pub struct JobSettledData {
   228	    #[serde(flatten)]
   229	    pub registered: JobRegisteredData,
   230	    pub finished_at: u64,
   231	    pub status: JobOutcomeStatus,
   232	    pub cause: JobSettleCause,
   233	    pub producer_reported: bool,
   234	    #[serde(default, skip_serializing_if = "Option::is_none")]
   235	    pub detail: Option<String>,
   236	}
   237	
   238	/// Terminal result supplied by a producer through `JobHooks.done`.
   239	#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   240	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   241	pub struct JobOutcome {
   242	    pub status: JobOutcomeStatus,
   243	    #[serde(default, skip_serializing_if = "Option::is_none")]
   244	    pub detail: Option<String>,
   245	    #[serde(default, skip_serializing_if = "Option::is_none")]
   246	    pub exit_code: Option<f64>,
   247	    #[serde(default, skip_serializing_if = "Option::is_none")]
   248	    pub result: Option<String>,
   249	}
   250	
   251	/// One incremental read from a pull output source.
   252	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   253	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   254	pub struct JobSourceRead {
   255	    pub text: String,
   256	    pub next_offset: u64,
   257	    pub lossy: bool,
   258	    #[serde(default, skip_serializing_if = "Option::is_none")]
   259	    pub spill_path: Option<String>,
   260	}
   261	
   262	/// A pull source the registry pumps into the job's output ring.
   263	///
   264	/// TypeScript models producer failure by throwing. In Rust the equivalent
   265	/// contract is `Err(String)`; the registry contains the first failure exactly
   266	/// as it contains a throwing TypeScript source.
   267	pub struct JobOutputSource {
   268	    pub channel: Option<JobChannel>,
   269	    pub read: Box<dyn FnMut(u64) -> Result<JobSourceRead, String> + Send>,
   270	}
   271	
   272	impl JobOutputSource {
   273	    pub fn new(
   274	        channel: Option<JobChannel>,
   275	        read: impl FnMut(u64) -> Result<JobSourceRead, String> + Send + 'static,
   276	    ) -> Self {
   277	        Self {
   278	            channel,
   279	            read: Box::new(read),
   280	        }
   281	    }
   282	}
   283	
   284	impl fmt::Debug for JobOutputSource {
   285	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
   286	        f.debug_struct("JobOutputSource")
   287	            .field("channel", &self.channel)
   288	            .finish_non_exhaustive()
   289	    }
   290	}
   291	
   292	/// Options for one producer append.
   293	#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
   294	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   295	pub struct JobAppendOptions {
   296	    #[serde(default, skip_serializing_if = "Option::is_none")]
   297	    pub channel: Option<JobChannel>,
   298	    #[serde(default, skip_serializing_if = "skip_false")]
   299	    pub gap_before: bool,
   300	}
   301	
   302	/// Output and post-read state returned by the consuming registry read.
   303	#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   304	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   305	pub struct JobRead {
   306	    pub chunks: Vec<JobChunk>,
   307	    pub lossy: bool,
   308	    #[serde(default, skip_serializing_if = "Option::is_none")]
   309	    pub result: Option<String>,
   310	    pub job: JobView,
   311	}
   312	
   313	/// Result of one non-consuming absolute-offset read.
   314	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   315	#[serde(crate = "dsh_prelude::serde", rename_all = "camelCase")]
   316	pub struct JobOutputRead {
   317	    pub chunks: Vec<JobChunk>,
   318	    pub next: u64,
   319	    pub lossy: bool,
   320	}
   321	
   322	/// Why a job settled.
   323	#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
   324	#[serde(crate = "dsh_prelude::serde", rename_all = "lowercase")]
   325	pub enum JobSettleCause {
   326	    Producer,
   327	    Kill,
   328	    Teardown,
   329	}
   330	
   331	impl JobSettleCause {
   332	    pub fn as_str(self) -> &'static str {
   333	        match self {
   334	            Self::Producer => "producer",
   335	            Self::Kill => "kill",
   336	            Self::Teardown => "teardown",
   337	        }
   338	    }
   339	}
   340	
   341	/// One lifecycle or output event.
   342	#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   343	#[serde(crate = "dsh_prelude::serde", tag = "type", rename_all = "lowercase")]
   344	pub enum JobEvent {
   345	    Registered {
   346	        job: JobView,
   347	    },
   348	    Progress {
   349	        job: JobView,
   350	    },
   351	    Stopping {
   352	        job: JobView,
   353	    },
   354	    Removed {
   355	        job: JobView,
   356	    },
   357	    Settled {
   358	        job: JobView,
   359	        cause: JobSettleCause,
   360	        awaited: bool,
   361	    },
   362	    Output {
   363	        id: JobId,
   364	        #[serde(default, skip_serializing_if = "Option::is_none")]
   365	        owner: Option<SessionId>,
   366	        total: u64,
   367	    },
   368	}
   369	
   370	impl JobEvent {
   371	    pub fn event_type(&self) -> &'static str {
   372	        match self {
   373	            Self::Registered { .. } => "registered",
   374	            Self::Progress { .. } => "progress",
   375	            Self::Stopping { .. } => "stopping",
   376	            Self::Removed { .. } => "removed",
   377	            Self::Settled { .. } => "settled",
   378	            Self::Output { .. } => "output",
   379	        }
   380	    }
   381	
   382	    pub fn owner(&self) -> Option<&SessionId> {
   383	        match self {
   384	            Self::Registered { job }
   385	            | Self::Progress { job }
   386	            | Self::Stopping { job }
   387	            | Self::Removed { job }
   388	            | Self::Settled { job, .. } => job.owner.as_ref(),
   389	            Self::Output { owner, .. } => owner.as_ref(),
   390	        }
   391	    }
   392	}
   393	
   394	/// Who a subscription hears about.
   395	#[derive(Debug, Clone, PartialEq, Eq)]
   396	pub enum JobEventFilter {
   397	    /// That session's jobs plus every unowned job.
   398	    Owner(SessionId),
   399	    /// Every job in the process.
   400	    OwnersAll,
   401	    /// Owners composed under the subscribing scope.
   402	    OwnersScope,
   403	}
   404	
   405	/// Shared future type used for producer completion.
   406	pub type JobDoneFuture = Shared<BoxFuture<'static, Result<JobOutcome, String>>>;
   407	
   408	/// Cancellation hook shared by the runtime and producer.
   409	pub type JobCancelHook = Arc<Mutex<dyn FnMut(Option<String>) -> Result<(), String> + Send>>;
   410	
   411	/// Hooks through which the runtime controls and observes producer work.
   412	#[derive(Clone)]
   413	pub struct JobHooks {
   414	    pub cancel: JobCancelHook,
   415	    pub done: JobDoneFuture,
   416	}
   417	
   418	impl JobHooks {
   419	    pub fn new(
   420	        cancel: impl FnMut(Option<String>) -> Result<(), String> + Send + 'static,
   421	        done: impl Future<Output = Result<JobOutcome, String>> + Send + 'static,
   422	    ) -> Self {
   423	        use dsh_prelude::futures::FutureExt;
   424	
   425	        Self {
   426	            cancel: Arc::new(Mutex::new(cancel)),
   427	            done: Box::pin(done).boxed().shared(),
   428	        }
   429	    }
   430	}
   431	
   432	/// Structured job registry error. `code` is present exactly for the public
   433	/// coded failures carried by TypeScript `JobError`.
   434	#[derive(Debug, Clone, PartialEq, Eq)]
   435	pub struct JobError {
   436	    pub message: String,
   437	    pub code: Option<JobErrorCode>,
   438	    pub name: &'static str,
   439	}
   440	
   441	impl JobError {
   442	    pub fn coded(code: JobErrorCode, message: impl Into<String>) -> Self {
   443	        Self {
   444	            message: message.into(),
   445	            code: Some(code),
   446	            name: "JobError",
   447	        }
   448	    }
   449	
   450	    pub fn plain(message: impl Into<String>) -> Self {
   451	        Self {
   452	            message: message.into(),
   453	            code: None,
   454	            name: "Error",
   455	        }
   456	    }
   457	
   458	    pub fn wait_aborted() -> Self {
   459	        Self {
   460	            message: "wait aborted".to_owned(),
   461	            code: None,
   462	            name: "AbortError",
   463	        }
   464	    }
   465	}
   466	
   467	impl fmt::Display for JobError {
   468	    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
   469	        f.write_str(&self.message)
   470	    }
   471	}
   472	
   473	impl std::error::Error for JobError {}
   474	
   475	/// Public coded failure vocabulary.
   476	#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
   477	#[serde(crate = "dsh_prelude::serde")]
   478	pub enum JobErrorCode {
   479	    #[serde(rename = "JOB_CONTROLLER_UNAVAILABLE")]
   480	    ControllerUnavailable,
   481	    #[serde(rename = "JOB_LIMIT_REACHED")]
   482	    LimitReached,
   483	    #[serde(rename = "JOB_NOT_FOUND")]
   484	    NotFound,
   485	    #[serde(rename = "JOB_FOREIGN_SESSION")]
   486	    ForeignSession,
   487	    #[serde(rename = "JOB_OWNER_REGISTRY_UNAVAILABLE")]
   488	    OwnerRegistryUnavailable,
   489	    #[serde(rename = "JOB_OWNER_NOT_LIVE")]
   490	    OwnerNotLive,
   491	}
   492	
   493	impl JobErrorCode {
   494	    pub fn as_str(self) -> &'static str {
   495	        match self {
   496	            Self::ControllerUnavailable => "JOB_CONTROLLER_UNAVAILABLE",
   497	            Self::LimitReached => "JOB_LIMIT_REACHED",
   498	            Self::NotFound => "JOB_NOT_FOUND",
   499	            Self::ForeignSession => "JOB_FOREIGN_SESSION",
   500	            Self::OwnerRegistryUnavailable => "JOB_OWNER_REGISTRY_UNAVAILABLE",
   501	            Self::OwnerNotLive => "JOB_OWNER_NOT_LIVE",
   502	        }
   503	    }
   504	}
   505	
   506	/// JavaScript `JSON.stringify` spelling for a number used in diagnostics.
   507	pub fn json_number(value: f64) -> String {
   508	    if value.is_nan() || value.is_infinite() {
   509	        "null".to_owned()
   510	    } else if value.fract() == 0.0 {
   511	        format!("{value:.0}")
   512	    } else {
   513	        value.to_string()
   514	    }
   515	}
