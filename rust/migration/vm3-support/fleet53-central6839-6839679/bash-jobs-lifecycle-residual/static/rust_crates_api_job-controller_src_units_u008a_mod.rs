     1	//! Migration unit `u008a` for `packages/api/job-controller`.
     2	//!
     3	//! Implements the job wire vocabulary, roster/observation stream algorithms,
     4	//! output frame byte budgeting, cancellation waiters, and the React-free client
     5	//! roster/output projection behind a narrow job-registry facade.
     6	
     7	use std::collections::HashMap;
     8	use std::sync::{Arc, Mutex};
     9	
    10	use dsh_prelude::serde::{Deserialize, Serialize};
    11	use futures::Stream;
    12	use tokio::sync::broadcast;
    13	use tokio_util::sync::CancellationToken;
    14	
    15	pub type JobId = String;
    16	pub type SessionId = String;
    17	
    18	#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    19	#[serde(rename_all = "lowercase")]
    20	pub enum JobStatus {
    21	    Running,
    22	    Stopping,
    23	    Completed,
    24	    Killed,
    25	    Failed,
    26	}
    27	impl JobStatus {
    28	    pub fn terminal(self) -> bool {
    29	        !matches!(self, Self::Running | Self::Stopping)
    30	    }
    31	}
    32	
    33	#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    34	#[serde(rename_all = "lowercase")]
    35	pub enum JobChannel {
    36	    Stdout,
    37	    Stderr,
    38	    Log,
    39	}
    40	
    41	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    42	#[serde(rename_all = "camelCase")]
    43	pub struct JobChunk {
    44	    pub at: u64,
    45	    pub text: String,
    46	    #[serde(default, skip_serializing_if = "Option::is_none")]
    47	    pub channel: Option<JobChannel>,
    48	    #[serde(default, skip_serializing_if = "Option::is_none")]
    49	    pub gap_before: Option<bool>,
    50	}
    51	
    52	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    53	#[serde(rename_all = "camelCase")]
    54	pub struct JobOutputCoordinates {
    55	    pub total: u64,
    56	    pub earliest: u64,
    57	    #[serde(default, skip_serializing_if = "Option::is_none")]
    58	    pub spill_paths: Option<Vec<String>>,
    59	}
    60	
    61	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    62	#[serde(rename_all = "camelCase")]
    63	pub struct JobView {
    64	    pub id: JobId,
    65	    pub kind: String,
    66	    pub label: String,
    67	    #[serde(default, skip_serializing_if = "Option::is_none")]
    68	    pub owner: Option<SessionId>,
    69	    #[serde(default, skip_serializing_if = "Option::is_none")]
    70	    pub output_limit_bytes: Option<u64>,
    71	    pub status: JobStatus,
    72	    #[serde(default, skip_serializing_if = "Option::is_none")]
    73	    pub progress: Option<String>,
    74	    #[serde(default, skip_serializing_if = "Option::is_none")]
    75	    pub detail: Option<String>,
    76	    #[serde(default, skip_serializing_if = "Option::is_none")]
    77	    pub exit_code: Option<i32>,
    78	    pub started_at: u64,
    79	    #[serde(default, skip_serializing_if = "Option::is_none")]
    80	    pub finished_at: Option<u64>,
    81	    pub output: JobOutputCoordinates,
    82	}
    83	
    84	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    85	#[serde(rename_all = "camelCase")]
    86	pub struct JobListRequest {
    87	    pub session_id: SessionId,
    88	}
    89	
    90	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    91	#[serde(tag = "type", rename_all = "lowercase")]
    92	pub enum JobListFrame {
    93	    Rows { jobs: Vec<JobView> },
    94	}
    95	
    96	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    97	#[serde(rename_all = "camelCase")]
    98	pub struct JobKillRequest {
    99	    pub session_id: SessionId,
   100	    pub job_id: JobId,
   101	}
   102	
   103	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   104	#[serde(tag = "outcome", rename_all = "kebab-case")]
   105	pub enum JobKillValue {
   106	    Requested,
   107	    AlreadyFinished,
   108	}
   109	
   110	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   111	#[serde(rename_all = "camelCase")]
   112	pub struct JobFollowRequest {
   113	    #[serde(default, skip_serializing_if = "Option::is_none")]
   114	    pub session_id: Option<SessionId>,
   115	    pub job_id: JobId,
   116	    #[serde(default, skip_serializing_if = "Option::is_none")]
   117	    pub from: Option<u64>,
   118	}
   119	
   120	#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   121	#[serde(tag = "type", rename_all = "lowercase")]
   122	pub enum JobFollowFrame {
   123	    Opened {
   124	        job: Box<JobView>,
   125	        from: u64,
   126	    },
   127	    Output {
   128	        chunks: Vec<JobChunk>,
   129	        next: u64,
   130	        #[serde(default, skip_serializing_if = "Option::is_none")]
   131	        lossy: Option<bool>,
   132	    },
   133	    Status {
   134	        job: Box<JobView>,
   135	    },
   136	}
   137	
   138	/// Non-consuming ring read used by observation.
   139	#[derive(Debug, Clone, PartialEq, Eq)]
   140	pub struct JobRingRead {
   141	    pub chunks: Vec<JobChunk>,
   142	    pub next: u64,
   143	    pub lossy: bool,
   144	}
   145	
   146	/// Registry event projection needed by the controller.
   147	#[derive(Debug, Clone, PartialEq, Eq)]
   148	pub enum JobRegistryEvent {
   149	    Output { id: JobId },
   150	    Changed { job: JobView },
   151	    Removed { job: JobView },
   152	}
   153	
   154	/// Narrow facade over the jobs-unit registry. Reads are projections and never
   155	/// consume model-facing cursors or notices.
   156	pub trait JobRegistryFacade: Send + Sync {
   157	    fn list(&self, session_id: &str) -> Vec<JobView>;
   158	    fn get(&self, id: &str, session_id: Option<&str>) -> Result<JobView, String>;
   159	    fn read_at(
   160	        &self,
   161	        id: &str,
   162	        offset: u64,
   163	        session_id: Option<&str>,
   164	    ) -> Result<JobRingRead, String>;
   165	    fn subscribe(&self) -> broadcast::Receiver<JobRegistryEvent>;
   166	    fn kill(&self, session_id: &str, id: &str) -> Result<JobKillValue, String>;
   167	}
   168	
   169	#[derive(Debug, Clone, Copy)]
   170	pub struct RowsOptions {
   171	    pub flush_ms: u64,
   172	}
   173	#[derive(Debug, Clone, Copy)]
   174	pub struct ObserveJobOptions {
   175	    pub flush_ms: u64,
   176	    pub max_frame_bytes: usize,
   177	}
   178	
   179	async fn sleep(ms: u64, signal: &CancellationToken) -> bool {
   180	    tokio::select! {
   181	        _ = tokio::time::sleep(std::time::Duration::from_millis(ms)) => true,
   182	        _ = signal.cancelled() => false,
   183	    }
   184	}
   185	
   186	/// Stream the jobs one session can see, whole-set replacement after lifecycle
   187	/// commits. Output events intentionally never refresh the roster.
   188	pub fn stream_job_rows(
   189	    registry: Arc<dyn JobRegistryFacade>,
   190	    request: JobListRequest,
   191	    options: RowsOptions,
   192	    signal: CancellationToken,
   193	) -> impl Stream<Item = JobListFrame> + Send + 'static {
   194	    let mut events = registry.subscribe();
   195	    async_stream::stream! {
   196	        if signal.is_cancelled() { return; }
   197	        yield JobListFrame::Rows { jobs: registry.list(&request.session_id) };
   198	        loop {
   199	            let relevant = loop {
   200	                let received = tokio::select! {
   201	                    _ = signal.cancelled() => return,
   202	                    received = events.recv() => received,
   203	                };
   204	                match received {
   205	                    Ok(JobRegistryEvent::Output { .. }) => continue,
   206	                    Ok(JobRegistryEvent::Changed { job }) | Ok(JobRegistryEvent::Removed { job }) => {
   207	                        if job.owner.as_deref().is_none_or(|owner| owner == request.session_id) { break true; }
   208	                    }
   209	                    Err(broadcast::error::RecvError::Lagged(_)) => break true,
   210	                    Err(broadcast::error::RecvError::Closed) => return,
   211	                }
   212	            };
   213	            if !relevant || !sleep(options.flush_ms, &signal).await { return; }
   214	            yield JobListFrame::Rows { jobs: registry.list(&request.session_id) };
   215	        }
   216	    }
   217	}
   218	
   219	/// Split one read into output frames along the soft per-frame byte budget.
   220	pub fn output_frames(
   221	    chunks: Vec<JobChunk>,
   222	    next: u64,
   223	    lossy: bool,
   224	    max_frame_bytes: usize,
   225	) -> Vec<JobFollowFrame> {
   226	    let mut out = Vec::new();
   227	    let mut batch = Vec::new();
   228	    let mut batch_bytes = 0usize;
   229	    let mut flagged_lossy = lossy;
   230	    for chunk in chunks {
   231	        batch_bytes += chunk.text.len();
   232	        batch.push(chunk);
   233	        if batch_bytes >= max_frame_bytes {
   234	            let end = batch
   235	                .last()
   236	                .map(|last| last.at + last.text.len() as u64)
   237	                .unwrap_or(next);
   238	            out.push(JobFollowFrame::Output {
   239	                chunks: std::mem::take(&mut batch),
   240	                next: end,
   241	                lossy: flagged_lossy.then_some(true),
   242	            });
   243	            flagged_lossy = false;
   244	            batch_bytes = 0;
   245	        }
   246	    }
   247	    if !batch.is_empty() || flagged_lossy {
   248	        out.push(JobFollowFrame::Output {
   249	            chunks: batch,
   250	            next,
   251	            lossy: flagged_lossy.then_some(true),
   252	        });
   253	    }
   254	    out
   255	}
   256	
   257	/// Stream one job's retained output: opened anchor, coalesced output, terminal status.
   258	pub fn observe_job_output(
   259	    registry: Arc<dyn JobRegistryFacade>,
   260	    request: JobFollowRequest,
   261	    options: ObserveJobOptions,
   262	    signal: CancellationToken,
   263	) -> impl Stream<Item = Result<JobFollowFrame, String>> + Send + 'static {
   264	    let mut events = registry.subscribe();
   265	    async_stream::stream! {
   266	        if let Some(from) = request.from && from > i64::MAX as u64 {
   267	            yield Err(format!("invalid observe offset: expected a non-negative safe integer, got {from}"));
   268	            return;
   269	        }
   270	        if signal.is_cancelled() { return; }
   271	        let id = request.job_id.clone();
   272	        let session = request.session_id.clone();
   273	        let mut removed: Option<JobView> = None;
   274	        let mut job = match registry.get(&id, session.as_deref()) {
   275	            Ok(job) => job,
   276	            Err(error) => { yield Err(error); return; }
   277	        };
   278	        let mut cursor = request.from.unwrap_or(job.output.earliest);
   279	        yield Ok(JobFollowFrame::Opened { job: Box::new(job.clone()), from: cursor });
   280	        while !signal.is_cancelled() {
   281	            if let Some(job) = removed.take() {
   282	                yield Ok(JobFollowFrame::Status { job: Box::new(job) });
   283	                return;
   284	            }
   285	            match registry.read_at(&id, cursor, session.as_deref()) {
   286	                Ok(read) => {
   287	                    if !read.chunks.is_empty() || read.lossy {
   288	                        for frame in output_frames(read.chunks, read.next, read.lossy, options.max_frame_bytes) {
   289	                            yield Ok(frame);
   290	                        }
   291	                    }
   292	                    cursor = read.next;
   293	                }
   294	                Err(error) => { yield Err(error); return; }
   295	            }
   296	            job = match registry.get(&id, session.as_deref()) {
   297	                Ok(job) => job,
   298	                Err(error) => { yield Err(error); return; }
   299	            };
   300	            if job.status.terminal() && cursor >= job.output.total {
   301	                yield Ok(JobFollowFrame::Status { job: Box::new(job) });
   302	                return;
   303	            }
   304	            loop {
   305	                let received = tokio::select! {
   306	                    _ = signal.cancelled() => return,
   307	                    received = events.recv() => received,
   308	                };
   309	                match received {
   310	                    Ok(JobRegistryEvent::Output { id: changed }) if changed == id => break,
   311	                    Ok(JobRegistryEvent::Changed { job: changed }) if changed.id == id => break,
   312	                    Ok(JobRegistryEvent::Removed { job: gone }) if gone.id == id => {
   313	                        removed = Some(gone);
   314	                        break;
   315	                    }
   316	                    Ok(_) => continue,
   317	                    Err(broadcast::error::RecvError::Lagged(_)) => break,
   318	                    Err(broadcast::error::RecvError::Closed) => return,
   319	                }
   320	            }
   321	            if !sleep(options.flush_ms, &signal).await { return; }
   322	        }
   323	    }
   324	}
   325	
   326	pub const RENDER_TAIL_LIMIT: usize = 128 * 1024;
   327	
   328	#[derive(Debug, Clone, PartialEq, Eq)]
   329	pub struct ObservedJob {
   330	    pub job_id: JobId,
   331	    pub text: String,
   332	    pub gap_before: bool,
   333	    pub streaming: bool,
   334	    pub error: Option<String>,
   335	}
   336	
   337	#[derive(Debug, Clone, Default, PartialEq)]
   338	pub struct JobsSnapshot {
   339	    pub rows: HashMap<String, Vec<JobView>>,
   340	    pub observed: HashMap<String, ObservedJob>,
   341	}
   342	
   343	#[derive(Default)]
   344	struct JobsMutable {
   345	    rows: HashMap<String, Vec<JobView>>,
   346	    observed: HashMap<String, (ObservedJob, Option<u64>)>,
   347	}
   348	
   349	/// React-free client job state: per-session rosters plus bounded accumulated output tails.
   350	pub struct ClientJobsModel {
   351	    mutable: Mutex<JobsMutable>,
   352	    listeners: Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>,
   353	}
   354	
   355	impl Default for ClientJobsModel {
   356	    fn default() -> Self {
   357	        Self::new()
   358	    }
   359	}
   360	
   361	impl ClientJobsModel {
   362	    pub fn new() -> Self {
   363	        Self {
   364	            mutable: Mutex::new(JobsMutable::default()),
   365	            listeners: Mutex::new(Vec::new()),
   366	        }
   367	    }
   368	    pub fn snapshot(&self) -> JobsSnapshot {
   369	        let state = self.mutable.lock().expect("jobs model poisoned");
   370	        JobsSnapshot {
   371	            rows: state.rows.clone(),
   372	            observed: state
   373	                .observed
   374	                .iter()
   375	                .map(|(id, (view, _))| (id.clone(), view.clone()))
   376	                .collect(),
   377	        }
   378	    }
   379	    pub fn subscribe(&self, listener: Arc<dyn Fn() + Send + Sync>) {
   380	        self.listeners
   381	            .lock()
   382	            .expect("jobs listeners poisoned")
   383	            .push(listener);
   384	    }
   385	    fn changed(&self) {
   386	        for listener in self
   387	            .listeners
   388	            .lock()
   389	            .expect("jobs listeners poisoned")
   390	            .clone()
   391	        {
   392	            listener();
   393	        }
   394	    }
   395	    pub fn rows_replaced(&self, session_id: &str, jobs: Vec<JobView>) {
   396	        let mut state = self.mutable.lock().expect("jobs model poisoned");
   397	        if jobs.is_empty() {
   398	            if state.rows.remove(session_id).is_none() {
   399	                return;
   400	            }
   401	        } else {
   402	            state.rows.insert(session_id.into(), jobs);
   403	        }
   404	        drop(state);
   405	        self.changed();
   406	    }
   407	    pub fn rows_dropped(&self, session_id: &str) {
   408	        if self
   409	            .mutable
   410	            .lock()
   411	            .expect("jobs model poisoned")
   412	            .rows
   413	            .remove(session_id)
   414	            .is_some()
   415	        {
   416	            self.changed();
   417	        }
   418	    }
   419	    pub fn cursor_of(&self, id: &str) -> Option<u64> {
   420	        self.mutable
   421	            .lock()
   422	            .expect("jobs model poisoned")
   423	            .observed
   424	            .get(id)
   425	            .and_then(|(_, cursor)| *cursor)
   426	    }
   427	    pub fn observe_opened(&self, id: &str, job: &JobView, from: u64) {
   428	        let mut state = self.mutable.lock().expect("jobs model poisoned");
   429	        let existing = state.observed.get(id);
   430	        let fresh_past_head = existing.is_none_or(|(view, _)| view.text.is_empty()) && from > 0;
   431	        let (text, prior_gap) = existing
   432	            .map(|(view, _)| (view.text.clone(), view.gap_before))
   433	            .unwrap_or_default();
   434	        state.observed.insert(
   435	            id.into(),
   436	            (
   437	                ObservedJob {
   438	                    job_id: id.into(),
   439	                    text,
   440	                    gap_before: prior_gap || from < job.output.earliest || fresh_past_head,
   441	                    streaming: true,
   442	                    error: None,
   443	                },
   444	                Some(from),
   445	            ),
   446	        );
   447	        drop(state);
   448	        self.changed();
   449	    }
   450	    pub fn observe_output(&self, id: &str, chunks: &[JobChunk], next: u64, lossy: bool) {
   451	        let mut state = self.mutable.lock().expect("jobs model poisoned");
   452	        let Some((view, cursor)) = state.observed.get_mut(id) else {
   453	            return;
   454	        };
   455	        view.text.push_str(
   456	            &chunks
   457	                .iter()
   458	                .map(|chunk| chunk.text.as_str())
   459	                .collect::<String>(),
   460	        );
   461	        view.gap_before |= lossy || chunks.iter().any(|chunk| chunk.gap_before == Some(true));
   462	        if view.text.len() > RENDER_TAIL_LIMIT {
   463	            let mut cut = view.text.len() - RENDER_TAIL_LIMIT;
   464	            while !view.text.is_char_boundary(cut) {
   465	                cut += 1;
   466	            }
   467	            view.text.drain(..cut);
   468	            view.gap_before = true;
   469	        }
   470	        *cursor = Some(next);
   471	        drop(state);
   472	        self.changed();
   473	    }
   474	    pub fn observe_settled(&self, id: &str) {
   475	        if let Some((view, _)) = self
   476	            .mutable
   477	            .lock()
   478	            .expect("jobs model poisoned")
   479	            .observed
   480	            .get_mut(id)
   481	        {
   482	            view.streaming = false;
   483	            self.changed();
   484	        }
   485	    }
   486	    pub fn observe_failed(&self, id: &str, error: impl Into<String>) {
   487	        let error = error.into();
   488	        let mut state = self.mutable.lock().expect("jobs model poisoned");
   489	        if let Some((view, _)) = state.observed.get_mut(id) {
   490	            view.streaming = false;
   491	            view.error = Some(error);
   492	        } else {
   493	            state.observed.insert(
   494	                id.into(),
   495	                (
   496	                    ObservedJob {
   497	                        job_id: id.into(),
   498	                        text: String::new(),
   499	                        gap_before: false,
   500	                        streaming: false,
   501	                        error: Some(error),
   502	                    },
   503	                    None,
   504	                ),
   505	            );
   506	        }
   507	        drop(state);
   508	        self.changed();
   509	    }
   510	    pub fn observe_stopped(&self, id: &str) {
   511	        if self
   512	            .mutable
   513	            .lock()
   514	            .expect("jobs model poisoned")
   515	            .observed
   516	            .remove(id)
   517	            .is_some()
   518	        {
   519	            self.changed();
   520	        }
   521	    }
   522	}
   523	
   524	/// Human kill passthrough; registry business state converges through streams.
   525	pub async fn kill_job(
   526	    registry: Arc<dyn JobRegistryFacade>,
   527	    request: JobKillRequest,
   528	) -> Result<JobKillValue, String> {
   529	    registry.kill(&request.session_id, &request.job_id)
   530	}
   531	
   532	#[cfg(test)]
   533	mod tests {
   534	    use super::*;
   535	    #[test]
   536	    fn frame_budget_preserves_oversized_chunks() {
   537	        let frames = output_frames(
   538	            vec![
   539	                JobChunk {
   540	                    at: 0,
   541	                    text: "abcd".into(),
   542	                    channel: None,
   543	                    gap_before: None,
   544	                },
   545	                JobChunk {
   546	                    at: 4,
   547	                    text: "ef".into(),
   548	                    channel: None,
   549	                    gap_before: None,
   550	                },
   551	            ],
   552	            6,
   553	            true,
   554	            3,
   555	        );
   556	        assert_eq!(frames.len(), 2);
   557	        assert!(matches!(
   558	            frames[0],
   559	            JobFollowFrame::Output {
   560	                next: 4,
   561	                lossy: Some(true),
   562	                ..
   563	            }
   564	        ));
   565	        assert!(matches!(
   566	            frames[1],
   567	            JobFollowFrame::Output {
   568	                next: 6,
   569	                lossy: None,
   570	                ..
   571	            }
   572	        ));
   573	    }
   574	}
