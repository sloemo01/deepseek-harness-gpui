//! Exercise the repository's analytics methods across worker plugin boundaries.
//! Do not import provider modules: their constructors attach real collection,
//! account and exporter services. Only the named methods reach the fixture.
//! Remote config is absent from this checkout. Only its ignored reference
//! probe requires a local rc.4 stage, never a running provider or a fetch.

use super::*;

const ANALYTICS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../packages/client/product-analytics/src/index.ts"
));
const TELEMETRY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../packages/host/product-telemetry-otel/src/index.ts"
));
const REPORTER: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../packages/telemetry/otel/src/event-log.ts"
));

// Only copy a method with its original body and erasable types. Fail on
// unexpected layout rather than taking the rest of an SDK or provider class.
fn method<'a>(source: &'a str, signature: &str) -> &'a str {
    let start = source.find(signature).expect("missing provider method");
    let rest = &source[start..];
    let opening = rest.lines().next().unwrap();
    let body = if opening.ends_with('}') {
        opening
    } else {
        let close = "\n  }";
        &rest[..rest.find(close).expect("missing method close") + close.len()]
    };
    assert!(!body.contains("constructor(") && !body.contains("@Remote"));
    body
}

fn provider() -> String {
    // No imports, storage, real account, environment queries or SDK queue.
    // The sink records only the immediate handoff to the in-memory logger.
    r#"
const p = globalThis.analyticsProbe = {
  allowed: false, queries: 0, identityCalls: 0, warnings: 0, queue: [],
};
const SeverityNumber = {INFO: 9, 9: 'INFO', 13: 'WARN'};
async function collectEnvironment() {
  p.queries++;
  return {missing_fields: {}, fixture: true};
}
class Reporter {
  logger = {emit: record => p.queue.push(record)};
  REPORTER_EMIT
}
class Telemetry {
  reporter = new Reporter();
  TELEMETRY_EMIT
}
class Analytics {
  active = true;
  listeners = new Set();
  environmentLifetime = new AbortController();
  config = {enabled: {get: () => p.allowed}};
  ctx = {
    deepseekAccount: {async getDeviceIdentity() { p.identityCalls++; return undefined; }},
    logger: {warn() { p.warnings++; }},
  };
  POLICY_ENABLED
  POLICY_WATCH
  POLICY_REPORT
}
export function apply(ctx) {
  const telemetry = new Telemetry();
  const intake = new Analytics();
  intake.ctx.productTelemetry = telemetry;
  p.setPolicy = enabled => {
    p.allowed = enabled;
    for (const changed of intake.listeners) changed();
  };
  p.subscriptions = () => intake.listeners.size;
  ctx.reflect.provide('productTelemetry', telemetry);
  ctx.reflect.provide('productAnalytics', intake);
}
"#
    .replace(
        "REPORTER_EMIT",
        method(REPORTER, "  emit(record: OTelEventRecord)"),
    )
    .replace(
        "TELEMETRY_EMIT",
        method(TELEMETRY, "  emit(record: ProductTelemetryRecord)"),
    )
    .replace("POLICY_ENABLED", method(ANALYTICS, "  enabled(): boolean"))
    .replace("POLICY_WATCH", method(ANALYTICS, "  async *watchPolicy("))
    .replace("POLICY_REPORT", method(ANALYTICS, "  async report("))
}

const CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['productAnalytics', 'productTelemetry'];
export async function apply(ctx) {
  const p = globalThis.analyticsProbe;
  const intake = ctx.productAnalytics;
  const controller = new AbortController();
  const policy = intake.watchPolicy(controller.signal);
  const frame = async value => assert.deepEqual(await policy.next(), {done: false, value});
  const event = {eventName: 'fixture', timestamp: 10, attributes: {count: 1}};
  assert.equal(intake.enabled(), false);
  await frame(false);
  assert.equal(p.subscriptions(), 1);
  await intake.report(event);
  assert.deepEqual([p.queries, p.identityCalls, p.queue.length], [0, 0, 0]);

  p.setPolicy(true);
  await frame(true);
  assert.equal(intake.enabled(), true);
  // Revoke synchronously, before report resumes after its Promise.all.
  const pending = intake.report(event);
  p.setPolicy(false);
  await pending;
  await frame(false);
  assert.deepEqual([p.queries, p.identityCalls, p.queue.length], [1, 1, 0]);
  p.setPolicy(true);
  await frame(true);
  await intake.report(event);
  assert.deepEqual([p.queries, p.identityCalls, p.queue.length, p.warnings], [1, 2, 1, 0]);
  const record = p.queue[0];
  assert.equal(record.body, event.eventName);
  assert.equal(record.timestamp, 10);
  assert.deepEqual(record.attributes, {count: 1, fixture: true});
  assert.equal(record.severityNumber, 9);
  assert.equal(record.severityText, 'INFO');
  assert.equal(typeof record.observedTimestamp, 'number');

  const stopped = policy.next();
  controller.abort();
  assert.equal((await stopped).done, true);
  assert.equal(p.subscriptions(), 0);
  // The lower-level reporter has no collection switch and returns no receipt.
  p.setPolicy(false);
  const direct = {eventName: 'second', body: 'fixture', timestamp: 11, severityNumber: 13};
  assert.equal(ctx.productTelemetry.emit(direct), undefined);
  assert.deepEqual(p.queue.map(r => r.eventName), ['fixture', 'second']);
  assert.equal(p.queue[1].severityText, 'WARN');
  assert.equal(direct.observedTimestamp, undefined);
  p.finished = true;
}
"#;

