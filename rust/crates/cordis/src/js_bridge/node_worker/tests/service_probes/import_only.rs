use super::*;

/// A package whose `exports` names only `import` loads as in rc.4, which
/// imports its plugins. `require` finds no such package.
#[tokio::test]
async fn a_package_exported_for_import_only_loads() {
    let directory = probe_dir("import-only");
    let package = directory.join("node_modules/import-only");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("package.json"),
        r#"{ "name": "import-only", "type": "module", "exports": { ".": { "types": "./index.d.ts", "import": "./index.js" } } }"#,
    )
    .unwrap();
    fs::write(package.join("index.js"), "export function apply(ctx) { ctx.provide('importOnly', { answer: 42 }); }").unwrap();
    let bridge = NodeJsBridge::default();
    let spec = JsPluginSpec::new("import-only", "import-only")
        .with_base_url(directory.to_string_lossy().into_owned());
    let activation = bridge.activate_plugin(&spec, &EvalScope::new()).await.unwrap();
    assert_eq!(activation.provided_services["importOnly"]["answer"], 42);
    bridge.shutdown().await.unwrap();
    fs::remove_dir_all(directory).unwrap();
}

/// A service that is a plain object may keep its plugin's context. Only its own
/// data is copied for the Host, not everything the context leads to.
#[tokio::test]
async fn a_service_with_its_context_is_copied_without_it() {
    let dir = probe_dir("service-with-context");
    let source = r#"
export function apply(ctx) {
  ctx.provide('own', { name: 'own', ctx, read() { return this.ctx.get('data'); } });
  ctx.plugin((child) => { child.provide('nested', { name: 'nested', ctx: child }); });
  ctx.provide('derived', [ctx.extend({ part: 1 }), ctx.isolate('own')]);
}
"#;
    fs::write(dir.join("keeper.mjs"), source).unwrap();
    let bridge = NodeJsBridge::default();
    let spec = JsPluginSpec::new("keeper", "./keeper.mjs").with_base_url(dir.to_string_lossy().into_owned());
    let activation = bridge.activate_plugin(&spec, &EvalScope::new()).await.unwrap();
    let copied = ["own", "nested", "derived"].map(|name| activation.provided_services.get(name).cloned());
    assert_eq!(
        copied,
        [
            Some(json!({"name": "own", "ctx": null})),
            Some(json!({"name": "nested", "ctx": null})),
            Some(json!([null, null])),
        ]
    );
    bridge.shutdown().await;
    fs::remove_dir_all(&dir).ok();
}
