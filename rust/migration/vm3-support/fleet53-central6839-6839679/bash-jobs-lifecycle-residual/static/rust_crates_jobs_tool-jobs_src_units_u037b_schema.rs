     1	//! Tool surface of `index.ts`: names, descriptions, parameter and output
     2	//! schemas, output rendering, call presentation, and argument validation —
     3	//! all verbatim.
     4	
     5	use dsh_prelude::serde_json::{Value, json};
     6	
     7	use super::render::{PublicJobSnapshot, status_line_of};
     8	
     9	/// `job_output` name.
    10	pub const JOB_OUTPUT: &str = "job_output";
    11	/// `job_list` name.
    12	pub const JOB_LIST: &str = "job_list";
    13	/// `job_kill` name.
    14	pub const JOB_KILL: &str = "job_kill";
    15	
    16	/// `job_output` description, verbatim.
    17	pub const JOB_OUTPUT_DESCRIPTION: &str = "Read a background job: output since the previous read for stream jobs, or the result of a finished final-output job.";
    18	/// `job_list` description, verbatim.
    19	pub const JOB_LIST_DESCRIPTION: &str =
    20	    "List your background jobs (running and finished) with their ids, kinds, and statuses.";
    21	/// `job_kill` description, verbatim.
    22	pub const JOB_KILL_DESCRIPTION: &str = "Request cancellation of a running background job.";
    23	
    24	/// The system prompt section name.
    25	pub const SYSTEM_PROMPT_SECTION: &str = "tool:jobs";
    26	/// The system prompt section ordering key.
    27	pub const SYSTEM_PROMPT_ORDER_KEY: &str = "TOOL_JOBS";
    28	/// Cross-call guidance text, verbatim.
    29	pub const SYSTEM_PROMPT_TEXT: &str = "Track every background job id you start. You are notified in-session when a job finishes — do not busy-poll or sleep on one; keep working on independent steps and do not duplicate a running job's work. Before giving a final answer, collect every still-relevant job with job_output (set wait: true only when you are genuinely blocked on it), and job_kill jobs that stopped mattering.";
    30	/// Retirement text of the section, verbatim.
    31	pub const SYSTEM_PROMPT_RETIREMENT: &str =
    32	    "The background-job tools are no longer available. Their guidance no longer applies.";
    33	
    34	/// Shared schema for job-control outputs (`PUBLIC_JOB_SCHEMA`).
    35	pub fn public_job_schema() -> Value {
    36	    json!({
    37	        "type": "object",
    38	        "additionalProperties": false,
    39	        "properties": {
    40	            "id": { "type": "string", "required": true },
    41	            "kind": { "type": "string", "required": true },
    42	            "label": { "type": "string", "required": true },
    43	            "status": {
    44	                "type": "string",
    45	                "required": true,
    46	                "enum": ["running", "stopping", "completed", "killed", "failed"],
    47	            },
    48	            "detail": { "type": "string" },
    49	            "startedAt": { "type": "integer", "required": true },
    50	            "finishedAt": { "type": "integer" },
    51	        },
    52	    })
    53	}
    54	
    55	/// `job_output` parameter spec, verbatim.
    56	pub fn job_output_parameters() -> Value {
    57	    json!({
    58	        "job_id": { "type": "string", "required": true, "description": "Job id returned by the tool that started the background work." },
    59	        "wait": { "type": "boolean", "description": "Block until the job finishes or the timeout expires; a timed-out wait leaves the job running. Defaults to false." },
    60	        "timeout_ms": { "type": "number", "description": "Max wait in milliseconds with wait: true. Defaults to and is capped by configuration." },
    61	    })
    62	}
    63	
    64	/// `job_list` parameter spec (empty), verbatim.
    65	pub fn job_list_parameters() -> Value {
    66	    json!({})
    67	}
    68	
    69	/// `job_kill` parameter spec, verbatim.
    70	pub fn job_kill_parameters() -> Value {
    71	    json!({
    72	        "job_id": { "type": "string", "required": true, "description": "Job id returned by the tool that started the background work." },
    73	        "reason": { "type": "string", "description": "Optional short reason, recorded in the log and forwarded to the job." },
    74	    })
    75	}
    76	
    77	/// `job_output` output schema, verbatim.
    78	pub fn job_output_output_schema() -> Value {
    79	    let mut job = public_job_schema();
    80	    job["required"] = json!(true);
    81	    json!({
    82	        "type": "object",
    83	        "additionalProperties": false,
    84	        "properties": {
    85	            "text": { "type": "string", "required": true },
    86	            "job": job,
    87	        },
    88	    })
    89	}
    90	
    91	/// `job_list` output schema, verbatim.
    92	pub fn job_list_output_schema() -> Value {
    93	    json!({
    94	        "type": "array",
    95	        "items": public_job_schema(),
    96	    })
    97	}
    98	
    99	/// `job_kill` output schema, verbatim.
   100	pub fn job_kill_output_schema() -> Value {
   101	    let mut job = public_job_schema();
   102	    job["required"] = json!(true);
   103	    json!({
   104	        "type": "object",
   105	        "additionalProperties": false,
   106	        "properties": {
   107	            "outcome": {
   108	                "type": "string",
   109	                "required": true,
   110	                "enum": ["cancellation-requested", "already-finished"],
   111	            },
   112	            "job": job,
   113	        },
   114	    })
   115	}
   116	
   117	/// Render one `job_output` value exactly as its output renderer does.
   118	pub fn render_job_output_output(text: &str, job: &PublicJobSnapshot) -> Vec<Value> {
   119	    let body = if text.is_empty() {
   120	        "(no new output)"
   121	    } else {
   122	        text
   123	    };
   124	    let separator = if body.ends_with('\n') { "" } else { "\n" };
   125	    vec![json!({
   126	        "type": "text",
   127	        "text": format!("{body}{separator}{}", status_line_of(job)),
   128	    })]
   129	}
   130	
   131	/// Render one `job_list` value exactly as its output renderer does.
   132	pub fn render_job_list_output(jobs: &[PublicJobSnapshot]) -> Vec<Value> {
   133	    let text = if jobs.is_empty() {
   134	        "(no background jobs)".to_string()
   135	    } else {
   136	        jobs.iter()
   137	            .map(|job| {
   138	                format!(
   139	                    "{} [{}] {} — {}",
   140	                    job.id,
   141	                    job.kind,
   142	                    job.status.as_str(),
   143	                    job.label
   144	                )
   145	            })
   146	            .collect::<Vec<_>>()
   147	            .join("\n")
   148	    };
   149	    vec![json!({ "type": "text", "text": text })]
   150	}
   151	
   152	/// `job_kill` outcome values, verbatim.
   153	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
   154	pub enum KillOutcome {
   155	    CancellationRequested,
   156	    AlreadyFinished,
   157	}
   158	
   159	impl KillOutcome {
   160	    pub fn as_str(self) -> &'static str {
   161	        match self {
   162	            Self::CancellationRequested => "cancellation-requested",
   163	            Self::AlreadyFinished => "already-finished",
   164	        }
   165	    }
   166	}
   167	
   168	/// Render one `job_kill` value exactly as its output renderer does.
   169	pub fn render_job_kill_output(outcome: KillOutcome, job: &PublicJobSnapshot) -> Vec<Value> {
   170	    let text = match outcome {
   171	        KillOutcome::AlreadyFinished => {
   172	            format!(
   173	                "job {} had already finished {}",
   174	                job.id,
   175	                status_line_of(job)
   176	            )
   177	        }
   178	        KillOutcome::CancellationRequested => {
   179	            format!("requested cancellation of job {}", job.id)
   180	        }
   181	    };
   182	    vec![json!({ "type": "text", "text": text })]
   183	}
   184	
   185	/// Pending presentation shared by the three generic job controls.
   186	pub fn present_job_call(title: &str, kind: &str, raw_input: Option<&str>) -> Value {
   187	    let mut view = json!({ "card": "generic", "title": title, "kind": kind });
   188	    if let Some(raw_input) = raw_input {
   189	        view["rawInput"] = json!(raw_input);
   190	    }
   191	    view
   192	}
   193	
   194	/// `job_output` call presentation.
   195	pub fn present_job_output_call(job_id: &str) -> Value {
   196	    present_job_call(
   197	        &format!("Read output from background job {job_id}"),
   198	        "read",
   199	        Some(job_id),
   200	    )
   201	}
   202	
   203	/// `job_list` call presentation.
   204	pub fn present_job_list_call() -> Value {
   205	    present_job_call("List background jobs", "read", None)
   206	}
   207	
   208	/// `job_kill` call presentation.
   209	pub fn present_job_kill_call(job_id: &str) -> Value {
   210	    present_job_call(
   211	        &format!("Kill background job {job_id}"),
   212	        "execute",
   213	        Some(job_id),
   214	    )
   215	}
   216	
   217	/// An argument-validation failure raised the way `ToolArgsError` raises it:
   218	/// a list of model-facing messages.
   219	#[derive(Debug, Clone, PartialEq)]
   220	pub struct ToolArgsError(pub Vec<String>);
   221	
   222	impl std::fmt::Display for ToolArgsError {
   223	    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
   224	        write!(f, "{}", self.0.join("; "))
   225	    }
   226	}
   227	
   228	impl std::error::Error for ToolArgsError {}
   229	
   230	/// Validate the non-empty constraint that ParameterSchemaSpec cannot express.
   231	pub fn validate_job_id(value: &str) -> Result<String, ToolArgsError> {
   232	    if value.is_empty() {
   233	        return Err(ToolArgsError(vec![format!(
   234	            "invalid job_id: expected a non-empty string, got {}",
   235	            json!(value)
   236	        )]));
   237	    }
   238	    Ok(value.to_string())
   239	}
   240	
   241	/// Validate `timeout_ms` exactly as `job_output` does.
   242	pub fn validate_timeout_ms(value: Option<f64>) -> Result<(), ToolArgsError> {
   243	    if let Some(timeout) = value {
   244	        if !timeout.is_finite() || timeout <= 0.0 {
   245	            return Err(ToolArgsError(vec![format!(
   246	                "invalid timeout_ms: expected a positive number of milliseconds, got {}",
   247	                js_json_number(timeout)
   248	            )]));
   249	        }
   250	    }
   251	    Ok(())
   252	}
   253	
   254	/// `JSON.stringify` of one number: integers without a decimal point,
   255	/// non-finite values as `null`.
   256	fn js_json_number(value: f64) -> String {
   257	    if !value.is_finite() {
   258	        return "null".to_string();
   259	    }
   260	    super::js_number(value)
   261	}
   262	
   263	/// The detail suffix a user-steered wait reports beside a still-running job.
   264	pub const RELEASED_BY_USER_STEERED: &str = "user steered";
   265	
   266	/// Merge the interruption explanation into the job detail, exactly as the
   267	/// `job_output` result path does: the model sees why a running job came back
   268	/// early beside its unchanged progress line.
   269	pub fn merge_released_detail(job: &mut PublicJobSnapshot, released_by: &str) {
   270	    use super::JobStatus;
   271	    if job.status == JobStatus::Running || job.status == JobStatus::Stopping {
   272	        job.detail = Some(match &job.detail {
   273	            None => released_by.to_string(),
   274	            Some(detail) => format!("{detail}; {released_by}"),
   275	        });
   276	    }
   277	}
   278	
   279	/// The producer's cap for the job a `job_output` or `job_kill` call names,
   280	/// when it is visible to the caller (`visibleOutputLimit`).
   281	pub fn visible_output_limit<'a>(
   282	    tool_name: &str,
   283	    job_id: Option<&str>,
   284	    list: impl FnOnce() -> Vec<super::JobView> + 'a,
   285	) -> Option<u64> {
   286	    if tool_name != JOB_OUTPUT && tool_name != JOB_KILL {
   287	        return None;
   288	    }
   289	    let job_id = job_id?;
   290	    if job_id.is_empty() {
   291	        return None;
   292	    }
   293	    list()
   294	        .into_iter()
   295	        .find(|job| job.id == job_id)?
   296	        .output_limit_bytes
   297	}
   298	
   299	/// The name this plugin attaches as the jobs controller (`ctx.jobs.attachController`).
   300	pub const CONTROLLER_NAME: &str = "tool-jobs";
   301	
   302	/// The two-step outputLimit capture of `finalizeContent`: the `tools/pre-execute`
   303	/// hook records the producer cap for the execution, and finalize consumes it,
   304	/// falling back to a fresh lookup when the hook never ran (the `outputLimits`
   305	/// WeakMap of the TypeScript original, keyed by execution rather than global).
   306	#[derive(Debug, Default)]
   307	pub struct OutputLimitCapture {
   308	    captured: Option<u64>,
   309	}
   310	
   311	impl OutputLimitCapture {
   312	    /// `tools/pre-execute`: record the cap visible at dispatch time.
   313	    pub fn pre_execute(&mut self, max_bytes: Option<u64>) {
   314	        if let Some(max_bytes) = max_bytes {
   315	            self.captured = Some(max_bytes);
   316	        }
   317	    }
   318	
   319	    /// The cap for finalize: the captured value, or a fresh lookup. Consumes
   320	    /// the capture exactly once, like the WeakMap delete.
   321	    pub fn finalize_cap(&mut self, fresh_lookup: Option<u64>) -> Option<u64> {
   322	        let captured = self.captured.take();
   323	        captured.or(fresh_lookup)
   324	    }
   325	}
   326	
   327	/// The complete `finalizeContent` for `job_output` and `job_kill`: bound the
   328	/// result to the producer cap, preserving the output/status split of a
   329	/// `job_output` success whose default rendering is intact. `value_text` and
   330	/// `value_job` are the schema-validated result value of a `job_output`
   331	/// success; pass `None` for an error result or a `job_kill` call.
   332	pub fn finalize_job_content(
   333	    tool_name: &str,
   334	    is_error: bool,
   335	    value: Option<(&str, &super::render::PublicJobSnapshot)>,
   336	    result_content: &[Value],
   337	    max_bytes: Option<u64>,
   338	) -> Option<Vec<Value>> {
   339	    let max_bytes = max_bytes? as usize;
   340	    if tool_name == JOB_OUTPUT && !is_error {
   341	        if let Some((text, job)) = value {
   342	            return super::notice::finalize_job_output_content(
   343	                text,
   344	                job,
   345	                result_content,
   346	                max_bytes,
   347	            );
   348	        }
   349	    }
   350	    super::notice::bound_single_text(result_content, max_bytes)
   351	}
