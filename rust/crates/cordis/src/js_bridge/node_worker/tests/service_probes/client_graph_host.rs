use super::*;

#[tokio::test]
async fn client_graph_reads_the_live_registry_without_sealing_an_early_scan() {
    use dsh_client_modules::units::u137b::{ClientModuleRegistry, WebBootRelease};

    struct Modules(Arc<ClientModuleRegistry>);
    #[dsh_prelude::async_trait]
    impl Plugin for Modules {
        fn name(&self) -> &'static str {
            "fixture-client-modules"
        }
        async fn apply(&self, ctx: &Context) -> dsh_prelude::anyhow::Result<()> {
            ctx.provide("clientModules", self.0.clone())?;
            Ok(())
        }
    }

    let mut runtime = dsh_cordis::Runtime::new();
    let handler = SessionPersistenceBridgeHandler::new(runtime.weak_services());
    let read = || handler.call_sync("clientModules/graph", &json!({})).unwrap();
    assert!(read().is_err());
    let registry = ClientModuleRegistry::new_arc(WebBootRelease {
        version: "fixture".into(),
        commit: None,
    }).unwrap();
    runtime.mount(&Modules(registry.clone())).await.unwrap();
    assert_eq!(read().unwrap(), json!(registry.graph()));
    let scans = Arc::new(AtomicU64::new(0));
    registry.defer_entries({
        let scans = scans.clone();
        move || {
            scans.fetch_add(1, Ordering::Relaxed);
            Vec::new()
        }
    });
    let spoof = json!({"principal": {"kind": "owner"}});
    assert!(handler.call_sync("clientModules/graph", &spoof).unwrap().is_err());
    assert!(handler.call_sync("clientModules/graphFor", &spoof).is_none());
    assert_eq!(scans.load(Ordering::Relaxed), 0);
    assert_eq!(read().unwrap(), json!(registry.graph()));
    assert_eq!(read().unwrap(), json!(registry.graph()));
    assert_eq!(scans.load(Ordering::Relaxed), 1);
    runtime.shutdown().await;
    assert!(read().is_err());
}
