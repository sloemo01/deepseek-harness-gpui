//! Native factories for batch `port-b7` (workspace, changes, schedule and log
//! export).
//!
//! Three of the five rows are bound here. `@deepseek-ai/dsh-api-workspace-controller`
//! is already host-served, and `@deepseek-ai/dsh-schedule` is not bound at all: the
//! scheduler audit that landed in `main` (`ds/schedule-dup`, merge `6ba174505`)
//! found the native `ScheduleService` incomplete, so the row keeps running in the
//! worker. Its gaps, reviewable against this file:
//!
//! * tools — `dsh-schedule-tool-schedule` has no app dependency and
//!   `ScheduleServiceFacade` exists only as a mock (`u026a/types.rs:716`), so
//!   suppressing the JavaScript row would remove `ctx.schedule` and the four
//!   `schedule_*` tools from the model;
//! * activity — the TypeScript row registers the `schedule` activity kind and the
//!   `workspace/session-stop` provider (`packages/schedule/src/index.ts:324-342`)
//!   while the native `register_activity_provider` has no caller and
//!   `apps/dsh/src/desktop.rs:771` hardcodes `scheduled_tasks: false`;
//! * config — `deliveryHistoryDays`, `deliveryHistoryRecords` and
//!   `newSessionIntervalSeconds` are never read, and the Web composition always
//!   passes `None`;
//! * storage — the native profile stores under `<profile>/desktop-backend/storages`
//!   while the worker stores under `<DSH home>/storages`, so a switch would orphan
//!   both histories.
//!
//! A row whose ports the composition did not supply stays unregistered, so a
//! composition without the Session-log data source still mounts the other rows.

use std::sync::Arc;

use crate::units::u093a::{NativeFactory, Registry};
use dsh_cordis::{EVENT_PLANE_SERVICE_KEY, Plugin};
use dsh_deliverables_workspace_changes::plugin::{
    WorkspaceChangesPlugin, config_from_value as workspace_changes_config,
};
// `plugin` re-exports the unit's items privately; the name lives in the unit.
use dsh_deliverables_workspace_changes::units::u040a::plugin::PLUGIN_NAME as WORKSPACE_CHANGES;
use dsh_prelude::anyhow::{Result, anyhow};
use dsh_prelude::serde_json::Value;
use dsh_session_query_session_log_export::plugin::{
    Config as SessionLogConfig, PLUGIN_NAME as SESSION_LOG, SessionLogExportPlugin,
    SessionLogExportSource, SessionLogExportSurface, config_from_value as session_log_config,
};
use dsh_workspace_workspace::plugin::{
    EVENTS_SERVICE_KEY as WORKSPACE_EVENTS, PLUGIN_NAME as WORKSPACE, SERVICE_KEY as WORKSPACE_SERVICE,
    WorkspacePlugin,
};

/// Row names owned by this batch, in bundle order.
pub const B7_ROWS: [&str; 5] = [
    "@deepseek-ai/dsh-workspace",
    "@deepseek-ai/dsh-workspace-changes",
    "@deepseek-ai/dsh-api-workspace-controller",
    "@deepseek-ai/dsh-schedule",
    "@deepseek-ai/dsh-session-log-export",
];

/// Rows this module binds to a native factory.
///
/// `@deepseek-ai/dsh-api-workspace-controller` is already served: the desktop Host
/// registers the `workspace` and `directoryPicker` Remote namespaces itself
/// (`apps/web/src/backend.rs`) over the native `WorkspaceRegistry`, and commit
/// `414c0d848` binds the legacy row to a host-served stub so its worker module no
/// longer runs. `@deepseek-ai/dsh-schedule` keeps running in the worker, see the
/// module documentation.
pub const B7_NATIVE_ROWS: [&str; 3] = [
    "@deepseek-ai/dsh-workspace",
    "@deepseek-ai/dsh-workspace-changes",
    "@deepseek-ai/dsh-session-log-export",
];

/// Host ports the bound rows cannot resolve from the plugin context.
#[derive(Default, Clone)]
pub struct B7Wiring {
    /// The Session logs, descendant logs, and attachments behind both export routes.
    pub session_log_source: Option<Arc<dyn SessionLogExportSource>>,
    /// The command registry plus Connection Fetch surface the export row registers into.
    pub session_log_surface: Option<Arc<dyn SessionLogExportSurface>>,
}

