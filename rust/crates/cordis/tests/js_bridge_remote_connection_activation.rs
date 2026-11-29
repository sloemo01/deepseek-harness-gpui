use dsh_cordis::js_bridge::{
    JsBridge, JsBridgePlugin, JsBridgeProvider, JsHostServiceHandler, JsPluginSpec,
};
use dsh_cordis::{Plugin, Runtime};
use dsh_prelude::async_trait;
use serde_json::{Value, json};
use std::fs;
use std::sync::{Arc, Mutex};

struct Presence(&'static str);
#[async_trait]
impl Plugin for Presence {
    fn name(&self) -> &'static str {
        "presence"
    }
    async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
        ctx.provide_dynamic(self.0, Arc::new(0_u8))?;
        Ok(())
    }
}

struct TestCredentialSurface {
    bridge: Arc<dyn JsBridge>,
    record: Mutex<Option<Value>>,
}
#[async_trait]
impl JsHostServiceHandler for TestCredentialSurface {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if service != "credentials/modifyRecord" {
            return Ok(None);
        }
        let callback_id = params
            .get("callbackId")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing callbackId".to_owned())?;
        let current = self.record.lock().expect("record poisoned").clone();
        let replacement = self
            .bridge
            .invoke_service_callback(callback_id, json!([current]))
            .await
            .map_err(|e| e.to_string())?;
        *self.record.lock().expect("record poisoned") =
            (!replacement.is_null()).then(|| replacement.clone());
        Ok(Some(replacement))
    }
}

#[tokio::test]
async fn legacy_remote_connection_activation_surfaces_are_live() {
    let dir = std::env::temp_dir().join(format!("dsh-remote-activation-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("remote-probe.mjs"), r#"
export default class RemoteConnectionProbe {
  static inject = ['connection', 'connection.authentication', 'credentials', 'webServer', 'webApp'];
  constructor(ctx) { this.ctx = ctx; }
  async [Symbol.for('cordis.init')]() {
    await this.ctx.credentials.modifyRecord('client-remote-connection/browser-session', async (current) =>
      current ?? { kind: 'grant', payload: { version: 1, secret: 'x' } });
    const peer = this.ctx.connection.createPeer({ principal: { kind: 'owner' } });
    this.ctx.effect(function* () {
      yield this.ctx.connection.authentication.register({ authenticate: () => peer });
      yield this.ctx.webServer.register({ kind: 'exact', path: '/', auth: 'anonymous', resource: async () => new Response('ok') });
    }.bind(this));
  }
}
"#).unwrap();
    let bridge: Arc<dyn JsBridge> = Arc::new(dsh_cordis::js_bridge::NodeJsBridge::default());
    let _surface = bridge
        .register_host_surface(Arc::new(TestCredentialSurface {
            bridge: bridge.clone(),
            record: Mutex::new(None),
        }))
        .unwrap();
    let mut runtime = Runtime::new();
    runtime.mount(&JsBridgeProvider::new(bridge)).await.unwrap();
    for key in [
        "connection",
        "connection.authentication",
        "credentials",
        "webServer",
        "webApp",
    ] {
        runtime.mount(&Presence(key)).await.unwrap();
    }
    runtime
        .mount(&JsBridgePlugin::new(
            JsPluginSpec::new("remote-connection", "./remote-probe.mjs")
                .with_base_url(dir.display().to_string()),
        ))
        .await
        .expect("oracle remote-connection activation surfaces must be live");
    runtime.shutdown().await;
}
