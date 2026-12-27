//! Native factories for product Host plugins whose migration units are complete.
//!
//! This module owns only composition glue: it adapts the owning crates' public
//! service types to Loader factories and Cordis service keys. Incomplete Host
//! backends deliberately have no factory here, so their rows cannot silently
//! pretend to be native.
//!
//! Service memory follows the oracle's fiber ownership: Cordis `provide`
//! effects own removal of `remoteAccess` and `typertGateway`; the Gateway is
//! cloneable shared state, while each Remote method registration is owned by
//! its contributor and withdraws the endpoint when dropped. `api-remotes`
//! borrows the Gateway only for its activation and disposes the single
//! forwarded-event source through its own effect.

use std::sync::Arc;

use dsh_api_gateway::admission::{
    AccessDecision, AccessRequest, Principal as GatewayPrincipal, RemoteAccessPolicy,
};
use dsh_api_gateway::{GatewayConfig, TypertGateway};
use dsh_api_remote_access::units::u009a as remote_access;
use dsh_api_remotes::units::u010b::host::ApiRemotesPlugin;
use dsh_cordis::{Context, Plugin};
use dsh_host_directory_picker::units::u011a::{
    DirectoryPicker, DirectoryPickerCapability, DirectoryPickerError, DirectoryPickerErrorCode,
};
use dsh_host_directory_picker_browse::units::u005c as browse;
use dsh_host_directory_picker_native::units::u008c as native;
use dsh_host_product_telemetry_otel::units::u006b as product;
use dsh_prelude::{
    anyhow::{Result, anyhow},
    async_trait,
    serde_json::Value,
};
use dsh_telemetry_otel::units::u040c as otel;
use dsh_vendor_loader::units::u101b::{NativeFactory, Registry};
use tokio_util::sync::CancellationToken;

struct RemoteAccessPlugin;

#[async_trait]
impl Plugin for RemoteAccessPlugin {
    fn name(&self) -> &'static str {
        "api-remote-access"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let service = remote_access::RemoteAccessService::new();
        ctx.provide("remoteAccess", service.clone())?;
        ctx.effect(move || async move {
            service.dispose();
        })?;
        Ok(())
    }
}

struct RemoteAccessFactory;

impl NativeFactory for RemoteAccessFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(RemoteAccessPlugin))
    }
}

struct GatewayAccessPolicy(Arc<remote_access::RemoteAccessService>);

impl RemoteAccessPolicy for GatewayAccessPolicy {
    fn decide(&self, request: &AccessRequest<'_>) -> AccessDecision {
        let principal = match request.principal {
            GatewayPrincipal::Owner => remote_access::Principal::owner(),
            GatewayPrincipal::Other { kind, fields } => remote_access::Principal {
                kind: kind.clone(),
                data: fields.clone(),
            },
        };
        let resources = request
            .resources
            .iter()
            .map(|resource| match resource {
                dsh_api_gateway::access::RemoteAccessResource::Global => {
                    remote_access::RemoteAccessResource::global()
                }
                dsh_api_gateway::access::RemoteAccessResource::Kind { kind, id } => {
                    remote_access::RemoteAccessResource::typed(kind.clone(), id.clone())
                }
            })
            .collect::<Vec<_>>();
        match self.0.decide(remote_access::RemoteAccessRequest {
            principal: &principal,
            action: request.action,
            resources: &resources,
            args: request.args,
        }) {
            remote_access::RemoteAccessDecision::Allow => AccessDecision::Allow,
            remote_access::RemoteAccessDecision::Deny { reason } => AccessDecision::Deny { reason },
        }
    }
}

struct TypertGatewayPlugin {
    config: GatewayConfig,
}

#[async_trait]
impl Plugin for TypertGatewayPlugin {
    fn name(&self) -> &'static str {
        "api-gateway"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        if !ctx.has("typert") {
            return Err(anyhow!("api-gateway requires the typert service"));
        }
        let access = ctx
            .get::<remote_access::RemoteAccessService>("remoteAccess")
            .ok_or_else(|| anyhow!("api-gateway requires the remoteAccess service"))?;
        let policy = Arc::new(GatewayAccessPolicy(access));
        ctx.provide(
            "typertGateway",
            Arc::new(TypertGateway::new(self.config.clone(), policy)),
        )?;
        Ok(())
    }
}

