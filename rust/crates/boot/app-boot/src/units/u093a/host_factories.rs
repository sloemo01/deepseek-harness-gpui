//! Native factories for product Host plugins whose migration units are complete.
//!
//! This module owns only composition glue: it adapts the owning crates' public
//! service types to Loader factories and Cordis service keys. Incomplete Host
//! backends deliberately have no factory here, so their rows cannot silently
//! pretend to be native.

use std::sync::Arc;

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
            Some(product::Compression::Gzip) => Some(otel::Compression::Gzip),
            // The OTel backend currently exposes only gzip-or-unset. An explicit
            // product `none` therefore remains unset here; that backend type gap
            // is owned by the telemetry crate rather than hidden in this adapter.
            Some(product::Compression::None) | None => None,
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::{DisabledJsBridge, EvalScope};
    use dsh_prelude::serde_json::json;
    use dsh_vendor_loader::units::u101b::activate;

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
