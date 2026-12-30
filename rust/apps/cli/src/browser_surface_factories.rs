use std::{path::Path, sync::Arc};

use dsh_boot_app_boot::units::u093a::{self as app_boot, Composition, NativeFactory, Registry};
use dsh_cordis::{Context, Plugin};
use dsh_prelude::{anyhow::Result, async_trait, serde_json::Value};

struct BrowserSurfaceFactory {
    package: &'static str,
}

impl NativeFactory for BrowserSurfaceFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn defers_config_interpolation(&self) -> bool {
        // The compatibility stub consumes no config; evaluating `!!js` here
        // would only pay bridge and worker startup cost for a discarded value.
        true
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(BrowserSurfacePlugin {
            package: self.package,
        }))
    }
}

struct BrowserSurfacePlugin {
    package: &'static str,
}

#[async_trait]
impl Plugin for BrowserSurfacePlugin {
    fn name(&self) -> &'static str {
        self.package
    }

    async fn apply(&self, _ctx: &Context) -> Result<()> {
        Ok(())
    }
}

/// Screen packages whose main entry is a Host service the native client calls, so the row must run.
const HOST_SERVICE_SCREEN_PACKAGES: [&str; 3] = [
    "@deepseek-ai/dsh-client-ui-connectors",
    "@deepseek-ai/dsh-client-ui-connector-account",
    "@deepseek-ai/dsh-client-ui-worktree",
];

fn browser_surface_package(name: &str) -> bool {
    (name.starts_with("@deepseek-ai/dsh-client-ui-") && !HOST_SERVICE_SCREEN_PACKAGES.contains(&name))
        || matches!(
            name,
            "@deepseek-ai/dsh-client-file-upload"
                | "@deepseek-ai/dsh-client-hmr"
                | "@deepseek-ai/dsh-client-locale"
                | "@deepseek-ai/dsh-client-product-analytics"
                | "@deepseek-ai/dsh-client-resources"
                | "@deepseek-ai/dsh-client-shortcuts"
                | "@deepseek-ai/dsh-cordis-client-runner"
                | "@deepseek-ai/dsh-message-quotes"
        )
}

fn collect_names(value: &Value, names: &mut Vec<String>) {
    match value {
        Value::Array(rows) => {
            for row in rows {
                collect_names(row, names);
            }
        }
        Value::Object(row) => {
            if let Some(name) = row.get("name").and_then(Value::as_str)
                && browser_surface_package(name)
            {
                names.push(name.to_owned());
            }
            for nested in row.values() {
                collect_names(nested, names);
            }
        }
        _ => {}
    }
}

/// Bind a row whose behaviour the desktop Host builds natively outside the
/// plugin runtime to a stub, so its legacy module is not run a second time.
pub fn register_host_served_factory(registry: &mut Registry, package: &'static str) {
    registry.register_default(package, Arc::new(BrowserSurfaceFactory { package }));
}

const FORGE_PANEL: &str = "@deepseek-ai/dsh-experimental-client-ui-forge";
const EXEC_OPTION: &str = "@deepseek-ai/dsh-client-ui-exec-host";
const EXEC_REGISTRY: &str = "@deepseek-ai/dsh-exec-host";
const EXEC_IMPORTS: [&str; 5] = [
    EXEC_OPTION, EXEC_REGISTRY, "@deepseek-ai/dsh-fs-exec-host",
    "@deepseek-ai/dsh-typert-protocol", "@deepseek-ai/dsh-error",
];

fn active(entries: &[Value], package: &str) -> bool {
    entries.iter().any(|entry| {
        entry.get("name").and_then(Value::as_str) == Some(package)
            && entry.get("disabled") != Some(&Value::Bool(true))
    })
}

// Restrict fallback to installation-owned entrypoints. A matching directory
// alone, the application manifest, or an unrelated package's main is not enough.
fn packaged<'a>(install: &Path, rows: impl IntoIterator<Item = &'a str>) -> bool {
    let Some(base) = install.to_str() else { return false };
    let modules = install.join("node_modules");
    modules.join("@deepseek-ai/dsh/package.json").is_file() && rows.into_iter().all(|row| {
        let package = modules.join(row);
        let Some(entry) = app_boot::lazy_recordings::resolve_entry_file(row, Some(base)) else { return false };
        entry.starts_with(&package)
            && std::fs::read(package.join("package.json")).ok()
                .and_then(|bytes| dsh_prelude::serde_json::from_slice::<Value>(&bytes).ok())
                .is_some_and(|manifest| manifest.get("name").and_then(Value::as_str) == Some(row))
    })
}

/// Both launchers must keep the panel and provider registry in the same
/// worker. Incomplete and standalone distributions retain their native ports.
pub fn keep_packaged_forge_together(registry: &mut Registry, install: &Path, entries: &[Value]) {
    let rows = app_boot::port::b13::ROWS;
    if active(entries, FORGE_PANEL) && packaged(install, rows.into_iter().chain([FORGE_PANEL])) {
        registry.block_rows(rows.map(str::to_owned));
    }
}