struct TypertGatewayFactory([String; 2]);

impl NativeFactory for TypertGatewayFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config = GatewayConfig::resolve(Some(&config)).map_err(|error| anyhow!("{error}"))?;
        Ok(Arc::new(TypertGatewayPlugin { config }))
    }
}

struct ApiRemotesFactoryPlugin;

#[async_trait]
impl Plugin for ApiRemotesFactoryPlugin {
    fn name(&self) -> &'static str {
        "api-remotes"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let gateway = ctx
            .get::<TypertGateway>("typertGateway")
            .ok_or_else(|| anyhow!("api-remotes requires the typertGateway service"))?;
        ApiRemotesPlugin::new(gateway).apply(ctx).await
    }
}

struct ApiRemotesFactory([String; 1]);

impl NativeFactory for ApiRemotesFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(ApiRemotesFactoryPlugin))
    }
}

struct OTelPlugin;

#[async_trait]
impl Plugin for OTelPlugin {
    fn name(&self) -> &'static str {
        "otel"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("otel", Arc::new(otel::OTel::new()))?;
        Ok(())
    }
}

struct OTelFactory;

impl NativeFactory for OTelFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(OTelPlugin))
    }
}

fn event_scalar(value: product::ProductTelemetryScalar) -> otel::EventScalar {
    match value {
        product::ProductTelemetryScalar::Bool(value) => otel::EventScalar::Bool(value),
        product::ProductTelemetryScalar::Int(value) => otel::EventScalar::Int(value),
        product::ProductTelemetryScalar::Double(value) => otel::EventScalar::Double(value),
        product::ProductTelemetryScalar::Text(value) => otel::EventScalar::Str(value),
    }
}

fn event_attribute(value: product::AttributeValue) -> otel::EventAttributeValue {
    match value {
        product::AttributeValue::Scalar(value) => {
            otel::EventAttributeValue::Scalar(event_scalar(value))
        }
        product::AttributeValue::Map(values) => otel::EventAttributeValue::Object(
            values
                .into_iter()
                .map(|(key, value)| (key, event_scalar(value)))
                .collect(),
        ),
    }
}

fn severity(value: product::SeverityNumber) -> otel::SeverityNumber {
    match value.0 {
        1 => otel::SeverityNumber::Trace,
        2 => otel::SeverityNumber::Trace2,
        3 => otel::SeverityNumber::Trace3,
        4 => otel::SeverityNumber::Trace4,
        5 => otel::SeverityNumber::Debug,
        6 => otel::SeverityNumber::Debug2,
        7 => otel::SeverityNumber::Debug3,
        8 => otel::SeverityNumber::Debug4,
        9 => otel::SeverityNumber::Info,
        10 => otel::SeverityNumber::Info2,
        11 => otel::SeverityNumber::Info3,
        12 => otel::SeverityNumber::Info4,
        13 => otel::SeverityNumber::Warn,
        14 => otel::SeverityNumber::Warn2,
        15 => otel::SeverityNumber::Warn3,
        16 => otel::SeverityNumber::Warn4,
        17 => otel::SeverityNumber::Error,
        18 => otel::SeverityNumber::Error2,
        19 => otel::SeverityNumber::Error3,
        20 => otel::SeverityNumber::Error4,
        21 => otel::SeverityNumber::Fatal,
        22 => otel::SeverityNumber::Fatal2,
        23 => otel::SeverityNumber::Fatal3,
        24 => otel::SeverityNumber::Fatal4,
        _ => otel::SeverityNumber::Info,
    }
}

struct ProductReporterAdapter(otel::EventLogReporter);

