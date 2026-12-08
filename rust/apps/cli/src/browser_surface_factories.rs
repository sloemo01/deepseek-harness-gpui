use std::sync::Arc;

use dsh_boot_app_boot::units::u093a::{Composition, NativeFactory, Registry};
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

fn browser_surface_package(name: &str) -> bool {
    name.starts_with("@deepseek-ai/dsh-client-ui-")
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

pub fn register_browser_surface_factories(
    composition: &Composition,
    registry: &mut Registry,
) -> usize {
    let mut names = Vec::new();
    for entry in &composition.tree.entries {
        collect_names(entry, &mut names);
    }
    names.sort();
    names.dedup();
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

    #[test]
    fn binds_browser_surface_rows_only() {
        let mut names = Vec::new();
        collect_names(
            &json!([
                {"name":"@deepseek-ai/dsh-client-ui-chat"},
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