/// Register every row this batch binds natively and return the count.
///
/// The two workspace rows always register. `session-log-export` registers only
/// when the composition supplies both of its ports: its factory refuses to
/// build a row that cannot read a Session log or reach the command/Fetch
/// surface, and a registered factory would suppress the legacy module that
/// still serves the export.
pub fn register_b7_factories(registry: &mut Registry, wiring: B7Wiring) -> usize {
    let mut count = 0;
    registry.register_default(
        "@deepseek-ai/dsh-workspace",
        Arc::new(WorkspaceFactory::default()),
    );
    count += 1;
    registry.register_default(
        "@deepseek-ai/dsh-workspace-changes",
        Arc::new(WorkspaceChangesFactory::default()),
    );
    count += 1;
    if let (Some(source), Some(surface)) = (wiring.session_log_source, wiring.session_log_surface) {
        registry.register_default(
            "@deepseek-ai/dsh-session-log-export",
            Arc::new(SessionLogExportFactory::new(Some(source), Some(surface))),
        );
        count += 1;
    }
    count
}

/// The workspace row is a service class with no config document, so the loader
/// must not interpolate one for it.
struct WorkspaceFactory {
    required: [String; 3],
}

impl Default for WorkspaceFactory {
    fn default() -> Self {
        // `#[derive(Default)]` would leave three empty service names, so the row
        // would activate before its injections exist.
        Self {
            required: dsh_workspace_workspace::plugin::REQUIRED_SERVICES.map(str::to_owned),
        }
    }
}

impl NativeFactory for WorkspaceFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn defers_config_interpolation(&self) -> bool {
        dsh_workspace_workspace::plugin::DEFERS_CONFIG_INTERPOLATION
    }

    fn create(&self, _config: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(WorkspacePlugin::new()))
    }
}

/// The workspace-changes row reads its five bounds, and its recorder needs the
/// activation event plane for `session/event` and `session/disposed`.
struct WorkspaceChangesFactory {
    required: [String; 1],
}

impl Default for WorkspaceChangesFactory {
    fn default() -> Self {
        Self {
            required: [EVENT_PLANE_SERVICE_KEY.to_owned()],
        }
    }
}

impl NativeFactory for WorkspaceChangesFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = workspace_changes_config(&config)
            .map_err(|error| anyhow!("{WORKSPACE_CHANGES} config: {error}"))?;
        Ok(Arc::new(WorkspaceChangesPlugin::new(config)))
    }
}

/// The session-log-export row reads its compression level and registers a command
/// plus two Fetch routes, so both host ports are required.
struct SessionLogExportFactory {
    source: Option<Arc<dyn SessionLogExportSource>>,
    surface: Option<Arc<dyn SessionLogExportSurface>>,
    required: [String; 2],
}

impl SessionLogExportFactory {
    fn new(
        source: Option<Arc<dyn SessionLogExportSource>>,
        surface: Option<Arc<dyn SessionLogExportSurface>>,
    ) -> Self {
        Self {
            source,
            surface,
            required: ["commands".to_owned(), "connection".to_owned()],
        }
    }
}

impl NativeFactory for SessionLogExportFactory {
    fn required_services(&self) -> &[String] {
        &self.required
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let source = self.source.clone().ok_or_else(|| {
            anyhow!("{SESSION_LOG} requires a Session log and attachment source")
        })?;
        let surface = self.surface.clone().ok_or_else(|| {
            anyhow!("{SESSION_LOG} requires the command and Connection Fetch surface")
        })?;
        let config: SessionLogConfig = session_log_config(&config)
            .map_err(|error| anyhow!("{SESSION_LOG} config: {error}"))?;
        Ok(Arc::new(SessionLogExportPlugin::new(
            config, source, surface,
        )))
    }
}

