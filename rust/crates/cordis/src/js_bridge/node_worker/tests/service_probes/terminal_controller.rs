//! The plugins' `terminalController` through a real worker: rc.4's synchronous
//! members, cancellation, and the refusal class its callers test for.
use super::*;

struct TerminalReplies(std::sync::Mutex<Vec<String>>);

#[async_trait]
impl JsHostServiceHandler for TerminalReplies {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        let Some(method) = service.strip_prefix("terminalController/") else {
            return Ok(None);
        };
        self.0.lock().unwrap().push(method.to_owned());
        Ok(Some(match method {
            "open" => {
                assert_eq!(params["agentId"], "synthetic");
                json!({ "handle": 7, "id": "t1", "pid": 42 })
            }
            "changed" => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                return Err("cancelled".into());
            }
            "write" => {
                return Err(json!({ "code": "user-control", "message": "taken over" }).to_string());
            }
            _ => Value::Null,
        }))
    }

    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        let method = service.strip_prefix("terminalController/")?;
        if method == "read" {
            return Some(Err(json!({ "code": "unavailable", "message": "closed" }).to_string()));
        }
        assert_eq!(params["handle"], 7);
        Some(Ok(match method {
            "info" => json!({ "id": "t1", "control": "agent" }),
            "revision" => json!(3),
            "mark" => json!(9),
            "markLines" => json!({ "lines": ["a"], "truncated": false }),
            _ => Value::Null,
        }))
    }
}

#[tokio::test]
async fn an_agent_terminal_answers_as_in_rc4() {
    isolated("terminal_controller::an_agent_terminal_answers_as_in_rc4", async {
        let mut f = Fixture::new();
        let host = Arc::new(TerminalReplies(Default::default()));
        f.bridge.add_host_service_handler(host.clone());
        f.scope.service_names.extend(["agents".into(), "terminalController".into()]);
        // The first plugin starts the worker, which then takes events.
        let early = f.activate("early.mjs", "export function apply() {}").await;
        f.bridge.push_event("agents/snapshot", json!([{"id":"synthetic","scopeKey":"71"}])).await;
        let package = f.dir.path().join("node_modules/@deepseek-ai/dsh-api-terminal-controller");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("package.json"), r#"{"name":"@deepseek-ai/dsh-api-terminal-controller","type":"module","main":"index.js"}"#).unwrap();
        fs::write(package.join("index.js"), "export class AgentTerminalError extends Error { constructor(code, message) { super(message); this.code = code; } }").unwrap();
        let plugin = f.activate("panel.mjs", r#"
import assert from 'node:assert/strict';
import { AgentTerminalError } from '@deepseek-ai/dsh-api-terminal-controller';
export const inject = ['agents', 'terminalController'];
export async function apply(ctx) {
  const agent = ctx.agents.get('synthetic');
  // The Agent's context finds the services of its composition.
  assert.equal(typeof agent.ctx.get('terminalController').openForAgent, 'function');
  assert.equal(agent.ctx.get('no-such-service'), undefined);
  const terminal = await ctx.terminalController.openForAgent(agent, { title: 'x' }, new AbortController().signal);
  assert.deepEqual([terminal.id, terminal.pid, terminal.info.control, terminal.revision], ['t1', 42, 'agent', 3]);
  const mark = terminal.mark();
  assert.deepEqual(mark.lines(), { lines: ['a'], truncated: false });
  mark.dispose();
  assert.throws(() => terminal.read({}), (error) => error instanceof AgentTerminalError && error.code === 'unavailable');
  await assert.rejects(terminal.write('x'), (error) => error instanceof AgentTerminalError && error.code === 'user-control');
  const stop = new AbortController();
  const waiting = terminal.changed(3, stop.signal);
  stop.abort(new Error('enough'));
  await assert.rejects(waiting, /enough/);
}
"#).await;
        // `forget` follows garbage collection, which may run at any time.
        let mut calls = host.0.lock().unwrap().clone();
        calls.retain(|call| call != "forget");
        assert_eq!(calls, ["open", "write", "changed", "cancel"]);
        f.dispose(&plugin).await;
        f.dispose(&early).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}
