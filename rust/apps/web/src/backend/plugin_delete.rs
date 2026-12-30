//! `workspaceRegistry.deleteSession` of plugins: a chat is deleted for good,
//! with its subagents and side conversations. Forks and rewound copies stay.
//! The person's own delete still moves a chat to the trash.
use super::*;
use dsh_cordis::js_bridge::{JS_BRIDGE_SERVICE_KEY, JsBridge, JsCompatFacade};

/// How long the plugins get to let go of the chats before nothing is deleted.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(3);
const STOP_EVENT: &str = "workspace/session-stop";

/// Why nothing, or not everything, was deleted: the error name plugins know,
/// and the message.
#[derive(Debug)]
pub(super) struct Refusal {
    pub(super) name: &'static str,
    pub(super) message: String,
}

impl Refusal {
    fn unknown(id: &str) -> Self {
        Self {
            name: "WorkspaceUnknownSessionError",
            message: format!(
                "cannot delete session '{id}': live sessions and session persistence hold no such session"
            ),
        }
    }

    fn failed(id: &str, remaining: &[String], cause: &str) -> Self {
        let remaining = remaining.join(", ");
        Self {
            name: "WorkspaceSessionDeleteFailedError",
            message: format!(
                "deleting session '{id}' failed; session(s) {remaining} still exist: {cause}"
            ),
        }
    }
}

/// `root` and every subagent and side conversation below it, root first, then
/// breadth first.
fn deletion_set(root: &str, headers: &HashMap<String, CoreSessionHeader>) -> Vec<String> {
    let mut children: HashMap<&str, Vec<&CoreSessionHeader>> = HashMap::new();
    for header in headers.values() {
        if matches!(header.origin, Some(CoreOrigin::Subagent | CoreOrigin::Side))
            && let Some(parent) = &header.parent_session
        {
            children.entry(parent.as_str()).or_default().push(header);
        }
    }
    let mut set = vec![root.to_owned()];
    let mut seen = HashSet::from([root.to_owned()]);
    let mut next = 0;
    while let Some(parent) = set.get(next).cloned() {
        next += 1;
        let mut found = children.remove(parent.as_str()).unwrap_or_default();
        found.sort_by(|a, b| (a.created_at, a.id.as_str()).cmp(&(b.created_at, b.id.as_str())));
        for child in found {
            if seen.insert(child.id.as_str().to_owned()) {
                set.push(child.id.as_str().to_owned());
            }
        }
    }
    set
}

impl BrowserBackend {
    /// Tell plugins which chats are gone for good. Nobody waits for them.
    pub(super) fn announce_deleted(&self, ids: &[String]) {
        const EVENT: &str = "workspace/session-deleted";
        if ids.is_empty() {
            return;
        }
        let args = vec![json!({ "sessionIds": ids })];
        if let Err(error) = self.emit_host_event(EVENT, args.clone()) {
            tracing::warn!("{EVENT} listener failed: {error}");
        }
        let worker = self
            .settings
            .profile_service::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .filter(|worker| worker.bridge().listens_to(EVENT));
        if let Some(worker) = worker {
            tokio::spawn(async move {
                worker
                    .bridge()
                    .push_event("host/event", json!({ "name": EVENT, "args": args }))
                    .await;
            });
        }
    }

    /// The deletion set of `id`, if a plugin may delete that chat.
    async fn deletable(
        &self,
        id: &str,
    ) -> Result<(Vec<String>, HashMap<String, CoreSessionHeader>), Refusal> {
        // Only ids the store lists go any further, so no other text of a plugin
        // ever becomes part of a path.
        let headers = self
            .persistence
            .list()
            .await
            .map_err(|error| Refusal::failed(id, &[id.to_owned()], &error.to_string()))?
            .into_iter()
            .map(|snapshot| (snapshot.header.id.as_str().to_owned(), snapshot.header))
            .collect::<HashMap<_, _>>();
        let Some(root) = headers.get(id) else {
            return Err(Refusal::unknown(id));
        };
        let created_by_another = root.origin == Some(CoreOrigin::Subagent)
            && root
                .parent_session
                .as_ref()
                .is_some_and(|parent| headers.contains_key(parent.as_str()));
        if created_by_another {
            return Err(Refusal {
                name: "WorkspaceSessionDeleteOriginError",
                message: format!(
                    "cannot delete session '{id}': a subagent session is deleted only with the session that created it"
                ),
            });
        }
        Ok((deletion_set(id, &headers), headers))
    }