#[async_trait]
impl product::EventLogReporter for ProductReporterAdapter {
    fn emit(&self, record: product::ProductTelemetryRecord) {
        self.0.emit(otel::OTelEventRecord {
            event_name: record.event_name,
            body: record.body,
            timestamp_ms: record.timestamp,
            severity_number: record.severity_number.map(severity),
            attributes: record
                .attributes
                .into_iter()
                .map(|(key, value)| (key, event_attribute(value)))
                .collect(),
        });
    }

    async fn shutdown(&self) {
        self.0.shutdown().await;
    }
}

struct OTelReporterFactory(Arc<otel::OTel>);

impl product::EventReporterFactory for OTelReporterFactory {
    fn create_event_reporter(
        &self,
        exporter: product::ExporterOptions,
        resource_attributes: Vec<product::ResourceAttribute>,
        scope: product::Scope,
        processor: product::ProcessorOptions,
        on_failure: product::FailureReporter,
    ) -> Box<dyn product::EventLogReporter> {
        let compression = match exporter.compression {
            // Preserve the oracle's three-way choice: gzip, explicit none, or
            // unset (which alone permits the OTLP environment fallback).
            Some(product::Compression::Gzip) => Some(otel::Compression::Gzip),
            Some(product::Compression::None) => Some(otel::Compression::None),
            None => None,
        };
        let reporter = self.0.create_event_reporter(otel::EventLogOptions {
            exporter: otel::LogExporterOptions {
                url: exporter.url,
                headers: Some(exporter.headers.into()),
                compression,
                timeout_millis: Some(u64::from(exporter.timeout_millis)),
                keep_alive: None,
                user_agent: None,
            },
            resource_attributes: resource_attributes
                .into_iter()
                .map(|(key, value)| (key, event_scalar(value).into()))
                .collect(),
            scope: otel::Scope {
                name: scope.name,
                version: scope.version,
            },
            processor: otel::EventLogProcessorOptions {
                max_queue_size: Some(processor.max_queue_size as usize),
                max_export_batch_size: Some(processor.max_export_batch_size as usize),
                scheduled_delay_millis: Some(u64::from(processor.scheduled_delay_millis)),
                export_timeout_millis: Some(u64::from(processor.export_timeout_millis)),
            },
            on_failure: Box::new(move |message, error| {
                if let Some(error) = error {
                    let error = std::io::Error::other(error.to_string());
                    on_failure(message, &error);
                }
            }),
        });
        Box::new(ProductReporterAdapter(reporter))
    }
}

struct ProductTelemetryPlugin {
    config: product::Config,
}

#[async_trait]
impl Plugin for ProductTelemetryPlugin {
    fn name(&self) -> &'static str {
        "product-telemetry-otel"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let otel_service = ctx
            .get::<otel::OTel>("otel")
            .ok_or_else(|| anyhow!("product-telemetry-otel requires the otel service"))?;
        let factory = OTelReporterFactory(otel_service);
        let service = Arc::new(product::ProductTelemetry::new(&self.config, &factory)?);
        ctx.provide("productTelemetry", service.clone())?;
        ctx.effect(move || async move {
            service.shutdown().await;
        })?;
        Ok(())
    }
}

struct ProductTelemetryFactory([String; 1]);

impl NativeFactory for ProductTelemetryFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: product::Config = serde_json::from_value(config)?;
        Ok(Arc::new(ProductTelemetryPlugin { config }))
    }
}

struct NativePickCapability(Arc<native::DirectoryPickerNativeCapability>);

#[async_trait]
impl dsh_host_directory_picker::units::u011a::DirectoryPickerNativeCapability
    for NativePickCapability
{
    async fn pick(&self, signal: CancellationToken) -> Result<Option<String>> {
        Ok(self.0.pick(signal).await?)
    }
}

struct NativeDirectoryPickerPlugin;

#[async_trait]
impl Plugin for NativeDirectoryPickerPlugin {
    fn name(&self) -> &'static str {
        "directory-picker-native"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let backend = native::NativeDirectoryPicker::new();
        let capability =
            DirectoryPickerCapability::Native(Arc::new(NativePickCapability(backend.capability())));
        DirectoryPicker::new(capability).apply(ctx).await
    }
}