/// Rows this batch deliberately leaves on the worker, with the reason the audit
/// gave for each.
pub const B7_WORKER_ROWS: [(&str, &str); 2] = [
    (
        "@deepseek-ai/dsh-api-workspace-controller",
        "already host-served: the desktop Host registers the workspace and directoryPicker \
         namespaces over the native WorkspaceRegistry, and 414c0d848 binds the legacy row to a stub",
    ),
    (
        "@deepseek-ai/dsh-schedule",
        "native ScheduleService is incomplete (tools, activity, config, storage roots), \
         so the row must keep running in the worker",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_prelude::serde_json::json;

    #[test]
    fn the_batch_binds_three_of_its_five_rows() {
        assert_eq!(B7_ROWS.len(), 5);
        assert_eq!(
            B7_ROWS,
            [
                "@deepseek-ai/dsh-workspace",
                "@deepseek-ai/dsh-workspace-changes",
                "@deepseek-ai/dsh-api-workspace-controller",
                "@deepseek-ai/dsh-schedule",
                "@deepseek-ai/dsh-session-log-export",
            ]
        );
        assert_eq!(
            B7_NATIVE_ROWS,
            [
                "@deepseek-ai/dsh-workspace",
                "@deepseek-ai/dsh-workspace-changes",
                "@deepseek-ai/dsh-session-log-export",
            ]
        );
        let mut registry = Registry::default();
        assert_eq!(register_b7_factories(&mut registry, B7Wiring::default()), 2);
        for row in &B7_NATIVE_ROWS[..2] {
            assert!(registry.has_native(row), "{row} is registered");
        }
        assert!(
            !registry.has_native("@deepseek-ai/dsh-session-log-export"),
            "the export row needs both host ports and stays on its legacy module without them"
        );
        let wired = B7Wiring {
            session_log_source: Some(Arc::new(EmptySource)),
            session_log_surface: Some(Arc::new(EmptySurface)),
        };
        assert_eq!(register_b7_factories(&mut registry, wired), 3);
        assert!(registry.has_native("@deepseek-ai/dsh-session-log-export"));
        // The two worker rows are never bound: the Host serves one and the other
        // must stay in the worker until its audit gaps close.
        for (row, _) in B7_WORKER_ROWS {
            assert!(!registry.has_native(row), "{row} stays on the worker");
        }
    }

    #[test]
    fn the_workspace_row_defers_config_and_waits_for_its_peers() {
        let factory = WorkspaceFactory::default();
        assert!(factory.defers_config_interpolation());
        assert_eq!(
            factory.required_services(),
            ["storageDomain", "sessionPersistence", "cordis.events"]
        );
        let plugin = factory.create(Value::Null).expect("the plugin needs no port");
        assert_eq!(plugin.name(), WORKSPACE);
    }

    #[test]
    fn the_workspace_row_publishes_the_registry_service_key() {
        assert_eq!(WORKSPACE, "workspace");
        assert_eq!(WORKSPACE_SERVICE, "workspaceRegistry");
        assert_eq!(WORKSPACE_EVENTS, "workspaceEvents");
    }

    #[test]
    fn the_changes_row_validates_its_bounds_before_activation() {
        let factory = WorkspaceChangesFactory::default();
        assert!(!factory.defers_config_interpolation());
        assert_eq!(factory.required_services(), ["cordis.events"]);
        let error = factory
            .create(json!({"maxFiles": 0}))
            .err()
            .expect("a zero cap is refused");
        assert!(
            format!("{error:#}")
                .contains("workspace-changes requires a positive integer maxFiles"),
            "{error:#}"
        );
        let plugin = factory.create(Value::Null).expect("defaults validate");
        assert_eq!(plugin.name(), WORKSPACE_CHANGES);
    }

    #[test]
    fn the_export_row_needs_both_host_ports() {
        let factory = SessionLogExportFactory::new(None, None);
        assert_eq!(factory.required_services(), ["commands", "connection"]);
        let error = factory
            .create(Value::Null)
            .err()
            .expect("no source is refused");
        assert!(
            format!("{error:#}").contains("requires a Session log and attachment source"),
            "{error:#}"
        );
        let error = SessionLogExportFactory::new(Some(Arc::new(EmptySource)), None)
            .create(Value::Null)
            .err()
            .expect("no surface is refused");
        assert!(
            format!("{error:#}").contains("requires the command and Connection Fetch surface"),
            "{error:#}"
        );
        let error =
            SessionLogExportFactory::new(Some(Arc::new(EmptySource)), Some(Arc::new(EmptySurface)))
            .create(json!({"compressionLevel": 42}))
            .err()
            .expect("an out-of-range level is refused");
        assert!(
            format!("{error:#}").contains("compressionLevel must be an integer between 0 and 9"),
            "{error:#}"
        );
        assert_eq!(SESSION_LOG, "session-log-download");
    }

    struct EmptySource;

    impl SessionLogExportSource for EmptySource {
        fn zip_entries(
            &self,
            _session_id: &str,
            _include_descendants: bool,
        ) -> dsh_session_query_session_log_export::plugin::ZipExport {
            dsh_session_query_session_log_export::plugin::ZipExport::NotFound
        }

        fn markdown(
            &self,
            _session_id: &str,
        ) -> dsh_session_query_session_log_export::plugin::MarkdownExport {
            dsh_session_query_session_log_export::plugin::MarkdownExport::NotFound
        }
    }

    struct EmptySurface;

    impl SessionLogExportSurface for EmptySurface {
        fn register_command(
            &self,
            _command: dsh_session_query_session_log_export::plugin::ExportCommand,
        ) -> std::result::Result<
            dsh_session_query_session_log_export::plugin::ExportDisposer,
            String,
        > {
            Ok(Box::new(|| {}))
        }

        fn register_route(
            &self,
            _path: &'static str,
            _handler: Arc<dsh_session_query_session_log_export::plugin::ExportRouteHandler>,
        ) -> std::result::Result<
            dsh_session_query_session_log_export::plugin::ExportDisposer,
            String,
        > {
            Ok(Box::new(|| {}))
        }
    }
}