    /// Ask the plugins once to stop their work for all of `set`.
    async fn release_for_deletion(&self, id: &str, set: &[String]) -> Result<(), Refusal> {
        let Some(worker) = self
            .settings
            .profile_service::<JsCompatFacade>(JS_BRIDGE_SERVICE_KEY)
            .filter(|worker| worker.bridge().listens_to(STOP_EVENT))
        else {
            return Ok(());
        };
        let request = json!({ "sessionId": id, "sessionIds": set });
        // A listener that takes too long goes on; only this call gives up.
        let asked = tokio::spawn(async move {
            worker
                .bridge()
                .invoke_waterfall(
                    &format!("{STOP_EVENT}:{}", uuid::Uuid::new_v4()),
                    STOP_EVENT,
                    request,
                    Value::Null,
                    None,
                )
                .await
                .map(drop)
                .map_err(|error| error.to_string())
        });
        match tokio::time::timeout(RELEASE_TIMEOUT, asked).await {
            Err(_) => Err(Refusal {
                name: "WorkspaceSessionReleaseTimeoutError",
                message: format!(
                    "cannot delete session '{id}': releasing session(s) {} did not finish within {} ms",
                    set.join(", "),
                    RELEASE_TIMEOUT.as_millis()
                ),
            }),
            Ok(Ok(Err(error))) => {
                tracing::warn!("stopping deleted session \"{id}\" failed: {error}");
                Ok(())
            }
            Ok(_) => Ok(()),
        }
    }

    /// Delete `id` for good. Answers the deleted ids, `id` first.
    pub(super) async fn delete_for_plugin(&self, id: &str) -> Result<Vec<String>, Refusal> {
        let (set, _) = self.deletable(id).await?;
        self.release_for_deletion(id, &set).await?;
        let mut gone = Vec::new();
        let outcome = self.delete_released(id, &mut gone).await;
        self.announce_deleted(&gone);
        outcome
    }