struct NativeDirectoryPickerFactory;

/// `@deepseek-ai/dsh-host-directory-picker-auto`: sample the host facts once
/// at boot (bind host, Connection trust, SSH launch, display), resolve the
/// interaction, and mount the matching backend. The oracle creates the backend
/// and its client surface as Loader entries; the native client binds its
/// surface itself, so only the Host backend is mounted here.
struct AutoDirectoryPickerFactory([String; 2]);

impl NativeFactory for AutoDirectoryPickerFactory {
    fn required_services(&self) -> &[String] {
        &self.0
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(AutoDirectoryPickerPlugin))
    }
}

struct AutoDirectoryPickerPlugin;

#[async_trait]
impl Plugin for AutoDirectoryPickerPlugin {
    fn name(&self) -> &'static str {
        "directory-picker-auto"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        use dsh_host_directory_picker_auto::units::u005b::{
            DirectoryPickerBackendKind, resolve_directory_picker_backend, sample_host_facts,
        };
        let bind_host = ctx
            .get::<dsh_host_webserver::units::u007c::WebServer>("webServer")
            .ok_or_else(|| anyhow!("directory-picker-auto requires webServer"))?
            .host()
            .to_owned();
        let allows_remote_authorities = ctx
            .get::<dsh_client_connection::HostConnectionService>("connection")
            .ok_or_else(|| anyhow!("directory-picker-auto requires connection"))?
            .allows_remote_authorities();
        let environment = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
        let facts =
            sample_host_facts(bind_host, allows_remote_authorities, environment, environment);
        match resolve_directory_picker_backend(&facts) {
            DirectoryPickerBackendKind::Native => NativeDirectoryPickerPlugin.apply(ctx).await,
            DirectoryPickerBackendKind::Browse => {
                let config: browse::Config = serde_json::from_value(Value::Object(Default::default()))?;
                BrowseDirectoryPickerPlugin { config }.apply(ctx).await
            }
        }
    }
}

impl NativeFactory for NativeDirectoryPickerFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
        Ok(Arc::new(NativeDirectoryPickerPlugin))
    }
}

fn browse_entry(
    entry: browse::DirectoryEntry,
) -> dsh_host_directory_picker::units::u011a::DirectoryEntry {
    dsh_host_directory_picker::units::u011a::DirectoryEntry {
        name: entry.name,
        path: entry.path,
        hidden: entry.hidden,
    }
}

fn browse_error(
    error: browse::BrowseFailure,
    path: String,
    abort_code: DirectoryPickerErrorCode,
) -> DirectoryPickerError {
    match error {
        browse::BrowseFailure::DirectoryPicker(error) => {
            let code = match error.code() {
                browse::DirectoryPickerErrorCode::DirectoryUnreadable => {
                    DirectoryPickerErrorCode::DirectoryUnreadable
                }
                browse::DirectoryPickerErrorCode::DirectoryExists => {
                    DirectoryPickerErrorCode::DirectoryExists
                }
                browse::DirectoryPickerErrorCode::DirectoryCreateFailed => {
                    DirectoryPickerErrorCode::DirectoryCreateFailed
                }
            };
            DirectoryPickerError::new(code, error.path(), error.message())
        }
        browse::BrowseFailure::Aborted(reason) => {
            DirectoryPickerError::new(abort_code, path, reason.message())
        }
    }
}

struct AbortBridge(dsh_prelude::tokio::task::JoinHandle<()>);

