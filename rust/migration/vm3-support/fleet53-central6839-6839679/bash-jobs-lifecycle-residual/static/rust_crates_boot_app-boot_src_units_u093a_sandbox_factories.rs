     1	//! Native composition of the shell sandbox policy chain.
     2	//!
     3	//! The plugins in this module mirror the base-bundle rows `subprocess`,
     4	//! `sandbox`, `sandboxPolicy`, `shellEnv`, `bash-sandbox`, and `pwsh-sandbox`.
     5	//! Service lifetime is activation-owned: every registration is installed with a
     6	//! Cordis effect and no singleton or global executor state is retained.
     7	
     8	use std::collections::{BTreeMap, HashMap};
     9	use std::ffi::OsString;
    10	use std::path::{Path, PathBuf};
    11	use std::str::FromStr;
    12	use std::sync::atomic::{AtomicU64, Ordering};
    13	use std::sync::{Arc, Mutex};
    14	use std::time::Duration;
    15	
    16	use super::jobs_factories::JobsService;
    17	use dsh_cordis::{Context, Plugin, WeakServices};
    18	use dsh_core_agent::Agent;
    19	use dsh_core_agent::live::UserMessage;
    20	use dsh_core_session::units::u023a::LiveSession;
    21	use dsh_core_session::units::u023a::SessionEventInput;
    22	use dsh_core_system_prompt::units::u042a::render::{
    23	    SANDBOX_POLICY_CONTEXT_ORDER, TOOL_BASH_ORDER, TOOL_PWSH_ORDER,
    24	};
    25	use dsh_core_system_prompt::units::u042a::{
    26	    ContributionText, PromptContext, PromptSection, SystemPrompt,
    27	};
    28	use dsh_core_tools::units::u022a::{TOOL_REGISTRATION_SCOPE_SERVICE, ToolRegistry};
    29	use dsh_core_tools::units::u022a::json_schema::validate_json_schema_value;
    30	use dsh_core_tools::units::u022b::{
    31	    BoxFuture, ContentBlock, HarnessError, ToolDefinition, ToolOutputDefinition, ToolRunContext,
    32	    tool_args_error,
    33	};
    34	use dsh_interaction_user_approval::units::u009c::{
    35	    ApprovalAgent, ApprovalRequest as UserApprovalRequest, ApprovalService as UserApprovalService,
    36	    ApprovalSession, ApprovalSessionEvent, DisplayReason,
    37	};
    38	use dsh_jobs_jobs_local::units::u039c::{
    39	    JobChannel, JobHooks, JobId as LocalJobId, JobOutcome, JobOutcomeStatus, JobOutputSource,
    40	    JobSourceRead, JobSpec as LocalJobSpec, JobStatus as LocalJobStatus, JobToolCall,
    41	    JobView as LocalJobView, SessionId as JobSessionId,
    42	};
    43	use dsh_prelude::serde::Deserialize;
    44	use dsh_prelude::serde_json::{self, Map, Value, json};
    45	use dsh_prelude::{
    46	    anyhow::{Result, anyhow},
    47	    async_trait,
    48	};
    49	use dsh_sandbox_sandbox::units::u110b::{
    50	    AbortController, AbortReason, EscalationApproval, EscalationApprovalRequest,
    51	    EscalationApprover, EscalationOutcome, EscalationRequest, Policy, SandboxMode,
    52	    approve_escalation, sandbox_denial_marker, validate_escalation_args,
    53	};
    54	use dsh_sandbox_sandbox_local::units::u110b::{
    55	    Config as LocalSandboxConfig, LocalSandboxError, LocalSandboxPolicy, LocalSandboxProvider,
    56	};
    57	use dsh_session_session_projection::integration::SessionProjectionRuntime;
    58	use dsh_session_session_projection::units::u038a::ProjectionDefinition;
    59	use dsh_shell_bash_sandbox::units::u112b::{
    60	    AsyncBashSandboxProvider, BashExecRequest, BashExecSpec, BashRunResult, BashSandboxError,
    61	    ConfinedCommand as BashConfinedCommand, RunnerFailureRule as BashRunnerFailureRule,
    62	    SandboxBashExecutor, SandboxExecutionPolicy as BashExecutionPolicy, SandboxedBashExecution,
    63	};
    64	use dsh_shell_pwsh_sandbox::units::u109b::{
    65	    AsyncSandboxProvider as AsyncPwshSandboxProvider, PwshConfinedArgv,
    66	    RunnerFailureRule as PwshRunnerFailureRule, SandboxExecutionPolicy as PwshExecutionPolicy,
    67	    SandboxPwshExecutor,
    68	};
    69	use dsh_shell_shell::{ExpiryPolicy, ShellConfig, ShellRequest};
    70	use dsh_shell_shell_env::units::u114a::{self as shell_env, ShellEnvironment};
    71	use dsh_subprocess_subprocess::{CancellationToken, OutputStream};
    72	use dsh_subprocess_subprocess_local::LocalExecutionProvider;
    73	use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};
    74	
    75	use dsh_sandbox_sandbox_policy::units::u106c::service::SANDBOX_MODE_PROJECTION_KEY;
    76	use dsh_sandbox_sandbox_policy::units::u106c::service::{
    77	    ComposedSandboxPolicy, SandboxPolicyService, WritableRootRegistration, is_execution_world_path,
    78	    sandbox_mode_projection_definition,
    79	};
    80	
    81	fn positive_duration(milliseconds: f64, name: &str) -> Result<Duration> {
    82	    if !milliseconds.is_finite() || milliseconds <= 0.0 {
    83	        return Err(anyhow!(
    84	            "bash-local: {name} must be a positive finite number"
    85	        ));
    86	    }
    87	    Ok(Duration::from_secs_f64(milliseconds / 1000.0))
    88	}
    89	
    90	#[derive(Debug, Default, Deserialize)]
    91	#[serde(rename_all = "camelCase")]
    92	struct ShellRowConfig {
    93	    cwd: Option<String>,
    94	    timeout_ms: Option<f64>,
    95	    max_timeout_ms: Option<f64>,
    96	    max_output_bytes: Option<usize>,
    97	    grace_ms: Option<f64>,
    98	}
    99	
   100	fn shell_config(program: &str, value: Value) -> Result<ShellConfig> {
   101	    let row: ShellRowConfig = if value.is_null() {
   102	        ShellRowConfig::default()
   103	    } else {
   104	        serde_json::from_value(value)?
   105	    };
   106	    let timeout = positive_duration(row.timeout_ms.unwrap_or(120_000.0), "timeoutMs")?;
   107	    let max_timeout = positive_duration(row.max_timeout_ms.unwrap_or(600_000.0), "maxTimeoutMs")?;
   108	    let output_limit = row.max_output_bytes.unwrap_or(64_000);
   109	    if output_limit == 0 {
   110	        return Err(anyhow!(
   111	            "bash-local: maxOutputBytes must be a positive finite number"
   112	        ));
   113	    }
   114	    let grace = positive_duration(row.grace_ms.unwrap_or(3_000.0), "graceMs")?;
   115	    let cwd = row
   116	        .cwd
   117	        .map(PathBuf::from)
   118	        .unwrap_or(std::env::current_dir()?);
   119	    let mut env = dsh_subprocess_subprocess::units::u111c::scrubbed_parent_env()
   120	        .into_iter()
   121	        .collect::<BTreeMap<_, _>>();
   122	    env.insert(OsString::from("NO_COLOR"), OsString::from("1"));
   123	    if program == "bash" {
   124	        env.insert(OsString::from("TERM"), OsString::from("dumb"));
   125	    }
   126	    env.insert(OsString::from("PAGER"), OsString::from("cat"));
   127	    env.insert(OsString::from("GIT_PAGER"), OsString::from("cat"));
   128	    Ok(ShellConfig {
   129	        program: OsString::from(program),
   130	        cwd,
   131	        timeout,
   132	        max_timeout,
   133	        output_limit,
   134	        drain_grace: grace,
   135	        env,
   136	    })
   137	}
   138	
   139	fn mode_from_value(value: Option<&Value>) -> Result<SandboxMode> {
   140	    match value.and_then(Value::as_str) {
   141	        None | Some("read-only") => Ok(SandboxMode::ReadOnly),
   142	        Some("workspace-write") => Ok(SandboxMode::WorkspaceWrite),
   143	        Some("danger-full-access") => Ok(SandboxMode::DangerFullAccess),
   144	        Some(other) => Err(anyhow!("sandbox-policy: unknown mode {other:?}")),
   145	    }
   146	}
   147	
   148	fn bash_execution_policy(policy: &ComposedSandboxPolicy) -> BashExecutionPolicy {
   149	    BashExecutionPolicy {
   150	        mode: policy.mode,
   151	        workspace_root: policy.workspace_root.clone(),
   152	        additional_writable_roots: policy.additional_writable_roots.clone(),
   153	        session_id: policy.session_id.clone(),
   154	    }
   155	}
   156	
   157	fn pwsh_execution_policy(policy: &ComposedSandboxPolicy) -> PwshExecutionPolicy {
   158	    PwshExecutionPolicy {
   159	        mode: policy.mode,
   160	        workspace_root: policy.workspace_root.clone(),
   161	        additional_writable_roots: policy.additional_writable_roots.clone(),
   162	        session_id: policy.session_id.clone(),
   163	    }
   164	}
   165	
   166	fn legacy_policy(policy: &ComposedSandboxPolicy) -> Policy {
   167	    Policy {
   168	        mode: policy.mode,
   169	        workspace_root: policy.workspace_root.clone(),
   170	        additional_writable_roots: policy.additional_writable_roots.clone(),
   171	    }
   172	}
   173	
   174	fn render_policy_context(policy: &ComposedSandboxPolicy) -> String {
   175	    match policy.mode {
   176	        SandboxMode::ReadOnly => "Current DSH file policy: read-only. Any available operation enforced by the DSH file sandbox cannot modify files in the standing mode. Do not refuse a required modification from this policy alone: try an available tool normally and follow any denial and escalation guidance it returns.".into(),
   177	        SandboxMode::WorkspaceWrite => {
   178	            let extra = if policy.additional_writable_roots.is_empty() {
   179	                String::new()
   180	            } else {
   181	                let rendered = policy
   182	                    .additional_writable_roots
   183	                    .iter()
   184	                    .map(|root| root.to_string_lossy())
   185	                    .collect::<Vec<_>>();
   186	                format!(
   187	                    " Additional writable directories: {}. On Windows, these additional grants apply to file tools only, not sandboxed processes.",
   188	                    serde_json::to_string(&rendered).unwrap_or_else(|_| "[]".into())
   189	                )
   190	            };
   191	            format!(
   192	                "Current DSH file policy: workspace-write. Any available operation enforced by the DSH file sandbox may modify files under the session workspace: {}.{extra} Some platform temporary areas may also be writable.",
   193	                serde_json::to_string(&policy.workspace_root.to_string_lossy()).unwrap_or_else(|_| "\"\"".into())
   194	            )
   195	        }
   196	        SandboxMode::DangerFullAccess => "Current DSH file policy: danger-full-access. The DSH file sandbox does not restrict file modifications by available operations.".into(),
   197	    }
   198	}
   199	
   200	struct SubprocessLocalPlugin;
   201	
   202	#[async_trait]
   203	impl Plugin for SubprocessLocalPlugin {
   204	    fn name(&self) -> &'static str {
   205	        "subprocess-local"
   206	    }
   207	
   208	    async fn apply(&self, ctx: &Context) -> Result<()> {
   209	        ctx.provide("subprocess", Arc::new(LocalExecutionProvider))?;
   210	        Ok(())
   211	    }
   212	}
   213	
   214	struct SubprocessLocalFactory;
   215	
   216	impl NativeFactory for SubprocessLocalFactory {
   217	    fn required_services(&self) -> &[String] {
   218	        &[]
   219	    }
   220	
   221	    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
   222	        Ok(Arc::new(SubprocessLocalPlugin))
   223	    }
   224	}
   225	
   226	struct SandboxLocalPlugin {
   227	    provider: Arc<LocalSandboxProvider>,
   228	}
   229	
   230	#[async_trait]
   231	impl Plugin for SandboxLocalPlugin {
   232	    fn name(&self) -> &'static str {
   233	        "sandbox-local"
   234	    }
   235	
   236	    async fn apply(&self, ctx: &Context) -> Result<()> {
   237	        ctx.provide("sandbox", self.provider.clone())?;
   238	        let provider = self.provider.clone();
   239	        ctx.effect(move || async move {
   240	            provider.revoke_acl_grants();
   241	        })?;
   242	        Ok(())
   243	    }
   244	}
   245	
   246	struct SandboxLocalFactory;
   247	
   248	impl NativeFactory for SandboxLocalFactory {
   249	    fn required_services(&self) -> &[String] {
   250	        &[]
   251	    }
   252	
   253	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
   254	        let runner_command = config
   255	            .get("runnerCommand")
   256	            .and_then(Value::as_array)
   257	            .map(|values| {
   258	                values
   259	                    .iter()
   260	                    .filter_map(Value::as_str)
   261	                    .map(OsString::from)
   262	                    .collect::<Vec<_>>()
   263	            })
   264	            .unwrap_or_default();
   265	        let runner_failure_signatures = config
   266	            .get("runnerFailureSignatures")
   267	            .and_then(Value::as_array)
   268	            .map(|values| {
   269	                values
   270	                    .iter()
   271	                    .filter_map(Value::as_str)
   272	                    .map(str::to_owned)
   273	                    .collect::<Vec<_>>()
   274	            })
   275	            .unwrap_or_default();
   276	        let probe_timeout_ms = config
   277	            .get("probeTimeoutMs")
   278	            .and_then(Value::as_f64)
   279	            .unwrap_or(5_000.0);
   280	        let provider = LocalSandboxProvider::new(LocalSandboxConfig {
   281	            runner_command,
   282	            runner_failure_signatures,
   283	            probe_timeout_ms,
   284	        })
   285	        .map_err(dsh_prelude::anyhow::Error::msg)?;
   286	        Ok(Arc::new(SandboxLocalPlugin {
   287	            provider: Arc::new(provider),
   288	        }))
   289	    }
   290	}
   291	
   292	struct SandboxPolicyPlugin {
   293	    default_mode: SandboxMode,
   294	    workspace_root: PathBuf,
   295	    additional_writable_roots: Vec<PathBuf>,
   296	}
   297	
   298	#[async_trait]
   299	impl Plugin for SandboxPolicyPlugin {
   300	    fn name(&self) -> &'static str {
   301	        "sandbox-policy"
   302	    }
   303	
   304	    async fn apply(&self, ctx: &Context) -> Result<()> {
   305	        let projections = ctx
   306	            .get::<SessionProjectionRuntime>("sessionProjectionRuntime")
   307	            .ok_or_else(|| {
   308	                anyhow!("sandbox-policy: missing required service sessionProjections")
   309	            })?;
   310	        projections
   311	            .register(sandbox_mode_projection_definition())
   312	            .map_err(dsh_prelude::anyhow::Error::msg)?;
   313	        let projection_registry = projections.registry().clone();
   314	        ctx.effect(move || async move {
   315	            projection_registry.release(SANDBOX_MODE_PROJECTION_KEY);
   316	        })?;
   317	        let service = Arc::new(SandboxPolicyService::new(
   318	            self.default_mode,
   319	            self.workspace_root.clone(),
   320	            self.additional_writable_roots.clone(),
   321	            projections,
   322	        )?);
   323	        ctx.provide("sandboxPolicy", service.clone())?;
   324	        let system_prompt = ctx
   325	            .get::<SystemPrompt>("systemPrompt")
   326	            .ok_or_else(|| anyhow!("sandbox-policy: missing required service systemPrompt"))?;
   327	        system_prompt
   328	            .context(
   329	                ctx,
   330	                None,
   331	                PromptContext {
   332	                    name: "sandbox:policy".into(),
   333	                    order: SANDBOX_POLICY_CONTEXT_ORDER,
   334	                    text: ContributionText::Dynamic(Arc::new(move |_context| {
   335	                        // Oracle behavior for an agentless assembly is empty text. The Rust
   336	                        // assembly context does not yet expose the agent object, so this
   337	                        // contribution deliberately does not invent a deployment fallback;
   338	                        // wiring that object is owned by the system-prompt integration seam.
   339	                        Ok(String::new())
   340	                    })),
   341	                    interpolate: Some(false),
   342	                    required: None,
   343	                },
   344	            )
   345	            .map_err(|error| anyhow!(error.to_string()))?;
   346	        Ok(())
   347	    }
   348	}
   349	
   350	struct SandboxPolicyFactory([String; 2]);
   351	
   352	impl NativeFactory for SandboxPolicyFactory {
   353	    fn required_services(&self) -> &[String] {
   354	        &self.0
   355	    }
   356	
   357	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
   358	        let mode = mode_from_value(config.get("mode"))?;
   359	        let workspace_root = config
   360	            .get("workspaceRoot")
   361	            .and_then(Value::as_str)
   362	            .map(PathBuf::from)
   363	            .unwrap_or(std::env::current_dir()?);
   364	        let mut additional = Vec::new();
   365	        if let Some(values) = config
   366	            .get("additionalWritableRoots")
   367	            .and_then(Value::as_array)
   368	        {
   369	            for value in values {
   370	                let Some(root) = value.as_str() else {
   371	                    return Err(anyhow!(
   372	                        "sandbox-policy: additionalWritableRoots entries must be strings"
   373	                    ));
   374	                };
   375	                additional.push(PathBuf::from(root));
   376	            }
   377	        }
   378	        Ok(Arc::new(SandboxPolicyPlugin {
   379	            default_mode: mode,
   380	            workspace_root,
   381	            additional_writable_roots: additional,
   382	        }))
   383	    }
   384	}
   385	
   386	struct ShellEnvPlugin {
   387	    service: Arc<ShellEnvironment>,
   388	}
   389	
   390	#[async_trait]
   391	impl Plugin for ShellEnvPlugin {
   392	    fn name(&self) -> &'static str {
   393	        "shell-env"
   394	    }
   395	
   396	    async fn apply(&self, ctx: &Context) -> Result<()> {
   397	        ctx.provide("shellEnv", self.service.clone())?;
   398	        Ok(())
   399	    }
   400	}
   401	
   402	struct ShellEnvFactory;
   403	
   404	impl NativeFactory for ShellEnvFactory {
   405	    fn required_services(&self) -> &[String] {
   406	        &[]
   407	    }
   408	
   409	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
   410	        let row: shell_env::Config = if config.is_null() {
   411	            shell_env::Config::default()
   412	        } else {
   413	            serde_json::from_value(config)?
   414	        };
   415	        Ok(Arc::new(ShellEnvPlugin {
   416	            service: Arc::new(shell_env::apply(row)),
   417	        }))
   418	    }
   419	}
   420	
   421	fn local_policy(policy: &ComposedSandboxPolicy) -> LocalSandboxPolicy {
   422	    LocalSandboxPolicy {
   423	        mode: policy.mode,
   424	        workspace_root: policy.workspace_root.clone(),
   425	        additional_writable_roots: policy.additional_writable_roots.clone(),
   426	        session_id: policy.session_id.clone(),
   427	    }
   428	}
   429	
   430	fn local_error_to_core(
   431	    error: LocalSandboxError,
   432	) -> dsh_sandbox_sandbox::units::u110b::SandboxError {
   433	    use dsh_sandbox_sandbox::units::u110b::SandboxError;
   434	    match error {
   435	        LocalSandboxError::Unavailable { mode } => SandboxError::Unavailable {
   436	            mode: mode.as_str(),
   437	        },
   438	        LocalSandboxError::Sandbox(error) => error,
   439	        other => SandboxError::Preparation(other.to_string()),
   440	    }
   441	}
   442	
   443	struct BashLocalSandboxAdapter {
   444	    provider: Arc<LocalSandboxProvider>,
   445	}
   446	
   447	#[async_trait]
   448	impl AsyncBashSandboxProvider for BashLocalSandboxAdapter {
   449	    async fn confine(
   450	        &self,
   451	        argv: Vec<OsString>,
   452	        policy: &BashExecutionPolicy,
   453	        cancellation: &CancellationToken,
   454	    ) -> std::result::Result<BashConfinedCommand, BashSandboxError> {
   455	        if cancellation.cancelled_at().is_some() {
   456	            return Err(BashSandboxError::Cancelled);
   457	        }
   458	        let composed = ComposedSandboxPolicy {
   459	            mode: policy.mode,
   460	            workspace_root: policy.workspace_root.clone(),
   461	            additional_writable_roots: policy.additional_writable_roots.clone(),
   462	            session_id: policy.session_id.clone(),
   463	        };
   464	        let cancellation = cancellation.clone();
   465	        let aborted = move || {
   466	            cancellation
   467	                .cancelled_at()
   468	                .map(|_| "operation cancelled".to_owned())
   469	        };
   470	        let confined = self
   471	            .provider
   472	            .confine_detailed(&argv, &local_policy(&composed), Some(&aborted))
   473	            .map_err(|error| BashSandboxError::Confine(local_error_to_core(error)))?;
   474	        Ok(BashConfinedCommand {
   475	            argv: confined.argv,
   476	            enforcement: confined.enforcement,
   477	            denial_signatures: confined.denial_signatures,
   478	            runner_failure_rules: confined
   479	                .runner_failure_rules
   480	                .into_iter()
   481	                .map(|rule| BashRunnerFailureRule {
   482	                    allowed_exit_codes: rule.allowed_exit_codes,
   483	                    fatal_signatures: rule.fatal_signatures,
   484	                    informational_lines: rule.informational_lines,
   485	                })
   486	                .collect(),
   487	        })
   488	    }
   489	}
   490	
   491	struct PwshLocalSandboxAdapter {
   492	    provider: Arc<LocalSandboxProvider>,
   493	}
   494	
   495	#[async_trait]
   496	impl AsyncPwshSandboxProvider for PwshLocalSandboxAdapter {
   497	    async fn confine(
   498	        &self,
   499	        argv: Vec<OsString>,
   500	        policy: &PwshExecutionPolicy,
   501	        cancellation: CancellationToken,
   502	    ) -> std::result::Result<PwshConfinedArgv, dsh_sandbox_sandbox::units::u110b::SandboxError>
   503	    {
   504	        if cancellation.cancelled_at().is_some() {
   505	            return Err(
   506	                dsh_sandbox_sandbox::units::u110b::SandboxError::Preparation(
   507	                    "operation cancelled".into(),
   508	                ),
   509	            );
   510	        }
   511	        let composed = ComposedSandboxPolicy {
   512	            mode: policy.mode,
   513	            workspace_root: policy.workspace_root.clone(),
   514	            additional_writable_roots: policy.additional_writable_roots.clone(),
   515	            session_id: policy.session_id.clone(),
   516	        };
   517	        let aborted = move || {
   518	            cancellation
   519	                .cancelled_at()
   520	                .map(|_| "operation cancelled".to_owned())
   521	        };
   522	        let confined = self
   523	            .provider
   524	            .confine_detailed(&argv, &local_policy(&composed), Some(&aborted))
   525	            .map_err(local_error_to_core)?;
   526	        Ok(PwshConfinedArgv {
   527	            argv: confined.argv,
   528	            enforcement: confined.enforcement,
   529	            denial_signatures: confined.denial_signatures,
   530	            runner_failure_rules: confined
   531	                .runner_failure_rules
   532	                .into_iter()
   533	                .map(|rule| PwshRunnerFailureRule {
   534	                    allowed_exit_codes: rule.allowed_exit_codes,
   535	                    fatal_signatures: rule.fatal_signatures,
   536	                    informational_lines: rule.informational_lines,
   537	                })
   538	                .collect(),
   539	        })
   540	    }
   541	}
   542	
   543	/// Platform-selected shell capability service behind the oracle `shell` key.
   544	pub enum ComposedShell {
   545	    Bash(Arc<SandboxBashExecutor>),
   546	    Pwsh(Arc<SandboxPwshExecutor>),
   547	}
   548	
   549	impl ComposedShell {
   550	    pub fn default_mode(&self) -> SandboxMode {
   551	        match self {
   552	            Self::Bash(executor) => executor.sandbox_mode(),
   553	            Self::Pwsh(executor) => executor.sandbox_mode(),
   554	        }
   555	    }
   556	}
   557	
   558	struct BashSandboxFactory([String; 3]);
   559	
   560	impl NativeFactory for BashSandboxFactory {
   561	    fn required_services(&self) -> &[String] {
   562	        &self.0
   563	    }
   564	
   565	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
   566	        let config = shell_config("bash", config)?;
   567	        Ok(Arc::new(BashSandboxFactoryPlugin { config }))
   568	    }
   569	}
   570	
   571	// Factories are synchronous while service dependencies are only available in
   572	// `apply`; the plugin therefore assembles its executor exactly once at mount.
   573	struct BashSandboxFactoryPlugin {
   574	    config: ShellConfig,
   575	}
   576	
   577	#[async_trait]
   578	impl Plugin for BashSandboxFactoryPlugin {
   579	    fn name(&self) -> &'static str {
   580	        "bash-sandbox"
   581	    }
   582	
   583	    async fn apply(&self, ctx: &Context) -> Result<()> {
   584	        let config = &self.config;
   585	        let subprocess = ctx
   586	            .get::<LocalExecutionProvider>("subprocess")
   587	            .ok_or_else(|| anyhow!("bash-sandbox: missing required service subprocess"))?;
   588	        let sandbox = ctx
   589	            .get::<LocalSandboxProvider>("sandbox")
   590	            .ok_or_else(|| anyhow!("bash-sandbox: missing required service sandbox"))?;
   591	        let policy_service = ctx
   592	            .get::<SandboxPolicyService>("sandboxPolicy")
   593	            .ok_or_else(|| anyhow!("bash-sandbox: missing required service sandboxPolicy"))?;
   594	        let default_policy = bash_execution_policy(
   595	            &policy_service
   596	                .resolve(None, None)
   597	                .map_err(dsh_prelude::anyhow::Error::msg)?,
   598	        );
   599	        let executor = SandboxBashExecutor::with_async_provider(
   600	            config.clone(),
   601	            default_policy,
   602	            Arc::new(BashLocalSandboxAdapter { provider: sandbox }),
   603	            subprocess,
   604	        );
   605	        ctx.provide("shell", Arc::new(ComposedShell::Bash(Arc::new(executor))))?;
   606	        Ok(())
   607	    }
   608	}
   609	
   610	struct PwshSandboxFactory([String; 3]);
   611	
   612	impl NativeFactory for PwshSandboxFactory {
   613	    fn required_services(&self) -> &[String] {
   614	        &self.0
   615	    }
   616	
   617	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
   618	        let config = shell_config("pwsh", config)?;
   619	        Ok(Arc::new(PwshSandboxFactoryPlugin { config }))
   620	    }
   621	}
   622	
   623	struct PwshSandboxFactoryPlugin {
   624	    config: ShellConfig,
   625	}
   626	
   627	#[async_trait]
   628	impl Plugin for PwshSandboxFactoryPlugin {
   629	    fn name(&self) -> &'static str {
   630	        "pwsh-sandbox"
   631	    }
   632	
   633	    async fn apply(&self, ctx: &Context) -> Result<()> {
   634	        let subprocess = ctx
   635	            .get::<LocalExecutionProvider>("subprocess")
   636	            .ok_or_else(|| anyhow!("pwsh-sandbox: missing required service subprocess"))?;
   637	        let sandbox = ctx
   638	            .get::<LocalSandboxProvider>("sandbox")
   639	            .ok_or_else(|| anyhow!("pwsh-sandbox: missing required service sandbox"))?;
   640	        let policy_service = ctx
   641	            .get::<SandboxPolicyService>("sandboxPolicy")
   642	            .ok_or_else(|| anyhow!("pwsh-sandbox: missing required service sandboxPolicy"))?;
   643	        let default_policy = legacy_policy(
   644	            &policy_service
   645	                .resolve(None, None)
   646	                .map_err(dsh_prelude::anyhow::Error::msg)?,
   647	        );
   648	        let executor = SandboxPwshExecutor::with_async_sandbox(
   649	            self.config.clone(),
   650	            default_policy,
   651	            Arc::new(PwshLocalSandboxAdapter { provider: sandbox }),
   652	            subprocess,
   653	        );
   654	        ctx.provide("shell", Arc::new(ComposedShell::Pwsh(Arc::new(executor))))?;
   655	        Ok(())
   656	    }
   657	}
   658	
   659	pub fn register_sandbox_factories(registry: &mut Registry) {
   660	    registry.register_default(
   661	        "@deepseek-ai/dsh-subprocess-local",
   662	        Arc::new(SubprocessLocalFactory),
   663	    );
   664	    registry.register_default(
   665	        "@deepseek-ai/dsh-sandbox-local",
   666	        Arc::new(SandboxLocalFactory),
   667	    );
   668	    registry.register_default(
   669	        "@deepseek-ai/dsh-sandbox-policy",
   670	        Arc::new(SandboxPolicyFactory([
   671	            "sessionProjections".into(),
   672	            "systemPrompt".into(),
   673	        ])),
   674	    );
   675	    registry.register_default("@deepseek-ai/dsh-shell-env", Arc::new(ShellEnvFactory));
   676	    registry.register_default(
   677	        "@deepseek-ai/dsh-bash-sandbox",
   678	        Arc::new(BashSandboxFactory([
   679	            "subprocess".into(),
   680	            "sandbox".into(),
   681	            "sandboxPolicy".into(),
   682	        ])),
   683	    );
   684	    registry.register_default(
   685	        "@deepseek-ai/dsh-pwsh-sandbox",
   686	        Arc::new(PwshSandboxFactory([
   687	            "subprocess".into(),
   688	            "sandbox".into(),
   689	            "sandboxPolicy".into(),
   690	        ])),
   691	    );
   692	    registry.register_default(
   693	        "@deepseek-ai/dsh-tool-bash",
   694	        Arc::new(ShellToolFactory {
   695	            kind: ShellToolKind::Bash,
   696	            required: [
   697	                "tools".into(),
   698	                "shell".into(),
   699	                "systemPrompt".into(),
   700	                "shellEnv".into(),
   701	                "sandboxPolicy".into(),
   702	            ],
   703	        }),
   704	    );
   705	    registry.register_default(
   706	        "@deepseek-ai/dsh-tool-pwsh",
   707	        Arc::new(ShellToolFactory {
   708	            kind: ShellToolKind::Pwsh,
   709	            required: [
   710	                "tools".into(),
   711	                "shell".into(),
   712	                "systemPrompt".into(),
   713	                "shellEnv".into(),
   714	                "sandboxPolicy".into(),
   715	            ],
   716	        }),
   717	    );
   718	}
   719	
   720	#[derive(Clone, Copy, Debug, PartialEq, Eq)]
   721	enum ShellToolKind {
   722	    Bash,
   723	    Pwsh,
   724	}
   725	
   726	impl ShellToolKind {
   727	    fn tool_name(self) -> &'static str {
   728	        match self {
   729	            Self::Bash => "bash",
   730	            Self::Pwsh => "pwsh",
   731	        }
   732	    }
   733	
   734	    fn subject(self) -> &'static str {
   735	        match self {
   736	            Self::Bash => "command",
   737	            Self::Pwsh => "command",
   738	        }
   739	    }
   740	}
   741	
   742	/// JavaScript `trim` whitespace: the exact Unicode set `String.prototype.trim`
   743	/// strips, which excludes characters Rust's `char::is_whitespace` treats as
   744	/// whitespace (such as NEL U+0085). Mirrors the sandbox crate's crate-private
   745	/// helper for the bash escalation-argument normalization.
   746	fn is_javascript_trim_whitespace(c: char) -> bool {
   747	    matches!(
   748	        c,
   749	        '\t' | '\n' | '\u{000b}'
   750	            | '\u{000c}'
   751	            | '\r'
   752	            | '\u{0020}'
   753	            | '\u{00a0}'
   754	            | '\u{1680}'
   755	            | '\u{2000}'..='\u{200a}'
   756	            | '\u{2028}'
   757	            | '\u{2029}'
   758	            | '\u{202f}'
   759	            | '\u{205f}'
   760	            | '\u{3000}'
   761	            | '\u{feff}'
   762	    )
   763	}
   764	
   765	fn javascript_trim(value: &str) -> &str {
   766	    value.trim_matches(is_javascript_trim_whitespace)
   767	}
   768	
   769	fn shell_tool_description(kind: ShellToolKind) -> String {
   770	    let shell = match kind {
   771	        ShellToolKind::Bash => "bash",
   772	        ShellToolKind::Pwsh => "pwsh",
   773	    };
   774	    format!(
   775	        "Execute a {shell} command (`{shell} -c`) and return its stdout/stderr. Each call runs in a fresh shell; pass `workdir` instead of using `cd`. Managed `$DSH_*` variables expose current harness environment facts. Long output is truncated to its tail; the full output is saved to a file whose path is reported when available. Provide `description` before `command` in the arguments. Before any delete or move, verify that the resolved absolute target path is the intended one; never run it against a computed path you have not checked. An unset variable expands to an empty string, so guard variables in such paths with `${{VAR:?}}`. Commands may run under a file sandbox; a blocked file operation is reported as `[sandbox: file access denied under <mode> mode]`, a policy denial: do not retry another way."
   776	    )
   777	}
   778	
   779	fn shell_parameters(kind: ShellToolKind) -> Map<String, Value> {
   780	    let command_name = kind.tool_name();
   781	    json!({
   782	        "type": "object",
   783	        "additionalProperties": false,
   784	        "required": ["description", "command"],
   785	        "properties": {
   786	            "description": {
   787	                "type": "string",
   788	                "description": "Clear, concise description of what this command does in active voice, 5-10 words (shown in the UI). Examples: \"ls\" → \"List files in current directory\"; \"git status\" → \"Show working tree status\"; \"npm install\" → \"Install package dependencies\"."
   789	            },
   790	            "command": {
   791	                "type": "string",
   792	                "description": format!("The {command_name} command to execute.")
   793	            },
   794	            "timeoutMs": {
   795	                "type": "number",
   796	                "description": "Timeout in milliseconds. The executor applies its configured default and cap, and kills the command on expiry."
   797	            },
   798	            "workdir": {
   799	                "type": "string",
   800	                "description": "Working directory for this command. Defaults to the session workspace; a relative path is resolved against it."
   801	            },
   802	            "run_in_background": {
   803	                "type": "boolean",
   804	                "description": "Run this command as a background job and return immediately. Use the job tools to read output, wait, or kill it."
   805	            },
   806	            "sandbox_permissions": {
   807	                "type": "string",
   808	                "enum": ["workspace-write", "danger-full-access"],
   809	                "description": dsh_sandbox_sandbox::units::u110b::sandbox_permissions_description(kind.subject())
   810	            },
   811	            "justification": {
   812	                "type": "string",
   813	                "description": "Required with sandbox_permissions: one sentence for the user explaining why this exact command needs the wider access. Use the language of the user’s current request."
   814	            }
   815	        }
   816	    })
   817	    .as_object()
   818	    .expect("shell parameters object")
   819	    .clone()
   820	}
   821	
   822	fn stream_schema() -> Value {
   823	    json!({
   824	        "type": "object",
   825	        "additionalProperties": false,
   826	        "required": ["text", "truncated"],
   827	        "properties": {
   828	            "text": { "type": "string" },
   829	            "truncated": { "type": "boolean" },
   830	            "spillPath": { "type": "string" }
   831	        }
   832	    })
   833	}
   834	
   835	fn shell_output_schema() -> Value {
   836	    let foreground = json!({
   837	        "type": "object",
   838	        "additionalProperties": false,
   839	        "required": ["kind", "cwd", "exitCode", "signal", "timedOut", "aborted", "timeoutMs", "stdout", "stderr"],
   840	        "properties": {
   841	            "kind": { "type": "string", "const": "foreground" },
   842	            "cwd": { "type": "string" },
   843	            "exitCode": { "oneOf": [{ "type": "number" }, { "type": "null" }] },
   844	            "signal": { "oneOf": [{ "type": "string" }, { "type": "null" }] },
   845	            "timedOut": { "type": "boolean" },
   846	            "aborted": { "type": "boolean" },
   847	            "stopped": { "type": "string" },
   848	            "timeoutMs": { "type": "number" },
   849	            "stdout": stream_schema(),
   850	            "stderr": stream_schema(),
   851	            "sandbox": {
   852	                "type": "object",
   853	                "additionalProperties": false,
   854	                "required": ["mode", "denied"],
   855	                "properties": {
   856	                    "mode": { "type": "string" },
   857	                    "denied": { "type": "boolean" },
   858	                    "enforcement": { "type": "string" },
   859	                    "runnerFailed": { "type": "boolean" }
   860	                }
   861	            }
   862	        }
   863	    });
   864	    json!({
   865	        "oneOf": [
   866	            foreground,
   867	            {
   868	                "type": "object",
   869	                "additionalProperties": false,
   870	                "required": ["kind", "jobId", "cwd"],
   871	                "properties": {
   872	                    "kind": { "type": "string", "const": "background" },
   873	                    "jobId": { "type": "string" },
   874	                    "cwd": { "type": "string" }
   875	                }
   876	            },
   877	            {
   878	                "type": "object",
   879	                "additionalProperties": false,
   880	                "required": ["kind", "cwd", "jobId", "timeoutMs", "output"],
   881	                "properties": {
   882	                    "kind": { "type": "string", "const": "promoted" },
   883	                    "cwd": { "type": "string" },
   884	                    "jobId": { "type": "string" },
   885	                    "timeoutMs": { "type": "number" },
   886	                    "output": { "type": "string" }
   887	                }
   888	            }
   889	        ]
   890	    })
   891	}
   892	
   893	fn schema_violation_error(schema: &Value, args: &Value) -> Result<(), HarnessError> {
   894	    let violations = validate_json_schema_value(schema, args, "");
   895	    if violations.is_empty() {
   896	        Ok(())
   897	    } else {
   898	        Err(tool_args_error(&violations))
   899	    }
   900	}
   901	
   902	fn shell_arg_error(message: impl Into<String>) -> HarnessError {
   903	    tool_args_error(&[message.into()])
   904	}
   905	
   906	fn signal_name(signal: i32) -> String {
   907	    match signal {
   908	        1 => "SIGHUP".into(),
   909	        2 => "SIGINT".into(),
   910	        3 => "SIGQUIT".into(),
   911	        6 => "SIGABRT".into(),
   912	        9 => "SIGKILL".into(),
   913	        13 => "SIGPIPE".into(),
   914	        15 => "SIGTERM".into(),
   915	        other => other.to_string(),
   916	    }
   917	}
   918	
   919	#[derive(Debug)]
   920	struct NormalizedShellResult {
   921	    cwd: PathBuf,
   922	    exit_code: Option<i32>,
   923	    signal: Option<String>,
   924	    timed_out: bool,
   925	    aborted: bool,
   926	    timeout_ms: u64,
   927	    stdout_text: String,
   928	    stdout_truncated: bool,
   929	    stdout_spill: Option<PathBuf>,
   930	    stderr_text: String,
   931	    stderr_truncated: bool,
   932	    stderr_spill: Option<PathBuf>,
   933	    sandbox_mode: Option<SandboxMode>,
   934	    sandbox_denied: bool,
   935	    sandbox_enforcement: Option<dsh_sandbox_sandbox::units::u110b::Enforcement>,
   936	    sandbox_runner_failed: bool,
   937	}
   938	
   939	impl NormalizedShellResult {
   940	    fn from_bash(cwd: PathBuf, result: BashRunResult) -> Self {
   941	        Self {
   942	            cwd,
   943	            exit_code: result.exit_code,
   944	            signal: result.signal.map(signal_name),
   945	            timed_out: result.timed_out,
   946	            aborted: result.aborted,
   947	            timeout_ms: u64::try_from(result.timeout_ms()).unwrap_or(u64::MAX),
   948	            stdout_text: result.stdout.text,
   949	            stdout_truncated: result.stdout.truncated,
   950	            stdout_spill: None,
   951	            stderr_text: result.stderr.text,
   952	            stderr_truncated: result.stderr.truncated,
   953	            stderr_spill: None,
   954	            sandbox_mode: result.sandbox.as_ref().map(|sandbox| sandbox.mode),
   955	            sandbox_denied: result
   956	                .sandbox
   957	                .as_ref()
   958	                .is_some_and(|sandbox| sandbox.denied),
   959	            sandbox_enforcement: result
   960	                .sandbox
   961	                .as_ref()
   962	                .and_then(|sandbox| sandbox.enforcement),
   963	            sandbox_runner_failed: result
   964	                .sandbox
   965	                .as_ref()
   966	                .is_some_and(|sandbox| sandbox.runner_failed),
   967	        }
   968	    }
   969	
   970	    fn from_pwsh(
   971	        cwd: PathBuf,
   972	        result: dsh_shell_pwsh_sandbox::units::u109b::ShellRunResult,
   973	    ) -> Self {
   974	        Self {
   975	            cwd,
   976	            exit_code: result.exit_code,
   977	            signal: result.signal.map(signal_name),
   978	            timed_out: result.timed_out,
   979	            aborted: result.aborted,
   980	            timeout_ms: result.timeout_ms,
   981	            stdout_text: result.stdout.text,
   982	            stdout_truncated: result.stdout.truncated,
   983	            stdout_spill: result.stdout.spill_path,
   984	            stderr_text: result.stderr.text,
   985	            stderr_truncated: result.stderr.truncated,
   986	            stderr_spill: result.stderr.spill_path,
   987	            sandbox_mode: result.sandbox.as_ref().map(|sandbox| sandbox.mode),
   988	            sandbox_denied: result
   989	                .sandbox
   990	                .as_ref()
   991	                .is_some_and(|sandbox| sandbox.denied),
   992	            sandbox_enforcement: result
   993	                .sandbox
   994	                .as_ref()
   995	                .and_then(|sandbox| sandbox.enforcement),
   996	            sandbox_runner_failed: result
   997	                .sandbox
   998	                .as_ref()
   999	                .is_some_and(|sandbox| sandbox.runner_failed),
  1000	        }
  1001	    }
  1002	
  1003	    fn stream(text: &str, truncated: bool, spill: Option<&PathBuf>) -> Value {
  1004	        let mut stream = json!({ "text": text, "truncated": truncated });
  1005	        if truncated {
  1006	            stream["spillPath"] = spill
  1007	                .map(|path| json!(path.to_string_lossy()))
  1008	                .unwrap_or(Value::Null);
  1009	            if stream["spillPath"].is_null() {
  1010	                stream
  1011	                    .as_object_mut()
  1012	                    .expect("stream object")
  1013	                    .remove("spillPath");
  1014	            }
  1015	        } else if let Some(path) = spill {
  1016	            stream["spillPath"] = json!(path.to_string_lossy());
  1017	        }
  1018	        stream
  1019	    }
  1020	
  1021	    fn to_value(&self) -> Value {
  1022	        let mut value = json!({
  1023	            "kind": "foreground",
  1024	            "cwd": self.cwd.to_string_lossy(),
  1025	            "exitCode": self.exit_code,
  1026	            "signal": self.signal,
  1027	            "timedOut": self.timed_out,
  1028	            "aborted": self.aborted,
  1029	            "timeoutMs": self.timeout_ms,
  1030	            "stdout": Self::stream(&self.stdout_text, self.stdout_truncated, self.stdout_spill.as_ref()),
  1031	            "stderr": Self::stream(&self.stderr_text, self.stderr_truncated, self.stderr_spill.as_ref()),
  1032	        });
  1033	        if let Some(mode) = self.sandbox_mode {
  1034	            let mut sandbox = json!({ "mode": mode.as_str(), "denied": self.sandbox_denied });
  1035	            if let Some(enforcement) = self.sandbox_enforcement {
  1036	                sandbox["enforcement"] = json!(match enforcement {
  1037	                    dsh_sandbox_sandbox::units::u110b::Enforcement::Full => "full",
  1038	                    dsh_sandbox_sandbox::units::u110b::Enforcement::Partial => "partial",
  1039	                });
  1040	            }
  1041	            if self.sandbox_runner_failed {
  1042	                sandbox["runnerFailed"] = json!(true);
  1043	            }
  1044	            value["sandbox"] = sandbox;
  1045	        }
  1046	        value
  1047	    }
  1048	}
  1049	
  1050	fn rendered_stream(stream: Option<&Value>) -> String {
  1051	    let Some(stream) = stream else {
  1052	        return String::new();
  1053	    };
  1054	    let text = stream
  1055	        .get("text")
  1056	        .and_then(Value::as_str)
  1057	        .unwrap_or_default();
  1058	    if stream.get("truncated").and_then(Value::as_bool) != Some(true) {
  1059	        return text.to_owned();
  1060	    }
  1061	    let spill = stream
  1062	        .get("spillPath")
  1063	        .and_then(Value::as_str)
  1064	        .unwrap_or("(unavailable)");
  1065	    format!("{text}\n[output truncated; full output: {spill}]")
  1066	}
  1067	
  1068	fn render_shell_result(value: &Value) -> String {
  1069	    match value.get("kind").and_then(Value::as_str) {
  1070	        Some("background") => {
  1071	            return format!(
  1072	                "[running in background job {}]",
  1073	                value
  1074	                    .get("jobId")
  1075	                    .and_then(Value::as_str)
  1076	                    .unwrap_or_default()
  1077	            );
  1078	        }
  1079	        Some("promoted") => {
  1080	            let output = value
  1081	                .get("output")
  1082	                .and_then(Value::as_str)
  1083	                .unwrap_or_default();
  1084	            let body = if output.is_empty() {
  1085	                String::new()
  1086	            } else if output.ends_with('\n') {
  1087	                output.to_owned()
  1088	            } else {
  1089	                format!("{output}\n")
  1090	            };
  1091	            return format!(
  1092	                "{}[still running after {}ms; moved to background job {}]",
  1093	                body,
  1094	                value
  1095	                    .get("timeoutMs")
  1096	                    .and_then(Value::as_f64)
  1097	                    .unwrap_or_default(),
  1098	                value
  1099	                    .get("jobId")
  1100	                    .and_then(Value::as_str)
  1101	                    .unwrap_or_default()
  1102	            );
  1103	        }
  1104	        _ => {}
  1105	    }
  1106	    let stdout = rendered_stream(value.get("stdout"));
  1107	    let stderr = rendered_stream(value.get("stderr"));
  1108	    let mut body = stdout;
  1109	    if !stderr.is_empty() {
  1110	        if !body.is_empty() && !body.ends_with('\n') {
  1111	            body.push('\n');
  1112	        }
  1113	        body.push_str("[stderr]\n");
  1114	        body.push_str(&stderr);
  1115	    }
  1116	    if body.is_empty() {
  1117	        body.push_str("(no output)");
  1118	    }
  1119	    let mut markers = Vec::new();
  1120	    let sandbox = value.get("sandbox");
  1121	    let runner_failed = sandbox
  1122	        .and_then(|sandbox| sandbox.get("runnerFailed"))
  1123	        .and_then(Value::as_bool)
  1124	        == Some(true);
  1125	    if runner_failed {
  1126	        let mode = sandbox
  1127	            .and_then(|sandbox| sandbox.get("mode"))
  1128	            .and_then(Value::as_str)
  1129	            .unwrap_or("unknown");
  1130	        markers.push(format!(
  1131	            "[sandbox: the sandbox runner itself failed under {mode} mode — the command did not run; this is a sandbox problem, not a command failure]"
  1132	        ));
  1133	    } else if sandbox
  1134	        .and_then(|sandbox| sandbox.get("denied"))
  1135	        .and_then(Value::as_bool)
  1136	        == Some(true)
  1137	    {
  1138	        let mode = sandbox
  1139	            .and_then(|sandbox| sandbox.get("mode"))
  1140	            .and_then(Value::as_str)
  1141	            .and_then(|mode| SandboxMode::from_str(mode).ok())
  1142	            .unwrap_or(SandboxMode::ReadOnly);
  1143	        markers.push(sandbox_denial_marker(mode));
  1144	        markers.push(dsh_sandbox_sandbox::units::u110b::escalation_hint_marker(
  1145	            "command",
  1146	        ));
  1147	    }
  1148	    if value.get("timedOut").and_then(Value::as_bool) == Some(true) {
  1149	        markers.push(format!(
  1150	            "[timed out after {}ms]",
  1151	            value
  1152	                .get("timeoutMs")
  1153	                .and_then(Value::as_f64)
  1154	                .unwrap_or_default()
  1155	        ));
  1156	    }
  1157	    if let Some(stopped) = value.get("stopped").and_then(Value::as_str) {
  1158	        markers.push(format!("[stopped: {stopped}]"));
  1159	    }
  1160	    if let Some(signal) = value.get("signal").and_then(Value::as_str) {
  1161	        markers.push(format!("[killed by signal: {signal}]"));
  1162	    } else if value.get("exitCode").and_then(Value::as_i64) != Some(0) {
  1163	        markers.push(format!(
  1164	            "[exit code: {}]",
  1165	            value
  1166	                .get("exitCode")
  1167	                .and_then(Value::as_i64)
  1168	                .unwrap_or_default()
  1169	        ));
  1170	    }
  1171	    if markers.is_empty() {
  1172	        return body;
  1173	    }
  1174	    if !body.ends_with('\n') {
  1175	        body.push('\n');
  1176	    }
  1177	    body + &markers.join("\n")
  1178	}
  1179	
  1180	fn harness_from_sandbox_error(
  1181	    error: dsh_sandbox_sandbox::units::u110b::SandboxEscalationError,
  1182	) -> HarnessError {
  1183	    let error = error.into_harness_error();
  1184	    HarnessError {
  1185	        message: error.message().into(),
  1186	        code: Some(error.code),
  1187	        name: Some(error.name),
  1188	        reason: None,
  1189	    }
  1190	}
  1191	
  1192	fn execution_error(error: impl std::fmt::Display, code: Option<&str>) -> HarnessError {
  1193	    HarnessError::harness(error.to_string(), code.unwrap_or("SHELL_EXECUTION_FAILED"))
  1194	}
  1195	
  1196	fn bash_execution_error(error: &BashSandboxError) -> HarnessError {
  1197	    if matches!(error, BashSandboxError::SandboxUnavailable(_)) {
  1198	        HarnessError::named(
  1199	            "SandboxUnavailableError",
  1200	            error.to_string(),
  1201	            error.code().unwrap_or("SANDBOX_UNAVAILABLE"),
  1202	        )
  1203	    } else {
  1204	        execution_error(error, error.code())
  1205	    }
  1206	}
  1207	
  1208	struct LiveApprovalSession {
  1209	    session: LiveSession,
  1210	}
  1211	
  1212	impl ApprovalSession for LiveApprovalSession {
  1213	    fn append(&self, kind: &str, data: Value) -> Result<(), dsh_prelude::anyhow::Error> {
  1214	        self.session
  1215	            .append(SessionEventInput {
  1216	                kind: kind.to_owned(),
  1217	                data,
  1218	                surface_op: None,
  1219	                source_event_seqs: None,
  1220	                ignorable: None,
  1221	                time: None,
  1222	            })
  1223	            .map(|_| ())
  1224	            .map_err(|error| anyhow!(error.to_string()))
  1225	    }
  1226	
  1227	    fn snapshot_events(&self) -> Vec<ApprovalSessionEvent> {
  1228	        self.session
  1229	            .events()
  1230	            .into_iter()
  1231	            .map(|event| ApprovalSessionEvent::new(event.kind, event.data))
  1232	            .collect()
  1233	    }
  1234	}
  1235	
  1236	struct LiveApprovalAgent {
  1237	    agent: Arc<Agent>,
  1238	}
  1239	
  1240	impl ApprovalAgent for LiveApprovalAgent {
  1241	    fn session(&self) -> Arc<dyn ApprovalSession> {
  1242	        Arc::new(LiveApprovalSession {
  1243	            session: self.agent.session(),
  1244	        })
  1245	    }
  1246	
  1247	    fn inject_policy_notice(
  1248	        &self,
  1249	        message: dsh_interaction_user_approval::units::u009c::UserApprovalMessage,
  1250	    ) -> Result<(), dsh_prelude::anyhow::Error> {
  1251	        let value = serde_json::to_value(message)?;
  1252	        let message = UserMessage::from_value(value).map_err(|error| anyhow!(error.to_string()))?;
  1253	        self.agent
  1254	            .inject(message)
  1255	            .map_err(|error| anyhow!(error.to_string()))
  1256	    }
  1257	
  1258	    fn identity(&self) -> Option<String> {
  1259	        Some(self.agent.id().to_string())
  1260	    }
  1261	}
  1262	
  1263	struct ComposedEscalationApprover {
  1264	    service: Arc<UserApprovalService>,
  1265	}
  1266	
  1267	fn approval_display_reason(
  1268	    reason: dsh_sandbox_sandbox::units::u110b::LocalizedText,
  1269	) -> DisplayReason {
  1270	    let mut localized = BTreeMap::new();
  1271	    localized.insert("zh".into(), reason.zh);
  1272	    localized.insert("ja".into(), reason.ja);
  1273	    localized.insert("es".into(), reason.es);
  1274	    localized.insert("fr".into(), reason.fr);
  1275	    localized.insert("de".into(), reason.de);
  1276	    localized.insert("ru".into(), reason.ru);
  1277	    localized.insert("pt".into(), reason.pt);
  1278	    DisplayReason {
  1279	        en: reason.en,
  1280	        localized,
  1281	    }
  1282	}
  1283	
  1284	#[async_trait]
  1285	impl EscalationApprover<Arc<Agent>, String> for ComposedEscalationApprover {
  1286	    async fn request(
  1287	        &self,
  1288	        request: EscalationApprovalRequest<Arc<Agent>, String>,
  1289	    ) -> EscalationOutcome {
  1290	        let approval_agent = Arc::new(LiveApprovalAgent {
  1291	            agent: request.agent,
  1292	        });
  1293	        let mut approval_request = UserApprovalRequest::new(approval_agent, request.tool_name)
  1294	            .with_call_id(dsh_core::ToolCallId::from(request.call_id))
  1295	            .with_reason(request.reason)
  1296	            .with_display_reason(approval_display_reason(request.display_reason));
  1297	        let cancellation_forward = if let Some(signal) = request.signal {
  1298	            let token = tokio_util::sync::CancellationToken::new();
  1299	            let forwarded = token.clone();
  1300	            let forward = dsh_prelude::tokio::spawn(async move {
  1301	                signal.cancelled().await;
  1302	                forwarded.cancel();
  1303	            });
  1304	            approval_request = approval_request.with_signal(token);
  1305	            Some(forward)
  1306	        } else {
  1307	            None
  1308	        };
  1309	        let outcome = self.service.request(approval_request).await;
  1310	        if let Some(forward) = cancellation_forward {
  1311	            forward.abort();
  1312	        }
  1313	        match outcome {
  1314	            Ok(dsh_interaction_user_approval::units::u009c::ApprovalOutcome::AllowedOnce) => {
  1315	                EscalationOutcome::AllowedOnce
  1316	            }
  1317	            Ok(dsh_interaction_user_approval::units::u009c::ApprovalOutcome::Rejected) => {
  1318	                EscalationOutcome::Rejected
  1319	            }
  1320	            Ok(dsh_interaction_user_approval::units::u009c::ApprovalOutcome::Cancelled) => {
  1321	                EscalationOutcome::Cancelled
  1322	            }
  1323	            Ok(dsh_interaction_user_approval::units::u009c::ApprovalOutcome::Unavailable)
  1324	            | Err(_) => EscalationOutcome::Unavailable,
  1325	        }
  1326	    }
  1327	}
  1328	
  1329	fn escalation_failure_to_harness(
  1330	    failure: dsh_sandbox_sandbox::units::u110b::EscalationFailure,
  1331	) -> HarnessError {
  1332	    match failure {
  1333	        dsh_sandbox_sandbox::units::u110b::EscalationFailure::Escalation(error) => {
  1334	            harness_from_sandbox_error(error)
  1335	        }
  1336	        dsh_sandbox_sandbox::units::u110b::EscalationFailure::Aborted(reason) => reason
  1337	            .error()
  1338	            .downcast_ref::<HarnessError>()
  1339	            .cloned()
  1340	            .unwrap_or_else(|| {
  1341	                HarnessError::abort(
  1342	                    reason.to_string(),
  1343	                    dsh_core_tools::units::u022b::TOOL_ABORTED,
  1344	                )
  1345	            }),
  1346	    }
  1347	}
  1348	
  1349	fn resolve_tool_workdir(args: &Value, fallback: &Path) -> Result<PathBuf, HarnessError> {
  1350	    let workdir = args.get("workdir").and_then(Value::as_str);
  1351	    match workdir {
  1352	        None => Ok(fallback.to_path_buf()),
  1353	        Some(path) => {
  1354	            let path = PathBuf::from(path);
  1355	            if path.is_absolute() {
  1356	                Ok(path)
  1357	            } else {
  1358	                Ok(fallback.join(path))
  1359	            }
  1360	        }
  1361	    }
  1362	}
  1363	
  1364	#[derive(Debug, Clone, Copy)]
  1365	struct ShellToolConfig {
  1366	    enable_run_in_background: bool,
  1367	    promote_on_timeout: bool,
  1368	}
  1369	
  1370	impl Default for ShellToolConfig {
  1371	    fn default() -> Self {
  1372	        Self {
  1373	            enable_run_in_background: true,
  1374	            promote_on_timeout: true,
  1375	        }
  1376	    }
  1377	}
  1378	
  1379	#[derive(Debug, serde::Deserialize)]
  1380	#[serde(rename_all = "camelCase")]
  1381	struct ShellToolConfigRow {
  1382	    enable_run_in_background: Option<bool>,
  1383	    promote_on_timeout: Option<bool>,
  1384	}
  1385	
  1386	fn parse_shell_tool_config(value: Value) -> Result<ShellToolConfig> {
  1387	    if value.is_null() {
  1388	        return Ok(ShellToolConfig::default());
  1389	    }
  1390	    let row: ShellToolConfigRow = serde_json::from_value(value)?;
  1391	    let enable = row.enable_run_in_background.unwrap_or(true);
  1392	    Ok(ShellToolConfig {
  1393	        enable_run_in_background: enable,
  1394	        promote_on_timeout: row.promote_on_timeout.unwrap_or(true) && enable,
  1395	    })
  1396	}
  1397	
  1398	struct BashJobShared {
  1399	    process: Mutex<Option<SandboxedBashExecution>>,
  1400	    stopped: Mutex<Option<String>>,
  1401	    failure: Mutex<Option<HarnessError>>,
  1402	    result: Mutex<Option<Result<BashRunResult, HarnessError>>>,
  1403	}
  1404	
  1405	struct StartedBashJob {
  1406	    id: LocalJobId,
  1407	    shared: Arc<BashJobShared>,
  1408	}
  1409	
  1410	fn bash_job_owner(exec: &ToolRunContext) -> Option<JobSessionId> {
  1411	    exec.agent
  1412	        .as_ref()
  1413	        .map(|agent| JobSessionId::from(agent.session().id().as_str()))
  1414	}
  1415	
  1416	fn job_error_harness(error: dsh_jobs_jobs_local::units::u039c::JobError) -> HarnessError {
  1417	    HarnessError {
  1418	        message: error.message,
  1419	        code: error.code.map(|code| code.as_str().to_owned()),
  1420	        name: Some(error.name.to_owned()),
  1421	        reason: None,
  1422	    }
  1423	}
  1424	
  1425	fn bash_job_source(
  1426	    shared: Arc<BashJobShared>,
  1427	    stream: OutputStream,
  1428	    channel: JobChannel,
  1429	) -> JobOutputSource {
  1430	    JobOutputSource::new(Some(channel), move |from_byte| {
  1431	        let read = shared
  1432	            .process
  1433	            .lock()
  1434	            .expect("bash job process poisoned")
  1435	            .as_ref()
  1436	            .map(|process| process.observed_output(stream, from_byte))
  1437	            .unwrap_or_default();
  1438	        Ok(JobSourceRead {
  1439	            text: String::from_utf8_lossy(&read.bytes).into_owned(),
  1440	            next_offset: read.next_offset,
  1441	            lossy: read.lossy,
  1442	            spill_path: None,
  1443	        })
  1444	    })
  1445	}
  1446	
  1447	fn bash_job_outcome(result: &BashRunResult) -> JobOutcome {
  1448	    let killed = result.signal.is_some() || result.aborted || result.timed_out;
  1449	    let mut detail = if killed {
  1450	        result.signal.map_or_else(
  1451	            || "killed before exit".to_owned(),
  1452	            |signal| format!("signal: {}", signal_name(signal)),
  1453	        )
  1454	    } else {
  1455	        format!("exit code: {}", result.exit_code.unwrap_or(0))
  1456	    };
  1457	    let mut notes = Vec::new();
  1458	    if let Some(sandbox) = &result.sandbox {
  1459	        if sandbox.runner_failed {
  1460	            notes.push(format!(
  1461	                "[sandbox: the sandbox runner itself failed under {} mode — the command did not run; this is a sandbox problem, not a command failure]",
  1462	                sandbox.mode.as_str()
  1463	            ));
  1464	        } else if sandbox.denied {
  1465	            notes.push(sandbox_denial_marker(sandbox.mode));
  1466	            notes.push(dsh_sandbox_sandbox::units::u110b::escalation_hint_marker(
  1467	                "command",
  1468	            ));
  1469	        }
  1470	    }
  1471	    if !notes.is_empty() {
  1472	        detail.push_str("; ");
  1473	        detail.push_str(&notes.join(" "));
  1474	    }
  1475	    JobOutcome {
  1476	        status: if killed {
  1477	            JobOutcomeStatus::Killed
  1478	        } else {
  1479	            JobOutcomeStatus::Completed
  1480	        },
  1481	        detail: Some(detail),
  1482	        exit_code: if killed {
  1483	            None
  1484	        } else {
  1485	            Some(result.exit_code.unwrap_or(0) as f64)
  1486	        },
  1487	        result: None,
  1488	    }
  1489	}
  1490	
  1491	fn start_bash_job(
  1492	    jobs: Arc<JobsService>,
  1493	    executor: Arc<SandboxBashExecutor>,
  1494	    mut spec: BashExecSpec,
  1495	    exec: &ToolRunContext,
  1496	) -> std::result::Result<StartedBashJob, dsh_jobs_jobs_local::units::u039c::JobError> {
  1497	    let cancellation = CancellationToken::default();
  1498	    spec.cancellation = cancellation.clone();
  1499	    let shared = Arc::new(BashJobShared {
  1500	        process: Mutex::new(None),
  1501	        stopped: Mutex::new(None),
  1502	        failure: Mutex::new(None),
  1503	        result: Mutex::new(None),
  1504	    });
  1505	    let starter_shared = shared.clone();
  1506	    let mut job_spec = LocalJobSpec::new("bash", spec.command.clone(), move |_handle| {
  1507	        let done_shared = starter_shared.clone();
  1508	        let cancel_shared = starter_shared.clone();
  1509	        let done_executor = executor.clone();
  1510	        let done_cancellation = cancellation.clone();
  1511	        let cancel_token = done_cancellation.clone();
  1512	        let done = async move {
  1513	            match done_executor.execute(spec).await {
  1514	                Ok(execution) => {
  1515	                    *done_shared
  1516	                        .process
  1517	                        .lock()
  1518	                        .expect("bash job process poisoned") = Some(execution.clone());
  1519	                    if done_cancellation.cancelled_at().is_some() {
  1520	                        execution.kill();
  1521	                    }
  1522	                    match execution.result().await {
  1523	                        Ok(result) => {
  1524	                            *done_shared.result.lock().expect("bash job result poisoned") =
  1525	                                Some(Ok(result.clone()));
  1526	                            Ok(bash_job_outcome(&result))
  1527	                        }
  1528	                        Err(error) => {
  1529	                            let harness = bash_execution_error(&error);
  1530	                            let killed = done_cancellation.cancelled_at().is_some();
  1531	                            if !killed {
  1532	                                *done_shared
  1533	                                    .failure
  1534	                                    .lock()
  1535	                                    .expect("bash job failure poisoned") = Some(harness.clone());
  1536	                            }
  1537	                            *done_shared.result.lock().expect("bash job result poisoned") =
  1538	                                Some(Err(harness));
  1539	                            Ok(JobOutcome {
  1540	                                status: if killed {
  1541	                                    JobOutcomeStatus::Killed
  1542	                                } else {
  1543	                                    JobOutcomeStatus::Failed
  1544	                                },
  1545	                                detail: Some(error.to_string()),
  1546	                                exit_code: None,
  1547	                                result: None,
  1548	                            })
  1549	                        }
  1550	                    }
  1551	                }
  1552	                Err(error) => {
  1553	                    let harness = bash_execution_error(&error);
  1554	                    let killed = done_cancellation.cancelled_at().is_some();
  1555	                    if !killed {
  1556	                        *done_shared
  1557	                            .failure
  1558	                            .lock()
  1559	                            .expect("bash job failure poisoned") = Some(harness.clone());
  1560	                    }
  1561	                    *done_shared.result.lock().expect("bash job result poisoned") =
  1562	                        Some(Err(harness));
  1563	                    Ok(JobOutcome {
  1564	                        status: if killed {
  1565	                            JobOutcomeStatus::Killed
  1566	                        } else {
  1567	                            JobOutcomeStatus::Failed
  1568	                        },
  1569	                        detail: Some(error.to_string()),
  1570	                        exit_code: None,
  1571	                        result: None,
  1572	                    })
  1573	                }
  1574	            }
  1575	        };
  1576	        Ok(JobHooks::new(
  1577	            move |reason| {
  1578	                *cancel_shared
  1579	                    .stopped
  1580	                    .lock()
  1581	                    .expect("bash job stopped poisoned") = reason;
  1582	                cancel_token.cancel();
  1583	                if let Some(process) = cancel_shared
  1584	                    .process
  1585	                    .lock()
  1586	                    .expect("bash job process poisoned")
  1587	                    .as_ref()
  1588	                {
  1589	                    process.kill();
  1590	                }
  1591	                Ok(())
  1592	            },
  1593	            done,
  1594	        ))
  1595	    });
  1596	    job_spec.owner = bash_job_owner(exec);
  1597	    job_spec.tool_call = Some(JobToolCall {
  1598	        call_id: exec.call_id.clone(),
  1599	        root_call_id: exec.root_call_id.clone(),
  1600	    });
  1601	    job_spec.output = vec![
  1602	        bash_job_source(shared.clone(), OutputStream::Stdout, JobChannel::Stdout),
  1603	        bash_job_source(shared.clone(), OutputStream::Stderr, JobChannel::Stderr),
  1604	    ];
  1605	    let id = jobs.start(job_spec)?;
  1606	    Ok(StartedBashJob { id, shared })
  1607	}
  1608	
  1609	fn ring_delta(chunks: &[dsh_jobs_jobs_local::units::u039c::JobChunk]) -> String {
  1610	    let out = chunks
  1611	        .iter()
  1612	        .filter(|chunk| chunk.channel != Some(JobChannel::Stderr))
  1613	        .map(|chunk| chunk.text.as_str())
  1614	        .collect::<String>();
  1615	    let err = chunks
  1616	        .iter()
  1617	        .filter(|chunk| chunk.channel == Some(JobChannel::Stderr))
  1618	        .map(|chunk| chunk.text.as_str())
  1619	        .collect::<String>();
  1620	    let separator = if !out.is_empty() && !out.ends_with('\n') {
  1621	        "\n"
  1622	    } else {
  1623	        ""
  1624	    };
  1625	    if err.is_empty() {
  1626	        out
  1627	    } else {
  1628	        format!("{out}{separator}[stderr]\n{err}")
  1629	    }
  1630	}
  1631	
  1632	fn render_bash_job_read(
  1633	    delta: String,
  1634	    lossy: bool,
  1635	    spill_paths: &[String],
  1636	    sandbox: Option<&dsh_shell_bash_sandbox::units::u112b::ShellSandboxInfo>,
  1637	) -> String {
  1638	    let mut notices = Vec::new();
  1639	    if lossy {
  1640	        notices.push(format!(
  1641	            "[some output was dropped from memory; full output: {}]",
  1642	            if spill_paths.is_empty() {
  1643	                "(unavailable)".to_owned()
  1644	            } else {
  1645	                spill_paths.join(", ")
  1646	            }
  1647	        ));
  1648	    }
  1649	    if let Some(sandbox) = sandbox {
  1650	        if sandbox.runner_failed {
  1651	            notices.push(format!(
  1652	                "[sandbox: the sandbox runner itself failed under {} mode — the command did not run; this is a sandbox problem, not a command failure]",
  1653	                sandbox.mode.as_str()
  1654	            ));
  1655	        } else if sandbox.denied {
  1656	            notices.push(sandbox_denial_marker(sandbox.mode));
  1657	            notices.push(dsh_sandbox_sandbox::units::u110b::escalation_hint_marker(
  1658	                "command",
  1659	            ));
  1660	        }
  1661	    }
  1662	    if notices.is_empty() {
  1663	        return delta;
  1664	    }
  1665	    format!(
  1666	        "{}{}{}",
  1667	        delta,
  1668	        if !delta.is_empty() && !delta.ends_with('\n') {
  1669	            "\n"
  1670	        } else {
  1671	            ""
  1672	        },
  1673	        notices.join("\n")
  1674	    )
  1675	}
  1676	
  1677	async fn stop_bash_job(
  1678	    jobs: &JobsService,
  1679	    id: &LocalJobId,
  1680	    owner: Option<&JobSessionId>,
  1681	    timeout_ms: f64,
  1682	    reason: &str,
  1683	) -> Result<LocalJobView, HarnessError> {
  1684	    jobs.registry()
  1685	        .kill(id, owner, Some(reason.to_owned()))
  1686	        .map_err(job_error_harness)?;
  1687	    let settled = jobs
  1688	        .registry()
  1689	        .wait(id, timeout_ms, owner)
  1690	        .await
  1691	        .map_err(job_error_harness)?;
  1692	    if settled.status.is_terminal() {
  1693	        let _ = jobs.registry().remove(id, owner);
  1694	    }
  1695	    Ok(settled)
  1696	}
  1697	
  1698	fn timeout_milliseconds(timeout: Duration) -> f64 {
  1699	    timeout.as_secs_f64() * 1000.0
  1700	}
  1701	
  1702	async fn wait_on_bash_job(
  1703	    jobs: Arc<JobsService>,
  1704	    attached: StartedBashJob,
  1705	    exec: &ToolRunContext,
  1706	    cwd: PathBuf,
  1707	    timeout: Duration,
  1708	    sandbox_mode: SandboxMode,
  1709	) -> Result<Value, HarnessError> {
  1710	    let owner = bash_job_owner(exec);
  1711	    let timeout_ms = timeout_milliseconds(timeout);
  1712	    let signal = exec.signal();
  1713	    let wait_cancellation = async move {
  1714	        signal.wait().await;
  1715	    };
  1716	    let view = match jobs
  1717	        .registry()
  1718	        .wait_with_cancellation(&attached.id, timeout_ms, owner.as_ref(), wait_cancellation)
  1719	        .await
  1720	    {
  1721	        Ok(view) => view,
  1722	        Err(error) => {
  1723	            if error.name == "AbortError" {
  1724	                let _ = stop_bash_job(
  1725	                    &jobs,
  1726	                    &attached.id,
  1727	                    owner.as_ref(),
  1728	                    timeout_ms,
  1729	                    "tool call aborted",
  1730	                )
  1731	                .await;
  1732	                return Err(HarnessError::abort(
  1733	                    "tool call aborted",
  1734	                    dsh_core_tools::units::u022b::TOOL_ABORTED,
  1735	                ));
  1736	            }
  1737	            return Err(job_error_harness(error));
  1738	        }
  1739	    };
  1740	    let process = attached
  1741	        .shared
  1742	        .process
  1743	        .lock()
  1744	        .expect("bash job process poisoned")
  1745	        .clone();
  1746	    if matches!(
  1747	        view.status,
  1748	        LocalJobStatus::Running | LocalJobStatus::Stopping
  1749	    ) {
  1750	        if process.is_none() {
  1751	            let _ = stop_bash_job(
  1752	                &jobs,
  1753	                &attached.id,
  1754	                owner.as_ref(),
  1755	                timeout_ms,
  1756	                "timed out during preparation",
  1757	            )
  1758	            .await;
  1759	            return Ok(json!({
  1760	                "kind":"foreground",
  1761	                "cwd":cwd.to_string_lossy(),
  1762	                "exitCode":Value::Null,
  1763	                "signal":Value::Null,
  1764	                "timedOut":true,
  1765	                "aborted":false,
  1766	                "timeoutMs":timeout_ms,
  1767	                "stdout":{"text":"","truncated":false},
  1768	                "stderr":{"text":"","truncated":false},
  1769	                "sandbox":{"mode":sandbox_mode.as_str(),"denied":false}
  1770	            }));
  1771	        }
  1772	        let read = jobs
  1773	            .registry()
  1774	            .read(&attached.id, owner.as_ref())
  1775	            .map_err(job_error_harness)?;
  1776	        let output = render_bash_job_read(
  1777	            ring_delta(&read.chunks),
  1778	            read.lossy,
  1779	            read.job.output.spill_paths.as_deref().unwrap_or(&[]),
  1780	            process
  1781	                .as_ref()
  1782	                .and_then(|process| process.sandbox())
  1783	                .as_ref(),
  1784	        );
  1785	        return Ok(json!({
  1786	            "kind":"promoted",
  1787	            "cwd":cwd.to_string_lossy(),
  1788	            "jobId":attached.id.as_str(),
  1789	            "timeoutMs":timeout_ms,
  1790	            "output":output,
  1791	        }));
  1792	    }
  1793	    let _ = jobs.registry().remove(&attached.id, owner.as_ref());
  1794	    let result = attached
  1795	        .shared
  1796	        .result
  1797	        .lock()
  1798	        .expect("bash job result poisoned")
  1799	        .clone();
  1800	    let result = match result {
  1801	        Some(result) => result?,
  1802	        None => {
  1803	            if let Some(error) = attached
  1804	                .shared
  1805	                .failure
  1806	                .lock()
  1807	                .expect("bash job failure poisoned")
  1808	                .clone()
  1809	            {
  1810	                return Err(error);
  1811	            }
  1812	            return Err(HarnessError::harness(
  1813	                view.detail
  1814	                    .unwrap_or_else(|| "bash job ended before producing a result".into()),
  1815	                "SHELL_EXECUTION_FAILED",
  1816	            ));
  1817	        }
  1818	    };
  1819	    let normalized = NormalizedShellResult::from_bash(cwd, result);
  1820	    let mut value = normalized.to_value();
  1821	    if let Some(stopped) = attached
  1822	        .shared
  1823	        .stopped
  1824	        .lock()
  1825	        .expect("bash job stopped poisoned")
  1826	        .clone()
  1827	    {
  1828	        value["stopped"] = json!(stopped);
  1829	    }
  1830	    Ok(value)
  1831	}
  1832	
  1833	async fn execute_composed_shell(
  1834	    kind: ShellToolKind,
  1835	    shell: Arc<ComposedShell>,
  1836	    sandbox_policy: Arc<SandboxPolicyService>,
  1837	    shell_env: Arc<ShellEnvironment>,
  1838	    services: WeakServices,
  1839	    jobs: Option<Arc<JobsService>>,
  1840	    tool_config: ShellToolConfig,
  1841	    args: Value,
  1842	    exec: ToolRunContext,
  1843	) -> Result<Value, HarnessError> {
  1844	    let command = args
  1845	        .get("command")
  1846	        .and_then(Value::as_str)
  1847	        .unwrap_or_default()
  1848	        .to_owned();
  1849	    if command.trim().is_empty() {
  1850	        return Err(shell_arg_error(
  1851	            "invalid command: expected a non-empty string",
  1852	        ));
  1853	    }
  1854	    if args
  1855	        .get("description")
  1856	        .and_then(Value::as_str)
  1857	        .unwrap_or_default()
  1858	        .trim()
  1859	        .is_empty()
  1860	    {
  1861	        return Err(shell_arg_error(
  1862	            "invalid description: expected a non-empty string",
  1863	        ));
  1864	    }
  1865	    if let Some(timeout) = args.get("timeoutMs").and_then(Value::as_f64)
  1866	        && (!timeout.is_finite() || timeout <= 0.0)
  1867	    {
  1868	        return Err(shell_arg_error(format!(
  1869	            "invalid timeoutMs: expected a positive number, got {}",
  1870	            args.get("timeoutMs").unwrap_or(&Value::Null)
  1871	        )));
  1872	    }
  1873	
  1874	    let run_in_background = args
  1875	        .get("run_in_background")
  1876	        .and_then(Value::as_bool)
  1877	        .unwrap_or(false);
  1878	    if run_in_background && !tool_config.enable_run_in_background {
  1879	        return Err(shell_arg_error(
  1880	            "run_in_background is disabled for this deployment (enableRunInBackground: false)",
  1881	        ));
  1882	    }
  1883	    if kind == ShellToolKind::Bash && run_in_background && jobs.is_none() {
  1884	        return Err(HarnessError {
  1885	            message: "background jobs unavailable: load @deepseek-ai/dsh-jobs and @deepseek-ai/dsh-tool-jobs".into(),
  1886	            code: Some(dsh_core_tools::units::u022b::TOOL_CONTEXT_UNAVAILABLE.into()),
  1887	            name: Some("ToolContextUnavailableError".into()),
  1888	            reason: None,
  1889	        });
  1890	    }
  1891	
  1892	    let standing = sandbox_policy
  1893	        .resolve(exec.agent.as_ref(), None)
  1894	        .map_err(|message| HarnessError::harness(message, "SANDBOX_INVALID_ROOT"))?;
  1895	    let requested_mode = args.get("sandbox_permissions").and_then(Value::as_str);
  1896	    let justification = args.get("justification").and_then(Value::as_str);
  1897	    let mut policy = standing;
  1898	    let bash_effective_mode_noop =
  1899	        kind == ShellToolKind::Bash && requested_mode == Some(policy.mode.as_str());
  1900	    if !bash_effective_mode_noop {
  1901	        // Oracle `validateBashArgs` normalization (bash only — pwsh validates
  1902	        // the raw justification): a blank orphan justification is treated as
  1903	        // absent before the pairing checks, so it neither errors nor forces one.
  1904	        let validation_justification = if kind == ShellToolKind::Bash
  1905	            && requested_mode.is_none()
  1906	            && justification.is_some_and(|text| javascript_trim(text).is_empty())
  1907	        {
  1908	            None
  1909	        } else {
  1910	            justification
  1911	        };
  1912	        validate_escalation_args(requested_mode, validation_justification)
  1913	            .map_err(harness_from_sandbox_error)?;
  1914	    }
  1915	    if let Some(requested) = requested_mode {
  1916	        let requested_mode = SandboxMode::from_str(requested).map_err(|_| {
  1917	            harness_from_sandbox_error(dsh_sandbox_sandbox::units::u110b::SandboxEscalationError::new(
  1918	                format!(
  1919	                    "sandbox escalation to \"{requested}\" is not strictly wider than this call's current \"{}\" mode",
  1920	                    policy.mode.as_str()
  1921	                ),
  1922	                dsh_sandbox_sandbox::units::u110b::SandboxEscalationErrorCode::InvalidArgument,
  1923	            ))
  1924	        })?;
  1925	        if requested_mode != policy.mode {
  1926	            let controller = AbortController::new();
  1927	            let approval_signal = controller.signal();
  1928	            let tool_signal = exec.signal();
  1929	            let forward_tool_signal = tool_signal.clone();
  1930	            let forward = dsh_prelude::tokio::spawn(async move {
  1931	                forward_tool_signal.wait().await;
  1932	                let reason = forward_tool_signal.reason().unwrap_or_else(|| {
  1933	                    HarnessError::abort(
  1934	                        "tool call aborted",
  1935	                        dsh_core_tools::units::u022b::TOOL_ABORTED,
  1936	                    )
  1937	                });
  1938	                controller.abort(AbortReason::new(reason));
  1939	            });
  1940	            let approved = approve_escalation(
  1941	                EscalationRequest {
  1942	                    requested_mode: requested.to_owned(),
  1943	                    justification: justification.unwrap_or_default().to_owned(),
  1944	                    effective_mode: policy.mode,
  1945	                    subject: kind.subject().into(),
  1946	                },
  1947	                EscalationApproval {
  1948	                    approver: services
  1949	                        .get::<UserApprovalService>("approval")
  1950	                        .map(|service| {
  1951	                            Arc::new(ComposedEscalationApprover { service })
  1952	                                as Arc<dyn EscalationApprover<Arc<Agent>, String>>
  1953	                        }),
  1954	                    agent: exec.agent.clone(),
  1955	                    call_id: exec.call_id.clone(),
  1956	                    tool_name: kind.tool_name().into(),
  1957	                    signal: Some(approval_signal),
  1958	                },
  1959	            )
  1960	            .await;
  1961	            forward.abort();
  1962	            let approved = approved.map_err(escalation_failure_to_harness)?;
  1963	            debug_assert_eq!(approved, requested_mode);
  1964	            let mut escalated = policy;
  1965	            escalated.mode = approved;
  1966	            policy = escalated;
  1967	        }
  1968	    }
  1969	
  1970	    let session_cwd = exec
  1971	        .agent
  1972	        .as_ref()
  1973	        .and_then(|agent| agent.header().cwd.clone())
  1974	        .map(PathBuf::from)
  1975	        .unwrap_or_else(|| policy.workspace_root.clone());
  1976	    let cwd = resolve_tool_workdir(&args, &session_cwd)?;
  1977	    let facts = shell_env::ExecutionFacts {
  1978	        session_id: policy.session_id.as_deref(),
  1979	        profile: None,
  1980	        node_executable: None,
  1981	    };
  1982	    let managed_env = shell_env
  1983	        .collect(&facts)
  1984	        .map_err(|error| HarnessError::harness(error.to_string(), error.code.as_str()))?;
  1985	    let timeout = args
  1986	        .get("timeoutMs")
  1987	        .and_then(Value::as_f64)
  1988	        .map(|milliseconds| Duration::from_secs_f64(milliseconds / 1000.0));
  1989	    let cancellation = CancellationToken::default();
  1990	    let forward_cancellation = cancellation.clone();
  1991	    let signal = exec.signal();
  1992	    let forward = dsh_prelude::tokio::spawn(async move {
  1993	        signal.wait().await;
  1994	        forward_cancellation.cancel();
  1995	    });
  1996	
  1997	    let result = match (kind, shell.as_ref()) {
  1998	        (ShellToolKind::Bash, ComposedShell::Bash(executor)) => {
  1999	            if run_in_background {
  2000	                if exec.signal().aborted() {
  2001	                    forward.abort();
  2002	                    return Err(exec.signal().reason().unwrap_or_else(|| {
  2003	                        HarnessError::abort(
  2004	                            "tool call aborted",
  2005	                            dsh_core_tools::units::u022b::TOOL_ABORTED,
  2006	                        )
  2007	                    }));
  2008	                }
  2009	                let request = BashExecRequest {
  2010	                    command,
  2011	                    workdir: Some(cwd.clone()),
  2012	                    timeout,
  2013	                    on_expiry: ExpiryPolicy::None,
  2014	                    cancellation,
  2015	                    dsh_env: managed_env,
  2016	                    sandbox_policy: Some(bash_execution_policy(&policy)),
  2017	                    ..Default::default()
  2018	                };
  2019	                let spec = executor
  2020	                    .resolve(request)
  2021	                    .map_err(|error| bash_execution_error(&error))?;
  2022	                let attached = start_bash_job(
  2023	                    jobs.clone()
  2024	                        .expect("background jobs checked before dispatch"),
  2025	                    executor.clone(),
  2026	                    spec,
  2027	                    &exec,
  2028	                )
  2029	                .map_err(job_error_harness)?;
  2030	                forward.abort();
  2031	                return Ok(json!({
  2032	                    "kind":"background",
  2033	                    "jobId":attached.id.as_str(),
  2034	                    "cwd":cwd.to_string_lossy(),
  2035	                }));
  2036	            }
  2037	            let promote = tool_config.promote_on_timeout && jobs.is_some();
  2038	            if promote {
  2039	                let request = BashExecRequest {
  2040	                    command: command.clone(),
  2041	                    workdir: Some(cwd.clone()),
  2042	                    timeout,
  2043	                    on_expiry: ExpiryPolicy::None,
  2044	                    cancellation: cancellation.clone(),
  2045	                    dsh_env: managed_env.clone(),
  2046	                    sandbox_policy: Some(bash_execution_policy(&policy)),
  2047	                    ..Default::default()
  2048	                };
  2049	                let spec = executor
  2050	                    .resolve(request)
  2051	                    .map_err(|error| bash_execution_error(&error))?;
  2052	                let timeout = spec.timeout;
  2053	                let sandbox_mode = spec.sandbox_policy.mode;
  2054	                if let Ok(attached) = start_bash_job(
  2055	                    jobs.clone()
  2056	                        .expect("promotion jobs checked before dispatch"),
  2057	                    executor.clone(),
  2058	                    spec,
  2059	                    &exec,
  2060	                ) {
  2061	                    forward.abort();
  2062	                    return wait_on_bash_job(
  2063	                        jobs.clone()
  2064	                            .expect("promotion jobs checked before dispatch"),
  2065	                        attached,
  2066	                        &exec,
  2067	                        cwd,
  2068	                        timeout,
  2069	                        sandbox_mode,
  2070	                    )
  2071	                    .await;
  2072	                }
  2073	            }
  2074	            let request = BashExecRequest {
  2075	                command,
  2076	                workdir: Some(cwd.clone()),
  2077	                timeout,
  2078	                cancellation,
  2079	                dsh_env: managed_env,
  2080	                sandbox_policy: Some(bash_execution_policy(&policy)),
  2081	                ..Default::default()
  2082	            };
  2083	            let spec = executor
  2084	                .resolve(request)
  2085	                .map_err(|error| bash_execution_error(&error))?;
  2086	            let execution = executor
  2087	                .execute(spec)
  2088	                .await
  2089	                .map_err(|error| bash_execution_error(&error))?;
  2090	            let result = execution
  2091	                .result()
  2092	                .await
  2093	                .map_err(|error| bash_execution_error(&error))?;
  2094	            Ok(NormalizedShellResult::from_bash(cwd, result).to_value())
  2095	        }
  2096	        (ShellToolKind::Pwsh, ComposedShell::Pwsh(executor)) => {
  2097	            let request = dsh_shell_pwsh_sandbox::units::u109b::ShellExecRequest {
  2098	                shell: ShellRequest {
  2099	                    command,
  2100	                    cwd: Some(cwd.clone()),
  2101	                    timeout,
  2102	                    cancellation,
  2103	                    env: managed_env
  2104	                        .into_iter()
  2105	                        .map(|(key, value)| (key, Some(value)))
  2106	                        .collect(),
  2107	                    ..Default::default()
  2108	                },
  2109	                sandbox_policy: Some(pwsh_execution_policy(&policy)),
  2110	            };
  2111	            let spec = executor
  2112	                .resolve(request)
  2113	                .map_err(|error| execution_error(&error, None))?;
  2114	            let execution = executor
  2115	                .execute(spec)
  2116	                .await
  2117	                .map_err(|error| execution_error(&error, None))?;
  2118	            let result = execution
  2119	                .settle()
  2120	                .await
  2121	                .map_err(|error| execution_error(&error, None))?;
  2122	            Ok(NormalizedShellResult::from_pwsh(cwd, result).to_value())
  2123	        }
  2124	        (ShellToolKind::Bash, ComposedShell::Pwsh(_))
  2125	        | (ShellToolKind::Pwsh, ComposedShell::Bash(_)) => Err(HarnessError::harness(
  2126	            format!(
  2127	                "{} tool executed against the wrong shell executor",
  2128	                kind.tool_name()
  2129	            ),
  2130	            "TOOL_CONTEXT_UNAVAILABLE",
  2131	        )),
  2132	    };
  2133	    forward.abort();
  2134	    let result = result?;
  2135	    if exec.signal().aborted() {
  2136	        return Err(exec.signal().reason().unwrap_or_else(|| {
  2137	            HarnessError::abort(
  2138	                "tool call aborted",
  2139	                dsh_core_tools::units::u022b::TOOL_ABORTED,
  2140	            )
  2141	        }));
  2142	    }
  2143	    Ok(result)
  2144	}
  2145	
  2146	fn shell_tool_definition(
  2147	    kind: ShellToolKind,
  2148	    shell: Arc<ComposedShell>,
  2149	    sandbox_policy: Arc<SandboxPolicyService>,
  2150	    shell_env: Arc<ShellEnvironment>,
  2151	    services: WeakServices,
  2152	    jobs: Option<Arc<JobsService>>,
  2153	    tool_config: ShellToolConfig,
  2154	) -> Result<ToolDefinition, HarnessError> {
  2155	    let parameters = shell_parameters(kind);
  2156	    let parameter_validation = Value::Object(parameters.clone());
  2157	    let execute = Arc::new(
  2158	        move |args: Value,
  2159	              exec: ToolRunContext|
  2160	              -> BoxFuture<'static, Result<Value, HarnessError>> {
  2161	            let parameter_validation = parameter_validation.clone();
  2162	            let shell = shell.clone();
  2163	            let sandbox_policy = sandbox_policy.clone();
  2164	            let shell_env = shell_env.clone();
  2165	            let services = services.clone();
  2166	            let jobs = jobs.clone();
  2167	            Box::pin(async move {
  2168	                schema_violation_error(&parameter_validation, &args)?;
  2169	                execute_composed_shell(
  2170	                    kind,
  2171	                    shell,
  2172	                    sandbox_policy,
  2173	                    shell_env,
  2174	                    services,
  2175	                    jobs,
  2176	                    tool_config,
  2177	                    args,
  2178	                    exec,
  2179	                )
  2180	                .await
  2181	            })
  2182	        },
  2183	    );
  2184	    Ok(ToolDefinition {
  2185	        name: kind.tool_name().into(),
  2186	        description: shell_tool_description(kind),
  2187	        parameters,
  2188	        defer_loading: None,
  2189	        timeout_ms: None,
  2190	        output: ToolOutputDefinition {
  2191	            schema: shell_output_schema(),
  2192	            render: Arc::new(|_args, value| {
  2193	                Ok(vec![ContentBlock::text_block(render_shell_result(value))])
  2194	            }),
  2195	            presentation_meta: Some(Arc::new(|_args, value| {
  2196	                Ok(json!({ "cwd": value.get("cwd").cloned().unwrap_or(Value::Null) }))
  2197	            })),
  2198	        },
  2199	        execute,
  2200	        project_content: None,
  2201	        finalize_content: None,
  2202	        is_concurrency_safe: None,
  2203	        present_call: None,
  2204	        present_result: None,
  2205	    })
  2206	}
  2207	
  2208	struct ShellToolPlugin {
  2209	    kind: ShellToolKind,
  2210	    config: ShellToolConfig,
  2211	}
  2212	
  2213	#[async_trait]
  2214	impl Plugin for ShellToolPlugin {
  2215	    fn name(&self) -> &'static str {
  2216	        match self.kind {
  2217	            ShellToolKind::Bash => "tool-bash",
  2218	            ShellToolKind::Pwsh => "tool-pwsh",
  2219	        }
  2220	    }
  2221	
  2222	    async fn apply(&self, ctx: &Context) -> Result<()> {
  2223	        let tools = ctx
  2224	            .get::<ToolRegistry>("tools")
  2225	            .ok_or_else(|| anyhow!("{}: missing required service tools", self.name()))?;
  2226	        let shell = ctx
  2227	            .get::<ComposedShell>("shell")
  2228	            .ok_or_else(|| anyhow!("{}: missing required service shell", self.name()))?;
  2229	        let sandbox_policy = ctx
  2230	            .get::<SandboxPolicyService>("sandboxPolicy")
  2231	            .ok_or_else(|| anyhow!("{}: missing required service sandboxPolicy", self.name()))?;
  2232	        let shell_env = ctx
  2233	            .get::<ShellEnvironment>("shellEnv")
  2234	            .ok_or_else(|| anyhow!("{}: missing required service shellEnv", self.name()))?;
  2235	        let services = ctx.weak_services();
  2236	        let jobs = ctx.get::<JobsService>("jobs");
  2237	        let scope = ctx
  2238	            .get::<dsh_core_scope::units::u041a::ScopeKey>(TOOL_REGISTRATION_SCOPE_SERVICE)
  2239	            .as_deref()
  2240	            .copied();
  2241	        if let Some(system_prompt) = ctx.get::<SystemPrompt>("systemPrompt") {
  2242	            let (order, text) = match self.kind {
  2243	                ShellToolKind::Bash => (
  2244	                    TOOL_BASH_ORDER,
  2245	                    "Check the [exit code: N] marker on every bash result; investigate failures before moving on.",
  2246	                ),
  2247	                ShellToolKind::Pwsh => (
  2248	                    TOOL_PWSH_ORDER,
  2249	                    "Check the [exit code: N] marker on every pwsh result; investigate failures before moving on.",
  2250	                ),
  2251	            };
  2252	            let mut section =
  2253	                PromptSection::static_text(format!("tool:{}", self.kind.tool_name()), order, text);
  2254	            section.retirement = Some(format!(
  2255	                "The {} tool is no longer available. Its guidance no longer applies.",
  2256	                self.kind.tool_name()
  2257	            ));
  2258	            system_prompt
  2259	                .section(ctx, scope, section)
  2260	                .map_err(|error| anyhow!(error.to_string()))?;
  2261	        }
  2262	        let definition = shell_tool_definition(
  2263	            self.kind,
  2264	            shell,
  2265	            sandbox_policy,
  2266	            shell_env,
  2267	            services,
  2268	            jobs,
  2269	            self.config,
  2270	        )
  2271	        .map_err(|error| anyhow!(error.to_string()))?;
  2272	        let registration = tools
  2273	            .register_in_context(ctx, Arc::new(definition))
  2274	            .map_err(|error| anyhow!(error.to_string()))?;
  2275	        ctx.effect(move || async move {
  2276	            drop(registration);
  2277	        })?;
  2278	        Ok(())
  2279	    }
  2280	}
  2281	
  2282	struct ShellToolFactory {
  2283	    kind: ShellToolKind,
  2284	    required: [String; 5],
  2285	}
  2286	
  2287	impl NativeFactory for ShellToolFactory {
  2288	    fn required_services(&self) -> &[String] {
  2289	        &self.required
  2290	    }
  2291	
  2292	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
  2293	        Ok(Arc::new(ShellToolPlugin {
  2294	            kind: self.kind,
  2295	            config: parse_shell_tool_config(config)?,
  2296	        }))
  2297	    }
  2298	}
