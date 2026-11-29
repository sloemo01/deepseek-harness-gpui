     1	//! Port of the completion-delivery controller in `apply`: the state machine
     2	//! deciding which settlements reach the owning agent, in which form, and
     3	//! through which delivery (wake followup or injection), plus notice
     4	//! withdrawal, released-read suppression, and the consecutive-wake budget.
     5	//!
     6	//! Cross-lane services (the jobs registry, the agent registry, inboxes) are
     7	//! narrow inputs and outputs here: every decision this plugin owns is made
     8	//! inside this state machine; integration only supplies facts (owner status,
     9	//! the consuming read) and performs the effects (followup/inject, inbox
    10	//! removal) the machine decides.
    11	
    12	use std::collections::{HashMap, HashSet};
    13	
    14	use super::notice::{completion_summary, fit_completion_notice, inline_completion_notice};
    15	use super::{CompletionDelivery, JobSettleCause, ResolvedConfig, SettledEvent, ToolJobsEvent};
    16	
    17	/// Opaque identity of one agent instance. Keyed by exact instance, not
    18	/// session, so a same-session replacement starts with a full wake budget —
    19	/// the `WeakMap<Agent, number>` semantics of the TypeScript original.
    20	#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    21	pub struct AgentToken(pub u64);
    22	
    23	/// A completion notice not yet logged; see `pending` in `apply`.
    24	#[derive(Debug, Clone, PartialEq)]
    25	pub struct PendingNotice {
    26	    pub owner: String,
    27	    pub message_id: String,
    28	    /// Whether the notice carries `held`; otherwise `job_output` returns it.
    29	    pub inline: bool,
    30	    /// The consuming read taken at settlement, absent when the read stayed in the registry.
    31	    pub held: Option<String>,
    32	}
    33	
    34	/// How one delivery reaches its owner.
    35	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
    36	pub enum DeliveryKind {
    37	    /// `owner.followup(message)`: opens a turn on an idle owner.
    38	    Followup,
    39	    /// `owner.inject(message)`: waits in a busy owner's next-step inbox.
    40	    Inject,
    41	}
    42	
    43	/// One settlement delivery the integration layer performs: the notice text
    44	/// and source summary exactly as the model receives them.
    45	#[derive(Debug, Clone, PartialEq)]
    46	pub struct SettlementDelivery {
    47	    /// Owning session.
    48	    pub owner: String,
    49	    /// The job this delivery announces.
    50	    pub job_id: String,
    51	    /// The complete notice text of the single text block.
    52	    pub text: String,
    53	    /// The `notice` form's collapsed-row summary.
    54	    pub summary: String,
    55	    /// The message source kind, always `tool-jobs` with form `notice`.
    56	    pub kind: DeliveryKind,
    57	}
    58	
    59	/// What the integration layer must do for one settlement no caller collected.
    60	#[derive(Debug, Clone, PartialEq)]
    61	pub enum SettlementPlan {
    62	    /// No agent is registered for the owner, or the settlement is a teardown:
    63	    /// no reader is left, deliver nothing.
    64	    Drop,
    65	    /// Deliver this notice.
    66	    Deliver(SettlementDelivery),
    67	}
    68	
    69	/// The delivery controller behind the plugin's event subscriptions.
    70	///
    71	/// Wiring contract for integration:
    72	/// - `handle_event` consumes registry events (`owners: 'scope'`).
    73	/// - `plan_delivery`/`take_read_then_plan` sequence each uncollected
    74	///   settlement: check `should_hold_read`, take the consuming read when told
    75	///   to, then call `plan_delivery` with the owner status fact.
    76	/// - `on_inbox_claimed` resets the wake budget on user-authored input.
    77	/// - `on_user_message_logged` drops notices the session log committed.
    78	/// - `begin_released_read`/`end_released_read` bracket a `job_output` wait
    79	///   released by user input, and `end_released_read` returns a suppressed
    80	///   settlement that must be delivered when the read never committed.
    81	#[derive(Debug)]
    82	pub struct ToolJobsController {
    83	    config: ResolvedConfig,
    84	    /// Each completion notice until the model receives its output.
    85	    pending: HashMap<String, PendingNotice>,
    86	    /// Live jobs whose kill the model itself requested through `job_kill`.
    87	    killed_by_model: HashSet<String>,
    88	    /// Waits this plugin ended on next-step input whose consuming read has
    89	    /// not committed yet, as a pending claim count per job.
    90	    released_reads: HashMap<String, usize>,
    91	    /// A settlement a released read is expected to carry; delivered at once
    92	    /// if that read never commits.
    93	    suppressed_settlements: HashMap<String, SettledEvent>,
    94	    /// Turns this plugin opened on each agent since that agent last consumed
    95	    /// human input.
    96	    spent_wakes: HashMap<AgentToken, usize>,
    97	}
    98	
    99	impl ToolJobsController {
   100	    /// Create the controller for one resolved, validated configuration.
   101	    pub fn new(config: ResolvedConfig) -> Self {
   102	        Self {
   103	            config,
   104	            pending: HashMap::new(),
   105	            killed_by_model: HashSet::new(),
   106	            released_reads: HashMap::new(),
   107	            suppressed_settlements: HashMap::new(),
   108	            spent_wakes: HashMap::new(),
   109	        }
   110	    }
   111	
   112	    /// The notices currently pending, for inspection and testing.
   113	    pub fn pending(&self) -> &HashMap<String, PendingNotice> {
   114	        &self.pending
   115	    }
   116	
   117	    /// Whether the settlement's consuming read should be taken at settlement
   118	    /// time: a stream longer than the bound cannot fit, so the read stays in
   119	    /// the registry.
   120	    pub fn should_hold_read(&self, event: &SettledEvent) -> bool {
   121	        let inline_bytes = self.config.inline_output_bytes;
   122	        inline_bytes > 0.0 && event.job.output.total as f64 <= inline_bytes
   123	    }
   124	
   125	    /// Registry event intake, mirroring the `ctx.jobs.events.subscribe`
   126	    /// listener: returns the settlement to deliver when this event is one no
   127	    /// caller collected, or `None` when the event is removal cleanup, an
   128	    /// already-delivered settlement, or one suppressed for a released read.
   129	    pub fn handle_event(&mut self, event: &ToolJobsEvent) -> Option<SettledEvent> {
   130	        match event {
   131	            ToolJobsEvent::Removed { job } => {
   132	                self.killed_by_model.remove(&job.id);
   133	                self.pending.remove(&job.id);
   134	                None
   135	            }
   136	            ToolJobsEvent::Settled(settled) => {
   137	                // The model's own kill result and a live waiter's collection both
   138	                // deliver this settlement; only a settlement no caller collected is
   139	                // held for a released read that has not committed yet.
   140	                if self.killed_by_model.remove(&settled.job.id) || settled.awaited {
   141	                    return None;
   142	                }
   143	                if self.released_reads.contains_key(&settled.job.id) {
   144	                    self.suppressed_settlements
   145	                        .insert(settled.job.id.clone(), settled.clone());
   146	                    return None;
   147	                }
   148	                Some(settled.clone())
   149	            }
   150	            ToolJobsEvent::Other => None,
   151	        }
   152	    }
   153	
   154	    /// Plan the delivery of one settlement no caller collected.
   155	    ///
   156	    /// Facts the integration layer supplies:
   157	    /// - `owner_idle`: `Some(true)` when the owner's agent exists and is idle,
   158	    ///   `Some(false)` when busy, `None` when no agent is registered (no inbox
   159	    ///   is left).
   160	    /// - `held`: the consuming read text when `should_hold_read` directed the
   161	    ///   read; `None` otherwise.
   162	    ///
   163	    /// A successful plan also records the pending notice; `message_id` is the
   164	    /// id integration assigned the created user message. `agent` is the exact
   165	    /// agent instance token the wake budget is keyed by.
   166	    pub fn plan_delivery(
   167	        &mut self,
   168	        event: &SettledEvent,
   169	        agent: AgentToken,
   170	        owner_idle: Option<bool>,
   171	        held: Option<String>,
   172	        message_id: &str,
   173	    ) -> SettlementPlan {
   174	        if event.cause == JobSettleCause::Teardown || event.job.owner.is_none() {
   175	            return SettlementPlan::Drop;
   176	        }
   177	        let owner = event.job.owner.clone().unwrap();
   178	        if owner_idle.is_none() {
   179	            return SettlementPlan::Drop;
   180	        }
   181	        let idle = owner_idle.unwrap();
   182	        let inline = held.as_deref().and_then(|text| {
   183	            inline_completion_notice(&event.job, text, self.config.inline_output_bytes as usize)
   184	        });
   185	        let text = match &inline {
   186	            Some(inline) => inline.clone(),
   187	            None => fit_completion_notice(&event.job),
   188	        };
   189	        self.pending.insert(
   190	            event.job.id.clone(),
   191	            PendingNotice {
   192	                owner: owner.clone(),
   193	                message_id: message_id.to_string(),
   194	                inline: inline.is_some(),
   195	                held,
   196	            },
   197	        );
   198	        let mut kind = DeliveryKind::Inject;
   199	        if self.config.completion_delivery == CompletionDelivery::Wakeup && idle {
   200	            match self.config.max_consecutive_wakes {
   201	                None => kind = DeliveryKind::Followup,
   202	                Some(budget) => {
   203	                    let spent = self.spent_wakes.get(&agent).copied().unwrap_or(0);
   204	                    if (spent as f64) < budget {
   205	                        self.spent_wakes.insert(agent, spent + 1);
   206	                        kind = DeliveryKind::Followup;
   207	                    }
   208	                }
   209	            }
   210	        }
   211	        SettlementPlan::Deliver(SettlementDelivery {
   212	            owner,
   213	            job_id: event.job.id.clone(),
   214	            text,
   215	            summary: completion_summary(&event.job),
   216	            kind,
   217	        })
   218	    }
   219	
   220	    /// `agent/inbox/claimed`: claiming is the point the human's input actually
   221	    /// enters a step; a notice this plugin itself queued must not refill the
   222	    /// budget it just spent. `source_is_user` is the message source check.
   223	    pub fn on_inbox_claimed(&mut self, agent: AgentToken, source_is_user: bool) {
   224	        if self.config.completion_delivery == CompletionDelivery::Wakeup
   225	            && self.config.max_consecutive_wakes.is_some()
   226	            && source_is_user
   227	        {
   228	            self.spent_wakes.remove(&agent);
   229	        }
   230	    }
   231	
   232	    /// `session/event` of type `user/message` with source kind `tool-jobs`:
   233	    /// a logged notice keeps only a read it did not carry, for `job_output`.
   234	    pub fn on_user_message_logged(&mut self, session_id: &str, message_id: &str) {
   235	        let ids: Vec<String> = self
   236	            .pending
   237	            .iter()
   238	            .filter(|(_, notice)| notice.message_id == message_id && notice.owner == session_id)
   239	            .filter(|(_, notice)| notice.inline || notice.held.is_none())
   240	            .map(|(id, _)| id.clone())
   241	            .collect();
   242	        for id in ids {
   243	            self.pending.remove(&id);
   244	        }
   245	    }
   246	
   247	    /// Record a kill the model itself requested through `job_kill`: that tool
   248	    /// result is the model's delivery, so the settlement notice would only
   249	    /// repeat it. Called only when the kill outcome is `requested`.
   250	    pub fn record_model_kill(&mut self, job_id: &str) {
   251	        self.killed_by_model.insert(job_id.to_string());
   252	    }
   253	
   254	    /// Begin one released-read claim for a wait user input ended; parallel
   255	    /// waits on the same job stack until the last of their reads commits.
   256	    pub fn begin_released_read(&mut self, job_id: &str) {
   257	        *self.released_reads.entry(job_id.to_string()).or_insert(0) += 1;
   258	    }
   259	
   260	    /// Whether a released-read claim is open for this job.
   261	    pub fn has_released_read(&self, job_id: &str) -> bool {
   262	        self.released_reads.contains_key(job_id)
   263	    }
   264	
   265	    /// End one released-read claim. When every released read committed, the
   266	    /// result carried the settlement; when a suppressed settlement exists and
   267	    /// the last claim closes without a committing read, it is returned so the
   268	    /// integration layer delivers it at once. The committing-read path calls
   269	    /// `commit_released_read` instead.
   270	    pub fn end_released_read(&mut self, job_id: &str) -> Option<SettledEvent> {
   271	        let pending = self.released_reads.get_mut(job_id)?;
   272	        *pending -= 1;
   273	        if *pending != 0 {
   274	            return None;
   275	        }
   276	        self.released_reads.remove(job_id);
   277	        self.suppressed_settlements.remove(job_id)
   278	    }
   279	
   280	    /// The committing read carries any settlement the released wait
   281	    /// suppressed (`job_output`'s read path).
   282	    pub fn commit_released_read(&mut self, job_id: &str) {
   283	        self.suppressed_settlements.remove(job_id);
   284	    }
   285	
   286	    /// `job_output` withdraws a notice still pending, which would only repeat
   287	    /// its result: returns the notice so integration removes the message from
   288	    /// the owner's inbox, and the caller prepends `held` to its result text.
   289	    pub fn withdraw_notice(&mut self, job_id: &str) -> Option<PendingNotice> {
   290	        self.pending.remove(job_id)
   291	    }
   292	
   293	    /// Inspect a pending notice without withdrawing it.
   294	    pub fn pending_notice(&self, job_id: &str) -> Option<&PendingNotice> {
   295	        self.pending.get(job_id)
   296	    }
   297	
   298	    /// Test hook inserting a suppressed settlement directly.
   299	    #[cfg(test)]
   300	    pub fn suppressed_settlements_insert_for_test(&mut self, job_id: &str, event: SettledEvent) {
   301	        self.suppressed_settlements
   302	            .insert(job_id.to_string(), event);
   303	    }
   304	}
