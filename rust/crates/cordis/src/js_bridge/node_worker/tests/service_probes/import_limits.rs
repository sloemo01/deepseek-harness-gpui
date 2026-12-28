//! Synthetic desktop route notifications only: no archive, account or HTTP.
use super::*;

fn marker(n: &str) -> Value {
    json!({"generation":n,"maxUploadBytes":33554432,"maxSessions":1000,"account":false})
}

#[tokio::test]
async fn import_limits_follow_the_owner_and_reject_stale_handles() {
    isolated(
        "import_limits::import_limits_follow_the_owner_and_reject_stale_handles",
        async {
            let f = Fixture::new();
            let watcher = f
                .activate(
                    "watch.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.get('deepseekChatImport'), undefined);
  ctx.inject(['deepseekChatImport'], scope => {
    globalThis.lateImportLimits = scope.deepseekChatImport.limits(new AbortController().signal);
  });
}
"#,
                )
                .await;
            let provide = "deepseekChatImport/provided";
            let dispose = "deepseekChatImport/disposed";
            let mut malformed = marker("900");
            malformed["account"] = json!(true);
            f.bridge.push_event(provide, malformed).await;
            f.bridge.push_event(provide, marker("10")).await;
            f.bridge
                .push_event(dispose, json!({"generation":"9"}))
                .await;
            let consumer = f
                .activate(
                    "consumer.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  const service = ctx.get('deepseekChatImport');
  const signal = new AbortController().signal;
  const expected = {maxUploadBytes:33554432, maxSessions:1000, account:false};
  assert.deepEqual(globalThis.lateImportLimits, expected);
  const first = service.limits(signal);
  assert.deepEqual(first, expected);
  first.account = true;
  assert.deepEqual(ctx.deepseekChatImport.limits(signal), expected);
  const reason = new Error('fixture cancelled');
  assert.throws(() => service.limits(AbortSignal.abort(reason)), err => err === reason);
  let kind = 'guest';
  ctx.accessor('invocation', {get: () => ({peer:{principal:{kind}}})});
  assert.throws(() => service.limits(signal), {code:'deepseekChatImport/owner-only'});
  kind = 'owner';
  assert.deepEqual(service.limits(signal), expected);
  globalThis.heldImportLimits = () => service.limits(signal);
}
"#,
                )
                .await;
            f.bridge
                .push_event(dispose, json!({"generation":"10"}))
                .await;
            f.bridge.push_event(provide, marker("10")).await;
            let withdrawn = f
                .activate(
                    "withdrawn.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.get('deepseekChatImport'), undefined);
  assert.throws(globalThis.heldImportLimits, /no longer connected/);
}
"#,
                )
                .await;
            f.bridge.push_event(provide, marker("11")).await;
            let renewed = f
                .activate(
                    "renewed.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.equal(ctx.deepseekChatImport.limits(new AbortController().signal).account, false);
  assert.throws(globalThis.heldImportLimits, /no longer connected/);
}
"#,
                )
                .await;
            for id in [renewed, withdrawn, consumer, watcher] {
                f.dispose(&id).await;
            }
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}

#[tokio::test]
async fn desktop_markers_do_not_replace_a_profile_service() {
    isolated(
        "import_limits::desktop_markers_do_not_replace_a_profile_service",
        async {
            let f = Fixture::new();
            let owner = f
                .activate(
                    "owner.mjs",
                    r#"
export function apply(ctx) {
  ctx.provide('deepseekChatImport', {limits() {return {account:true}}});
}
"#,
                )
                .await;
            f.bridge
                .push_event("deepseekChatImport/provided", marker("3"))
                .await;
            f.bridge
                .push_event("deepseekChatImport/disposed", json!({"generation":"3"}))
                .await;
            let other = f
                .activate(
                    "other.mjs",
                    r#"
import assert from 'node:assert/strict';
export function apply(ctx) {
  assert.deepEqual(ctx.deepseekChatImport.limits(new AbortController().signal), {account:true});
}
"#,
                )
                .await;
            f.dispose(&other).await;
            f.dispose(&owner).await;
            f.bridge.shutdown().await.unwrap();
        },
    )
    .await;
}