impl Drop for AbortBridge {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn browse_signal(
    signal: Option<CancellationToken>,
) -> (Option<browse::AbortSignal>, Option<AbortBridge>) {
    let Some(token) = signal else {
        return (None, None);
    };
    let signal = browse::AbortSignal::new();
    if token.is_cancelled() {
        signal.abort("cancelled");
        return (Some(signal), None);
    }
    let forwarded = signal.clone();
    let bridge = dsh_prelude::tokio::spawn(async move {
        token.cancelled().await;
        forwarded.abort("cancelled");
    });
    (Some(signal), Some(AbortBridge(bridge)))
}

struct BrowseCapabilityAdapter(browse::DirectoryPickerBrowseCapability);

#[async_trait]
impl dsh_host_directory_picker::units::u011a::DirectoryPickerBrowseCapability
    for BrowseCapabilityAdapter
{
    async fn list(
        &self,
        path: Option<String>,
        signal: Option<CancellationToken>,
    ) -> std::result::Result<
        dsh_host_directory_picker::units::u011a::DirectoryListing,
        DirectoryPickerError,
    > {
        let (browse_signal, _bridge) = browse_signal(signal);
        let subject = path.clone().unwrap_or_default();
        let listing = self
            .0
            .list(path.as_deref(), browse_signal.as_ref())
            .await
            .map_err(|error| {
                browse_error(
                    error,
                    subject,
                    DirectoryPickerErrorCode::DirectoryUnreadable,
                )
            })?;
        Ok(dsh_host_directory_picker::units::u011a::DirectoryListing {
            path: listing.path,
            home: listing.home,
            crumbs: listing.crumbs.into_iter().map(browse_entry).collect(),
            entries: listing.entries.into_iter().map(browse_entry).collect(),
            truncated: listing.truncated,
        })
    }

    async fn create_directory(
        &self,
        path: &str,
        name: &str,
    ) -> std::result::Result<String, DirectoryPickerError> {
        self.0.create_directory(path, name).await.map_err(|error| {
            browse_error(
                error,
                path.to_owned(),
                DirectoryPickerErrorCode::DirectoryCreateFailed,
            )
        })
    }
}

struct BrowseDirectoryPickerPlugin {
    config: browse::Config,
}

#[async_trait]
impl Plugin for BrowseDirectoryPickerPlugin {
    fn name(&self) -> &'static str {
        "directory-picker-browse"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let backend = browse::BrowseDirectoryPicker::try_new(self.config)
            .map_err(|error| anyhow!(error.message().to_owned()))?;
        let capability = DirectoryPickerCapability::Browse(Arc::new(BrowseCapabilityAdapter(
            backend.browse_capability(),
        )));
        DirectoryPicker::new(capability).apply(ctx).await
    }
}

struct BrowseDirectoryPickerFactory;

impl NativeFactory for BrowseDirectoryPickerFactory {
    fn required_services(&self) -> &[String] {
        &[]
    }

    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
        let config: browse::Config = serde_json::from_value(config)?;
        browse::BrowseDirectoryPicker::try_new(config)
            .map_err(|error| anyhow!(error.message().to_owned()))?;
        Ok(Arc::new(BrowseDirectoryPickerPlugin { config }))
    }
}