/// Only the real optional service can offer execution targets. It hides
/// hosts and refuses selection when the tool host service is unavailable.
pub fn register_desktop_surface_factories(entries: &[Value], registry: &mut Registry, install: &Path) -> usize {
    let worker_option = active(entries, EXEC_OPTION) && active(entries, EXEC_REGISTRY)
        && !registry.has_native(EXEC_REGISTRY) && packaged(install, EXEC_IMPORTS);
    register_surfaces(entries, registry, worker_option)
}

pub fn register_browser_surface_factories(
    composition: &Composition,
    registry: &mut Registry,
) -> usize {
    register_surfaces(&composition.tree.entries, registry, false)
}

fn register_surfaces(entries: &[Value], registry: &mut Registry, worker_option: bool) -> usize {
    let mut names = Vec::new();
    for entry in entries {
        collect_names(entry, &mut names);
    }
    names.sort();
    names.dedup();
    if worker_option { names.retain(|name| name != EXEC_OPTION); }
    let count = names.len();
    for name in names {
        let leaked: &'static str = Box::leak(name.into_boxed_str());
        registry.register_default(leaked, Arc::new(BrowserSurfaceFactory { package: leaked }));
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    // Inert files only: registration must not load any worker or SSH code.
    fn installed(root: &Path, name: &str) {
        let dir = root.join("node_modules").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("package.json"), json!({
            "name": name, "exports": {".": {"default": "./index.js"}}
        }).to_string()).unwrap();
        std::fs::write(dir.join("index.js"), "throw Error('must not load');").unwrap();
    }

    #[test]
    fn desktop_exec_option_needs_a_packaged_worker_registry_and_provider() {
        let root = tempfile::tempdir().unwrap();
        let check = |disabled: bool, stub: bool| {
            let entries = [json!({"name":EXEC_REGISTRY,"disabled":disabled}),
                json!({"name":EXEC_OPTION}), json!({"name":"@deepseek-ai/dsh-client-ui-chat"})];
            let mut registry = Registry::default();
            register_desktop_surface_factories(&entries, &mut registry, root.path());
            assert_eq!(registry.has_native(EXEC_OPTION), stub);
            assert!(!registry.has_native(EXEC_REGISTRY));
            assert!(registry.has_native("@deepseek-ai/dsh-client-ui-chat"));
        };
        check(false, true);
        installed(root.path(), "@deepseek-ai/dsh");
        for name in &EXEC_IMPORTS[1..] { installed(root.path(), name); }
        check(false, true);
        installed(root.path(), EXEC_OPTION);
        check(true, true);
        check(false, false);
        std::fs::write(root.path().join("node_modules").join(EXEC_OPTION).join("package.json"),
            r#"{"name":"another-package","main":"./index.js"}"#).unwrap();
        check(false, true);
    }

    #[test]
    fn packaged_forge_keeps_the_worker_panel_and_its_dependencies_together() {
        let root = tempfile::tempdir().unwrap();
        let rows = app_boot::port::b13::ROWS;
        for name in rows.into_iter().chain([FORGE_PANEL, "@deepseek-ai/dsh"]) {
            if name != rows[1] { installed(root.path(), name); }
        }
        let check = |disabled: bool, native: bool| {
            let mut registry = Registry::default();
            keep_packaged_forge_together(&mut registry, root.path(), &[json!({"name":FORGE_PANEL,"disabled":disabled})]);
            app_boot::port::b13::register(&mut registry);
            for row in rows { assert_eq!(registry.has_native(row), native, "{row}"); }
            assert!(!registry.is_blocked("@deepseek-ai/dsh-experimental-worktree"));
        };
        check(false, true);
        installed(root.path(), rows[1]);
        check(true, true);
        check(false, false);
    }

    #[test]
    fn binds_browser_surface_rows_only() {
        let mut names = Vec::new();
        collect_names(
            &json!([
                {"name":"@deepseek-ai/dsh-client-ui-chat"},
                {"name":"@deepseek-ai/dsh-client-ui-connectors"},
                {"name":"@deepseek-ai/dsh-client-ui-connector-account"},
                {"name":"@deepseek-ai/dsh-client-ui-worktree"},
                {"name":"@deepseek-ai/dsh-client-resources"},
                {"name":"@deepseek-ai/dsh-agent"},
                {"name":"@deepseek-ai/dsh-client-modules"}
            ]),
            &mut names,
        );
        names.sort();
        assert_eq!(
            names,
            [
                "@deepseek-ai/dsh-client-resources",
                "@deepseek-ai/dsh-client-ui-chat"
            ]
        );
    }

    #[test]
    fn browser_surface_stubs_do_not_evaluate_unused_config() {
        assert!(BrowserSurfaceFactory {
            package: "@deepseek-ai/dsh-client-ui-chat",
        }
        .defers_config_interpolation());
    }
}
