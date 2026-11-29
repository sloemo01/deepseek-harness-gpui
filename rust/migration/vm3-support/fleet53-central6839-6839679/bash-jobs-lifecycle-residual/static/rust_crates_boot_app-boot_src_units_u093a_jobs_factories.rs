     1	use super::{NativeFactory, Registry};
     2	use dsh_cordis::{Context, Plugin, WeakServices};
     3	use dsh_core::ids::SessionId as CoreSessionId;
     4	use dsh_core_agent::live::{
     5	    Agent, AgentLifecycleEdge, InboxNotification, LiveAgentRegistry, UserMessage,
     6	};
     7	use dsh_core_session::units::u023a::SessionEventPublication;
     8	use dsh_core_system_prompt::units::u042a::{PromptSection, SystemPrompt};
     9	use dsh_core_tools::units::u022a::TOOL_REGISTRATION_SCOPE_SERVICE;
    10	use dsh_core_tools::units::u022b::{ContentBlock, HarnessError, ToolDefinition, tool_args_error};
    11	use dsh_jobs_jobs_local::units::u039c::{
    12	    self as jobs_local, Config as JobsConfig, JobEvent as LocalEvent, JobEventFilter, JobHooks,
    13	    JobId, JobOwner, JobSpec, LocalJobRegistry, ScopeGraph, ScopeKey, ScopeParentResolver,
    14	    SessionId,
    15	};
    16	use dsh_jobs_tool_jobs::units::u037b::{
    17	    self as tj, AgentToken, Config as ToolConfig, JobChannel, JobChunk, JobOutputCoords, JobRead,
    18	    JobSettleCause, JobStatus, JobView, JobsFacade, KillOutcome, KillResult as ToolKillResult,
    19	    ResolvedConfig, SettledEvent, ToolJobsController, ToolJobsEvent,
    20	};
    21	use dsh_prelude::{
    22	    anyhow::{Result, anyhow},
    23	    async_trait,
    24	    serde_json::{Value, json},
    25	    tokio,
    26	    uuid::Uuid,
    27	};
    28	use dsh_preset_agent_preset_registry::units::u103b::AgentPresetRegistry;
    29	use std::collections::HashMap;
    30	use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    31	use std::sync::{Arc, Mutex, Weak};
    32	
    33	type InboxClaimedCallback = Arc<dyn Fn(AgentToken, bool) + Send + Sync>;
    34	
    35	struct InboxClaimedObserver {
    36	    scope: Option<ScopeKey>,
    37	    callback: InboxClaimedCallback,
    38	}
    39	
    40	static NEXT_INBOX_CLAIMED_OBSERVER: AtomicU64 = AtomicU64::new(1);
    41	
    42	/// Exact registration returned for one wake-budget observer.
    43	pub struct InboxClaimedSubscription {
    44	    observers: Arc<Mutex<HashMap<u64, Arc<InboxClaimedObserver>>>>,
    45	    id: u64,
    46	    active: AtomicBool,
    47	}
    48	
    49	impl InboxClaimedSubscription {
    50	    pub fn dispose(&self) {
    51	        if self.active.swap(false, Ordering::SeqCst) {
    52	            self.observers
    53	                .lock()
    54	                .expect("inbox claimed observers poisoned")
    55	                .remove(&self.id);
    56	        }
    57	    }
    58	}
    59	
    60	/// `ctx.jobs`: the oracle-local registry plus the exact live-agent owner
    61	/// adapter. Jobs state itself is never copied into this adapter.
    62	pub struct JobsService {
    63	    registry: LocalJobRegistry,
    64	    agents: Option<Arc<LiveAgentRegistry>>,
    65	    services: Option<WeakServices>,
    66	    owners: Mutex<HashMap<String, JobOwner>>,
    67	    inbox_claimed_observers: Arc<Mutex<HashMap<u64, Arc<InboxClaimedObserver>>>>,
    68	}
    69	
    70	impl std::fmt::Debug for JobsService {
    71	    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    72	        f.debug_struct("JobsService").finish_non_exhaustive()
    73	    }
    74	}
    75	
    76	impl JobsService {
    77	    fn new(
    78	        config: JobsConfig,
    79	        agents: Option<Arc<LiveAgentRegistry>>,
    80	        services: Option<WeakServices>,
    81	    ) -> std::result::Result<Self, jobs_local::JobError> {
    82	        Ok(Self {
    83	            registry: LocalJobRegistry::with_owner_directory(
    84	                config,
    85	                Some(jobs_local::OwnerDirectory::new()),
    86	                ScopeGraph::new(),
    87	                Arc::new(|message| dsh_prelude::tracing::warn!("{message}")),
    88	            )?,
    89	            agents,
    90	            services,
    91	            owners: Mutex::new(HashMap::new()),
    92	            inbox_claimed_observers: Arc::new(Mutex::new(HashMap::new())),
    93	        })
    94	    }
    95	
    96	    /// Subscribe to exact-agent inbox claims under `scope` (`None` for an
    97	    /// unscoped/global listener). The adapter owns one agent-local fanout per
    98	    /// live agent; each plugin registration remains independently disposable
    99	    /// even though the agent observer itself is agent-lifetime.
   100	    pub fn observe_inbox_claimed(
   101	        &self,
   102	        scope: Option<ScopeKey>,
   103	        observer: impl Fn(AgentToken, bool) + Send + Sync + 'static,
   104	    ) -> InboxClaimedSubscription {
   105	        let id = NEXT_INBOX_CLAIMED_OBSERVER.fetch_add(1, Ordering::Relaxed);
   106	        self.inbox_claimed_observers
   107	            .lock()
   108	            .expect("inbox claimed observers poisoned")
   109	            .insert(
   110	                id,
   111	                Arc::new(InboxClaimedObserver {
   112	                    scope,
   113	                    callback: Arc::new(observer),
   114	                }),
   115	            );
   116	        InboxClaimedSubscription {
   117	            observers: self.inbox_claimed_observers.clone(),
   118	            id,
   119	            active: AtomicBool::new(true),
   120	        }
   121	    }
   122	
   123	    fn bind_agents(self: &Arc<Self>) {
   124	        let Some(agents) = &self.agents else { return };
   125	        let weak: Weak<Self> = Arc::downgrade(self);
   126	        agents.observe_lifecycle(move |agent, edge| {
   127	            let Some(service) = weak.upgrade() else {
   128	                return;
   129	            };
   130	            match edge {
   131	                AgentLifecycleEdge::Created => {
   132	                    service.register_agent(agent);
   133	                }
   134	                AgentLifecycleEdge::Disposed => {
   135	                    service
   136	                        .registry
   137	                        .scope_graph()
   138	                        .unbind_scope_parent(ScopeKey::from_raw(agent.scope_key().id()));
   139	                    let owner = service
   140	                        .owners
   141	                        .lock()
   142	                        .expect("jobs owners poisoned")
   143	                        .remove(agent.id().as_str());
   144	                    if let Some(owner) = owner {
   145	                        let registry = service.registry.clone();
   146	                        tokio::spawn(async move { registry.dispose_owner(&owner).await });
   147	                    }
   148	                }
   149	            }
   150	        });
   151	        for agent in agents.list() {
   152	            self.register_agent(&agent);
   153	        }
   154	    }
   155	
   156	    fn register_agent(&self, agent: &Arc<Agent>) -> Option<JobOwner> {
   157	        let key = agent.id().as_str().to_owned();
   158	        if let Some(owner) = self.owners.lock().expect("jobs owners poisoned").get(&key) {
   159	            return Some(owner.clone());
   160	        }
   161	        let raw_scope = agent.scope_key().id();
   162	        let owner_scope = ScopeKey::from_raw(raw_scope);
   163	        if let Some(services) = &self.services {
   164	            let services = services.clone();
   165	            let resolve_parent: ScopeParentResolver = Arc::new(move || {
   166	                services
   167	                    .get::<AgentPresetRegistry>("agentPresets")
   168	                    .and_then(|presets| presets.generation_key_for_scope(raw_scope))
   169	                    .map(ScopeKey::from_raw)
   170	            });
   171	            self.registry
   172	                .scope_graph()
   173	                .bind_dynamic_scope_parent(owner_scope, resolve_parent)
   174	                .expect("agent execution scopes are unique and bind exactly once");
   175	        }
   176	        let observers = self.inbox_claimed_observers.clone();
   177	        let graph = self.registry.scope_graph();
   178	        let agent_token = AgentToken(raw_scope);
   179	        agent.observe_inbox(move |notification| {
   180	            let InboxNotification::Claimed { message, .. } = notification else {
   181	                return;
   182	            };
   183	            let source_is_user = message.as_value()["source"]["kind"].as_str() == Some("user");
   184	            let observers: Vec<Arc<InboxClaimedObserver>> = observers
   185	                .lock()
   186	                .expect("inbox claimed observers poisoned")
   187	                .values()
   188	                .cloned()
   189	                .collect();
   190	            let chain = graph.scope_chain_of(Some(owner_scope));
   191	            for observer in observers {
   192	                if observer.scope.is_some_and(|scope| !chain.contains(&scope)) {
   193	                    continue;
   194	                }
   195	                (observer.callback)(agent_token, source_is_user);
   196	            }
   197	        });
   198	        let append_agent = agent.clone();
   199	        let owner = JobOwner::new(
   200	            SessionId::from(agent.session().id().as_str()),
   201	            Some(owner_scope),
   202	            Arc::new(move |kind, data| {
   203	                append_agent
   204	                    .append_event(&kind, data)
   205	                    .map(|_| ())
   206	                    .map_err(|error| error.to_string())
   207	            }),
   208	        );
   209	        if self.registry.register_owner(owner.clone()).is_ok() {
   210	            self.owners
   211	                .lock()
   212	                .expect("jobs owners poisoned")
   213	                .insert(key, owner.clone());
   214	            Some(owner)
   215	        } else {
   216	            self.owners
   217	                .lock()
   218	                .expect("jobs owners poisoned")
   219	                .get(&key)
   220	                .cloned()
   221	        }
   222	    }
   223	
   224	    pub fn registry(&self) -> &LocalJobRegistry {
   225	        &self.registry
   226	    }
   227	
   228	    pub fn start(&self, spec: JobSpec) -> std::result::Result<JobId, jobs_local::JobError> {
   229	        if let (Some(owner), Some(agents)) = (&spec.owner, &self.agents)
   230	            && let Some(agent) = agents.get(&CoreSessionId::from(owner.as_str()))
   231	        {
   232	            self.register_agent(&agent);
   233	        }
   234	        self.registry.start(spec)
   235	    }
   236	}
   237	
   238	fn caller(exec: &dsh_core_tools::units::u022b::ToolRunContext) -> Option<String> {
   239	    exec.agent
   240	        .as_ref()
   241	        .map(|agent| agent.session().id().as_str().to_owned())
   242	}
   243	
   244	fn sid(caller: Option<&str>) -> Option<SessionId> {
   245	    caller.map(SessionId::from)
   246	}
   247	
   248	fn jid(id: &str) -> JobId {
   249	    JobId::from(id)
   250	}
   251	
   252	fn local_error(error: jobs_local::JobError) -> HarnessError {
   253	    HarnessError {
   254	        message: error.message,
   255	        code: error.code.map(|code| code.as_str().to_owned()),
   256	        name: Some(error.name.to_owned()),
   257	        reason: None,
   258	    }
   259	}
   260	
   261	fn convert_status(status: jobs_local::JobStatus) -> JobStatus {
   262	    match status {
   263	        jobs_local::JobStatus::Running => JobStatus::Running,
   264	        jobs_local::JobStatus::Stopping => JobStatus::Stopping,
   265	        jobs_local::JobStatus::Completed => JobStatus::Completed,
   266	        jobs_local::JobStatus::Killed => JobStatus::Killed,
   267	        jobs_local::JobStatus::Failed => JobStatus::Failed,
   268	    }
   269	}
   270	
   271	fn convert_view(view: jobs_local::JobView) -> JobView {
   272	    JobView {
   273	        id: view.id.as_str().to_owned(),
   274	        kind: view.kind,
   275	        label: view.label,
   276	        owner: view.owner.map(|owner| owner.as_str().to_owned()),
   277	        output_limit_bytes: view.output_limit_bytes,
   278	        status: convert_status(view.status),
   279	        progress: view.progress,
   280	        detail: view.detail,
   281	        exit_code: view.exit_code.map(|code| code as i64),
   282	        started_at: view.started_at as f64,
   283	        finished_at: view.finished_at.map(|at| at as f64),
   284	        output: JobOutputCoords {
   285	            total: view.output.total,
   286	            earliest: view.output.earliest,
   287	            spill_paths: view.output.spill_paths,
   288	        },
   289	    }
   290	}
   291	
   292	fn convert_read(read: jobs_local::JobRead) -> JobRead {
   293	    JobRead {
   294	        chunks: read
   295	            .chunks
   296	            .into_iter()
   297	            .map(|chunk| JobChunk {
   298	                at: chunk.at,
   299	                text: chunk.text,
   300	                channel: match chunk.channel {
   301	                    None => None,
   302	                    Some(jobs_local::JobChannel::Stdout) => Some(JobChannel::Stdout),
   303	                    Some(jobs_local::JobChannel::Stderr) => Some(JobChannel::Stderr),
   304	                    Some(jobs_local::JobChannel::Log) => Some(JobChannel::Log),
   305	                },
   306	                gap_before: chunk.gap_before,
   307	            })
   308	            .collect(),
   309	        lossy: read.lossy,
   310	        result: read.result,
   311	        job: convert_view(read.job),
   312	    }
   313	}
   314	
   315	fn convert_event(event: LocalEvent) -> ToolJobsEvent {
   316	    match event {
   317	        LocalEvent::Removed { job } => ToolJobsEvent::Removed {
   318	            job: convert_view(job),
   319	        },
   320	        LocalEvent::Settled {
   321	            job,
   322	            cause,
   323	            awaited,
   324	        } => ToolJobsEvent::Settled(SettledEvent {
   325	            job: convert_view(job),
   326	            cause: match cause {
   327	                jobs_local::JobSettleCause::Producer => JobSettleCause::Producer,
   328	                jobs_local::JobSettleCause::Kill => JobSettleCause::Kill,
   329	                jobs_local::JobSettleCause::Teardown => JobSettleCause::Teardown,
   330	            },
   331	            awaited,
   332	        }),
   333	        _ => ToolJobsEvent::Other,
   334	    }
   335	}
   336	
   337	struct ComposedJobsFacade(Arc<JobsService>);
   338	
   339	impl ComposedJobsFacade {
   340	    fn list_sync(&self, caller: Option<&str>) -> Vec<JobView> {
   341	        self.0
   342	            .registry
   343	            .list(sid(caller).as_ref())
   344	            .into_iter()
   345	            .map(convert_view)
   346	            .collect()
   347	    }
   348	}
   349	
   350	#[async_trait]
   351	impl JobsFacade for ComposedJobsFacade {
   352	    async fn read(&self, id: &str, caller: Option<&str>) -> std::result::Result<JobRead, String> {
   353	        self.0
   354	            .registry
   355	            .read(&jid(id), sid(caller).as_ref())
   356	            .map(convert_read)
   357	            .map_err(|error| error.message)
   358	    }
   359	
   360	    async fn get(&self, id: &str, caller: Option<&str>) -> std::result::Result<JobView, String> {
   361	        self.0
   362	            .registry
   363	            .get(&jid(id), sid(caller).as_ref())
   364	            .map(convert_view)
   365	            .map_err(|error| error.message)
   366	    }
   367	
   368	    async fn list(&self, caller: Option<&str>) -> Vec<JobView> {
   369	        self.0
   370	            .registry
   371	            .list(sid(caller).as_ref())
   372	            .into_iter()
   373	            .map(convert_view)
   374	            .collect()
   375	    }
   376	
   377	    async fn kill(&self, id: &str, caller: Option<&str>, reason: Option<&str>) -> ToolKillResult {
   378	        match self
   379	            .0
   380	            .registry
   381	            .kill(&jid(id), sid(caller).as_ref(), reason.map(str::to_owned))
   382	        {
   383	            Ok(jobs_local::KillResult::Requested) => ToolKillResult::Requested,
   384	            _ => ToolKillResult::AlreadyFinished,
   385	        }
   386	    }
   387	
   388	    async fn wait(
   389	        &self,
   390	        id: &str,
   391	        timeout_ms: f64,
   392	        caller: Option<&str>,
   393	    ) -> std::result::Result<JobView, String> {
   394	        self.0
   395	            .registry
   396	            .wait(&jid(id), timeout_ms, sid(caller).as_ref())
   397	            .await
   398	            .map(convert_view)
   399	            .map_err(|error| error.message)
   400	    }
   401	}
   402	
   403	struct JobsLocalFactory;
   404	
   405	impl NativeFactory for JobsLocalFactory {
   406	    fn required_services(&self) -> &[String] {
   407	        &[]
   408	    }
   409	
   410	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
   411	        let config: JobsConfig = dsh_prelude::serde_json::from_value(config)
   412	            .map_err(|error| anyhow!("invalid jobs-local config: {error}"))?;
   413	        // Construction of the registry performs the oracle resolve-time validation.
   414	        Ok(Arc::new(JobsLocalPlugin(config)))
   415	    }
   416	}
   417	
   418	struct JobsLocalPlugin(JobsConfig);
   419	
   420	#[async_trait]
   421	impl Plugin for JobsLocalPlugin {
   422	    fn name(&self) -> &'static str {
   423	        "@deepseek-ai/dsh-jobs-local"
   424	    }
   425	
   426	    async fn apply(&self, ctx: &Context) -> Result<()> {
   427	        let agents = ctx.get::<LiveAgentRegistry>("agents");
   428	        let service = Arc::new(
   429	            JobsService::new(self.0, agents, Some(ctx.weak_services()))
   430	                .map_err(|error| anyhow!(error.message))?,
   431	        );
   432	        service.bind_agents();
   433	        ctx.provide("jobs", service.clone())?;
   434	        ctx.effect(move || async move {
   435	            service.registry.dispose_all().await;
   436	        })?;
   437	        Ok(())
   438	    }
   439	}
   440	
   441	struct ToolJobsFactory;
   442	
   443	impl NativeFactory for ToolJobsFactory {
   444	    fn required_services(&self) -> &[String] {
   445	        static REQUIRED: std::sync::LazyLock<Vec<String>> =
   446	            std::sync::LazyLock::new(|| vec!["tools".into(), "jobs".into(), "systemPrompt".into()]);
   447	        &REQUIRED
   448	    }
   449	
   450	    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
   451	        let raw: ToolConfig = dsh_prelude::serde_json::from_value(config)
   452	            .map_err(|error| anyhow!("invalid tool-jobs config: {error}"))?;
   453	        let config = raw.resolve();
   454	        tj::validate_config(&config).map_err(|error| anyhow!(error))?;
   455	        Ok(Arc::new(ToolJobsPlugin(config)))
   456	    }
   457	}
   458	
   459	struct ToolJobsPlugin(ResolvedConfig);
   460	
   461	#[async_trait]
   462	impl Plugin for ToolJobsPlugin {
   463	    fn name(&self) -> &'static str {
   464	        "@deepseek-ai/dsh-tool-jobs"
   465	    }
   466	
   467	    async fn apply(&self, ctx: &Context) -> Result<()> {
   468	        let tools = ctx
   469	            .get::<dsh_core_tools::units::u022a::ToolRegistry>("tools")
   470	            .ok_or_else(|| anyhow!("tools service is unavailable"))?;
   471	        let jobs = ctx
   472	            .get::<JobsService>("jobs")
   473	            .ok_or_else(|| anyhow!("jobs service is unavailable"))?;
   474	        let prompts = ctx
   475	            .get::<SystemPrompt>("systemPrompt")
   476	            .ok_or_else(|| anyhow!("systemPrompt service is unavailable"))?;
   477	
   478	        let tool_scope = ctx
   479	            .get::<dsh_core_scope::units::u041a::ScopeKey>(TOOL_REGISTRATION_SCOPE_SERVICE)
   480	            .as_deref()
   481	            .copied();
   482	        let routing_scope = tool_scope.map(|scope| ScopeKey::from_raw(scope.id()));
   483	        let controller_registration = jobs
   484	            .registry
   485	            .attach_controller(routing_scope, tj::CONTROLLER_NAME);
   486	        ctx.effect(move || async move {
   487	            controller_registration.dispose();
   488	        })?;
   489	
   490	        let mut section = PromptSection::static_text(
   491	            tj::SYSTEM_PROMPT_SECTION,
   492	            prompts
   493	                .get_section_order(tj::SYSTEM_PROMPT_ORDER_KEY)
   494	                .ok_or_else(|| anyhow!("TOOL_JOBS section order is unavailable"))?,
   495	            tj::SYSTEM_PROMPT_TEXT,
   496	        );
   497	        section.retirement = Some(tj::SYSTEM_PROMPT_RETIREMENT.into());
   498	        prompts
   499	            .section(ctx, tool_scope, section)
   500	            .map_err(|error| anyhow!(error.to_string()))?;
   501	
   502	        let shared: tj::SharedController = Arc::new(Mutex::new(ToolJobsController::new(self.0)));
   503	        let inbox_claimed = jobs.observe_inbox_claimed(routing_scope, {
   504	            let shared = shared.clone();
   505	            move |agent, source_is_user| {
   506	                shared
   507	                    .lock()
   508	                    .expect("jobs controller poisoned")
   509	                    .on_inbox_claimed(agent, source_is_user);
   510	            }
   511	        });
   512	        ctx.effect(move || async move {
   513	            inbox_claimed.dispose();
   514	        })?;
   515	        if let Some(plane) = ctx.get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY)
   516	        {
   517	            plane
   518	                .event::<SessionEventPublication>("session/event")
   519	                .on(ctx, false, {
   520	                    let shared = shared.clone();
   521	                    move |publication: &SessionEventPublication| {
   522	                        if publication.event.kind != "user/message"
   523	                            || publication.event.data["source"]["kind"].as_str()
   524	                                != Some("tool-jobs")
   525	                        {
   526	                            return Ok(());
   527	                        }
   528	                        if let Some(message_id) = publication.event.data["id"].as_str() {
   529	                            shared
   530	                                .lock()
   531	                                .expect("jobs controller poisoned")
   532	                                .on_user_message_logged(
   533	                                    publication.session.id().as_str(),
   534	                                    message_id,
   535	                                );
   536	                        }
   537	                        Ok(())
   538	                    }
   539	                })?;
   540	        }
   541	        let subscription = jobs.registry.subscribe(
   542	            routing_scope,
   543	            JobEventFilter::OwnersScope,
   544	            Arc::new({
   545	                let jobs = jobs.clone();
   546	                let shared = shared.clone();
   547	                move |event| {
   548	                    let jobs = jobs.clone();
   549	                    let shared = shared.clone();
   550	                    tokio::spawn(async move {
   551	                        let settled = {
   552	                            shared
   553	                                .lock()
   554	                                .expect("jobs controller poisoned")
   555	                                .handle_event(&convert_event(event))
   556	                        };
   557	                        if let Some(settled) = settled {
   558	                            deliver_settlement(jobs, shared, settled).await;
   559	                        }
   560	                    });
   561	                }
   562	            }),
   563	        );
   564	        ctx.effect(move || async move {
   565	            subscription.dispose();
   566	        })?;
   567	
   568	        let facade = ComposedJobsFacade(jobs.clone());
   569	        let registrations = [
   570	            tools
   571	                .register_in_context(ctx, Arc::new(job_output_tool(
   572	                    facade.clone(),
   573	                    shared.clone(),
   574	                    self.0,
   575	                )?))
   576	                .map_err(|error| anyhow!(error.message))?,
   577	            tools
   578	                .register_in_context(ctx, Arc::new(job_list_tool(facade.clone())?))
   579	                .map_err(|error| anyhow!(error.message))?,
   580	            tools
   581	                .register_in_context(ctx, Arc::new(job_kill_tool(facade, shared)?))
   582	                .map_err(|error| anyhow!(error.message))?,
   583	        ];
   584	        ctx.effect(move || async move {
   585	            drop(registrations);
   586	        })?;
   587	        Ok(())
   588	    }
   589	}
   590	
   591	fn blocks(rendered: Vec<Value>) -> std::result::Result<Vec<ContentBlock>, HarnessError> {
   592	    Ok(rendered
   593	        .into_iter()
   594	        .filter_map(|value| value["text"].as_str().map(str::to_owned))
   595	        .map(ContentBlock::text_block)
   596	        .collect())
   597	}
   598	
   599	fn finalize_with_output_limit(
   600	    tool_name: &'static str,
   601	    jobs: ComposedJobsFacade,
   602	) -> Arc<dsh_core_tools::units::u022b::FinalizeContentFn> {
   603	    Arc::new(move |exec, result| {
   604	        let job_id = exec.arguments["job_id"].as_str();
   605	        let caller = caller(exec);
   606	        let cap = tj::visible_output_limit(tool_name, job_id, || jobs.list_sync(caller.as_deref()));
   607	        let content = result
   608	            .content
   609	            .iter()
   610	            .map(dsh_prelude::serde_json::to_value)
   611	            .collect::<std::result::Result<Vec<_>, _>>()
   612	            .map_err(|error| HarnessError::type_error(error.to_string()))?;
   613	        let value = if tool_name == tj::JOB_OUTPUT && !result.is_error {
   614	            result.value.as_ref().and_then(|value| {
   615	                let text = value["text"].as_str()?;
   616	                let job = dsh_prelude::serde_json::from_value(value["job"].clone()).ok()?;
   617	                Some((text.to_owned(), job))
   618	            })
   619	        } else {
   620	            None
   621	        };
   622	        let finalized = tj::finalize_job_content(
   623	            tool_name,
   624	            result.is_error,
   625	            value.as_ref().map(|(text, job)| (text.as_str(), job)),
   626	            &content,
   627	            cap,
   628	        );
   629	        finalized.map(blocks).transpose()
   630	    })
   631	}
   632	
   633	fn output_tool_error(error: tj::ToolArgsError) -> HarnessError {
   634	    tool_args_error(&error.0)
   635	}
   636	
   637	fn job_output_tool(
   638	    jobs: ComposedJobsFacade,
   639	    controller: tj::SharedController,
   640	    config: ResolvedConfig,
   641	) -> std::result::Result<ToolDefinition, HarnessError> {
   642	    let finalize = finalize_with_output_limit(tj::JOB_OUTPUT, jobs.clone());
   643	    dsh_core_tools::units::u022b::define_tool(dsh_core_tools::units::u022b::DefineToolOptions {
   644	        name: tj::JOB_OUTPUT.into(),
   645	        description: tj::JOB_OUTPUT_DESCRIPTION.into(),
   646	        parameters: tj::job_output_parameters(),
   647	        output_schema: tj::job_output_output_schema(),
   648	        render: Arc::new(|_args, value| {
   649	            let text = value["text"].as_str().unwrap_or_default();
   650	            let job: tj::PublicJobSnapshot =
   651	                dsh_prelude::serde_json::from_value(value["job"].clone())
   652	                    .map_err(|error| HarnessError::type_error(error.to_string()))?;
   653	            blocks(tj::render_job_output_output(text, &job))
   654	        }),
   655	        presentation_meta: None,
   656	        defer_loading: None,
   657	        timeout_ms: None,
   658	        is_concurrency_safe: Some(Arc::new(|_| true)),
   659	        execute: Arc::new(move |args, exec| {
   660	            let jobs = jobs.clone();
   661	            let controller = controller.clone();
   662	            Box::pin(async move {
   663	                let parsed = tj::parse_job_output_args(&args).map_err(output_tool_error)?;
   664	                let caller = caller(&exec);
   665	                let mut release = tj::WaitRelease::Uninterrupted;
   666	                if parsed.wait {
   667	                    let timeout = tj::clamp_timeout(&config, parsed.timeout_ms);
   668	                    let signal = exec.signal();
   669	                    let agent = exec.agent.clone();
   670	                    let wait = tj::run_job_output_wait(
   671	                        &jobs,
   672	                        &controller,
   673	                        &parsed.job_id,
   674	                        timeout,
   675	                        caller.as_deref(),
   676	                        move || {
   677	                            agent.as_ref().is_some_and(|agent| {
   678	                                agent.inbox_state().next_step.iter().any(|message| {
   679	                                    message.as_value()["source"]["kind"].as_str() == Some("user")
   680	                                })
   681	                            })
   682	                        },
   683	                    );
   684	                    tokio::pin!(wait);
   685	                    release = tokio::select! {
   686	                        result = &mut wait => result.map_err(|message| HarnessError::type_error(message))?,
   687	                        () = signal.wait() => return Err(HarnessError::named("AbortError", "aborted", "ABORTED")),
   688	                    };
   689	                }
   690	                let read = jobs
   691	                    .read(&parsed.job_id, caller.as_deref())
   692	                    .await
   693	                    .map_err(HarnessError::type_error)?;
   694	                let (value, withdrawal, suppressed) = {
   695	                    let mut guard = controller.lock().expect("jobs controller poisoned");
   696	                    tj::finish_job_output(&mut guard, &read, release)
   697	                };
   698	                if let Some((owner, message_id)) = withdrawal
   699	                    && let Some(agent) = &exec.agent
   700	                    && agent.session().id().as_str() == owner
   701	                {
   702	                    let _ = agent.remove_inbox_message(&message_id);
   703	                }
   704	                if let Some(settled) = suppressed {
   705	                    tokio::spawn(deliver_settlement(
   706	                        jobs.0.clone(),
   707	                        controller.clone(),
   708	                        settled,
   709	                    ));
   710	                }
   711	                dsh_prelude::serde_json::to_value(json!({"text": value.text, "job": value.job}))
   712	                    .map_err(|error| HarnessError::type_error(error.to_string()))
   713	            })
   714	        }),
   715	        project_content: None,
   716	        finalize_content: Some(finalize),
   717	        present_call: None,
   718	        present_result: None,
   719	    })
   720	}
   721	
   722	impl Clone for ComposedJobsFacade {
   723	    fn clone(&self) -> Self {
   724	        Self(self.0.clone())
   725	    }
   726	}
   727	
   728	fn job_list_tool(jobs: ComposedJobsFacade) -> std::result::Result<ToolDefinition, HarnessError> {
   729	    dsh_core_tools::units::u022b::define_tool(dsh_core_tools::units::u022b::DefineToolOptions {
   730	        name: tj::JOB_LIST.into(),
   731	        description: tj::JOB_LIST_DESCRIPTION.into(),
   732	        parameters: tj::job_list_parameters(),
   733	        output_schema: tj::job_list_output_schema(),
   734	        render: Arc::new(|_args, value| {
   735	            let jobs: Vec<tj::PublicJobSnapshot> =
   736	                dsh_prelude::serde_json::from_value(value.clone())
   737	                    .map_err(|error| HarnessError::type_error(error.to_string()))?;
   738	            blocks(tj::render_job_list_output(&jobs))
   739	        }),
   740	        presentation_meta: None,
   741	        defer_loading: None,
   742	        timeout_ms: None,
   743	        is_concurrency_safe: Some(Arc::new(|_| true)),
   744	        execute: Arc::new(move |_args, exec| {
   745	            let jobs = jobs.clone();
   746	            Box::pin(async move {
   747	                let rows = tj::execute_job_list(&jobs, caller(&exec).as_deref()).await;
   748	                dsh_prelude::serde_json::to_value(rows)
   749	                    .map_err(|error| HarnessError::type_error(error.to_string()))
   750	            })
   751	        }),
   752	        project_content: None,
   753	        finalize_content: None,
   754	        present_call: None,
   755	        present_result: None,
   756	    })
   757	}
   758	
   759	fn job_kill_tool(
   760	    jobs: ComposedJobsFacade,
   761	    controller: tj::SharedController,
   762	) -> std::result::Result<ToolDefinition, HarnessError> {
   763	    let finalize = finalize_with_output_limit(tj::JOB_KILL, jobs.clone());
   764	    dsh_core_tools::units::u022b::define_tool(dsh_core_tools::units::u022b::DefineToolOptions {
   765	        name: tj::JOB_KILL.into(),
   766	        description: tj::JOB_KILL_DESCRIPTION.into(),
   767	        parameters: tj::job_kill_parameters(),
   768	        output_schema: tj::job_kill_output_schema(),
   769	        render: Arc::new(|_args, value| {
   770	            let outcome = if value["outcome"].as_str() == Some("already-finished") {
   771	                KillOutcome::AlreadyFinished
   772	            } else {
   773	                KillOutcome::CancellationRequested
   774	            };
   775	            let job: tj::PublicJobSnapshot =
   776	                dsh_prelude::serde_json::from_value(value["job"].clone())
   777	                    .map_err(|error| HarnessError::type_error(error.to_string()))?;
   778	            blocks(tj::render_job_kill_output(outcome, &job))
   779	        }),
   780	        presentation_meta: None,
   781	        defer_loading: None,
   782	        timeout_ms: None,
   783	        is_concurrency_safe: Some(Arc::new(|_| false)),
   784	        execute: Arc::new(move |args, exec| {
   785	            let jobs = jobs.clone();
   786	            let controller = controller.clone();
   787	            Box::pin(async move {
   788	                let (id, reason) = tj::parse_job_kill_args(&args).map_err(output_tool_error)?;
   789	                let caller = caller(&exec);
   790	                let requested = jobs.kill(&id, caller.as_deref(), reason.as_deref()).await;
   791	                if requested == ToolKillResult::Requested {
   792	                    controller
   793	                        .lock()
   794	                        .expect("jobs controller poisoned")
   795	                        .record_model_kill(&id);
   796	                }
   797	                let job = jobs
   798	                    .get(&id, caller.as_deref())
   799	                    .await
   800	                    .map_err(HarnessError::type_error)?;
   801	                let value = tj::JobKillValue {
   802	                    outcome: match requested {
   803	                        ToolKillResult::AlreadyFinished => KillOutcome::AlreadyFinished,
   804	                        ToolKillResult::Requested => KillOutcome::CancellationRequested,
   805	                    },
   806	                    job: tj::public_job(&job),
   807	                };
   808	                dsh_prelude::serde_json::to_value(
   809	                    json!({"outcome": value.outcome.as_str(), "job": value.job}),
   810	                )
   811	                .map_err(|error| HarnessError::type_error(error.to_string()))
   812	            })
   813	        }),
   814	        project_content: None,
   815	        finalize_content: Some(finalize),
   816	        present_call: None,
   817	        present_result: None,
   818	    })
   819	}
   820	
   821	async fn deliver_settlement(
   822	    jobs: Arc<JobsService>,
   823	    controller: tj::SharedController,
   824	    event: SettledEvent,
   825	) {
   826	    if event.cause == JobSettleCause::Teardown {
   827	        return;
   828	    }
   829	    let Some(owner) = event.job.owner.clone() else {
   830	        return;
   831	    };
   832	    let Some(agents) = &jobs.agents else { return };
   833	    let Some(agent) = agents.get(&CoreSessionId::from(owner.as_str())) else {
   834	        return;
   835	    };
   836	    let held = if controller
   837	        .lock()
   838	        .expect("jobs controller poisoned")
   839	        .should_hold_read(&event)
   840	    {
   841	        let facade = ComposedJobsFacade(jobs.clone());
   842	        facade
   843	            .read(&event.job.id, Some(owner.as_str()))
   844	            .await
   845	            .ok()
   846	            .map(|read| tj::read_body(&read).0)
   847	    } else {
   848	        None
   849	    };
   850	    let idle = agent.inbox_state().next_turn.is_empty() && agent.inbox_state().next_step.is_empty();
   851	    let message_id = Uuid::new_v4().to_string();
   852	    let plan = controller
   853	        .lock()
   854	        .expect("jobs controller poisoned")
   855	        .plan_delivery(
   856	            &event,
   857	            AgentToken(agent.scope_key().id()),
   858	            Some(idle),
   859	            held,
   860	            &message_id,
   861	        );
   862	    let tj::SettlementPlan::Deliver(delivery) = plan else {
   863	        return;
   864	    };
   865	    let Ok(message) = UserMessage::from_value(json!({
   866	        "id": message_id,
   867	        "role": "user",
   868	        "content": [{"type":"text","text":delivery.text}],
   869	        "source": {"kind":"tool-jobs","form":"notice","summary":delivery.summary},
   870	    })) else {
   871	        return;
   872	    };
   873	    let _ = match delivery.kind {
   874	        tj::DeliveryKind::Followup => agent.followup(message),
   875	        tj::DeliveryKind::Inject => agent.inject(message),
   876	    };
   877	}
   878	
   879	pub fn register_jobs_factories(registry: &mut Registry) {
   880	    registry.register_default("@deepseek-ai/dsh-jobs-local", Arc::new(JobsLocalFactory));
   881	    registry.register_default("@deepseek-ai/dsh-tool-jobs", Arc::new(ToolJobsFactory));
   882	}
   883	
   884	#[cfg(test)]
   885	mod tests {
   886	    use super::*;
   887	    use std::time::Duration;
   888	
   889	    #[tokio::test]
   890	    async fn inbox_claim_observer_is_scoped_exactly_and_disposable() {
   891	        use dsh_core::session_header::SessionHeader;
   892	        use dsh_core_agent::live::InboxTarget;
   893	        use dsh_core_agent::units::u031b::AgentOptions;
   894	
   895	        let agents = Arc::new(LiveAgentRegistry::new());
   896	        let service =
   897	            Arc::new(JobsService::new(Default::default(), Some(agents.clone()), None).unwrap());
   898	        service.bind_agents();
   899	        let execution_scope = dsh_core_scope::units::u041a::ScopeKey::new();
   900	        let session = dsh_core_session::units::u023a::LiveSession::new(
   901	            SessionHeader::new(CoreSessionId::from("agent-a"), 1),
   902	            vec![],
   903	        )
   904	        .unwrap();
   905	        let agent = agents
   906	            .activate_with_scope(session, AgentOptions::default(), execution_scope)
   907	            .unwrap();
   908	        let exact = ScopeKey::from_raw(execution_scope.id());
   909	        let foreign = ScopeKey::new();
   910	        let exact_hits = Arc::new(Mutex::new(Vec::new()));
   911	        let foreign_hits = Arc::new(Mutex::new(0usize));
   912	        let exact_writer = exact_hits.clone();
   913	        let subscription = service.observe_inbox_claimed(Some(exact), move |token, is_user| {
   914	            exact_writer.lock().unwrap().push((token, is_user));
   915	        });
   916	        let foreign_writer = foreign_hits.clone();
   917	        let _foreign_subscription = service.observe_inbox_claimed(Some(foreign), move |_, _| {
   918	            *foreign_writer.lock().unwrap() += 1;
   919	        });
   920	
   921	        agent
   922	            .inbox_append(
   923	                InboxTarget::NextStep,
   924	                UserMessage::new_text("hello", "user"),
   925	            )
   926	            .unwrap();
   927	        agent.claim_inbox(InboxTarget::NextTurn, 1).unwrap();
   928	        assert_eq!(
   929	            exact_hits.lock().unwrap().as_slice(),
   930	            &[(AgentToken(execution_scope.id()), true)]
   931	        );
   932	        assert_eq!(*foreign_hits.lock().unwrap(), 0);
   933	
   934	        subscription.dispose();
   935	        agent
   936	            .inbox_append(
   937	                InboxTarget::NextStep,
   938	                UserMessage::new_text("again", "user"),
   939	            )
   940	            .unwrap();
   941	        agent.claim_inbox(InboxTarget::NextTurn, 2).unwrap();
   942	        assert_eq!(exact_hits.lock().unwrap().len(), 1);
   943	    }
   944	
   945	    #[tokio::test]
   946	    async fn composed_registry_starts_collects_waits_and_removes_a_job() {
   947	        let service = Arc::new(JobsService::new(Default::default(), None, None).unwrap());
   948	        let registration = service.registry.attach_controller(None, "tool-jobs");
   949	        let id = service
   950	            .start(JobSpec::new("test", "observable job", move |handle| {
   951	                tokio::spawn(async move {
   952	                    tokio::time::sleep(Duration::from_millis(10)).await;
   953	                    handle.append("finished-output", Default::default());
   954	                });
   955	                Ok(JobHooks::new(|_reason| Ok(()), async {
   956	                    tokio::time::sleep(Duration::from_millis(30)).await;
   957	                    Ok(jobs_local::JobOutcome {
   958	                        status: jobs_local::JobOutcomeStatus::Completed,
   959	                        detail: None,
   960	                        exit_code: Some(0.0),
   961	                        result: None,
   962	                    })
   963	                }))
   964	            }))
   965	            .expect("job starts");
   966	        let settled = service
   967	            .registry
   968	            .wait(&id, 1000.0, None)
   969	            .await
   970	            .expect("job settles");
   971	        assert_eq!(settled.status, jobs_local::JobStatus::Completed);
   972	        let read = service.registry.read(&id, None).expect("read commits");
   973	        assert_eq!(
   974	            read.chunks
   975	                .iter()
   976	                .map(|chunk| chunk.text.as_str())
   977	                .collect::<String>(),
   978	            "finished-output"
   979	        );
   980	        service.registry.remove(&id, None).expect("remove");
   981	        registration.dispose();
   982	    }
   983	}
