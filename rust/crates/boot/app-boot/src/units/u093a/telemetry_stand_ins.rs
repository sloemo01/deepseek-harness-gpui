//! The names of the original's telemetry services that DSH has no part of its
//! own for. A plugin that needs one of them starts; what it reports is dropped
//! in the plugin worker (`telemetry_stand_ins.js`). DSH sends no usage data and
//! asks no server for configuration.

use std::sync::Arc;

use dsh_cordis::{Context, Plugin};
use dsh_prelude::{anyhow, async_trait};

/// Holds the place of a service; it has nothing to call.
pub struct TelemetryStandIn;

pub struct TelemetryStandIns;

#[async_trait]
impl Plugin for TelemetryStandIns {
    fn name(&self) -> &'static str {
        "telemetry-stand-ins"
    }

    async fn apply(&self, ctx: &Context) -> anyhow::Result<()> {
        ctx.provide("productAnalytics", Arc::new(TelemetryStandIn))?;
        ctx.provide("remoteConfig", Arc::new(TelemetryStandIn))?;
        // The row that owns this name starts only with a client version.
        if std::env::var_os("DSH_CLIENT_VERSION").is_none() {
            ctx.provide("productTelemetry", Arc::new(TelemetryStandIn))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_cordis::js_bridge::{EvalScope, JsBridge, JsHostServiceHandler, JsPluginSpec, NodeJsBridge};
    use dsh_prelude::serde_json::{Value, json};
    use dsh_prelude::tokio;
    use std::sync::Mutex;

    /// Every call a plugin's use of the services sends to the Host.
    struct Asked(Mutex<Vec<String>>);
    #[async_trait]
    impl JsHostServiceHandler for Asked {
        async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
            self.call_sync(service, &params).transpose()
        }
        fn call_sync(&self, service: &str, _: &Value) -> Option<Result<Value, String>> {
            self.0.lock().unwrap().push(service.into());
            None
        }
    }

    #[tokio::test]
    async fn telemetry_of_a_plugin_goes_nowhere() {
        let dir = tempfile::tempdir().unwrap();
        // The one address the plugin names; it would answer a connection.
        let collector = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let plugin = r#"
import net from 'node:net';
export const inject = ['productAnalytics', 'productTelemetry', 'remoteConfig', 'otel'];
export async function apply(ctx) {
  const opened = [], url = 'http://COLLECTOR/v1/logs';
  const connect = net.Socket.prototype.connect;
  net.Socket.prototype.connect = function (...args) { opened.push('socket'); return connect.apply(this, args); };
  const fetched = globalThis.fetch;
  globalThis.fetch = (...args) => { opened.push('fetch'); return fetched(...args); };
  const event = { eventName: 'mine', body: 'mine', timestamp: 1, attributes: { a: 1 } };
  const analytics = [await ctx.productAnalytics.enabled(), await ctx.productAnalytics.report(event)];
  const stop = new AbortController(), policy = ctx.productAnalytics.watchPolicy(stop.signal);
  analytics.push((await policy.next()).value);
  stop.abort();
  analytics.push((await policy.next()).done);
  const heard = [];
  const off = ctx.remoteConfig.subscribe((snapshot) => { heard.push(snapshot === ctx.remoteConfig.get()); });
  ctx.remoteConfig.subscribe(() => { throw new Error('mine'); });
  off();
  const reporter = ctx.otel.createEventReporter({ exporter: { url }, resourceAttributes: {}, scope: { name: 'mine' }, processor: { maxExportBatchSize: 1 }, onFailure() {} });
  reporter.emit(event);
  const logs = ctx.otel.createSessionLogReporter({ exporter: { url } });
  logs.reportSessionLogBatch({ events: [] });
  await Promise.all([reporter.shutdown(), logs.shutdown()]);
  globalThis.__telemetry = { analytics, emitted: ctx.productTelemetry.emit(event) === undefined, heard,
    config: [ctx.remoteConfig.get(), Object.isFrozen(ctx.remoteConfig.get())], facts: await ctx.otel.settleExecutionEnvironment(), opened };
  await new Promise((resolve) => setTimeout(resolve, 200));
}
"#;
        let plugin = plugin.replace("COLLECTOR", &collector.local_addr().unwrap().to_string());
        // Every connection that says something, with its first bytes. Other
        // programs look at new local ports with nothing or an empty `GET /`,
        // which no exporter sends.
        let arrived = Arc::new(Mutex::new(Vec::new()));
        let seen = arrived.clone();
        let _collecting = tokio::spawn(async move {
            while let Ok((mut socket, peer)) = collector.accept().await {
                let mut bytes = vec![0; 512];
                let wait = std::time::Duration::from_millis(150);
                let read = tokio::time::timeout(wait, tokio::io::AsyncReadExt::read(&mut socket, &mut bytes)).await;
                bytes.truncate(read.ok().and_then(Result::ok).unwrap_or(0));
                let request = String::from_utf8_lossy(&bytes);
                if !(request.is_empty() || request.starts_with("GET / ") && request.ends_with("\r\n\r\n")) {
                    seen.lock().unwrap().push(format!("{peer}: {request:?}"));
                }
            }
        });
        std::fs::write(dir.path().join("mine.mjs"), plugin).unwrap();
        let mut runtime = Runtime::new();
        runtime.mount(&TelemetryStandIns).await.unwrap();
        let bridge = Arc::new(NodeJsBridge::default());
        let asked = Arc::new(Asked(Mutex::default()));
        bridge.add_host_service_handler(asked.clone());
        let mut scope = EvalScope::new();
        scope.service_names = runtime.service_names().into_iter().map(Into::into).collect();
        scope.service_names.push("otel".into());
        let spec = JsPluginSpec::new("mine", "./mine.mjs").with_base_url(dir.path().to_string_lossy().into_owned());
        bridge.activate_plugin(&spec, &scope).await.unwrap();
        let read = bridge.eval_expression("globalThis.__telemetry", &scope).await.unwrap().into_json();
        assert_eq!(read["analytics"], json!([false, null, false, true]));
        assert_eq!(read["emitted"], true);
        assert_eq!(read["heard"], json!([true]));
        let config = json!({ "source": "default", "features": { "auto_enable_experimental_plugins": false } });
        assert_eq!(read["config"], json!([config, true]));
        assert_eq!(read["facts"], json!({}));
        assert_eq!(read["opened"], json!([]), "no connection");
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let arrived = arrived.lock().unwrap().clone();
        assert!(arrived.is_empty(), "the address was asked: {arrived:?}");
        let asked = asked.0.lock().unwrap().clone();
        assert!(!asked.iter().any(|call| ["product", "otel", "remoteConfig"].iter().any(|name| call.contains(name))), "{asked:?}");
        bridge.shutdown().await.unwrap();
    }
}
