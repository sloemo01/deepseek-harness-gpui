//! `ctx.pluginPackages` for worker plugins: package lookup with the profile's
//! own table, answered at once.
use dsh_cordis::WeakServices;
use dsh_cordis::js_bridge::JsHostServiceHandler;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};

use crate::units::u093d::PluginPackages;

pub(super) struct PluginPackagesBridgeHandler(pub WeakServices);

#[async_trait]
impl JsHostServiceHandler for PluginPackagesBridgeHandler {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let method = service.strip_prefix("pluginPackages/")?;
        let packages = self.0.get::<PluginPackages>("pluginPackages")?;
        let text = |key: &str| params[key].as_str().unwrap_or_default();
        let (specifier, parent) = (text("specifier"), text("parentURL"));
        match method {
            "packageOf" => Some(packages.package_of(specifier, parent).map(|found| json!(found)).map_err(|error| error.to_string())),
            "metaOf" => Some(Ok(json!(packages.meta_of(specifier, parent)))),
            _ => None,
        }
    }
}
