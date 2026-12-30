//! `sessionController.forkSession` of plugins (oracle `fork-cut.ts` and
//! `commands.ts`). The application stores the child. The plugin process then
//! composes its Agent, so that the plugin's hooks run around the preset mount,
//! and asks for the child to be shown.
use super::*;
use dsh_core_session::units::u023a::build_fork_seed_events;
use dsh_session_session_persistence::{
    ParentForkSource, SessionPersistence, SessionPersistenceCreateOptions,
};

/// The most inherited history a plugin may fork, as JSON text. The source is in
/// memory while its child is written, so this bounds what one fork adds.
const MAX_FORK_BYTES: u64 = 256 * 1024 * 1024;

/// One plugin fork at a time: each holds a whole history.
static FORKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(serde::Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
enum ForkCut {
    /// The named event.
    Exact { seq: u64 },
    /// The last completed turn and the standalone events after it.
    LatestCompletedTurn,
    /// The last event of a chat that has started a turn, a running one included.
    LatestStarted,
    /// Just before one message that a turn admitted.
    MessageBefore { message_id: String },
}

/// The header fields that class a child and name its source.
#[derive(Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ForkMeta {
    origin: Option<CoreOrigin>,
    parent_session: Option<CoreSessionId>,
}

fn appended_message(event: &EventEnvelope) -> bool {
    event.kind == "user/message"
        && event.surface_op.as_ref().and_then(Value::as_str) == Some("append")
}

/// `from` and the standalone events that follow it.
fn through_tail(events: &[EventEnvelope], from: usize) -> usize {
    let ends = |event: &EventEnvelope| {
        matches!(
            event.kind.as_str(),
            "turn/start" | "step/start" | "agent/inbox/spliced"
        ) || appended_message(event)
    };
    from + events[from + 1..]
        .iter()
        .take_while(|event| !ends(event))
        .count()
}

fn before_message(events: &[EventEnvelope], message_id: &str) -> Option<usize> {
    let message = events.iter().position(|event| {
        event.kind == "user/message"
            && event.data.get("id").and_then(Value::as_str) == Some(message_id)
    })?;
    let before = &events[..message];
    let turn = before
        .iter()
        .rposition(|event| event.kind == "turn/start")?;
    // A message after its turn ended, such as a compaction's, belongs to none.
    if before[turn..].iter().any(|event| event.kind == "turn/end") {
        return None;
    }
    let step = turn
        + before[turn..]
            .iter()
            .rposition(|event| event.kind == "step/start")?;
    // What a step adds after its input, such as the runtime context.
    let snapshot = |event: &EventEnvelope| {
        event.kind == "user/message"
            && event
                .data
                .get("source")
                .and_then(|source| source.get("form"))
                .and_then(Value::as_str)
                == Some("snapshot")
    };
    let same_step = (step + 1..message)
        .filter(|&index| !snapshot(&events[index]))
        .collect::<Vec<_>>();
    if same_step
        .iter()
        .any(|&index| events[index].kind == "user/message")
    {
        return same_step.last().copied();
    }
    let completed = before[turn..step]
        .iter()
        .rposition(|event| event.kind == "step/end")
        .map(|index| turn + index)
        .or_else(|| {
            before[..turn]
                .iter()
                .rposition(|event| event.kind == "turn/end")
        })?;
    Some(through_tail(events, completed))
}

fn boundary(events: &[EventEnvelope], cut: &ForkCut) -> Option<usize> {
    match cut {
        ForkCut::Exact { seq } => usize::try_from(*seq).ok().filter(|&index| {
            events
                .get(index)
                .is_some_and(|event| event.seq.get() == *seq)
        }),
        ForkCut::LatestCompletedTurn => {
            let end = events.iter().rposition(|event| event.kind == "turn/end")?;
            Some(through_tail(events, end))
        }
        ForkCut::LatestStarted => events
            .iter()
            .any(|event| event.kind == "turn/start")
            .then(|| events.len() - 1),
        ForkCut::MessageBefore { message_id } => before_message(events, message_id),
    }
}