#[tokio::test]
async fn policy_gates_intake_before_the_in_memory_queue() {
    isolated(
        "analytics::policy_gates_intake_before_the_in_memory_queue",
        async {
            let f = Fixture::new();
            let owner = f.activate("synthetic-intake.mts", &provider()).await;
            let consumer = f.activate("analytics-consumer.mjs", CONSUMER).await;
            assert_eq!(
                f.bridge
                    .eval_expression("globalThis.analyticsProbe.finished", &f.scope)
                    .await
                    .unwrap(),
                EvalValue::Value(json!(true)),
            );
            f.dispose(&consumer).await;
            f.dispose(&owner).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}

// The reference controller normally starts a background loop on construction.
// Feed already-validated, frozen snapshots directly to its publication method;
// never import the package, construct its controller, or load a storage domain.
fn snapshot_provider() -> String {
    let root =
        std::path::PathBuf::from(std::env::var_os("DSH_RC4_STAGE").expect("local rc.4 stage"))
            .join("node_modules/@deepseek-ai/dsh-remote-config/src");
    let service = fs::read_to_string(root.join("index.ts")).unwrap();
    let controller = fs::read_to_string(root.join("controller.ts")).unwrap();
    let get = "  get(): RemoteConfigSnapshot";
    let subscribe = "  subscribe(listener:";
    r#"
import { isDeepStrictEqual } from 'node:util';
const p = globalThis.snapshotProbe = { failures: [] };
class Controller {
  lifetime = new AbortController();
  listeners = new Set();
  state = Object.freeze({ source: 'default', configuration: undefined,
    features: Object.freeze({ auto_enable_experimental_plugins: false }), lastSuccessAt: undefined });
  log(record) { p.failures.push(record.event); }
  CONTROLLER_GET
  CONTROLLER_SUBSCRIBE
  CONTROLLER_PUBLISH
}
class Service {
  controller = new Controller();
  SERVICE_GET
  SERVICE_SUBSCRIBE
}
export function apply(ctx) {
  const service = new Service();
  p.publish = (revision, enabled, source, time) => {
    const features = Object.freeze({auto_enable_experimental_plugins: enabled});
    service.controller.publish(Object.freeze({schema_version: 1, revision, features}), source, time);
  };
  ctx.reflect.provide('remoteConfig', service);
}
"#
    .replace("CONTROLLER_GET", method(&controller, get))
    .replace("CONTROLLER_SUBSCRIBE", method(&controller, subscribe))
    .replace("CONTROLLER_PUBLISH", method(&controller, "  private publish("))
    .replace("SERVICE_GET", method(&service, get))
    .replace("SERVICE_SUBSCRIBE", method(&service, subscribe))
}

const SNAPSHOT_CONSUMER: &str = r#"
import assert from 'node:assert/strict';
export const inject = ['remoteConfig'];
export function apply(ctx) {
  const rc = ctx.remoteConfig;
  const p = globalThis.snapshotProbe;
  const seen = [];
  const stop = rc.subscribe(snapshot => { seen.push(snapshot); });
  assert.equal(typeof stop, 'function');
  assert.equal(seen.length, 1);
  assert.equal(seen[0], rc.get());
  assert.equal(seen[0].source, 'default');
  assert.equal(seen[0].configuration, undefined);
  const stopBroken = rc.subscribe(() => { throw new Error('fixture listener'); });
  p.publish('a', false, 'cache', 100);
  assert.equal(seen.length, 2); // first usable configuration, even with default values
  assert.equal(seen[1].lastSuccessAt, 100);
  assert.equal(seen[1].source, 'cache');
  stopBroken();
  assert.deepEqual(p.failures, ['subscriber-failed', 'subscriber-failed']);
  p.publish('b', false, 'remote', 200);
  assert.equal(seen.length, 2); // revision and fetch time alone are not feature changes
  assert.equal(rc.get().configuration.revision, 'b');
  assert.equal(rc.get().lastSuccessAt, 200);
  p.publish('c', true, 'remote', 300);
  assert.equal(seen.length, 3);
  assert.equal(seen[2].features.auto_enable_experimental_plugins, true);
  assert.equal(seen[1].features.auto_enable_experimental_plugins, false);
  assert.ok(Object.isFrozen(seen[2]));
  assert.throws(() => { seen[2].source = 'cache'; }, TypeError);
  stop();
  p.publish('d', false, 'remote', 400);
  assert.equal(seen.length, 3);
  assert.equal(rc.get().configuration.revision, 'd');
  p.finished = true;
}
"#;

#[tokio::test]
#[ignore = "requires a local rc.4 reference tree via DSH_RC4_STAGE"]
async fn remote_config_snapshot_and_subscription_contract() {
    isolated_stage(
        "analytics::remote_config_snapshot_and_subscription_contract",
        async {
            let f = Fixture::new();
            let owner = f
                .activate("remote-snapshot.mts", &snapshot_provider())
                .await;
            let consumer = f.activate("snapshot-consumer.mjs", SNAPSHOT_CONSUMER).await;
            assert_eq!(
                f.bridge
                    .eval_expression("globalThis.snapshotProbe.finished", &f.scope)
                    .await
                    .unwrap(),
                EvalValue::Value(json!(true)),
            );
            f.dispose(&consumer).await;
            f.dispose(&owner).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}
