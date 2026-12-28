//! Probe the checked-in JS provider classes, not native service descriptors.
//! These are deliberately narrow, in-memory worker contracts. They do not
//! establish that a profile mounts these providers or projects native owners.

use super::*;

macro_rules! package {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../packages/",
            $file
        ))
    };
}

// Load only the named top-level declaration. Node strips its erasable types
// in the private .mts fixture. Keep constructors and method bodies unchanged;
// static Schemastery defaults are supplied directly at construction instead.
fn declaration(source: &str, signature: &str) -> String {
    let start = source
        .find(signature)
        .expect("provider declaration missing");
    let rest = &source[start..];
    let end = rest.find("\n}\n").expect("provider declaration not closed");
    let mut body = rest[..end + 2].to_owned();
    if let Some(start) = body.find("\n  static Config") {
        let end = body[start..]
            .find("\n  })")
            .expect("provider schema not closed");
        body.replace_range(start..start + end + "\n  })".len(), "");
    }
    body
}

// Minimal Cordis base only: publication, caller tracking and lifetime belong
// to the real worker. No dependency is allowed to open a transport or process.
const BASE: &str = r#"
const HarnessError = Error;
class Service {
  static init = Symbol('init');
  constructor(ctx, name) {
    this.ctx = ctx;
    Object.defineProperty(this, Symbol.for('cordis.tracker'), {value: {property: 'ctx'}});
    ctx.reflect.provide(name, this);
  }
}
"#;

async fn exercise(name: &str, declarations: &[String], setup: &str, assertions: &str) {
    let f = Fixture::new();
    let source = format!(
        "{BASE}\n{}\nexport function apply(ctx) {{\n{setup}\n}}",
        declarations.join("\n")
    );
    let provider = f.activate("runtime.mts", &source).await;
    let consumer = format!(
        r#"
import assert from 'node:assert/strict';
export const inject = [{name:?}];
export async function apply(ctx) {{
  const service = ctx[{name:?}];
  assert.equal(service.ctx, ctx);
  assert.equal(ctx.isolate({name:?}).get({name:?}), undefined);
  {assertions}
  globalThis.probedRuntime = {name:?};
}}
"#
    );
    let caller = f.activate("consumer.mjs", &consumer).await;
    assert_eq!(
        f.bridge
            .eval_expression("globalThis.probedRuntime", &f.scope)
            .await
            .unwrap(),
        EvalValue::Value(json!(name)),
    );
    f.dispose(&caller).await;
    f.dispose(&provider).await;
    let check = f.activate("withdrawn.mjs", &format!(
        "import assert from 'node:assert/strict'; export function apply(ctx) {{ assert.equal(ctx.get({name:?}), undefined); }}"
    )).await;
    f.dispose(&check).await;
}

#[tokio::test]
async fn gateway_event_source_lifetime_without_clients() {
    isolated(
        "runtime_services::gateway_event_source_lifetime_without_clients",
        async {
            exercise(
                "typertGateway",
                &[declaration(
                    package!("api/gateway/src/index.ts"),
                    "export class TypertGatewayService",
                )],
                "new TypertGatewayService(ctx.isolate('connection').isolate('webServer'), {});",
                r#"
  assert.equal(service.hasLiveClient(), false);
  assert.deepEqual(service.getPendingRemoteEvents(), []);
  const signals = [];
  const source = signal => {
    signals.push(signal);
    return (async function* () {
      await new Promise(resolve => signal.addEventListener('abort', resolve, {once: true}));
    })();
  };
  const host = {home: 'fixture'};
  const dispose = service.registerRemoteEvents(source, host);
  assert.throws(() => service.registerRemoteEvents(source, host), /already registered/);
  assert.equal(signals.length, 1);
  await dispose();
  assert.equal(signals[0].aborted, true);
  const next = service.registerRemoteEvents(source, host);
  await dispose();
  assert.equal(signals[1].aborted, false);
  await next();
  assert.equal(signals[1].aborted, true);
"#,
            )
            .await;
        },
    )
    .await;
}

