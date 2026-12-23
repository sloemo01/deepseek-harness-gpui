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
