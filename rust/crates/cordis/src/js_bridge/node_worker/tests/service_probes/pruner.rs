//! Exercise the projected pruner from a real worker, using only a synthetic
//! mirrored log. The host fixture commits events; it does not implement pruning.
use super::*;

#[derive(Default)]
struct Commits(std::sync::Mutex<Vec<Value>>);

#[async_trait]
impl JsHostServiceHandler for Commits {
    async fn call(&self, _: &str, _: Value) -> Result<Option<Value>, String> {
        Ok(None)
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service != "agents/commitEvent" {
            return None;
        }
        let mut committed = self.0.lock().unwrap();
        let seq = 2 + committed.len();
        if params["agentId"] != "prune-fixture" || params["from"] != json!(seq) {
            return Some(Err("wrong session or stale mirror".into()));
        }
        let mut event = json!({
            "seq":seq, "time":42, "kind":params["kind"], "data":params["data"],
        });
        for field in ["surfaceOp", "sourceEventSeqs"] {
            if let Some(value) = params.get(field) {
                event[field] = value.clone();
            }
        }
        committed.push(event.clone());
        Some(Ok(json!({"events":[event]})))
    }
}

fn descriptor(head: usize) -> Value {
    json!({
        "nativePruner":true,
        "marker":"\n\n[... tool result middle pruned ...]\n\n",
        "config":{"thresholdChars":64,"headChars":head,"tailChars":1},
    })
}

#[cfg(unix)]
#[tokio::test]
async fn scoped_pruner_commits_shadow_and_ordered_replacement() {
    isolated("pruner::scoped_pruner_commits_shadow_and_ordered_replacement", async {
        let mut f = Fixture::new();
        let host = Arc::new(Commits::default());
        f.bridge.add_host_service_handler(host.clone());
        f.scope = f.scope.clone().with_service("toolResultPruner", descriptor(1));
        let listener = f.activate("listen.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  const p = globalThis.firstPruner = ctx.toolResultPruner;
  assert.equal(ctx.get('toolResultPruner').config.headChars, 1);
  assert.ok(Object.isFrozen(p.config));
  assert.equal(p.measureContent([{type:'text',text:'😀é'}, {type:'image'}]), 2);
  assert.equal(p.pruneContent([{type:'text',text:'x'.repeat(64)}]), null);
  const limits = { thresholdChars: 45, headChars: 2, tailChars: 1 };
  assert.equal(p.measureContent(p.pruneContent([{type:'text',text:'x'.repeat(64)}], limits)), 42);
  assert.throws(() => p.pruneContent([], { headChars: 64 }), /at most thresholdChars/);
  assert.throws(() => p.pruneContent([], { head: 1 }), /unknown limit/);
  ctx.on('session/event', session => { globalThis.prunerSession = session; });
}
"#).await;
        let events = json!([
            {"seq":0,"kind":"tool/result","time":1,"surfaceOp":"append","data":{
                "extra":42,"message":{"source":{"callId":"c1"},"content":[
                    {"type":"text","text":format!("😀{}", "x".repeat(65)),"meta":true},
                    {"type":"image","url":"fixture"}, {"type":"text","text":"界"}
                ]}
            }},
            {"seq":1,"kind":"tool/result","time":2,"surfaceOp":"append","data":{
                "message":{"source":{"callId":"c2"},"content":[{"type":"text","text":"ok"}]}
            }}
        ]);
        f.bridge.push_event("host/event", json!({
            "name":"session/event", "agentId":"prune-fixture", "sessionEvents":events,
        })).await;
        f.scope = f.scope.clone().with_service("toolResultPruner", descriptor(2));
        let second = f.activate("prune.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.toolResultPruner.config.headChars, 2);
  const p = globalThis.firstPruner;
  assert.equal(p.config.headChars, 1);
  const session = globalThis.prunerSession;
  const marker = '\n\n[... tool result middle pruned ...]\n\n';
  const after = marker.length + 2;
  assert.deepEqual(p.pruneSession(session), {
    pruned:[{originalSeq:0,replacementSeq:3,callId:'c1',charsBefore:67,charsAfter:after}],
    charsRemoved:67-after,
  });
  assert.deepEqual(session.surface.nodes, [3,1]);
  assert.deepEqual(session.eventAt(3).data.message.content, [
    {type:'text',text:'😀'+marker,meta:true}, {type:'image',url:'fixture'}, {type:'text',text:'界'},
  ]);
  assert.equal(session.eventAt(3).data.extra,42);
  assert.equal(session.eventAt(0).data.message.content[0].text,'😀'+'x'.repeat(65));
}
"#).await;
        let committed = host.0.lock().unwrap().clone();
        assert_eq!(committed.len(), 2);
        assert_eq!(committed[0]["kind"], "compaction/prune");
        assert_eq!(committed[0]["data"], json!({"shadowedRange":{"start":0,"end":0},"shadowedSeqs":[0]}));
        assert_eq!(committed[1]["kind"], "tool/result");
        assert_eq!(committed[1]["surfaceOp"], json!({"op":"replace","startSeq":0,"endSeq":0}));
        assert_eq!(committed[1]["sourceEventSeqs"], json!([0]));
        f.bridge.push_event("host/event", json!({
            "name":"session/event", "agentId":"prune-fixture", "sessionEvents":committed,
        })).await;
        f.scope.services.clear();
        f.scope.service_names.clear();
        let absent = f.activate("absent.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.get('toolResultPruner'), undefined);
  assert.deepEqual(globalThis.prunerSession.surface.nodes, [3,1]);
  assert.deepEqual(globalThis.firstPruner.pruneSession(globalThis.prunerSession), {pruned:[],charsRemoved:0});
}
"#).await;
        assert_eq!(host.0.lock().unwrap().len(), 2);
        for id in [&absent, &second, &listener] {
            f.dispose(id).await;
        }
    }).await;
}
