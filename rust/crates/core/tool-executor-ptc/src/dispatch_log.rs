//! The `tools/ptc-dispatch-log` waterfall
//! (`packages/core/tool-executor-ptc/src/runtime-types.ts`).
//!
//! A listener may replace the content of the DURABLE `tool/ptc-dispatch` copy of
//! one settled sub-call, for example with a preview and locator for an oversized
//! text result. The program already received the complete value and the model
//! sees neither copy, so only the logged event changes. A failing listener is
//! contained: the original settled content is logged.

use std::sync::{Arc, Mutex, Weak};

use dsh_core_scope::units::u041a::{ScopeGraph, ScopeKey};
use dsh_core_tools::units::u022b::{
    BoxFuture, ContentBlock, HarnessError, Next, ToolRunContext, WaterfallListener,
};

/// One settled `run_code` sub-dispatch about to be logged.
#[derive(Clone)]
pub struct PtcDispatchLog {
    /// The outer `run_code` execution; its agent is the scope routing key and spill owner.
    pub exec: ToolRunContext,
    /// Opaque sub-call id `<parent>:ptc:<n>`.
    pub sub_call_id: String,
    /// The dispatched sub-tool name.
    pub name: String,
    /// Whether the sub-call settled as an error.
    pub is_error: bool,
    /// The sub-call's complete model-facing content, the settle event's default payload.
    pub content: Vec<ContentBlock>,
}

/// Result of one listener: the replacement content for the durable copy.
pub type PtcDispatchLogOutput = Result<Vec<ContentBlock>, HarnessError>;

/// Waterfall listener; call `next` to keep the content unchanged.
pub type PtcDispatchLogListener = dyn WaterfallListener<PtcDispatchLog, PtcDispatchLogOutput>;

struct Entry {
    id: u64,
    scope: Option<ScopeKey>,
    listener: Arc<PtcDispatchLogListener>,
    /// Whether the listener has something to do now.
    wanted: Option<Box<dyn Fn() -> bool + Send + Sync>>,
}

impl Entry {
    fn active(&self) -> bool {
        self.wanted.as_ref().is_none_or(|wanted| wanted())
    }
}

#[derive(Default)]
struct Listeners {
    next_id: u64,
    entries: Vec<Entry>,
}

/// Listener registry for one executor.
pub struct PtcDispatchLogHooks {
    graph: ScopeGraph,
    listeners: Arc<Mutex<Listeners>>,
}

/// Removes its listener when dropped.
pub struct PtcDispatchLogRegistration {
    id: u64,
    listeners: Weak<Mutex<Listeners>>,
}

impl Drop for PtcDispatchLogRegistration {
    fn drop(&mut self) {
        if let Some(listeners) = self.listeners.upgrade() {
            listeners
                .lock()
                .expect("dispatch log listeners poisoned")
                .entries
                .retain(|entry| entry.id != self.id);
        }
    }
}

impl PtcDispatchLogHooks {
    /// Create a registry whose scope filtering follows `graph`.
    pub fn new(graph: ScopeGraph) -> Self {
        Self { graph, listeners: Arc::default() }
    }

    /// Add a listener. A listener with a `scope` receives only dispatches of
    /// agents in that scope; `prepend` places it before existing listeners.
    /// Dropping the returned registration removes the listener.
    pub fn register(
        &self,
        scope: Option<ScopeKey>,
        listener: Arc<PtcDispatchLogListener>,
        prepend: bool,
    ) -> PtcDispatchLogRegistration {
        self.add(scope, listener, prepend, None)
    }

    /// Add a listener after the existing ones that counts only while `wanted` answers true.
    pub fn register_while(
        &self,
        listener: Arc<PtcDispatchLogListener>,
        wanted: impl Fn() -> bool + Send + Sync + 'static,
    ) -> PtcDispatchLogRegistration {
        self.add(None, listener, false, Some(Box::new(wanted)))
    }

    fn add(
        &self,
        scope: Option<ScopeKey>,
        listener: Arc<PtcDispatchLogListener>,
        prepend: bool,
        wanted: Option<Box<dyn Fn() -> bool + Send + Sync>>,
    ) -> PtcDispatchLogRegistration {
        let mut listeners = self.listeners.lock().expect("dispatch log listeners poisoned");
        let id = listeners.next_id;
        listeners.next_id += 1;
        let entry = Entry { id, scope, listener, wanted };
        if prepend {
            listeners.entries.insert(0, entry);
        } else {
            listeners.entries.push(entry);
        }
        PtcDispatchLogRegistration { id, listeners: Arc::downgrade(&self.listeners) }
    }

    /// Whether any listener has something to do.
    pub fn has_listeners(&self) -> bool {
        self.listeners.lock().expect("dispatch log listeners poisoned").entries.iter().any(Entry::active)
    }

    /// Content to log for `dispatch`. Never fails: a listener error logs the original content.
    pub async fn shape(&self, dispatch: &PtcDispatchLog) -> Vec<ContentBlock> {
        let scope = dispatch.exec.agent.as_ref().map(|agent| agent.scope_key());
        let carrier = self.graph.scope_target(scope);
        let chain: Vec<Arc<PtcDispatchLogListener>> = self
            .listeners
            .lock()
            .expect("dispatch log listeners poisoned")
            .entries
            .iter()
            .filter(|entry| entry.active() && carrier.admits_listener(entry.scope))
            .map(|entry| entry.listener.clone())
            .collect();
        match waterfall(&chain, dispatch).await {
            Ok(content) => content,
            Err(error) => {
                tracing::warn!(
                    "tools: ptc-dispatch-log listener failed for {}: {}; logging the original settled content",
                    dispatch.name,
                    error.message
                );
                dispatch.content.clone()
            }
        }
    }
}

fn waterfall<'a>(
    listeners: &'a [Arc<PtcDispatchLogListener>],
    dispatch: &'a PtcDispatchLog,
) -> BoxFuture<'a, PtcDispatchLogOutput> {
    match listeners.split_first() {
        Some((outer, rest)) => outer.call(dispatch, Next::new(move || waterfall(rest, dispatch))),
        None => Box::pin(async move { Ok(dispatch.content.clone()) }),
    }
}
