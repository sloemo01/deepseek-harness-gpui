//! A host plugin reads the live graph synchronously, not a loader snapshot.
use super::*;

#[derive(Default)]
struct GraphProbe(std::sync::atomic::AtomicUsize);

#[async_trait]
impl JsHostServiceHandler for GraphProbe {
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service != "clientModules/graph" {
            return None;
        }
        if params != &json!({}) {
            return Some(Err("unexpected client graph arguments".into()));
        }
        let n = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n >= 2 {
            return Some(Err("clientModules is not active".into()));
        }
        Some(Ok(json!({
            "rev": format!("graph-{n}"),
            "release": {"version": "fixture"},
            "entries": [{"id":"example", "url":"/plugins/example", "rev":"a", "config":{"theme":"dark"}}],
            "batches": [{"phase":"application", "url":"/plugins/batch", "rev":"b", "entries":["example"]}]
        })))
    }

    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

#[tokio::test]
async fn host_graph_is_synchronous_and_tracks_the_registry() {
    isolated("client_graph::host_graph_is_synchronous_and_tracks_the_registry", async {
        let mut f = Fixture::new();
        let host = Arc::new(GraphProbe::default());
        f.bridge.add_host_service_handler(host.clone());
        f.scope.service_names.push("clientModules".into());
        let consumer = f.activate("consumer.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['clientModules'];
export function apply(ctx) {
  const graph = ctx.clientModules.graph();
  assert.equal(graph.rev, 'graph-0');
  assert.equal(graph.release.version, 'fixture');
  assert.deepEqual(graph.entries.map(row => row.id), ['example']);
  assert.deepEqual(graph.entries[0].config, {theme: 'dark'});
  assert.deepEqual(graph.batches[0].entries, ['example']);
  const service = ctx.get('clientModules');
  assert.equal(service.graph({principal: {kind: 'owner'}}).rev, 'graph-1');
  assert.equal(service.graphFor, undefined);
  assert.throws(() => service.graph(), /clientModules is not active/);
}
"#).await;
        assert_eq!(host.0.load(std::sync::atomic::Ordering::Relaxed), 3);
        f.dispose(&consumer).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}