#[tokio::test]
async fn webhook_rules_register_and_drain_without_dispatch() {
    isolated(
        "runtime_services::webhook_rules_register_and_drain_without_dispatch",
        async {
            // The repository provider is a compatibility reference, not evidence
            // that the webhook package ships in every rc.4 installation.
            exercise(
                "webhookRuntime",
                &[declaration(
                    package!("experimental/webhook/src/index.ts"),
                    "export class WebhookRuntime",
                )],
                "new WebhookRuntime(ctx);",
                r#"
  const rule = {id: 'probe', kind: 'local', run() { assert.fail('no delivery'); }};
  assert.throws(() => service.register({...rule, id: ' '}), /non-empty string/);
  const dispose = service.register(rule);
  assert.throws(() => service.register(rule), /already registered/);
  await dispose();
  const replacement = service.register(rule);
  await dispose();
  assert.throws(() => service.register(rule), /already registered/);
  await replacement();
"#,
            )
            .await;
        },
    )
    .await;
}

#[tokio::test]
async fn headless_worktree_refuses_traversal_before_lookup() {
    isolated("runtime_services::headless_worktree_refuses_traversal_before_lookup", async {
        let source = package!("experimental/worktree/src/index.ts");
        // No archive reclamation, projection initialization, Git or session
        // services: invalid input must fail before even inspecting the agent.
        exercise(
            "worktrees",
            &[
                declaration(source, "function relativePath("),
                declaration(package!("experimental/worktree/src/error.ts"), "export class WorktreeError"),
                declaration(source, "export class WorktreeService"),
                "const MAX_TIMER_DELAY_MS = 2147483647;".into(),
            ],
            r#"
  new WorktreeService(ctx.isolate('settings'), {
    directory: 'pool', namePrefix: 'probe-', gitCommand: 'unused', nodeCommand: 'unused',
    timeoutMs: 1000, graceMs: 1000, maxOutputBytes: 1024,
  });
"#,
            r#"
  assert.equal(await service.cleanupOf('synthetic', null), null);
  const agent = new Proxy({}, {get() { assert.fail('agent lookup'); }});
  await assert.rejects(service.enter(agent, {name: '../outside'}), {code: 'WORKTREE_INVALID_ARGUMENT'});
"#,
        ).await;
    }).await;
}

#[tokio::test]
async fn workflow_rejects_invalid_metadata_before_script_access() {
    isolated("runtime_services::workflow_rejects_invalid_metadata_before_script_access", async {
        let contract = package!("workflow/workflow/src/index.ts");
        let validation = package!("workflow/workflow-ptc/src/meta.ts");
        // No script, parent, run constructor, runtime execution method or
        // subagents exist here. Only the real synchronous refusal is reachable.
        exercise(
            "workflowEngine",
            &[
                declaration(contract, "export class WorkflowError"),
                declaration(contract, "export abstract class WorkflowEngine"),
                declaration(validation, "function validateMetaShape("),
                declaration(validation, "export function validateMeta("),
                declaration(package!("workflow/workflow-ptc/src/index.ts"), "class PtcWorkflowEngine"),
            ],
            r#"
  const scope = ctx.extend({ptcRuntime: {language: 'typescript'}});
  new PtcWorkflowEngine(scope, {});
"#,
            r#"
  const invalid = {meta: {}, get script() { assert.fail('script accessed'); }};
  assert.throws(() => service.start(invalid), error =>
    error.code === 'META_INVALID' && /meta.name/.test(error.message) && /meta.description/.test(error.message));
"#,
        ).await;
    }).await;
}

/// dsh-deltabox replaces the shell and accepts no other than its own.
#[tokio::test]
async fn a_service_is_an_instance_of_the_class_that_provides_it() {
    // `instanceof` as `Service` of the original answers it.
    let setup = r#"
  class Base extends Service {
    static [Symbol.hasInstance](instance) {
      let constructor = instance?.constructor;
      while (constructor) {
        constructor = constructor.prototype?.constructor;
        if (constructor === this) return true;
        constructor &&= Object.getPrototypeOf(constructor);
      }
      return false;
    }
  }
  class Own extends Base { Part = class { kind = 'part'; }; answer() { return 42; } }
  class Other extends Base {}
  globalThis.probedClasses = { Base, Own, Other };
  new Own(ctx, 'ownService');
"#;
    let assertions = r#"
  const { Base, Own, Other } = globalThis.probedClasses;
  for (const seen of [service, ctx.get('ownService')]) {
    assert.ok(seen instanceof Own && seen instanceof Base);
    assert.ok(!(seen instanceof Other));
    assert.equal(seen.constructor, Own);
    assert.equal(new seen.Part().kind, 'part');
    assert.equal(seen.answer(), 42);
  }
"#;
    exercise("ownService", &[], setup, assertions).await;
}
