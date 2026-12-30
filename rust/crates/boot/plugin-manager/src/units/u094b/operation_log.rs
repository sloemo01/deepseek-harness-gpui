//! `plugin-manager/operation`: every requested change, before and after it ran.
//!
//! The facts are diagnostic. They name registry packages and known plugin
//! rows; an installation spec can hold a path or an address and stays private.
use dsh_boot_app_boot::units::u093a::{read_profile_manifest, resolve_bundle_dir, validate_plugin_version_exemption};
use dsh_prelude::{chrono, uuid};

use super::install_spec::{ParsedInstallSpec, parse_install_spec};
use super::manager::PluginManager;
use crate::units::u094c::operations::bundle_manifest;
use crate::units::u094c::types::*;

/// The event's name in the original.
pub const PLUGIN_MANAGER_OPERATION_EVENT: &str = "plugin-manager/operation";

fn package_target(spec: &str) -> Option<String> {
    match parse_install_spec(spec) {
        Ok(ParsedInstallSpec::Registry { name, .. }) => Some(name),
        _ => None,
    }
}

/// Unusable file metadata must not discard the rest of an operation record.
fn diagnostic_version(version: Option<String>) -> Option<String> {
    version.filter(|version| version.encode_utf16().count() <= 128)
}

impl PluginManager {
    /// Grant or revoke one exact plugin/runtime exemption.
    pub async fn set_version_exemption(
        &self,
        package_version: &str,
        runtime_version: &str,
        enabled: bool,
        accept_risk: Option<bool>,
    ) -> Result<ChangeResult, String> {
        let mut facts = self.operation(PluginChangeReason::Bundle, ChangeStage::Enable, Some(enabled));
        if validate_plugin_version_exemption(package_version, runtime_version).is_ok()
            && let Some((name, version)) = package_version.rsplit_once('@')
        {
            facts.target = package_target(name);
            facts.version = diagnostic_version(Some(version.to_owned()));
        }
        let change = self.apply_set_version_exemption(package_version, runtime_version, enabled, accept_risk);
        self.recorded(facts, change).await
    }

    /// Run a persistent bundle/profile enablement change.
    pub async fn set_bundle_enabled(&self, name: &str, enabled: bool) -> Result<ChangeResult, String> {
        let mut facts = self.operation(PluginChangeReason::Bundle, ChangeStage::Enable, Some(enabled));
        self.name_bundle(&mut facts, name);
        self.recorded(facts, self.apply_set_bundle_enabled(name, enabled)).await
    }

    /// Write one plugin enablement override through the comment-preserving patch editor.
    pub async fn set_plugin_enabled(&self, entry_id: &str, enabled: bool) -> Result<ChangeResult, String> {
        let mut facts = self.operation(PluginChangeReason::Plugin, ChangeStage::Enable, Some(enabled));
        if entry_id.encode_utf16().count() <= 256 {
            let row = self.list_plugins().unwrap_or_default().into_iter().find(|entry| entry.entry_id == entry_id);
            facts.version = row.as_ref().and_then(|row| self.module_version(&row.module_name));
            facts.target = row.map(|row| row.entry_id);
        }
        self.recorded(facts, self.apply_set_plugin_enabled(entry_id, enabled)).await
    }

    /// Install a bundle through pnpm. See `apply_install_bundle`.
    pub async fn install_bundle(
        &self,
        spec: &str,
        options: Option<InstallBundleOptions>,
    ) -> Result<ChangeResult, String> {
        let enabled = options.as_ref().and_then(|options| options.enabled) != Some(false);
        let mut facts = self.operation(PluginChangeReason::Install, ChangeStage::Install, Some(enabled));
        facts.target = package_target(spec);
        self.recorded(facts, self.apply_install_bundle(spec, options, false)).await
    }

    /// [`Self::install_bundle`] for a caller that holds the profile's write lock.
    pub(super) async fn install_bundle_held(
        &self,
        spec: &str,
        options: InstallBundleOptions,
    ) -> Result<ChangeResult, String> {
        let mut facts =
            self.operation(PluginChangeReason::Install, ChangeStage::Install, Some(options.enabled != Some(false)));
        facts.target = package_target(spec);
        self.recorded(facts, self.apply_install_bundle(spec, Some(options), true)).await
    }

    /// Unload and remove a bundle of the profile. See `apply_remove_bundle`.
    pub async fn remove_bundle(&self, name: &str) -> Result<ChangeResult, String> {
        let mut facts = self.operation(PluginChangeReason::Remove, ChangeStage::Remove, None);
        self.name_bundle(&mut facts, name);
        self.recorded(facts, self.apply_remove_bundle(name, false)).await
    }

    /// [`Self::remove_bundle`] for a caller that holds the profile's write lock.
    pub(super) async fn remove_bundle_held(&self, name: &str) -> Result<ChangeResult, String> {
        let mut facts = self.operation(PluginChangeReason::Remove, ChangeStage::Remove, None);
        self.name_bundle(&mut facts, name);
        self.recorded(facts, self.apply_remove_bundle(name, true)).await
    }

    fn operation(&self, reason: PluginChangeReason, stage: ChangeStage, enabled: Option<bool>) -> PluginOperation {
        PluginOperation {
            id: uuid::Uuid::new_v4().to_string(),
            time: String::new(),
            reason,
            target: None,
            stage,
            enabled,
            version: None,
            phase: PluginOperationPhase::Started,
            application: None,
            changed: None,
            error_code: None,
            restart_reason: None,
        }
    }

    fn name_bundle(&self, facts: &mut PluginOperation, name: &str) {
        facts.target = package_target(name).filter(|target| target == name);
        if facts.target.is_some() {
            facts.version = self.bundle_version(name);
        }
    }

