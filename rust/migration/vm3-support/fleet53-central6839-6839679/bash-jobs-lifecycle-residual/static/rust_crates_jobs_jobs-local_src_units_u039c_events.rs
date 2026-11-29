     1	//! Scope-aware job event routing.
     2	
     3	use std::collections::{BTreeMap, HashMap};
     4	use std::panic::{AssertUnwindSafe, catch_unwind};
     5	use std::sync::atomic::{AtomicBool, Ordering};
     6	use std::sync::{Arc, Mutex, Weak};
     7	
     8	use super::types::SessionId;
     9	
    10	use super::types::{JobEvent, JobEventFilter};
    11	
    12	/// An opaque, identity-compared scope key. Internally minted keys use the
    13	/// core scope package's process-wide allocator so they cannot collide with
    14	/// externally adopted agent or preset identities.
    15	#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
    16	pub struct ScopeKey(u64);
    17	
    18	impl ScopeKey {
    19	    pub fn new() -> Self {
    20	        Self(dsh_core_scope::units::u041a::ScopeKey::new().id())
    21	    }
    22	
    23	    /// Adopt an externally allocated scope identity. This is the composition
    24	    /// boundary used when a host service already owns stable numeric scope
    25	    /// identity; allocation inside this unit still uses `new`.
    26	    pub fn from_raw(id: u64) -> Self {
    27	        Self(id)
    28	    }
    29	
    30	    pub fn id(self) -> u64 {
    31	        self.0
    32	    }
    33	}
    34	
    35	impl Default for ScopeKey {
    36	    fn default() -> Self {
    37	        Self::new()
    38	    }
    39	}
    40	
    41	/// Resolves the current semantic parent of a dynamically bound scope. The
    42	/// resolver is read on every chain walk, matching a rebindable oracle scope
    43	/// link rather than snapshotting the parent at registration time. It must
    44	/// preserve the graph's acyclicity invariant.
    45	pub type ScopeParentResolver = Arc<dyn Fn() -> Option<ScopeKey> + Send + Sync>;
    46	
    47	#[derive(Clone)]
    48	enum ScopeParent {
    49	    Fixed(ScopeKey),
    50	    Dynamic(ScopeParentResolver),
    51	}
    52	
    53	impl std::fmt::Debug for ScopeParent {
    54	    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    55	        match self {
    56	            Self::Fixed(parent) => f.debug_tuple("Fixed").field(parent).finish(),
    57	            Self::Dynamic(_) => f.write_str("Dynamic"),
    58	        }
    59	    }
    60	}
    61	
    62	/// Owned scope-parent graph. The chain is nearest-first internally and is
    63	/// reversed by registry reads that need farthest-ancestor-first ordering.
    64	#[derive(Debug, Default, Clone)]
    65	pub struct ScopeGraph {
    66	    parents: Arc<Mutex<HashMap<ScopeKey, ScopeParent>>>,
    67	}
    68	
    69	impl ScopeGraph {
    70	    pub fn new() -> Self {
    71	        Self::default()
    72	    }
    73	
    74	    fn resolve(parent: &ScopeParent) -> Option<ScopeKey> {
    75	        match parent {
    76	            ScopeParent::Fixed(parent) => Some(*parent),
    77	            ScopeParent::Dynamic(resolve) => resolve(),
    78	        }
    79	    }
    80	
    81	    fn linked_parent(&self, key: ScopeKey) -> Option<ScopeKey> {
    82	        let parent = self
    83	            .parents
    84	            .lock()
    85	            .expect("scope graph lock poisoned")
    86	            .get(&key)
    87	            .cloned()?;
    88	        Self::resolve(&parent)
    89	    }
    90	
    91	    /// Bind `parent` as `key`'s enclosing scope. Rebinding or cycles are
    92	    /// rejected loudly because either would corrupt routing.
    93	    pub fn bind_scope_parent(&self, key: ScopeKey, parent: ScopeKey) -> Result<(), String> {
    94	        if self
    95	            .parents
    96	            .lock()
    97	            .expect("scope graph lock poisoned")
    98	            .contains_key(&key)
    99	        {
   100	            return Err(
   101	                "dsh-scope: scope key is already bound to a parent; re-linking requires the binding returned by the original bind"
   102	                    .to_owned(),
   103	            );
   104	        }
   105	        let mut cursor = Some(parent);
   106	        while let Some(current) = cursor {
   107	            if current == key {
   108	                return Err("dsh-scope: scope parent link would form a cycle".to_owned());
   109	            }
   110	            cursor = self.linked_parent(current);
   111	        }
   112	        self.parents
   113	            .lock()
   114	            .expect("scope graph lock poisoned")
   115	            .insert(key, ScopeParent::Fixed(parent));
   116	        Ok(())
   117	    }
   118	
   119	    /// Bind a resolver as `key`'s current enclosing scope. Unlike a fixed
   120	    /// rebind, every chain read asks the resolver again, so semantic
   121	    /// recomposition is reflected in routing without copying registry state.
   122	    pub fn bind_dynamic_scope_parent(
   123	        &self,
   124	        key: ScopeKey,
   125	        resolve: ScopeParentResolver,
   126	    ) -> Result<(), String> {
   127	        let mut parents = self.parents.lock().expect("scope graph lock poisoned");
   128	        if parents.contains_key(&key) {
   129	            return Err(
   130	                "dsh-scope: scope key is already bound to a parent; re-linking requires the binding returned by the original bind"
   131	                    .to_owned(),
   132	            );
   133	        }
   134	        parents.insert(key, ScopeParent::Dynamic(resolve));
   135	        Ok(())
   136	    }
   137	
   138	    /// Remove one scope-parent link at owner teardown. Dynamic scope keys are
   139	    /// identity-unique, so removal cannot affect a later owner of the same key.
   140	    pub fn unbind_scope_parent(&self, key: ScopeKey) -> bool {
   141	        self.parents
   142	            .lock()
   143	            .expect("scope graph lock poisoned")
   144	            .remove(&key)
   145	            .is_some()
   146	    }
   147	
   148	    /// Re-link an already bound key after cycle checking. This is the binding
   149	    /// operation the core scope package exposes through its privileged handle.
   150	    pub fn rebind_scope_parent(&self, key: ScopeKey, parent: ScopeKey) -> Result<(), String> {
   151	        let mut cursor = Some(parent);
   152	        while let Some(current) = cursor {
   153	            if current == key {
   154	                return Err("dsh-scope: scope parent link would form a cycle".to_owned());
   155	            }
   156	            cursor = self.linked_parent(current);
   157	        }
   158	        self.parents
   159	            .lock()
   160	            .expect("scope graph lock poisoned")
   161	            .insert(key, ScopeParent::Fixed(parent));
   162	        Ok(())
   163	    }
   164	
   165	    pub fn scope_parent_of(&self, key: ScopeKey) -> Option<ScopeKey> {
   166	        self.linked_parent(key)
   167	    }
   168	
   169	    /// Nearest-first chain `[key, parent, grandparent, ...]`.
   170	    pub fn scope_chain_of(&self, scope: Option<ScopeKey>) -> Vec<ScopeKey> {
   171	        let mut chain = Vec::new();
   172	        let mut cursor = scope;
   173	        while let Some(current) = cursor {
   174	            chain.push(current);
   175	            cursor = self.linked_parent(current);
   176	        }
   177	        chain
   178	    }
   179	}
   180	
   181	/// Event callback; contained by the registry and never awaited.
   182	pub type JobEventListener = Arc<dyn Fn(JobEvent) + Send + Sync>;
   183	/// Warning sink used for contained listener failures.
   184	pub type WarnSink = Arc<dyn Fn(String) + Send + Sync>;
   185	
   186	/// One registered listener and the filter it declared.
   187	#[derive(Clone)]
   188	struct Subscription {
   189	    filter: JobEventFilter,
   190	    listener: JobEventListener,
   191	}
   192	
   193	/// One scope's contributions: attached controllers and scoped subscriptions.
   194	#[derive(Default)]
   195	pub struct JobLayer {
   196	    controllers: BTreeMap<u64, String>,
   197	    scoped: BTreeMap<u64, Subscription>,
   198	}
   199	
   200	impl JobLayer {
   201	    pub fn is_empty(&self) -> bool {
   202	        self.controllers.is_empty() && self.scoped.is_empty()
   203	    }
   204	}
   205	
   206	struct LayersState {
   207	    next_entry: u64,
   208	    global: JobLayer,
   209	    scoped: HashMap<ScopeKey, JobLayer>,
   210	}
   211	
   212	impl LayersState {
   213	    fn new() -> Self {
   214	        Self {
   215	            next_entry: 1,
   216	            global: JobLayer::default(),
   217	            scoped: HashMap::new(),
   218	        }
   219	    }
   220	
   221	    fn allocate(&mut self) -> u64 {
   222	        let id = self.next_entry;
   223	        self.next_entry += 1;
   224	        id
   225	    }
   226	
   227	    fn layer_mut(&mut self, scope: Option<ScopeKey>) -> &mut JobLayer {
   228	        match scope {
   229	            None => &mut self.global,
   230	            Some(key) => self.scoped.entry(key).or_default(),
   231	        }
   232	    }
   233	
   234	    fn prune(&mut self, scope: Option<ScopeKey>) {
   235	        if let Some(key) = scope
   236	            && self.scoped.get(&key).is_some_and(JobLayer::is_empty)
   237	        {
   238	            self.scoped.remove(&key);
   239	        }
   240	    }
   241	}
   242	
   243	/// Shared insertion-ordered layer table used by both the controller handshake
   244	/// and scoped event subscriptions.
   245	#[derive(Clone)]
   246	pub struct JobScopeLayers {
   247	    graph: ScopeGraph,
   248	    state: Arc<Mutex<LayersState>>,
   249	}
   250	
   251	impl JobScopeLayers {
   252	    pub fn new(graph: ScopeGraph) -> Self {
   253	        Self {
   254	            graph,
   255	            state: Arc::new(Mutex::new(LayersState::new())),
   256	        }
   257	    }
   258	
   259	    pub fn graph(&self) -> ScopeGraph {
   260	        self.graph.clone()
   261	    }
   262	
   263	    fn lock(&self) -> std::sync::MutexGuard<'_, LayersState> {
   264	        self.state.lock().expect("job scope layers lock poisoned")
   265	    }
   266	
   267	    fn add_controller(&self, scope: Option<ScopeKey>, name: String) -> u64 {
   268	        let mut state = self.lock();
   269	        let id = state.allocate();
   270	        state.layer_mut(scope).controllers.insert(id, name);
   271	        id
   272	    }
   273	
   274	    fn remove_controller(&self, scope: Option<ScopeKey>, id: u64) {
   275	        let mut state = self.lock();
   276	        match scope {
   277	            None => {
   278	                state.global.controllers.remove(&id);
   279	            }
   280	            Some(key) => {
   281	                if let Some(layer) = state.scoped.get_mut(&key) {
   282	                    layer.controllers.remove(&id);
   283	                }
   284	            }
   285	        }
   286	        state.prune(scope);
   287	    }
   288	
   289	    /// Whether a controller in the global layer or the owner's chain serves it.
   290	    pub fn serves(&self, owner_scope: Option<ScopeKey>) -> bool {
   291	        let state = self.lock();
   292	        if !state.global.controllers.is_empty() {
   293	            return true;
   294	        }
   295	        let mut chain = self.graph.scope_chain_of(owner_scope);
   296	        chain.reverse();
   297	        chain.into_iter().any(|key| {
   298	            state
   299	                .scoped
   300	                .get(&key)
   301	                .is_some_and(|layer| !layer.controllers.is_empty())
   302	        })
   303	    }
   304	
   305	    fn add_scoped_subscription(&self, scope: Option<ScopeKey>, subscription: Subscription) -> u64 {
   306	        let mut state = self.lock();
   307	        let id = state.allocate();
   308	        state.layer_mut(scope).scoped.insert(id, subscription);
   309	        id
   310	    }
   311	
   312	    fn remove_scoped_subscription(&self, scope: Option<ScopeKey>, id: u64) {
   313	        let mut state = self.lock();
   314	        match scope {
   315	            None => {
   316	                state.global.scoped.remove(&id);
   317	            }
   318	            Some(key) => {
   319	                if let Some(layer) = state.scoped.get_mut(&key) {
   320	                    layer.scoped.remove(&id);
   321	                }
   322	            }
   323	        }
   324	        state.prune(scope);
   325	    }
   326	
   327	    /// Snapshot global scoped subscriptions followed by chain subscriptions,
   328	    /// farthest ancestor first, without retaining the lock during delivery.
   329	    fn scoped_subscriptions_for(&self, owner_scope: Option<ScopeKey>) -> Vec<Subscription> {
   330	        let state = self.lock();
   331	        let mut result: Vec<Subscription> = state.global.scoped.values().cloned().collect();
   332	        if owner_scope.is_some() {
   333	            let mut chain = self.graph.scope_chain_of(owner_scope);
   334	            chain.reverse();
   335	            for key in chain {
   336	                if let Some(layer) = state.scoped.get(&key) {
   337	                    result.extend(layer.scoped.values().cloned());
   338	                }
   339	            }
   340	        }
   341	        result
   342	    }
   343	}
   344	
   345	#[derive(Clone, Copy, Debug, PartialEq, Eq)]
   346	enum SubscriptionLocation {
   347	    Unscoped,
   348	    Scoped(Option<ScopeKey>),
   349	}
   350	
   351	/// Explicit disposer returned for one event subscription.
   352	pub struct EventSubscription {
   353	    hub: Weak<Mutex<HubState>>,
   354	    layers: JobScopeLayers,
   355	    id: u64,
   356	    location: SubscriptionLocation,
   357	    active: AtomicBool,
   358	}
   359	
   360	impl EventSubscription {
   361	    /// Unregister the listener. Repeated disposal is idempotent.
   362	    pub fn dispose(&self) {
   363	        if self.active.swap(false, Ordering::SeqCst)
   364	            && let Some(hub) = self.hub.upgrade()
   365	        {
   366	            match self.location {
   367	                SubscriptionLocation::Unscoped => {
   368	                    hub.lock()
   369	                        .expect("job event hub lock poisoned")
   370	                        .unscoped
   371	                        .remove(&self.id);
   372	                }
   373	                SubscriptionLocation::Scoped(scope) => {
   374	                    self.layers.remove_scoped_subscription(scope, self.id);
   375	                }
   376	            }
   377	        }
   378	    }
   379	
   380	    pub fn is_active(&self) -> bool {
   381	        self.active.load(Ordering::SeqCst)
   382	    }
   383	}
   384	
   385	struct HubState {
   386	    next_subscription: u64,
   387	    unscoped: BTreeMap<u64, Subscription>,
   388	}
   389	
   390	/// Routes events to subscriptions with listener containment.
   391	#[derive(Clone)]
   392	pub struct JobEventHub {
   393	    state: Arc<Mutex<HubState>>,
   394	    layers: JobScopeLayers,
   395	    warn: WarnSink,
   396	}
   397	
   398	impl JobEventHub {
   399	    pub fn new(layers: JobScopeLayers, warn: WarnSink) -> Self {
   400	        Self {
   401	            state: Arc::new(Mutex::new(HubState {
   402	                next_subscription: 1,
   403	                unscoped: BTreeMap::new(),
   404	            })),
   405	            layers,
   406	            warn,
   407	        }
   408	    }
   409	
   410	    /// Register one listener. `scope` is the subscribing context's scope;
   411	    /// `None` is the unscoped/global layer. Disposal is explicit through the
   412	    /// returned handle until the Cordis integration lane binds it to effects.
   413	    pub fn subscribe(
   414	        &self,
   415	        scope: Option<ScopeKey>,
   416	        filter: JobEventFilter,
   417	        listener: JobEventListener,
   418	    ) -> EventSubscription {
   419	        let subscription = Subscription { filter, listener };
   420	        if matches!(subscription.filter, JobEventFilter::OwnersScope) {
   421	            let id = self.layers.add_scoped_subscription(scope, subscription);
   422	            EventSubscription {
   423	                hub: Arc::downgrade(&self.state),
   424	                layers: self.layers.clone(),
   425	                id,
   426	                location: SubscriptionLocation::Scoped(scope),
   427	                active: AtomicBool::new(true),
   428	            }
   429	        } else {
   430	            let mut state = self.state.lock().expect("job event hub lock poisoned");
   431	            let id = state.next_subscription;
   432	            state.next_subscription += 1;
   433	            state.unscoped.insert(id, subscription);
   434	            EventSubscription {
   435	                hub: Arc::downgrade(&self.state),
   436	                layers: self.layers.clone(),
   437	                id,
   438	                location: SubscriptionLocation::Unscoped,
   439	                active: AtomicBool::new(true),
   440	            }
   441	        }
   442	    }
   443	
   444	    /// Deliver one event to every matching subscription. Listener panics are
   445	    /// contained so an observer cannot break the commit already made.
   446	    pub fn emit(
   447	        &self,
   448	        event: JobEvent,
   449	        owner_id: Option<&SessionId>,
   450	        owner_scope: Option<ScopeKey>,
   451	    ) {
   452	        let unscoped: Vec<Subscription> = self
   453	            .state
   454	            .lock()
   455	            .expect("job event hub lock poisoned")
   456	            .unscoped
   457	            .values()
   458	            .cloned()
   459	            .collect();
   460	        for subscription in unscoped {
   461	            if let JobEventFilter::Owner(wanted) = &subscription.filter
   462	                && let Some(actual) = owner_id
   463	                && actual != wanted
   464	            {
   465	                continue;
   466	            }
   467	            self.deliver(&subscription, &event);
   468	        }
   469	        for subscription in self.layers.scoped_subscriptions_for(owner_scope) {
   470	            self.deliver(&subscription, &event);
   471	        }
   472	    }
   473	
   474	    fn deliver(&self, subscription: &Subscription, event: &JobEvent) {
   475	        let listener = subscription.listener.clone();
   476	        let result = catch_unwind(AssertUnwindSafe(|| listener(event.clone())));
   477	        if let Err(payload) = result {
   478	            let detail = if let Some(text) = payload.downcast_ref::<&str>() {
   479	                (*text).to_owned()
   480	            } else if let Some(text) = payload.downcast_ref::<String>() {
   481	                text.clone()
   482	            } else {
   483	                "unknown panic".to_owned()
   484	            };
   485	            (self.warn)(format!(
   486	                "jobs: event listener threw on {}: {detail}",
   487	                event.event_type()
   488	            ));
   489	        }
   490	    }
   491	}
   492	
   493	/// Explicit disposer for an attached controller token.
   494	pub struct ControllerRegistration {
   495	    layers: JobScopeLayers,
   496	    scope: Option<ScopeKey>,
   497	    id: u64,
   498	    active: AtomicBool,
   499	}
   500	
   501	impl ControllerRegistration {
   502	    pub fn dispose(&self) {
   503	        if self.active.swap(false, Ordering::SeqCst) {
   504	            self.layers.remove_controller(self.scope, self.id);
   505	        }
   506	    }
   507	
   508	    pub fn is_active(&self) -> bool {
   509	        self.active.load(Ordering::SeqCst)
   510	    }
   511	}
   512	
   513	/// Attach one controller token in `scope` (`None` for the global layer).
   514	pub fn attach_controller(
   515	    layers: &JobScopeLayers,
   516	    scope: Option<ScopeKey>,
   517	    name: impl Into<String>,
   518	) -> ControllerRegistration {
   519	    let id = layers.add_controller(scope, name.into());
   520	    ControllerRegistration {
   521	        layers: layers.clone(),
   522	        scope,
   523	        id,
   524	        active: AtomicBool::new(true),
   525	    }
   526	}
   527	
   528	#[cfg(test)]
   529	mod tests {
   530	    use super::*;
   531	    use crate::units::u039c::types::{JobOutputCoordinates, JobStatus, JobView};
   532	
   533	    fn view(owner: Option<&str>) -> JobView {
   534	        JobView {
   535	            id: "bash-1".into(),
   536	            kind: "bash".into(),
   537	            label: "x".into(),
   538	            owner: owner.map(SessionId::from),
   539	            output_limit_bytes: None,
   540	            status: JobStatus::Running,
   541	            progress: None,
   542	            detail: None,
   543	            exit_code: None,
   544	            started_at: 0,
   545	            finished_at: None,
   546	            output: JobOutputCoordinates {
   547	                total: 0,
   548	                earliest: 0,
   549	                spill_paths: None,
   550	            },
   551	        }
   552	    }
   553	
   554	    #[test]
   555	    fn owner_filter_hears_owner_and_unowned_never_foreign() {
   556	        let graph = ScopeGraph::new();
   557	        let layers = JobScopeLayers::new(graph);
   558	        let warnings = Arc::new(Mutex::new(Vec::new()));
   559	        let hub = JobEventHub::new(
   560	            layers,
   561	            Arc::new({
   562	                let warnings = warnings.clone();
   563	                move |message| warnings.lock().unwrap().push(message)
   564	            }),
   565	        );
   566	        let seen = Arc::new(Mutex::new(Vec::new()));
   567	        let seen_writer = seen.clone();
   568	        let _subscription = hub.subscribe(
   569	            None,
   570	            JobEventFilter::Owner(SessionId::from("alice")),
   571	            Arc::new(move |event| {
   572	                seen_writer
   573	                    .lock()
   574	                    .unwrap()
   575	                    .push(event.owner().cloned().map(|id| id.as_str().to_owned()));
   576	            }),
   577	        );
   578	        hub.emit(
   579	            JobEvent::Registered {
   580	                job: view(Some("alice")),
   581	            },
   582	            Some(&SessionId::from("alice")),
   583	            None,
   584	        );
   585	        hub.emit(
   586	            JobEvent::Registered {
   587	                job: view(Some("bob")),
   588	            },
   589	            Some(&SessionId::from("bob")),
   590	            None,
   591	        );
   592	        hub.emit(JobEvent::Registered { job: view(None) }, None, None);
   593	        assert_eq!(*seen.lock().unwrap(), vec![Some("alice".to_owned()), None]);
   594	    }
   595	}
