//! Exercise the public Team writer, including its synchronous visibility and
//! asynchronous durability boundary, without a real store or model.
use super::*;

#[derive(Default)]
struct TeamReplies {
    selections: AtomicUsize,
    flushes: AtomicUsize,
}

#[async_trait]
impl JsHostServiceHandler for TeamReplies {
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if service != "agentTeams/setEnabled" {
            return None;
        }
        let step = self.selections.fetch_add(1, Ordering::SeqCst);
        let (enabled, from, events) = match step {
            0 => (false, 0, json!([{"type":"team/mode","seq":0,"time":1,"data":{"enabled":true}}])),
            1 => (true, 1, json!([{"type":"team/mode","seq":1,"time":2,"data":{"enabled":true}}])),
            2 => (true, 2, json!([])),
            3 => (false, 2, json!([{"type":"team/mode","seq":2,"time":3,"data":{"enabled":false}}])),
            _ => return Some(Err("unexpected team selection".into())),
        };
        Some(if params == &json!({"agentId":"root","scopeKey":"71","enabled":enabled,"from":from}) {
            Ok(json!({"events":events,"inheritedEventCount":1}))
        } else {
            Err("unexpected Team target or payload".into())
        })
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if service != "sessions/flush" {
            return Ok(None);
        }
        if params != json!({"id":"root"}) {
            return Err("unexpected flush target".into());
        }
        if self.flushes.fetch_add(1, Ordering::SeqCst) == 1 {
            return Err("persistence unavailable".into());
        }
        Ok(Some(json!(true)))
    }
}