    async fn delete_released(
        &self,
        id: &str,
        gone: &mut Vec<String>,
    ) -> Result<Vec<String>, Refusal> {
        let _create_guard = self.session_create_lock.lock().await;
        let _mutation = self.workspace_mutations.lock().await;
        // Read again: chats may have started meanwhile.
        let (set, headers) = self.deletable(id).await?;
        // A purge takes its subagents along but no side conversation, so each of
        // those is purged first, the deepest one before the others.
        let is_side = |member: &String| {
            headers
                .get(member)
                .is_some_and(|header| header.origin == Some(CoreOrigin::Side))
        };
        let heads = set
            .iter()
            .rev()
            .filter(|member| member.as_str() == id || is_side(member))
            .collect::<Vec<_>>();
        for head in heads {
            let was_trashed = self.trash.contains(head);
            if !was_trashed {
                self.trash
                    .insert(std::slice::from_ref(head), now_ms())
                    .map_err(|error| Refusal::failed(id, &set, &error.to_string()))?;
            }
            if let Err(error) = self.purge_locked(head, gone).await {
                // What still exists goes back to where it was, not to the trash,
                // which would delete it later.
                let stored = self
                    .persistence
                    .has_stored_jsonl(&head.as_str().into())
                    .await;
                if !was_trashed && !matches!(stored, Ok(false)) {
                    if let Err(error) = self.trash.remove(std::slice::from_ref(head)) {
                        tracing::warn!(
                            "taking session \"{head}\" out of the trash failed: {error}"
                        );
                    }
                    self.emit_workspaces_containing(std::slice::from_ref(head));
                }
                let remaining = set
                    .iter()
                    .filter(|member| !gone.contains(member))
                    .cloned()
                    .collect::<Vec<_>>();
                return Err(Refusal::failed(id, &remaining, &error.message));
            }
        }
        Ok(set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_session_session_persistence::{SessionPersistence, SessionPersistenceCreateOptions};

    fn title(text: &str) -> EventEnvelope {
        EventEnvelope {
            kind: "session/title".into(),
            seq: dsh_core::ids::SessionSeq::try_from(0).unwrap(),
            time: 1,
            data: json!({ "title": text, "messageSeqs": [], "source": { "kind": "user" } }).into(),
            surface_op: None,
            source_event_seqs: None,
            ignorable: None,
        }
    }

    /// Store a chat with one event, as `origin` of `parent`.
    async fn store(
        backend: &BrowserBackend,
        id: &str,
        origin: Option<CoreOrigin>,
        parent: Option<&str>,
    ) {
        let mut header = CoreSessionHeader::new(id.into(), 1);
        header.cwd = Some(std::env::temp_dir().display().to_string());
        header.origin = origin;
        header.parent_session = parent.map(CoreSessionId::from);
        let handle = backend
            .persistence
            .create(header, SessionPersistenceCreateOptions::default())
            .await
            .unwrap();
        handle.append(&[title(id)]).await.unwrap();
        handle.close().await.unwrap();
    }

    async fn backend() -> (Arc<BrowserBackend>, PathBuf) {
        let root = std::env::temp_dir().join(format!("dsh-plugin-delete-{}", uuid::Uuid::new_v4()));
        (BrowserBackend::open(&root).await.unwrap(), root)
    }

    async fn stored(backend: &BrowserBackend, id: &str) -> bool {
        backend
            .persistence
            .has_stored_jsonl(&id.into())
            .await
            .unwrap()
    }

    async fn folder(backend: &BrowserBackend, id: &str) -> PathBuf {
        let listed = backend.persistence.list().await.unwrap();
        let snapshot = listed
            .into_iter()
            .find(|snapshot| snapshot.header.id.as_str() == id)
            .unwrap();
        PathBuf::from(snapshot.location.unwrap().path)
            .parent()
            .unwrap()
            .to_owned()
    }

    #[tokio::test]
    async fn a_plugin_deletes_a_chat_with_what_it_started_and_keeps_its_forks() {
        let (backend, root) = backend().await;
        store(&backend, "chat", None, None).await;
        store(&backend, "helper", Some(CoreOrigin::Subagent), Some("chat")).await;
        store(&backend, "aside", Some(CoreOrigin::Side), Some("chat")).await;
        store(
            &backend,
            "aside-helper",
            Some(CoreOrigin::Subagent),
            Some("aside"),
        )
        .await;
        store(&backend, "fork", None, Some("chat")).await;
        store(&backend, "rewound", Some(CoreOrigin::Rewind), Some("chat")).await;

        let deleted = backend.delete_for_plugin("chat").await.unwrap();
        assert_eq!(deleted[0], "chat");
        let mut deleted = deleted;
        deleted.sort();
        assert_eq!(deleted, ["aside", "aside-helper", "chat", "helper"]);
        for id in ["chat", "helper", "aside", "aside-helper"] {
            assert!(!stored(&backend, id).await, "{id}");
            assert!(!backend.trash.contains(id), "{id}");
        }
        for id in ["fork", "rewound"] {
            assert!(backend.read_session(id).await.is_ok(), "{id}");
        }
        // A second time there is nothing to delete.
        let again = backend.delete_for_plugin("chat").await.unwrap_err();
        assert_eq!(again.name, "WorkspaceUnknownSessionError");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn one_announcement_names_the_chats_that_are_gone_and_none_for_the_trash() {
        let (backend, root) = backend().await;
        let bus = Arc::new(WebHostEventBus::default());
        backend.install_host_event_bus(bus.clone());
        let heard = Arc::new(SyncMutex::new(Vec::<Value>::new()));
        let told = heard.clone();
        let _listening = bus.on_emit(
            "workspace/session-deleted",
            Arc::new(move |args: Vec<Value>| {
                told.lock().unwrap().extend(args);
                Ok(())
            }),
        );
        for id in ["chat", "other"] {
            store(&backend, id, None, None).await;
        }
        store(&backend, "aside", Some(CoreOrigin::Side), Some("chat")).await;
        backend
            .session_delete(SessionDeleteRequest {
                session_id: "other".into(),
            })
            .await
            .unwrap();
        assert!(
            heard.lock().unwrap().is_empty(),
            "a chat in the trash is not gone"
        );

        backend.delete_for_plugin("chat").await.unwrap();
        assert_eq!(
            *heard.lock().unwrap(),
            [json!({ "sessionIds": ["aside", "chat"] })]
        );
        // The trash page deletes for good as well.
        backend
            .session_purge(SessionDeleteRequest {
                session_id: "other".into(),
            })
            .await
            .unwrap();
        assert_eq!(heard.lock().unwrap()[1], json!({ "sessionIds": ["other"] }));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_subagent_is_deleted_only_with_its_creator_while_that_exists() {
        let (backend, root) = backend().await;
        store(&backend, "chat", None, None).await;
        store(&backend, "helper", Some(CoreOrigin::Subagent), Some("chat")).await;
        store(
            &backend,
            "orphan",
            Some(CoreOrigin::Subagent),
            Some("no-such-chat"),
        )
        .await;

        let refused = backend.delete_for_plugin("helper").await.unwrap_err();
        assert_eq!(refused.name, "WorkspaceSessionDeleteOriginError");
        assert!(
            refused
                .message
                .contains("deleted only with the session that created it"),
            "{}",
            refused.message
        );
        assert!(stored(&backend, "helper").await && !backend.trash.contains("helper"));
        assert_eq!(
            backend.delete_for_plugin("orphan").await.unwrap(),
            ["orphan"]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_chat_in_the_trash_and_an_open_one_are_deleted() {
        let (backend, id, root) = super::super::tests::backend_with_session().await;
        backend.session_agents.resolve_agent(&id).await.unwrap();
        store(&backend, "binned", None, None).await;
        backend
            .session_delete(SessionDeleteRequest {
                session_id: "binned".into(),
            })
            .await
            .unwrap();

        assert_eq!(
            backend.delete_for_plugin("binned").await.unwrap(),
            ["binned"]
        );
        assert_eq!(backend.delete_for_plugin(&id).await.unwrap(), [id.clone()]);
        assert!(
            backend
                .agent_host
                .live_registry()
                .get(&CoreSessionId::from(id.as_str()))
                .is_none()
        );
        assert!(!stored(&backend, &id).await && !stored(&backend, "binned").await);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn the_persons_delete_still_only_moves_a_chat_to_the_trash() {
        let (backend, root) = backend().await;
        store(&backend, "chat", None, None).await;
        backend
            .session_delete(SessionDeleteRequest {
                session_id: "chat".into(),
            })
            .await
            .unwrap();
        assert!(stored(&backend, "chat").await && backend.trash.contains("chat"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn nothing_outside_the_chats_folder_is_removed() {
        let (backend, root) = backend().await;
        let outside = root.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), "mine").unwrap();
        store(&backend, "chat", None, None).await;
        store(&backend, "linked", None, None).await;

        // A link inside the folder goes, what it points to stays.
        std::os::unix::fs::symlink(&outside, folder(&backend, "chat").await.join("way-out"))
            .unwrap();
        backend.delete_for_plugin("chat").await.unwrap();
        assert!(outside.join("keep.txt").exists());

        // A chat folder that is itself a link is not a stored chat.
        let linked = folder(&backend, "linked").await;
        let moved = root.join("moved");
        std::fs::rename(&linked, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &linked).unwrap();
        let strange = [
            "linked",
            "",
            ".",
            "..",
            "../outside",
            "/tmp",
            "chat/../../outside",
        ];
        for id in strange {
            let refused = backend.delete_for_plugin(id).await.unwrap_err();
            assert_eq!(refused.name, "WorkspaceUnknownSessionError", "{id:?}");
        }
        assert!(outside.join("keep.txt").exists());
        assert!(std::fs::read_dir(&moved).unwrap().next().is_some());
        std::fs::remove_dir_all(root).unwrap();
    }
}