fn unavailable(source: &str, events: &[EventEnvelope], cut: &ForkCut) -> String {
    match cut {
        ForkCut::Exact { seq } => {
            let last = events
                .last()
                .map_or_else(|| "none".to_owned(), |event| event.seq.get().to_string());
            format!("event {seq} does not exist in session \"{source}\" (last seq: {last})")
        }
        ForkCut::LatestCompletedTurn => {
            format!("session \"{source}\" has no completed turn to fork from")
        }
        ForkCut::LatestStarted => format!("session \"{source}\" has no started turn to fork from"),
        ForkCut::MessageBefore { message_id } => {
            format!("session \"{source}\" has no stored cut before message \"{message_id}\"")
        }
    }
}

/// Refuse a history whose JSON text is longer than `limit`, without building it.
fn within(events: &[EventEnvelope], limit: u64) -> bool {
    struct Count(u64, u64);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len() as u64;
            if self.0 > self.1 {
                return Err(std::io::Error::other("too long"));
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(Count(0, limit), events).is_ok()
}

fn preset_of(header: &CoreSessionHeader, events: &[EventEnvelope]) -> Option<String> {
    let selected = events
        .iter()
        .rev()
        .filter(|event| event.kind == "agent-preset/selected");
    selected
        .filter_map(|event| event.data.get("agentPreset").and_then(Value::as_str))
        .next()
        .map(str::to_owned)
        .or_else(|| header.agent_preset.clone())
}

impl BrowserBackend {
    /// One step of a plugin's fork.
    pub(super) async fn plugin_fork(
        &self,
        step: &str,
        request: Value,
    ) -> Result<Value, RemoteFailure> {
        let session_id = request["sessionId"]
            .as_str()
            .ok_or_else(|| failure("gateway/bad-request", "a fork names its source"))?;
        match step {
            "forkSource" => self.fork_source(session_id).await,
            "forkSession" => self.fork_store(session_id, &request, MAX_FORK_BYTES).await,
            "forkPublish" => {
                let child = request["childId"]
                    .as_str()
                    .ok_or_else(|| failure("gateway/bad-request", "a fork names its child"))?;
                self.fork_publish(session_id, child).await
            }
            other => Err(failure(
                "gateway/bad-request",
                format!("unknown fork step {other}"),
            )),
        }
    }

    /// What a planner reads of the source. The events stay here.
    async fn fork_source(&self, session_id: &str) -> Result<Value, RemoteFailure> {
        self.refuse_trashed(session_id).await?;
        let (header, inherited, count, preset) = self.with_session(session_id, |header, events| {
            (header.clone(), find_inherited_event_count(events), events.len(), preset_of(header, events))
        }).await?;
        let live = self
            .runtime
            .materialized_session(&CoreSessionId::from(session_id))
            .is_some();
        let request = SessionProjectionsRequest {
            session_id: session_id.into(),
        };
        let projections = self.session_projections(request).await?;
        Ok(json!({
            "source": if live { "live" } else { "prepared" },
            "header": header,
            "inheritedEventCount": inherited,
            "eventCount": count,
            "agentPreset": preset,
            "projections": { "asOfSeq": projections["asOfSeq"], "values": projections["values"] },
        }))
    }

    /// Store the child of one cut. The source is only read.
    async fn fork_store(
        &self,
        session_id: &str,
        request: &Value,
        limit: u64,
    ) -> Result<Value, RemoteFailure> {
        let cut = ForkCut::deserialize(&request["cut"]).map_err(|error| {
            failure("gateway/bad-request", format!("invalid fork cut: {error}"))
        })?;
        let meta = Option::<ForkMeta>::deserialize(&request["meta"])
            .map_err(|error| failure("gateway/bad-request", format!("invalid fork meta: {error}")))?
            .unwrap_or_default();
        let _one = FORKING.lock().await;
        self.refuse_trashed(session_id).await?;
        let (source, events) = self.read_session(session_id).await?;
        let details = || json!({ "sessionId": session_id });
        let Some(last) = boundary(&events, &cut) else {
            let message = unavailable(session_id, &events, &cut);
            return Err(failure_with_details(
                "session/fork-unavailable",
                message,
                details(),
            ));
        };
        if !off_worker(|| within(&events[..=last], limit)) {
            let message = format!(
                "session \"{session_id}\" is too long to fork: more than {} MB of history",
                limit / (1024 * 1024)
            );
            return Err(failure_with_details(
                "session/fork-unavailable",
                message,
                details(),
            ));
        }
        let internal = |error: String| {
            failure(
                "gateway/internal",
                format!("failed to fork session \"{session_id}\": {error}"),
            )
        };
        let seed = build_fork_seed_events(&events, last as u64)
            .map_err(|error| internal(error.to_string()))?;
        let inherited = dsh_core::ids::SessionLogOffset::try_from(last as u64 + 1)
            .map_err(|error| internal(error.to_string()))?;
        drop(events);

        let mut header = CoreSessionHeader::new(
            format!("session-{}", uuid::Uuid::new_v4()).into(),
            now_ms().max(0) as u64,
        );
        header.is_seeded = true;
        header.cwd = source.cwd.clone();
        header.parent_session = meta.parent_session;
        header.origin = meta.origin;
        header.agent_preset = request["agentPreset"].as_str().map(str::to_owned);
        let options = SessionPersistenceCreateOptions {
            inherited_event_count: Some(inherited),
            parent_source: Some(ParentForkSource {
                session_id: CoreSessionId::from(session_id),
                end_seq: inherited,
                events: seed,
            }),
        };
        let handle = self
            .persistence
            .create(header.clone(), options)
            .await
            .map_err(|error| internal(error.to_string()))?;
        handle
            .close()
            .await
            .map_err(|error| internal(error.to_string()))?;
        Ok(json!({ "header": header, "inheritedEventCount": inherited }))
    }

    /// Put the composed child into its source's Workspace and into the lists.
    async fn fork_publish(&self, source_id: &str, child_id: &str) -> Result<Value, RemoteFailure> {
        let child = CoreSessionId::from(child_id);
        let Some(session) = self.runtime.materialized_session(&child) else {
            return Err(failure(
                "session/not-found",
                format!("session \"{child_id}\" not found"),
            ));
        };
        self.catalog.add_live(workspace_header(&session.header()));
        // The source's own Workspace; a subagent has its creator's.
        let mut owner = source_id.to_owned();
        let mut seen = HashSet::new();
        let workspace = loop {
            let found = self.workspace.list().into_iter().find(|workspace| {
                workspace
                    .session_ids()
                    .iter()
                    .any(|id| id.as_str() == owner)
            });
            if found.is_some() || !seen.insert(owner.clone()) {
                break found;
            }
            match self.session_header(&owner).await {
                Ok(header) if header.origin == Some(CoreOrigin::Subagent) => {
                    match header.parent_session {
                        Some(parent) => owner = parent.as_str().to_owned(),
                        None => break None,
                    }
                }
                _ => break None,
            }
        };
        let mut attached = Ok(());
        if let Some(workspace) = workspace {
            let _mutation = self.workspace_mutations.lock().await;
            attached = workspace.attach_session(child_id.to_owned()).await.map_err(|error| {
                let message = format!(
                    "session \"{child_id}\" was forked but could not attach to workspace \"{}\": {error}",
                    workspace.id.as_str()
                );
                let details = json!({ "sessionId": child_id, "workspaceId": workspace.id.as_str() });
                failure_with_details("session/workspace-attach-failed", message, details)
            });
            self.emit_workspace_upsert(&workspace);
        }
        self.emit_session_added(&session);
        attached?;
        Ok(json!({ "sessionId": child_id }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(seq: u64, kind: &str, data: Value) -> EventEnvelope {
        EventEnvelope {
            kind: kind.into(),
            seq: SessionSeq::try_from(seq).unwrap(),
            time: 1,
            data: data.into(),
            surface_op: (kind == "user/message").then(|| json!("append")),
            source_event_seqs: None,
            ignorable: None,
        }
    }

    fn said(id: &str) -> Value {
        json!({ "id": id, "content": [{ "type": "text", "text": id }], "source": { "kind": "user" } })
    }

    /// A finished turn with two steps, then a turn that only began.
    fn log() -> Vec<EventEnvelope> {
        let entries = [
            ("turn/start", json!({ "turn": 1 })),
            ("step/start", json!({ "turn": 1, "step": 1 })),
            ("user/message", said("first")),
            ("step/end", json!({ "turn": 1, "step": 1 })),
            ("step/start", json!({ "turn": 1, "step": 2 })),
            ("user/message", said("second")),
            ("step/end", json!({ "turn": 1, "step": 2 })),
            (
                "turn/end",
                json!({ "turn": 1, "reason": { "kind": "completed" } }),
            ),
            (
                "session/title",
                json!({ "title": "named", "messageSeqs": [], "source": { "kind": "user" } }),
            ),
            ("step/start", json!({ "turn": 2, "step": 1 })),
        ];
        let numbered = entries.into_iter().enumerate();
        numbered
            .map(|(seq, (kind, data))| event(seq as u64, kind, data))
            .collect()
    }

    #[test]
    fn the_four_cuts_end_where_the_original_ends_them() {
        let events = log();
        let at = |cut: Value| boundary(&events, &ForkCut::deserialize(&cut).unwrap());
        assert_eq!(
            at(json!({ "kind": "latest-completed-turn" })),
            Some(8),
            "ends before the next step"
        );
        assert_eq!(at(json!({ "kind": "latest-started" })), Some(9));
        assert_eq!(at(json!({ "kind": "exact", "seq": 3 })), Some(3));
        assert_eq!(at(json!({ "kind": "exact", "seq": 10 })), None);
        // The first message of a later step keeps the steps before it.
        assert_eq!(
            at(json!({ "kind": "message-before", "messageId": "second" })),
            Some(3)
        );
        // Nothing was completed before the first message of all.
        assert_eq!(
            at(json!({ "kind": "message-before", "messageId": "first" })),
            None
        );
        let refusal = unavailable("s", &events, &ForkCut::Exact { seq: 10 });
        assert_eq!(
            refusal,
            "event 10 does not exist in session \"s\" (last seq: 9)"
        );
    }

    /// Every file of the chat's folder with its bytes.
    async fn files(backend: &BrowserBackend, id: &str) -> Vec<(PathBuf, Vec<u8>)> {
        let listed = backend.persistence.list().await.unwrap();
        let snapshot = listed
            .into_iter()
            .find(|snapshot| snapshot.header.id.as_str() == id)
            .unwrap();
        let folder = PathBuf::from(snapshot.location.unwrap().path)
            .parent()
            .unwrap()
            .to_owned();
        let mut found: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| (path.clone(), std::fs::read(&path).unwrap()))
            .collect();
        found.sort();
        found
    }

    async fn source() -> (Arc<BrowserBackend>, PathBuf) {
        let root = std::env::temp_dir().join(format!("dsh-plugin-fork-{}", uuid::Uuid::new_v4()));
        let backend = BrowserBackend::open(&root).await.unwrap();
        let mut header = CoreSessionHeader::new("source".into(), 1);
        header.cwd = Some(std::env::temp_dir().display().to_string());
        let handle = backend
            .persistence
            .create(header, SessionPersistenceCreateOptions::default())
            .await
            .unwrap();
        handle.append(&log()).await.unwrap();
        handle.close().await.unwrap();
        (backend, root)
    }

    #[tokio::test]
    async fn a_fork_leaves_its_source_as_it_was_and_outlives_it() {
        let (backend, root) = source().await;
        let before = files(&backend, "source").await;
        let request = json!({
            "sessionId": "source",
            "cut": { "kind": "latest-completed-turn" },
            "meta": { "origin": "side", "parentSession": "source" },
        });
        let stored = backend.plugin_fork("forkSession", request).await.unwrap();
        let child = stored["header"]["id"].as_str().unwrap().to_owned();
        assert_eq!(stored["header"]["origin"], "side");
        assert_eq!(stored["header"]["parentSession"], "source");
        assert_eq!(stored["inheritedEventCount"], 9);
        assert_eq!(files(&backend, "source").await, before);

        backend
            .persistence
            .delete_session(&"source".into())
            .await
            .unwrap();
        let (_, events) = backend.read_session(&child).await.unwrap();
        assert_eq!(events[..9], log()[..9]);
        assert_eq!(events[9].kind, "session/end-seed");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_history_over_the_limit_is_refused_and_nothing_is_stored() {
        let (backend, root) = source().await;
        let request = json!({ "sessionId": "source", "cut": { "kind": "latest-started" } });
        let refused = backend
            .fork_store("source", &request, 100)
            .await
            .unwrap_err();
        assert_eq!(refused.code, "session/fork-unavailable");
        assert!(
            refused.message.contains("too long to fork"),
            "{}",
            refused.message
        );
        assert_eq!(backend.persistence.list().await.unwrap().len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }
}