#[tokio::test]
async fn root_selection_is_visible_before_flush_and_retries_without_append() {
    isolated("team_mode::root_selection_is_visible_before_flush_and_retries_without_append", async {
        let mut f = Fixture::new();
        let host = Arc::new(TeamReplies::default());
        f.bridge.add_host_service_handler(host.clone());
        for name in ["agents", "sessions", "subagents", "agentTeams"] {
            f.scope.service_names.push(name.into());
        }
        // Roster pushes intentionally do not start a worker. Keep a consumer
        // mounted so both snapshots reach the mirror before testing selection.
        let observer = f.activate("team-observer.mjs", r#"
import assert from 'node:assert/strict';
export function apply(ctx) { assert.equal(ctx.agents.list().length, 0); }
"#).await;
        f.bridge.push_event("agents/snapshot", json!([
            {"id":"root","scopeKey":"71"},
            {"id":"child","scopeKey":"72","isSubagent":true,"parentSessionId":"root"}
        ])).await;
        f.bridge.push_event("subagents/snapshot", json!({"children":[
            {"childId":"child","parentId":"root","rootId":"root"}
        ]})).await;
        let plugin = f.activate("select-team.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['agents', 'agentTeams', 'subagents'];
export async function apply(ctx) {
  const root = ctx.agents.get('root'), child = ctx.agents.get('child');
  assert.equal(root?.id, 'root');
  assert.equal(child?.id, 'child');
  assert.equal(ctx.subagents.rootOf(child), root);
  globalThis.oldTeamRoot = root;
  const team = ctx.agentTeams;
  const aborted = AbortSignal.abort(new Error('cancelled'));
  await assert.rejects(team.setEnabled(child, true, aborted), {code:'TEAM_LEAD_REQUIRED'});
  await assert.rejects(team.setEnabled(root, true, aborted), /cancelled/);
  await assert.rejects(team.setEnabled({...root}, true), {code:'UNAUTHORIZED'});
  await assert.rejects(team.setEnabled(root, 1), TypeError);
  assert.equal(await team.setEnabled(root, false), undefined);
  assert.equal(team.isEnabled(root), false, 'inherited selection must not apply');
  const failed = team.setEnabled(root, true);
  assert.equal(team.isEnabled(child), true, 'visible to descendants before flush');
  await assert.rejects(failed, /persistence unavailable/);
  assert.equal(team.isEnabled(root), true);
  assert.equal(await team.setEnabled(root, true), undefined);
  assert.equal(root.session.events.length, 2);
  await team.setEnabled(root, false);
  assert.equal(team.isEnabled(child), false);
}
"#).await;
        f.bridge.push_event("agents/snapshot", json!([{"id":"root","scopeKey":"73"}])).await;
        let stale = f.activate("stale-team.mjs", r#"
import assert from 'node:assert/strict';
export async function apply(ctx) {
  await assert.rejects(ctx.agentTeams.setEnabled(globalThis.oldTeamRoot, true), {code:'UNAUTHORIZED'});
}
"#).await;
        assert_eq!(host.selections.load(Ordering::SeqCst), 4);
        assert_eq!(host.flushes.load(Ordering::SeqCst), 4);
        f.dispose(&stale).await;
        f.dispose(&plugin).await;
        f.dispose(&observer).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}

/// A child creates and claims a task of its root; the second call is given up.
#[derive(Default)]
struct TaskReplies(std::sync::Mutex<Vec<(String, Value)>>);

#[async_trait]
impl JsHostServiceHandler for TaskReplies {
    fn call_sync(&self, service: &str, params: &Value) -> Option<Result<Value, String>> {
        if !service.starts_with("agentTeams/") {
            return None;
        }
        self.0.lock().unwrap().push((service.to_owned(), params.clone()));
        Some(match service {
            "agentTeams/listTasks" => Ok(json!([{"id":"task-1"}])),
            "agentTeams/getTask" => {
                Err(json!({"code":"TEAM_TASK_NOT_FOUND","message":"no such task"}).to_string())
            }
            _ => Ok(Value::Null),
        })
    }

    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        self.0.lock().unwrap().push((service.to_owned(), params.clone()));
        match service {
            "agentTeams/createTask" => Ok(Some(json!({"id":"task-1","revision":1}))),
            "agentTeams/updateTask" => {
                let given_up = || {
                    self.0.lock().unwrap().iter().any(|(name, call)| {
                        name == "agentTeams/abortTask" && call["key"] == params["key"]
                    })
                };
                while !given_up() {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
                Err(json!({"code":"ABORTED","message":"cancelled"}).to_string())
            }
            "sessions/events" => Ok(Some(json!({"events":[
                {"type":"team/task","seq":0,"time":1,"data":{"version":2}}
            ]}))),
            _ => Ok(None),
        }
    }
}

#[tokio::test]
async fn members_work_on_the_task_board() {
    isolated("team_mode::members_work_on_the_task_board", async {
        let mut f = Fixture::new();
        let host = Arc::new(TaskReplies::default());
        f.bridge.add_host_service_handler(host.clone());
        for name in ["agents", "sessions", "subagents", "agentTeams"] {
            f.scope.service_names.push(name.into());
        }
        let observer = f.activate("task-observer.mjs", "export function apply() {}").await;
        f.bridge.push_event("agents/snapshot", json!([
            {"id":"root","scopeKey":"71"},
            {"id":"child","scopeKey":"72","isSubagent":true,"parentSessionId":"root"}
        ])).await;
        f.bridge.push_event("subagents/snapshot", json!({"children":[
            {"childId":"child","parentId":"root","rootId":"root"}
        ]})).await;
        let plugin = f.activate("tasks.mjs", r#"
import assert from 'node:assert/strict';
export const inject = ['agents', 'agentTeams'];
export async function apply(ctx) {
  const root = ctx.agents.get('root'), child = ctx.agents.get('child'), team = ctx.agentTeams;
  const request = { subject: 'Read', description: 'All', blockedBy: ['task-0'] };
  assert.deepEqual(await team.createTask(child, request), { id: 'task-1', revision: 1 });
  assert.equal(root.session.events.at(-1).type, 'team/task', 'in the log before the call ends');
  assert.deepEqual(team.listTasks(child), [{ id: 'task-1' }]);
  assert.throws(() => team.getTask(root, 'task-9'), { name: 'TeamError', code: 'TEAM_TASK_NOT_FOUND', message: 'no such task' });
  assert.throws(() => team.listTasks({ ...root }), { name: 'SubagentError', code: 'UNAUTHORIZED' });
  const given = new AbortController(), reason = new Error('enough');
  const update = team.updateTask(root, { taskId: 'task-1', expectedRevision: 1, action: 'claim' }, given.signal);
  setTimeout(() => given.abort(reason), 20);
  await assert.rejects(update, (error) => error === reason);
  await assert.rejects(team.createTask(root, request, AbortSignal.abort(reason)), (error) => error === reason);
}
"#).await;
        let mut calls = host.0.lock().unwrap().clone();
        calls.retain(|(name, _)| name.starts_with("agentTeams/"));
        assert_eq!(calls[0].0, "agentTeams/createTask");
        assert_eq!(calls[0].1["agentId"], "child");
        assert_eq!(calls[0].1["scopeKey"], "72");
        assert_eq!(calls[0].1["request"]["blockedBy"], json!(["task-0"]));
        assert_eq!(calls.iter().filter(|(name, _)| name == "agentTeams/createTask").count(), 1);
        f.dispose(&plugin).await;
        f.dispose(&observer).await;
        f.bridge.shutdown().await.unwrap();
    }).await;
}
