//! Opt in with `worker_to_forge_query -- --ignored --nocapture`.
//! The endpoint is the existing reader's checked Forge/Session queries and
//! first forgePanel.extensions frame, NOT checkout discovery or UI readiness.

use super::*;

async fn census(bridge: &NodeJsBridge) -> u64 {
    let start = Instant::now();
    let response = bridge.call_worker("idleCensus", json!({})).await.unwrap();
    let us = start.elapsed().as_micros() as u64;
    assert!(response.ok && response.result["pins"].is_array());
    us
}

async fn sample() -> [u64; 8] {
    let f = Fixture::new();
    // Prepare only the same local sources as live_forge_services. Keep file
    // writes and fixture generation outside the worker timings.
    let sources = [
        ("projections.mjs", PROJECTIONS.to_owned()),
        (
            "forge.mts",
            host(
                source!("forge/src/index.ts"),
                "const changeRequestKey = ref => JSON.stringify(ref);",
            ),
        ),
        (
            "forge-session.mts",
            host(source!("forge-session/src/index.ts"), SESSION),
        ),
        ("panel.mts", panel()),
        ("provider.mjs", PLUGIN.to_owned()),
        ("reader.mjs", READER.to_owned()),
    ];
    let specs = sources.map(|(file, source)| {
        let path = f.dir.path().join(file);
        fs::write(&path, source).unwrap();
        JsPluginSpec::new(file, path.to_string_lossy().into_owned())
    });
    let mut us = [0; 8];
    assert!(f.bridge.worker.lock().await.is_none());
    us[0] = census(&f.bridge).await; // script cache, spawn, evaluation and first RPC
    us[1] = census(&f.bridge).await;
    let mut active = Vec::new();
    for (duration, spec) in us[2..].iter_mut().zip(&specs) {
        let start = Instant::now();
        let activation = f.bridge.activate_plugin(spec, &f.scope).await.unwrap();
        *duration = start.elapsed().as_micros() as u64;
        active.push(activation.activation_id);
    }
    for id in active.iter().rev() {
        f.dispose(id).await;
    }
    f.bridge.shutdown().await.unwrap();
    us
}

#[tokio::test]
#[ignore = "offline Node timing probe; run explicitly with --ignored --nocapture"]
async fn worker_to_forge_query() {
    const CHILD: &str = "DSH_CORDIS_STARTUP_CHILD";
    let module = module_path!().split_once("::").unwrap().1;
    let name = format!("{module}::worker_to_forge_query");
    if std::env::var(CHILD).as_deref() == Ok(name.as_str()) {
        time::timeout(Duration::from_secs(40), async {
            let cache = cordis_cache_root();
            assert!(!cache.exists());
            let fresh = sample().await;
            assert!(cache.join("worker-scripts").is_dir());
            let reused = sample().await;
            fs::write(
                "samples.json",
                serde_json::to_vec(&[fresh, reused]).unwrap(),
            )
            .unwrap();
        })
        .await
        .expect("worker timing probe stalled");
        return;
    }

    // Unlike isolated(), the child must select an ignored test. Its numeric
    // result doubles as a completion marker even with libtest capture on.
    for pair in 0..5 {
        let home = tempfile::tempdir().unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", &name, "--ignored"])
            .env_clear()
            .env(CHILD, &name)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .current_dir(home.path())
            .kill_on_drop(true);
        for var in ["HOME", "USERPROFILE", "DSH_HOME", "TMPDIR", "TMP", "TEMP"] {
            child.env(var, home.path());
        }
        let status = time::timeout(Duration::from_secs(55), child.status())
            .await
            .expect("isolated worker timing probe stalled")
            .unwrap();
        assert!(status.success());
        let samples: [[u64; 8]; 2] =
            serde_json::from_slice(&fs::read(home.path().join("samples.json")).unwrap()).unwrap();
        for (reuse, us) in samples.into_iter().enumerate() {
            eprintln!(
                "{}",
                json!({
                    "pair": pair, "reuse_cache": reuse, "first_rpc_us": us[0], "warm_rpc_us": us[1],
                    "projections_us": us[2], "forge_us": us[3], "session_us": us[4],
                    "panel_us": us[5], "contributor_us": us[6], "reader_us": us[7]
                })
            );
        }
    }
}