    fn bundle_version(&self, name: &str) -> Option<String> {
        let manifest = bundle_manifest(name, &self.config().profile_dir, &self.config().install_anchor).ok()??;
        diagnostic_version(manifest.version)
    }

    /// The version of the package that holds a plugin module.
    fn module_version(&self, module: &str) -> Option<String> {
        let parts = if module.starts_with('@') { 2 } else { 1 };
        let package = module.split('/').take(parts).collect::<Vec<_>>().join("/");
        let config = self.config();
        let dir = resolve_bundle_dir("dsh", &package, &config.install_anchor, &config.profile_dir).ok()?;
        diagnostic_version(read_profile_manifest("dsh", &dir).ok()?.version)
    }

    async fn recorded(
        &self,
        facts: PluginOperation,
        change: impl Future<Output = Result<ChangeResult, String>>,
    ) -> Result<ChangeResult, String> {
        self.report(facts.clone());
        let settled = change.await;
        let mut report = PluginOperation { phase: PluginOperationPhase::Unknown, ..facts };
        if let Ok(result) = &settled {
            // A refused version explains itself where nothing was installed.
            let refused = || {
                let refused = result.error.as_ref()?.incompatible.as_ref()?;
                let plugin = refused.iter().find(|plugin| Some(&plugin.name) == report.target.as_ref())?;
                Some(plugin.version.clone())
            };
            let install = report.reason == PluginChangeReason::Install;
            let observed = diagnostic_version(result.version.clone().or_else(|| if install { refused() } else { None }));
            if let Some(bundle) = &result.bundle {
                report.target = package_target(bundle);
            }
            report.phase = PluginOperationPhase::Settled;
            report.stage = result.stage;
            report.application = Some(result.application);
            report.changed = Some(result.changed);
            report.version = observed.or(report.version);
            report.error_code = result.error.as_ref().map(|error| error.code);
            report.restart_reason = result.restart_reason;
        }
        self.report(report);
        settled
    }

    fn report(&self, mut operation: PluginOperation) {
        operation.time = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        if let Ok(payload) = serde_json::to_value(&operation) {
            self.emit_event(PLUGIN_MANAGER_OPERATION_EVENT, payload);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u094b::manager::{PluginManagerConfig, PluginManagerEventSink};
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Recording(Mutex<Vec<Value>>);

    impl PluginManagerEventSink for Recording {
        fn emit(&self, event: &'static str, payload: Value) {
            if event == PLUGIN_MANAGER_OPERATION_EVENT {
                self.0.lock().unwrap().push(payload);
            }
        }
    }

    #[tokio::test]
    async fn every_requested_change_is_told_twice_and_a_private_spec_never() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("profile");
        let bundle = profile.join("node_modules/dsh-one");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(profile.join("package.json"), r#"{"name":"p","dependencies":{"dsh-one":"1.2.0"},"dsh":{"profile":{"bundles":[]}}}"#).unwrap();
        std::fs::write(bundle.join("package.json"), r#"{"name":"dsh-one","version":"1.2.0","dsh":{"bundle":{"patch":"./p.yml"}}}"#).unwrap();
        std::fs::write(bundle.join("p.yml"), "[]\n").unwrap();
        let anchor = root.path().join("installation.json");
        std::fs::write(&anchor, r#"{"name":"installation","dependencies":{}}"#).unwrap();
        let heard = Arc::new(Recording::default());
        let mut config = PluginManagerConfig::new("test", profile, anchor);
        config.pnpm_command = "/usr/bin/false".into();
        let manager = PluginManager::new(config).with_events(heard.clone());
        let mut told = async |change: &str| {
            match change {
                "enable" => manager.set_bundle_enabled("dsh-one", true).await,
                "unknown row" => manager.set_plugin_enabled("no-such-row", false).await,
                "path" => manager.install_bundle("/private/secret-place", None).await,
                "exemption" => manager.set_version_exemption("dsh-one@1.2.0", "0.0.0", true, None).await,
                _ => manager.remove_bundle("not installed").await,
            }
            .unwrap();
            let mut told = std::mem::take(&mut *heard.0.lock().unwrap());
            assert_eq!(told.len(), 2, "{change}: {told:?}");
            assert_eq!(told[0]["id"], told[1]["id"]);
            for operation in &mut told {
                let facts = operation.as_object_mut().unwrap();
                assert!(facts.remove("id").is_some());
                assert!(facts.remove("time").unwrap().as_str().unwrap().ends_with('Z'));
            }
            told
        };

        let started = json!({ "reason": "bundle", "stage": "enable", "target": "dsh-one", "version": "1.2.0", "enabled": true, "phase": "started" });
        let enabled = told("enable").await;
        assert_eq!(enabled[0], started);
        assert_eq!(enabled[1]["phase"], "settled");
        assert_eq!(enabled[1]["version"], "1.2.0");
        assert_eq!((&enabled[1]["changed"], &enabled[1]["application"]), (&json!(true), &json!("restart-required")));

        assert_eq!(
            told("unknown row").await[1],
            json!({ "reason": "plugin", "stage": "enable", "target": null, "enabled": false, "phase": "settled", "application": "failed", "changed": false, "errorCode": "unknown-plugin" }),
        );
        let refused = told("exemption").await;
        assert_eq!((&refused[1]["target"], &refused[1]["version"]), (&json!("dsh-one"), &json!("1.2.0")));
        assert_eq!(refused[1]["application"], "failed");
        assert_eq!(told("remove").await[0]["target"], Value::Null);
        let private = told("path").await;
        assert_eq!(private[1]["errorCode"], "operation-error");
        assert!(!json!(private).to_string().contains("secret-place"), "{private:?}");
    }
}
