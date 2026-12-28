//! The settings the parts of the original's page start with, for the rows DSH
//! runs itself. The plugin process hands over those of the plugins it runs
//! (`cordis/src/js_bridge/page_config.js`).
use super::*;
use dsh_client_modules::units::u137b::{ClientModuleRegistry, SyncedConfigPublisher};
use dsh_client_modules::units::u137c::SyncedConfigValues;

/// A settings namespace and the package whose page part gets its values.
const PARTS: [(&str, &str); 16] = [
    ("connection", "@deepseek-ai/dsh-client-connection"),
    ("locale", "@deepseek-ai/dsh-client-locale"),
    ("product-analytics", "@deepseek-ai/dsh-client-product-analytics"),
    ("shortcuts", "@deepseek-ai/dsh-client-shortcuts"),
    ("ui-account-notifications", "@deepseek-ai/dsh-client-ui-account-notifications"),
    ("ui-chat", "@deepseek-ai/dsh-client-ui-chat"),
    ("ui-context-menu", "@deepseek-ai/dsh-client-ui-context-menu"),
    ("ui-conversation", "@deepseek-ai/dsh-client-ui-conversation"),
    ("ui-cua", "@deepseek-ai/dsh-cua"),
    ("ui-settings", "@deepseek-ai/dsh-client-ui-settings"),
    ("ui-settings-account", "@deepseek-ai/dsh-client-ui-settings-account"),
    ("ui-settings-general", "@deepseek-ai/dsh-client-ui-settings-general"),
    ("ui-settings-models", "@deepseek-ai/dsh-client-ui-settings-models"),
    ("ui-sidebar-documentpreview", "@deepseek-ai/dsh-client-ui-sidebar-documentpreview"),
    ("ui-theme", "@deepseek-ai/dsh-client-ui-theme"),
    ("ui-workspace", "@deepseek-ai/dsh-client-ui-workspace"),
];

/// Hand over the current settings: the person's to their own pages, the
/// defaults to pages of anyone else.
fn publish(settings: &SettingsBackend, publisher: &SyncedConfigPublisher) {
    for form in settings.served() {
        let Some((_, package)) = PARTS.iter().find(|(ns, _)| *ns == form.ns) else { continue };
        // A row can hold fields of DSH's own, which the page part does not know.
        let known = |layer: &Value| -> Option<SyncedConfigValues> {
            let fields = layer.as_object()?.iter().filter(|(name, _)| original_settings::knows(&form.ns, name));
            Some(fields.map(|(name, value)| (name.clone(), value.clone())).collect())
        };
        publisher.publish(package, known(&form.value), form.base.as_ref().and_then(known));
    }
}

/// Publish the settings now and after every change, for as long as the
/// backend lives.
pub(super) fn follow(backend: &Arc<BrowserBackend>, services: dsh_cordis::WeakServices) {
    let mut changes = backend.settings.changes.subscribe();
    let publish_now = move |backend: &BrowserBackend| {
        if let Some(registry) = services.get::<ClientModuleRegistry>("clientModules") {
            publish(&backend.settings, registry.synced_config_publisher());
        }
    };
    publish_now(backend);
    let backend = Arc::downgrade(backend);
    tokio::spawn(async move {
        while changes.changed().await.is_ok() {
            let Some(backend) = backend.upgrade() else { return };
            publish_now(&backend);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_page_parts_get_the_settings_the_original_gives_them() {
        let root = tempfile::tempdir().unwrap();
        let settings = SettingsBackend::open(root.path()).await.unwrap();
        let publisher = SyncedConfigPublisher::new();
        // The graph names a row by its package here.
        publisher.apply(&[], &PARTS.iter().map(|(ns, package)| ((*ns).to_owned(), (*package).to_owned())).collect());
        publish(&settings, &publisher);

        let recorded: Value = serde_json::from_str(include_str!("original_settings_recorded.json")).unwrap();
        let parts = recorded["page"].as_object().unwrap();
        assert_eq!(parts.len(), PARTS.len());
        for (ns, config) in parts {
            let config = if ns == "product-analytics" { json!({ "enabled": false }) } else { config.clone() };
            assert_eq!(json!(publisher.values(ns)), config, "{ns}");
            assert_eq!(json!(publisher.defaults(ns)), config, "{ns}");
        }

        settings.update("ui-theme".into(), json!({ "fontSize": 17, "ownField": 1 }), None).await.unwrap();
        settings.update("product-analytics".into(), json!({ "enabled": true }), None).await.unwrap();
        publish(&settings, &publisher);
        let (mine, others) = (publisher.values("ui-theme").unwrap(), publisher.defaults("ui-theme").unwrap());
        assert_eq!((&mine["fontSize"], &others["fontSize"]), (&json!(17), &json!(14)));
        assert!(!mine.contains_key("ownField"));
        assert_eq!(json!(publisher.values("product-analytics")), json!({ "enabled": false }));
    }
}
