     1	//! Port of the three tool executors in `index.ts`: `job_output` (including
     2	//! its bounded wait and user-steer release), `job_list`, and `job_kill`.
     3	//! Registry and agent facts arrive through narrow async facades the
     4	//! integration layer implements over the real services.
     5	
     6	use std::sync::Arc;
     7	
     8	use dsh_prelude::async_trait;
     9	
    10	use super::controller::ToolJobsController;
    11	use super::notice::read_body;
    12	use super::render::{PublicJobSnapshot, public_job};
    13	use super::schema::{
    14	    KillOutcome, RELEASED_BY_USER_STEERED, ToolArgsError, merge_released_detail, validate_job_id,
    15	    validate_timeout_ms,
    16	};
    17	use super::{JobRead, JobView, ResolvedConfig};
    18	
    19	/// Narrow facade over `ctx.jobs` for the surfaces the tools consume.
    20	#[async_trait]
    21	pub trait JobsFacade: Send + Sync {
    22	    /// `jobs.read(id, caller)`: the consuming read.
    23	    async fn read(&self, id: &str, caller: Option<&str>) -> Result<JobRead, String>;
    24	    /// `jobs.get(id, caller)`: current projection without consuming output.
    25	    async fn get(&self, id: &str, caller: Option<&str>) -> Result<JobView, String>;
    26	    /// `jobs.list(caller)`: owner-visible jobs.
    27	    async fn list(&self, caller: Option<&str>) -> Vec<JobView>;
    28	    /// `jobs.kill(id, caller, reason)`: `requested` for live work, otherwise `already-finished`.
    29	    async fn kill(&self, id: &str, caller: Option<&str>, reason: Option<&str>) -> KillResult;
    30	    /// `jobs.wait(id, timeoutMs, caller)`: resolves at settlement or timeout;
    31	    /// errors on caller cancellation (the abort signal is integration-owned).
    32	    async fn wait(
    33	        &self,
    34	        id: &str,
    35	        timeout_ms: f64,
    36	        caller: Option<&str>,
    37	    ) -> Result<JobView, String>;
    38	}
    39	
    40	/// Kill outcomes as the registry reports them.
    41	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
    42	pub enum KillResult {
    43	    Requested,
    44	    AlreadyFinished,
    45	}
    46	
    47	/// Shared controller state the executors mutate through the tool pipeline.
    48	pub type SharedController = Arc<std::sync::Mutex<ToolJobsController>>;
    49	
    50	/// The parsed arguments of one `job_output` call.
    51	#[derive(Debug, Clone, PartialEq)]
    52	pub struct JobOutputArgs {
    53	    pub job_id: String,
    54	    pub wait: bool,
    55	    pub timeout_ms: Option<f64>,
    56	}
    57	
    58	/// Parse and validate `job_output` arguments exactly as its execute does.
    59	pub fn parse_job_output_args(
    60	    args: &dsh_prelude::serde_json::Value,
    61	) -> Result<JobOutputArgs, ToolArgsError> {
    62	    let job_id = args.get("job_id").and_then(|v| v.as_str()).unwrap_or("");
    63	    let id = validate_job_id(job_id)?;
    64	    let timeout_ms = args.get("timeout_ms").and_then(|v| v.as_f64());
    65	    validate_timeout_ms(timeout_ms)?;
    66	    Ok(JobOutputArgs {
    67	        job_id: id,
    68	        wait: args.get("wait").and_then(|v| v.as_bool()).unwrap_or(false),
    69	        timeout_ms,
    70	    })
    71	}
    72	
    73	/// The `job_output` result value, pre-render: `{ text, job }`.
    74	#[derive(Debug, Clone, PartialEq)]
    75	pub struct JobOutputValue {
    76	    pub text: String,
    77	    pub job: PublicJobSnapshot,
    78	}
    79	
    80	/// Outcome of the wait phase: how a released wait ended.
    81	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
    82	pub enum WaitRelease {
    83	    /// The wait settled or timed out on its own.
    84	    Uninterrupted,
    85	    /// User-authored next-step input released the wait.
    86	    UserSteered,
    87	}
    88	
    89	/// Clamp one model-supplied or default timeout to the configured cap.
    90	pub fn clamp_timeout(config: &ResolvedConfig, timeout_ms: Option<f64>) -> f64 {
    91	    timeout_ms
    92	        .unwrap_or(config.wait_timeout_ms)
    93	        .min(config.max_wait_timeout_ms)
    94	}
    95	
    96	/// `job_output`'s read-and-assemble path after any wait has ended.
    97	///
    98	/// Mirrors the post-wait body of execute: the consuming read, the released
    99	/// wait's settlement commit, withdrawal of a still-pending notice (whose
   100	/// `held` text the result prepends), and the user-steer detail merge.
   101	/// Returns the value plus the inbox-withdrawal fact `(owner, message_id)`
   102	/// integration uses to remove the notice message.
   103	pub fn assemble_job_output_read(
   104	    controller: &mut ToolJobsController,
   105	    read: &JobRead,
   106	    released_by: Option<&str>,
   107	) -> (JobOutputValue, Option<(String, String)>) {
   108	    let (mut text, mut job) = read_body(read);
   109	    // This result carries any settlement the released wait suppressed.
   110	    if released_by.is_some() {
   111	        controller.commit_released_read(&read.job.id);
   112	    }
   113	    let mut withdrawal = None;
   114	    if let Some(notice) = controller.withdraw_notice(&read.job.id) {
   115	        // This result covers everything the pending notice reports.
   116	        withdrawal = Some((notice.owner.clone(), notice.message_id.clone()));
   117	        text = format!("{}{}", notice.held.unwrap_or_default(), text);
   118	    }
   119	    if let Some(released_by) = released_by {
   120	        merge_released_detail(&mut job, released_by);
   121	    }
   122	    (JobOutputValue { text, job }, withdrawal)
   123	}
   124	
   125	/// `job_list` execute: the owner-visible projections, no output cursor or
   126	/// completion notice consumed.
   127	pub async fn execute_job_list(
   128	    jobs: &dyn JobsFacade,
   129	    caller: Option<&str>,
   130	) -> Vec<PublicJobSnapshot> {
   131	    jobs.list(caller).await.iter().map(public_job).collect()
   132	}
   133	
   134	/// The `job_kill` result value: `{ outcome, job }`.
   135	#[derive(Debug, Clone, PartialEq)]
   136	pub struct JobKillValue {
   137	    pub outcome: KillOutcome,
   138	    pub job: PublicJobSnapshot,
   139	}
   140	
   141	/// Parse and validate `job_kill` arguments.
   142	pub fn parse_job_kill_args(
   143	    args: &dsh_prelude::serde_json::Value,
   144	) -> Result<(String, Option<String>), ToolArgsError> {
   145	    let job_id = args.get("job_id").and_then(|v| v.as_str()).unwrap_or("");
   146	    let id = validate_job_id(job_id)?;
   147	    let reason = args
   148	        .get("reason")
   149	        .and_then(|v| v.as_str())
   150	        .map(str::to_owned);
   151	    Ok((id, reason))
   152	}
   153	
   154	/// `job_kill` execute: request cancellation, record the model's own kill so
   155	/// its settlement notice is not repeated, and project current state without
   156	/// consuming pending output.
   157	pub async fn execute_job_kill(
   158	    jobs: &dyn JobsFacade,
   159	    controller: &mut ToolJobsController,
   160	    args: &dsh_prelude::serde_json::Value,
   161	    caller: Option<&str>,
   162	) -> Result<JobKillValue, ToolArgsError> {
   163	    let (id, reason) = parse_job_kill_args(args)?;
   164	    let result = jobs.kill(&id, caller, reason.as_deref()).await;
   165	    // The model's own kill is its delivery: the settlement notice would only
   166	    // repeat what this tool result already said.
   167	    if result == KillResult::Requested {
   168	        controller.record_model_kill(&id);
   169	    }
   170	    // A projection describes current state without consuming pending output.
   171	    let job = jobs
   172	        .get(&id, caller)
   173	        .await
   174	        .map_err(|message| ToolArgsError(vec![message]))?;
   175	    Ok(JobKillValue {
   176	        outcome: match result {
   177	            KillResult::AlreadyFinished => KillOutcome::AlreadyFinished,
   178	            KillResult::Requested => KillOutcome::CancellationRequested,
   179	        },
   180	        job: public_job(&job),
   181	    })
   182	}
   183	
   184	/// The wait phase of `job_output`, factored from execute: run the bounded
   185	/// wait, releasing early when `user_steered` becomes true (the integration
   186	/// layer polls or is notified of `agent/inbox/inserted` and passes the
   187	/// user-authored-input fact). Returns how the wait ended; a caller-side
   188	/// abort surfaces as the error string the tool pipeline maps to its
   189	/// cancellation path.
   190	///
   191	/// The user-steer release mirrors the TypeScript control flow: when input
   192	/// releases the wait, the plugin claims the read that follows it so a
   193	/// settlement landing first is delivered by the result, not a notice.
   194	pub async fn run_job_output_wait(
   195	    jobs: &dyn JobsFacade,
   196	    controller: &SharedController,
   197	    id: &str,
   198	    timeout_ms: f64,
   199	    caller: Option<&str>,
   200	    mut user_steered: impl FnMut() -> bool + Send,
   201	) -> Result<WaitRelease, String> {
   202	    use dsh_prelude::tokio;
   203	    // Poll the steer fact alongside the wait; the registry's own timeout is
   204	    // the deadline, matching `jobs.wait` rejecting only for caller abort.
   205	    let wait = jobs.wait(id, timeout_ms, caller);
   206	    tokio::pin!(wait);
   207	    let released = loop {
   208	        if user_steered() {
   209	            break true;
   210	        }
   211	        match tokio::time::timeout(std::time::Duration::from_millis(25), &mut wait).await {
   212	            Ok(result) => {
   213	                result?;
   214	                break false;
   215	            }
   216	            Err(_) => continue,
   217	        }
   218	    };
   219	    if released {
   220	        controller.lock().unwrap().begin_released_read(id);
   221	        return Ok(WaitRelease::UserSteered);
   222	    }
   223	    Ok(WaitRelease::Uninterrupted)
   224	}
   225	
   226	/// Complete `job_output` execute for the non-async assembly: given the wait
   227	/// outcome and the read, produce the value. The `end_released_read` claim
   228	/// close runs in the same call, mirroring the `finally` of the TypeScript
   229	/// execute; a suppressed settlement surfacing here is returned so
   230	/// integration delivers it.
   231	pub fn finish_job_output(
   232	    controller: &mut ToolJobsController,
   233	    read: &JobRead,
   234	    wait_release: WaitRelease,
   235	) -> (
   236	    JobOutputValue,
   237	    Option<(String, String)>,
   238	    Option<super::SettledEvent>,
   239	) {
   240	    let released_by = match wait_release {
   241	        WaitRelease::UserSteered => Some(RELEASED_BY_USER_STEERED),
   242	        WaitRelease::Uninterrupted => None,
   243	    };
   244	    let (value, withdrawal) = assemble_job_output_read(controller, read, released_by);
   245	    let suppressed = if wait_release == WaitRelease::UserSteered {
   246	        controller.end_released_read(&read.job.id)
   247	    } else {
   248	        None
   249	    };
   250	    (value, withdrawal, suppressed)
   251	}
