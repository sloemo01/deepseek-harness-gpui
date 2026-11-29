# rust candidate 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 rust/crates/session/working-directory/src/units/u030c/service.rs lines 1-260
     1	//! `WorkingDirectoryService`: one owner for each Session's directory and its
     2	//! model-visible changes.
     3	//!
     4	//! Exact port of the oracle `packages/session/working-directory/src/index.ts`.
     5	//! A Session works in one directory. Relative paths resolve from it, and it is
     6	//! the workspace root that the write boundary, file views, and discovery
     7	//! follow. Only Host operations move it, through [`WorkingDirectoryService::set`]
     8	//! or the recovery of [`WorkingDirectoryService::ensure`]. The
     9	//! `working-directory/change` events of a log written while the model could
    10	//! move the directory do not move it.
    11	
    12	use std::collections::HashMap;
    13	use std::sync::atomic::{AtomicUsize, Ordering};
    14	use std::sync::{Arc, Mutex, RwLock};
    15	
    16	use dsh_prelude::futures::future::BoxFuture;
    17	use dsh_prelude::serde_json::json;
    18	use dsh_prelude::tokio::sync::{Mutex as AsyncMutex, Notify};
    19	
    20	use super::cancel::CancellationToken;
    21	use super::error::{HarnessError, WorkingDirectoryError, WorkingDirectoryErrorCode};
    22	use super::facades::{AccessRequest, AgentFacade, FsFacade, FsFileType, SessionFacade};
    23	use super::projection::{fold_working_directory, is_absolute};
    24	
    25	/// JSON.stringify of a string, for exact oracle message interpolation.
    26	fn js(value: &str) -> String {
    27	    dsh_prelude::serde_json::to_string(value).expect("string serialization is infallible")
    28	}
    29	
    30	/// System-prompt context contribution name, fixed by the oracle.
    31	pub const WORKING_DIRECTORY_CONTEXT_NAME: &str = "working-directory:current";
    32	
    33	/// Model-visible message source kind of committed transition notices.
    34	pub const WORKING_DIRECTORY_SOURCE_KIND: &str = "working-directory";
    35	
    36	/// Terminal validation/commit step of a `working-directory/access` waterfall.
    37	type AccessTerminal = Box<dyn FnOnce() -> BoxFuture<'static, Result<String, HarnessError>> + Send>;
    38	
    39	/// One registered `working-directory/access` waterfall listener.
    40	///
    41	/// Coordinate directory validation and publication with a resource operation
    42	/// on the directory, such as a checkout being removed. A listener that must
    43	/// wait awaits that operation, then calls `next`; every other listener calls
    44	/// `next` at once. A rejection fails the access and leaves the recorded
    45	/// directory unchanged; it is not a fallback.
    46	pub type AccessListener = Arc<
    47	    dyn Fn(AccessRequest, AccessChain) -> BoxFuture<'static, Result<String, HarnessError>>
    48	        + Send
    49	        + Sync,
    50	>;
    51	
    52	/// The remaining `working-directory/access` waterfall chain handed to each
    53	/// listener as `next`. Waterfall listeners MUST call `next` to delegate;
    54	/// dropping it short-circuits the chain, exactly as in cordis.
    55	pub struct AccessChain {
    56	    listeners: Arc<Vec<(u64, AccessListener)>>,
    57	    index: usize,
    58	    request: AccessRequest,
    59	    terminal: Option<AccessTerminal>,
    60	}
    61	
    62	impl AccessChain {
    63	    /// Delegate to the next listener, or perform validation and commit when
    64	    /// the chain is exhausted.
    65	    pub fn next(mut self) -> BoxFuture<'static, Result<String, HarnessError>> {
    66	        if self.index >= self.listeners.len() {
    67	            let terminal = self
    68	                .terminal
    69	                .take()
    70	                .expect("working-directory/access terminal invoked once");
    71	            return terminal();
    72	        }
    73	        let listener = self.listeners[self.index].1.clone();
    74	        self.index += 1;
    75	        listener(self.request.clone(), self)
    76	    }
    77	}
    78	
    79	/// One system-prompt context assembly entry, reduced to the fields this
    80	/// package reads and writes during `system-prompt/assemble`.
    81	#[derive(Clone, Debug, PartialEq, Eq)]
    82	pub struct AssemblyContextEntry {
    83	    /// Context contribution name.
    84	    pub name: String,
    85	    /// Contributed text.
    86	    pub text: String,
    87	    /// Whether the assembler interpolates `{{variables}}` in the text.
    88	    pub interpolate: bool,
    89	}
    90	
    91	/// Reconcile the required current-directory context after the rest of the
    92	/// assembly ran, exactly as the oracle's prepended `system-prompt/assemble`
    93	/// listener does after `next()`:
    94	///
    95	/// - when no `working-directory:current` contribution survives, a fresh one
    96	///   is unshifted to the front;
    97	/// - otherwise its text is rewritten with the post-recovery directory and
    98	///   interpolation is forced off, so variable-looking directory names render
    99	///   literally.
   100	///
   101	/// Integration note: the `system-prompt` service migrates in another unit.
   102	/// Its assembler must, for assemblies with an agent, first run
   103	/// [`WorkingDirectoryService::ensure`], then the remaining listeners, then
   104	/// this reconciliation with [`WorkingDirectoryService::context_text`] of the
   105	/// post-ensure state — in a prepended waterfall position.
   106	pub fn reconcile_assembly_contexts(contexts: &mut Vec<AssemblyContextEntry>, text: String) {
   107	    match contexts
   108	        .iter_mut()
   109	        .find(|entry| entry.name == WORKING_DIRECTORY_CONTEXT_NAME)
   110	    {
   111	        None => contexts.insert(
   112	            0,
   113	            AssemblyContextEntry {
   114	                name: WORKING_DIRECTORY_CONTEXT_NAME.to_string(),
   115	                text,
   116	                interpolate: false,
   117	            },
   118	        ),
   119	        Some(contribution) => {
   120	            contribution.text = text;
   121	            contribution.interpolate = false;
   122	        }
   123	    }
   124	}
   125	
   126	/// Deployment configuration: default for Sessions without an original project.
   127	#[derive(Clone, Debug, Default)]
   128	pub struct WorkingDirectoryConfig {
   129	    /// Absolute execution-world fallback directory; omitted values use the
   130	    /// launch directory.
   131	    pub default_directory: Option<String>,
   132	}
   133	
   134	/// Warn sink for the one non-fatal failure path (notice queueing). Mirrors
   135	/// `ctx.logger.warn`; defaults to `tracing::warn!` when unset.
   136	pub type WarnSink = Arc<dyn Fn(&str) + Send + Sync>;
   137	
   138	struct InflightOperations {
   139	    count: AtomicUsize,
   140	    notify: Notify,
   141	}
   142	
   143	impl InflightOperations {
   144	    fn track(&self) -> InflightGuard<'_> {
   145	        self.count.fetch_add(1, Ordering::SeqCst);
   146	        InflightGuard { operations: self }
   147	    }
   148	
   149	    async fn drain(&self) {
   150	        loop {
   151	            if self.count.load(Ordering::SeqCst) == 0 {
   152	                return;
   153	            }
   154	            let notified = self.notify.notified();
   155	            if self.count.load(Ordering::SeqCst) == 0 {
   156	                return;
   157	            }
   158	            notified.await;
   159	        }
   160	    }
   161	}
   162	
   163	struct InflightGuard<'a> {
   164	    operations: &'a InflightOperations,
   165	}
   166	
   167	impl Drop for InflightGuard<'_> {
   168	    fn drop(&mut self) {
   169	        self.operations.count.fetch_sub(1, Ordering::SeqCst);
   170	        self.operations.notify.notify_waiters();
   171	    }
   172	}
   173	
   174	/// One owner for each Session's directory and its model-visible changes.
   175	pub struct WorkingDirectoryService {
   176	    fs: Arc<dyn FsFacade>,
   177	    /// Absolute deployment fallback for Sessions with no recorded original directory.
   178	    default_directory: String,
   179	    lifecycle: CancellationToken,
   180	    pending: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
   181	    operations: InflightOperations,
   182	    access_listeners: RwLock<(u64, Arc<Vec<(u64, AccessListener)>>)>,
   183	    warn: WarnSink,
   184	}
   185	
   186	impl WorkingDirectoryService {
   187	    /// Construct the service. `defaultDirectory` falls back to the launch
   188	    /// directory and must be absolute; a relative deployment default is
   189	    /// rejected before any Session is accepted, failing loud at load.
   190	    pub fn new(
   191	        fs: Arc<dyn FsFacade>,
   192	        config: WorkingDirectoryConfig,
   193	        launch_directory: impl FnOnce() -> String,
   194	        warn: Option<WarnSink>,
   195	    ) -> Result<Arc<Self>, HarnessError> {
   196	        let directory = config
   197	            .default_directory
   198	            .unwrap_or_else(|| launch_directory());
   199	        if !is_absolute(&directory) {
   200	            return Err(HarnessError::plain(
   201	                "working-directory: defaultDirectory must be absolute",
   202	            ));
   203	        }
   204	        Ok(Arc::new(Self {
   205	            fs,
   206	            default_directory: directory,
   207	            lifecycle: CancellationToken::new(),
   208	            pending: Mutex::new(HashMap::new()),
   209	            operations: InflightOperations {
   210	                count: AtomicUsize::new(0),
   211	                notify: Notify::new(),
   212	            },
   213	            access_listeners: RwLock::new((0, Arc::new(Vec::new()))),
   214	            warn: warn.unwrap_or_else(|| {
   215	                Arc::new(|message| {
   216	                    dsh_prelude::tracing::warn!("{message}");
   217	                })
   218	            }),
   219	        }))
   220	    }
   221	
   222	    /// Absolute deployment fallback for Sessions with no recorded original directory.
   223	    pub fn default_directory(&self) -> &str {
   224	        &self.default_directory
   225	    }
   226	
   227	    /// Register a `working-directory/access` waterfall listener; the returned
   228	    /// disposer removes it, mirroring cordis effect disposal.
   229	    pub fn on_access(self: &Arc<Self>, listener: AccessListener) -> impl FnOnce() + Send + 'static {
   230	        let id = {
   231	            let mut table = self
   232	                .access_listeners
   233	                .write()
   234	                .expect("access listeners poisoned");
   235	            table.0 += 1;
   236	            let id = table.0;
   237	            let mut listeners = (*table.1).clone();
   238	            listeners.push((id, listener));
   239	            table.1 = Arc::new(listeners);
   240	            id
   241	        };
   242	        let service = Arc::clone(self);
   243	        move || {
   244	            let mut table = service
   245	                .access_listeners
   246	                .write()
   247	                .expect("access listeners poisoned");
   248	            let mut listeners = (*table.1).clone();
   249	            listeners.retain(|(existing, _)| *existing != id);
   250	            table.1 = Arc::new(listeners);
   251	        }
   252	    }
   253	
   254	    /// Service disposal, mirroring the oracle's effect cleanup: the lifecycle
   255	    /// aborts every pending and future operation with
   256	    /// `working-directory service disposed` (`WORKING_DIRECTORY_UNAVAILABLE`),
   257	    /// then disposal waits for all in-flight operations to settle.
   258	    pub async fn dispose(&self) {
   259	        self.lifecycle.abort(WorkingDirectoryError::new(
   260	            "working-directory service disposed",
