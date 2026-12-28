//! `pluginEvents/follow`: the client packages of a page with their settings,
//! again after every change (oracle `client/hmr/src/plugin-events.ts`).
use super::*;
use dsh_api_gateway::units::u001::types::PrincipalKind;
use dsh_client_modules::units::u137b::{ClientModuleRegistry, Principal};
use tokio::sync::mpsc;

enum Change {
    Graph,
    Rebuilt { id: String, rev: String },
}

/// Takes a listener out of the registry when its stream ends.
struct Leave(Vec<Box<dyn FnOnce() + Send>>);

impl Drop for Leave {
    fn drop(&mut self) {
        self.0.drain(..).for_each(|leave| leave());
    }
}

/// The current graph, then what changes. Only the owner gets the configured
/// settings; any other principal gets the defaults.
fn follow(registry: Arc<ClientModuleRegistry>, principal: Principal) -> impl futures::Stream<Item = Value> + Send {
    // Listens before the first graph is read, also when that is polled later.
    let (sender, mut changes) = mpsc::unbounded_channel();
    let rebuilt = sender.clone();
    let leave = Leave(vec![
        Box::new(registry.on_graph_changed(move || drop(sender.send(Change::Graph)))),
        Box::new(registry.on_rebuilt(move |id, rev| {
            drop(rebuilt.send(Change::Rebuilt { id: id.to_owned(), rev: rev.to_owned() }));
        })),
    ]);
    stream! {
        let _leave = leave;
        let mut sent = registry.graph_for(Some(&principal));
        yield json!({ "type": "baseline", "graph": sent });
        while let Some(change) = changes.recv().await {
            match change {
                Change::Rebuilt { id, rev } => yield json!({ "type": "rebuilt", "id": id, "rev": rev }),
                Change::Graph => {
                    let graph = registry.graph_for(Some(&principal));
                    if graph != sent {
                        sent = graph;
                        yield json!({ "type": "graph", "graph": sent });
                    }
                }
            }
        }
    }
}

/// `connected` runs with every page that begins to follow.
pub(super) fn register(
    dispatcher: &mut TypertGatewayDispatcher,
    services: dsh_cordis::WeakServices,
    connected: Arc<dyn Fn() + Send + Sync>,
) {
    register_stream(dispatcher, "pluginEvents", "follow", vec![], {
        Arc::new(move |_, invocation| {
            connected();
            let services = services.clone();
            Box::pin(async move {
                let registry = services
                    .get::<ClientModuleRegistry>("clientModules")
                    .ok_or_else(|| failure("gateway/service-unavailable", "clientModules is not active"))?;
                registry.activate_deferred_entries().await;
                let kind = match invocation.peer.principal.kind {
                    PrincipalKind::Owner => "owner",
                    PrincipalKind::Guest => "guest",
                    PrincipalKind::Agent => "agent",
                };
                Ok(follow(registry, Principal { kind: kind.to_owned() })
                    .take_until(async move { invocation.signal.wait().await })
                    .map(|frame| Ok(Some(frame)))
                    .boxed())
            })
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_client_modules::units::u137b::{LoaderEntrySnapshot, release_for_version};

    /// A package with a page part, as the loader reports it.
    fn package(root: &Path, id: &str) {
        let directory = root.join("node_modules").join(id);
        std::fs::create_dir_all(&directory).unwrap();
        let manifest = json!({
            "name": id, "version": "1.0.0", "exports": { "./client": "./client.js" },
            "dsh": { "client": { "platform": "web" } },
        });
        std::fs::write(directory.join("package.json"), manifest.to_string()).unwrap();
        std::fs::write(directory.join("client.js"), "").unwrap();
    }

    #[tokio::test]
    async fn a_page_hears_of_changed_settings_and_only_the_owner_gets_them() {
        let root = std::env::temp_dir().join(format!("dsh-plugin-events-{}", uuid::Uuid::new_v4()));
        package(&root, "plug");
        let registry = ClientModuleRegistry::new_arc(release_for_version("0.0.0-test")).unwrap();
        registry
            .activate_entries(&[LoaderEntrySnapshot {
                name: "plug".to_owned(),
                base_url: url::Url::from_directory_path(&root).unwrap().to_string(),
                disabled: false,
                has_fiber: true,
                module_path: None,
            }])
            .unwrap();
        let values = |text: &str| Some([("greeting".to_owned(), json!(text))].into());
        let publisher = registry.synced_config_publisher();
        assert!(publisher.publish("plug", values("mine"), values("hello")));

        let follow = |kind: &str| Box::pin(follow(registry.clone(), Principal { kind: kind.to_owned() }));
        let (mut owner, mut guest) = (follow("owner"), follow("guest"));
        // Before anyone reads: the stream already listens.
        assert!(publisher.publish("plug", values("new"), values("hello")));
        let first = owner.next().await.unwrap();
        assert_eq!(first["type"], "baseline");
        assert_eq!(first["graph"]["entries"][0]["config"], json!({ "greeting": "new" }));
        assert_eq!(guest.next().await.unwrap()["graph"]["entries"][0]["config"], json!({ "greeting": "hello" }));

        assert!(publisher.publish("plug", values("newer"), values("hello")));
        let next = owner.next().await.unwrap();
        assert_eq!((&next["type"], &next["graph"]["entries"][0]["config"]), (&json!("graph"), &json!({ "greeting": "newer" })));
        // The guest hears of a new revision too, with the defaults as before.
        let next = guest.next().await.unwrap();
        assert_eq!((&next["type"], &next["graph"]["entries"][0]["config"]), (&json!("graph"), &json!({ "greeting": "hello" })));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