/// Install product Host factories whose backends expose complete public service behavior.
pub fn register_host_factories(registry: &mut Registry) {
    registry.register_default(
        "@deepseek-ai/dsh-api-remote-access",
        Arc::new(RemoteAccessFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-api-gateway",
        Arc::new(TypertGatewayFactory([
            "typert".into(),
            "remoteAccess".into(),
        ])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-api-remotes",
        Arc::new(ApiRemotesFactory(["typertGateway".into()])),
    );
    registry.register_default("@deepseek-ai/dsh-otel", Arc::new(OTelFactory));
    registry.register_default(
        "@deepseek-ai/dsh-host-product-telemetry-otel",
        Arc::new(ProductTelemetryFactory(["otel".into()])),
    );
    registry.register_default(
        "@deepseek-ai/dsh-host-directory-picker-native",
        Arc::new(NativeDirectoryPickerFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-host-directory-picker-browse",
        Arc::new(BrowseDirectoryPickerFactory),
    );
    registry.register_default(
        "@deepseek-ai/dsh-host-directory-picker-auto",
        Arc::new(AutoDirectoryPickerFactory([
            "webServer".into(),
            "connection".into(),
        ])),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::{DisabledJsBridge, EvalScope};
    use dsh_prelude::serde_json::json;
    use dsh_vendor_loader::units::u101b::{activate, activate_with};

    async fn activate_rows(rows: Vec<Value>) -> dsh_vendor_loader::units::u101b::Booted {
        let mut registry = Registry::default();
        register_host_factories(&mut registry);
        activate(
            rows,
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap()
    }

    struct TypertProvider;

    #[async_trait]
    impl Plugin for TypertProvider {
        fn name(&self) -> &'static str {
            "typert-test-provider"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("typert", Arc::new(()))?;
            Ok(())
        }
    }

    struct EchoMethod;

    #[async_trait]
    impl dsh_api_gateway::RemoteMethod for EchoMethod {
        async fn invoke(
            &self,
            request: dsh_api_gateway::InvokeRemoteRequest,
        ) -> std::result::Result<dsh_api_gateway::RemoteReply, dsh_api_gateway::RemoteError>
        {
            Ok(dsh_api_gateway::RemoteReply::Value(Some(Value::Object(
                request.args,
            ))))
        }
    }

    #[dsh_prelude::tokio::test]
    async fn typert_gateway_and_api_remotes_activate_and_invoke_natively() {
        use dsh_cordis::{EventPlane, EventPlaneProvider};

        let mut registry = Registry::default();
        register_host_factories(&mut registry);
        let plane = Arc::new(EventPlane::new());
        let event_provider = EventPlaneProvider::new(plane.clone());
        let typert = TypertProvider;
        let providers: Vec<&dyn Plugin> = vec![&event_provider, &typert];
        let boot = activate_with(
            vec![
                json!({"id":"api-remote-access","name":"@deepseek-ai/dsh-api-remote-access"}),
                json!({"id":"api-gateway","name":"@deepseek-ai/dsh-api-gateway"}),
                json!({"id":"api-remotes","name":"@deepseek-ai/dsh-api-remotes"}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
            &providers,
        )
        .await
        .unwrap();
        assert_eq!(boot.warnings, Vec::new());
        assert!(boot.active.iter().any(|row| row == "api-remote-access"));
        assert!(boot.active.iter().any(|row| row == "api-gateway"));
        assert!(boot.active.iter().any(|row| row == "api-remotes"));

        let gateway = boot
            .runtime
            .get::<TypertGateway>("typertGateway")
            .expect("typertGateway service");
        let registration = gateway.register("test/echo", Arc::new(EchoMethod)).unwrap();
        let reply = gateway
            .invoke(dsh_api_gateway::InvokeRemoteRequest {
                namespace: "test".into(),
                method: "echo".into(),
                args: json!({"value": 7}).as_object().unwrap().clone(),
                peer: dsh_api_gateway::PeerScope::owner(dsh_api_gateway::Interactions::Answer),
                signal: dsh_api_gateway::AbortSignal::new(),
                uplink: None,
                uplink_window: None,
            })
            .await
            .unwrap();
        let dsh_api_gateway::RemoteReply::Value(Some(value)) = reply else {
            panic!("echo method must return a unary value");
        };
        assert_eq!(value, json!({"value": 7}));

        let guest = dsh_api_gateway::PeerScope::new(
            dsh_api_gateway::PeerId::mint(),
            dsh_api_gateway::Principal::Other {
                kind: "guest".into(),
                fields: Default::default(),
            },
            dsh_api_gateway::Interactions::None,
        );
        let denied = match gateway
            .invoke(dsh_api_gateway::InvokeRemoteRequest {
                namespace: "test".into(),
                method: "echo".into(),
                args: Default::default(),
                peer: guest,
                signal: dsh_api_gateway::AbortSignal::new(),
                uplink: None,
                uplink_window: None,
            })
            .await
        {
            Ok(_) => panic!("guest invocation without a policy must be denied"),
            Err(error) => error,
        };
        assert_eq!(denied.code, "remote-access/denied");
        drop(registration);

        let event = plane.event::<Vec<Value>>("commands/change");
        assert_eq!(event.listener_count(), 1);
        boot.runtime.shutdown().await;
        assert_eq!(event.listener_count(), 0);
    }

    #[dsh_prelude::tokio::test]
    async fn api_remotes_still_reports_missing_gateway_when_dependencies_are_absent() {
        let mut registry = Registry::default();
        register_host_factories(&mut registry);
        let boot = activate_with(
            vec![
                json!({"id":"api-gateway","name":"@deepseek-ai/dsh-api-gateway"}),
                json!({"id":"api-remotes","name":"@deepseek-ai/dsh-api-remotes"}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
            &[],
        )
        .await
        .unwrap();
        assert!(boot.active.is_empty());
        assert!(
            boot.warnings
                .iter()
                .any(|warning| warning.id == "api-remotes"
                    && warning.message == "missing required services: typertGateway")
        );
        boot.runtime.shutdown().await;
    }

    #[test]
    fn typert_gateway_factory_rejects_invalid_config_before_activation() {
        let factory = TypertGatewayFactory(["typert".into(), "remoteAccess".into()]);
        assert!(factory.create(json!({"streamOutboxBytes": 0})).is_err());
    }

    #[dsh_prelude::tokio::test]
    async fn otel_and_product_telemetry_activate_natively() {
        let boot = activate_rows(vec![
            json!({"id":"otel", "name":"@deepseek-ai/dsh-otel"}),
            json!({
                "id":"desktop-product-telemetry",
                "name":"@deepseek-ai/dsh-host-product-telemetry-otel",
                "config":{
                    "serviceName":"deepseek-harness-desktop",
                    "serviceVersion":"test"
                }
            }),
        ])
        .await;
        assert_eq!(boot.active, ["otel", "desktop-product-telemetry"]);
        assert!(boot.runtime.get::<otel::OTel>("otel").is_some());
        assert!(
            boot.runtime
                .get::<product::ProductTelemetry>("productTelemetry")
                .is_some()
        );
        boot.runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn native_directory_picker_registers_the_seam_service() {
        let boot = activate_rows(vec![json!({
            "id":"directory-picker-native",
            "name":"@deepseek-ai/dsh-host-directory-picker-native"
        })])
        .await;
        let service = boot
            .runtime
            .get::<DirectoryPicker>("directoryPicker")
            .expect("directoryPicker service");
        assert_eq!(service.capability().kind(), "native");
        boot.runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn browse_directory_picker_registers_the_seam_service() {
        let boot = activate_rows(vec![json!({
            "id":"directory-picker-browse",
            "name":"@deepseek-ai/dsh-host-directory-picker-browse",
            "config":{"maxEntries": 2}
        })])
        .await;
        let service = boot
            .runtime
            .get::<DirectoryPicker>("directoryPicker")
            .expect("directoryPicker service");
        assert_eq!(service.capability().kind(), "browse");
        boot.runtime.shutdown().await;
    }

    #[test]
    fn browse_factory_rejects_zero_max_entries_before_activation() {
        let result = BrowseDirectoryPickerFactory.create(json!({"maxEntries": 0}));
        let Err(error) = result else {
            panic!("zero maxEntries must fail factory validation");
        };
        assert!(error.to_string().contains("maxEntries"));
    }
}

/// Worker owner of `remoteAccess/*`: the worker `remoteAccess` projection's
/// `invalidate` reaches the native service published under `remoteAccess`.
pub struct RemoteAccessBridgeHandler {
    services: dsh_cordis::WeakServices,
}

impl RemoteAccessBridgeHandler {
    pub fn new(services: dsh_cordis::WeakServices) -> Self {
        Self { services }
    }
}

#[async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for RemoteAccessBridgeHandler {
    async fn call(&self, service: &str, _params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix("remoteAccess/") else {
            return Ok(None);
        };
        match method {
            "invalidate" => {
                // The native service re-pushes every follower, so the
                // principal filter is not forwarded.
                if let Some(service) = self
                    .services
                    .get::<remote_access::RemoteAccessService>("remoteAccess")
                {
                    service.invalidate(None);
                }
                Ok(Some(Value::Null))
            }
            other => Err(format!("unknown remoteAccess operation {other}")),
        }
    }
}
