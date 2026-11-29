# fleet47 sync-terminal-settings-residual evidence

- Lane: `sync-terminal-settings-residual`
- Exact candidate/static source commit: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`
- Candidate parents: `aa92bf5028de3426c46ee8e3627481b2dd7637b5` + central `eb495ec3979117df7d370d80f43a2c73436b5b92`
- TypeScript oracle checkout HEAD used for line references: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Validated at: `2026-11-29T06:56Z` UTC (artifact timestamps in JSON files)
- Result: **fail**, 8 defects. All eight fleet45 defect conclusions remain residual at the exact candidate. STS-002 remains fixed. No new lane defect was identified in the fleet45→candidate lane-path diff.
- Runtime: **not launched**. This is static-only validation because exact-source/oracle mismatches are decisive. No `/tmp/dsh47-runtime-lock` acquisition was attempted and no runtime state was created or removed.

## Freshness and runtime serialization

`build-manifest-copy.json` is the exact manifest input. `freshness.json` is machine-readable verification: both `/Users/devin/dsh-fleet47-runtime/dsh` and `/Users/devin/dsh-fleet47-runtime/dsh-gpui` sha256 values match the manifest, whose `candidate_commit`/`validation_head` is exactly `a70f8725f89a66a9ba425bb05e98adaf4003fe28`; manifest build time is `2026-11-29T06:54:46.166035+00:00`. Because no runtime process was launched, launch and screenshot times are null.

## Mechanical fleet45→candidate comparison

`diff-fleet45-to-candidate.txt` is the controlling freshness comparison. Within this lane's relevant paths, only `rust/apps/dsh-gpui/src/main.rs` and unrelated `workspace_files.rs` changed. These files are byte-identical between fleet45 central028 and exact fleet47 candidate:

- `rust/apps/dsh-gpui/src/remote.rs`
- `rust/apps/dsh-gpui/src/models_host.rs`
- `rust/apps/dsh-gpui/src/model_picker.rs`
- `rust/crates/api/session-controller/src/units/u003/{session.rs,manager.rs,assistant_stream.rs,wire.rs}`
- `rust/crates/api/terminal-controller/src/units/u004c/model.rs`
- `rust/crates/api/terminal-controller/src/units/u004b/terminal.rs`
- `rust/crates/client/ui-model-selection/src/units/u142b/mod.rs`

The `main.rs` diff is preserved in `logs/diff-main-fleet45-to-candidate.txt`. A token scan of that diff found no `model_catalog`, `select_model`, `reasoningEffort`, `llm/models-updated`, `waterfall`, `$events/result`, `connection/reset`, invalidation, or credential-event changes. Its changes are dominated by subagent panel projection and workspace-file watching integration and do not repair this lane's synchronization defects.

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| check | result | fleet45 overlap | surface |
|---|---:|---|---|
| STS-001 | fail | residual-unchanged | session event synchronization / stale client |
| STS-002 | pass | fixed-remains-fixed | restart uses a fresh stop generation |
| STS-003 | fail | residual-unchanged | session journal ordering, repair, assistant stream |
| STS-004 | fail | residual-unchanged | forwarded remote events / waterfalls |
| STS-005 | fail | residual-unchanged | terminal close/create race |
| STS-006 | fail | residual-unchanged | terminal stale-client cleanup |
| STS-007 | fail | residual-unchanged | terminal input-control broadcast on drop |
| STS-101 | fail | residual-unchanged | model catalog/settings synchronization and reconnect generation |
| STS-102 | fail | residual-unchanged | `session/selectModel` wire shape |

## Defects at exact candidate

### STS-001 — per-session `session/follow` still does not reconnect or report stale-client failure (critical, residual)

**Defect.** Per-session `session/follow` remains one physical websocket generation with no automatic reconnect chain. When the carrier disconnects or ends, `follow()` only finishes the startup/error channel and exits; the stored `StreamFailureListener` is never invoked. `dispose()` aborts without awaiting task quiescence. The separate `session/control` reconnect path refreshes list/projection state but does not resynchronize open per-session event streams.

**Exact candidate evidence.**

- `rust/apps/dsh-gpui/src/remote.rs:670-679` stores `failed: StreamFailureListener`.
- `remote.rs:745-861` opens exactly one websocket, handles snapshot/event/assistant frames, and returns errors on `error`, `end`, or carrier disconnect. There is no loop around the physical generation and no call to `failed`.
- `remote.rs:866-884` spawns that one follow task in `open()`.
- `remote.rs:896-926` implements manual `restart()`; `remote.rs:928-936` implements `dispose()` by sending stop/aborting the task without joining it.
- `rust/crates/api/session-controller/src/units/u003/session.rs:676-691` installs the failure listener; `session.rs:1667-1685` would terminally fail the stream if invoked.
- `rust/crates/api/session-controller/src/units/u003/manager.rs:898-926` handles a re-established control generation by clearing projections and refreshing list/projections only; it does not restart open per-session event streams.
- Exact-candidate grep found no `self.failed`/`failed(...)` invocation in `remote.rs`.
- Excerpts: `excerpts/rust-remote-session-follow.txt`, `excerpts/rust-session-event-open-failure.txt`, `excerpts/rust-session-manager-connected.txt`.

**Oracle reference.** `packages/api/gateway/src/client/remote-stream.ts:34-160` is explicitly a reconnecting logical stream across carrier generations, paced by Host connection generation; `dispose(): Promise<void>` waits for iterator closure. `packages/api/gateway/src/client/journal-stream.ts:222-241` restarts and awaits stream/background consumer quiescence. Excerpts: `excerpts/oracle-remote-stream-reconnect.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`.

**Reproduction.**

1. Open a native session.
2. Restart the Host or close the `session/follow` websocket after its opening snapshot.
3. Append a session event from another client.
4. The native follow task has exited; no failure notification or automatic replacement occurs, so the native client remains stale until unrelated manual recovery.

### STS-003 — journal revision/order repair remains absent; `buffer_older` is still a no-op (critical, residual)

**Defect.** Transport revision contiguity is still not validated, durable duplicate/overlap/gap detection and bounded Host-page repair are absent, replacement snapshots are not cursor-validated, and `buffer_older` remains a no-op. Assistant folding detects some presentation inconsistencies, but it is not the oracle transport continuity/repair layer.

**Exact candidate evidence.**

- `rust/apps/dsh-gpui/src/remote.rs:806-830` directly publishes snapshot/event/assistant frames.
- `remote.rs:890-894` implements `buffer_older` as an empty method with only a comment.
- `rust/crates/api/session-controller/src/units/u003/session.rs:1196-1207` sends durable and assistant frames to the local assistant fold; `session.rs:1358-1367` appends live durable events without carrier continuity checks.
- `rust/crates/api/session-controller/src/units/u003/wire.rs:821-877` exposes assistant baseline/frame revisions on the wire.
- `rust/crates/api/session-controller/src/units/u003/assistant_stream.rs:121-255` validates dense chunk indexes within an attempt and can request local rebaseline, but it does not implement oracle transport generation/cursor validation, durable overlap/gap repair, or older-entry buffering.
- Excerpts: `excerpts/rust-remote-session-follow.txt`, `excerpts/rust-assistant-stream-fold.txt`, `excerpts/rust-assistant-wire-revisions.txt`, `excerpts/rust-session-append-assistant.txt`, `excerpts/rust-session-append-live.txt`.

**Oracle reference.** `packages/api/session-controller/src/client/transport.ts:199-203` implements `bufferOlder`; `transport.ts:212-254` requires an opening assistant baseline and throws a carrier error when an assistant revision skips. `packages/api/gateway/src/client/journal-stream.ts:277-325` validates replacement cursors, duplicate/overlap, and continuity and performs bounded repair. Excerpts: `excerpts/oracle-session-transport-revision-buffer.txt`, `excerpts/oracle-journal-stream-restart-dispose-repair.txt`.

**Reproduction.**

1. Drop, reorder, or duplicate one websocket item, or reconnect after missing durable events.
2. Native code appends what arrives without oracle transport continuity checks; a missed assistant `Start` can make later chunks inert rather than failing/repairing the carrier.
3. Trim older history and scroll upward; the no-op older buffer cannot supply entries the oracle retains locally.

### STS-004 — owner `$events` streams still never answer waterfalls (critical, residual)

**Defect.** The GPUI process still opens several independent owner `$events` streams: the general shell stream, permission/settings listener, Models invalidation listener, and session-control mux. These listeners look only for `ready`/`emit` frames. `waterfall` and `cancel` frames are ignored, and there is no `$events/result` use or `RemoteEventDownlink`/interaction integration anywhere in `rust/apps/dsh-gpui/src`. Scoped Host waterfalls delivered to this owner client can remain unanswered until disconnect, and first-result/delegation semantics differ from the oracle.

**Exact candidate evidence.**

- General shell stream: `main.rs:3234-3329`; opens `$events` at `3268`, filters non-`emit` values at `3299-3300`.
- Permission/settings listener: `main.rs:3457-3594`; requires `ready` at `3517-3528` and handles selected `emit` events at `3530-3553`.
- Models listener: `models_host.rs:252-345`; handles `ready`/`emit` at `289-310` and reconnects at `326-345`.
- Session-control mux: `remote.rs:1882-1885` opens `$events` plus `session/control`; `1938-1951` handles only `emit` frames.
- `logs/events-stream-grep.txt` lists exact openings and frame filters; its waterfall/cancel/result control section is empty.
- `negative-grep-evidence.txt` shows no `$events/result`, no `waterfall`, and no `parse_remote_event`/`RemoteEventDownlink`/`interaction::` in `rust/apps/dsh-gpui/src` at the candidate.
- Excerpts: `excerpts/rust-main-shell-events.txt`, `excerpts/rust-models-host-events.txt`, `excerpts/rust-remote-session-control-events.txt`.

**Oracle reference.** `packages/api/gateway/src/client/remote-events.ts:147-167` parses cancel/emit/waterfall frames and starts answer tasks; `211-224` posts every result/delegation/rejection to `$events/result`. `packages/api/gateway/src/index.ts:474-490` accepts those results only from live owner peers and active streams. Excerpts: `excerpts/oracle-remote-events-waterfall-result.txt`, `excerpts/oracle-gateway-events-result-owner.txt`.

**Reproduction.**

1. Start the native shell so its owner event streams connect.
2. Trigger a scoped forwarded waterfall event visible to owner clients.
3. Observe waterfall frames arriving on GPUI-owned streams with no corresponding `$events/result` RPC.
4. The Host waterfall remains pending for this client generation instead of receiving result/next/rejected as the oracle requires.

### STS-005 — terminal close still races in-flight creation (high, residual)

**Defect.** `refresh()`/`create()` run under `operation_lock`, but `close()` does not acquire that lock or otherwise await in-flight creation before sending Host close. It detaches and immediately calls `remote.close`. On a slow Host, close can arrive before create commits and be reported missing; creation can then complete afterward as an orphaned live terminal removed from the client inventory.

**Exact candidate evidence.**

- `u004c/model.rs:188-264` `refresh()` takes `operation_lock` and awaits create inside that operation.
- `u004c/model.rs:267-300` create can still be awaiting the Host when close starts.
- `u004c/model.rs:692-721` `close()` takes only `close_lock`, patches Closing, detaches, and immediately calls `remote.close`; it never joins `operation_lock`/creation.
- Excerpts: `excerpts/rust-terminal-create-operation-lock.txt`, `excerpts/rust-terminal-close-dispose-detach.txt`.

**Oracle reference.** `packages/api/terminal-controller/src/client/model.ts:308-320`, especially `313-315`: `await this.creation` before remote close because even a refused/lost creation response may leave an allocation to close. Excerpt: `excerpts/oracle-terminal-close-dispose.txt`.

**Reproduction.**

1. Start terminal creation against a slow Host/shell.
2. Close the tab before the create RPC settles.
3. Native close is concurrent with create rather than ordered after it. Depending on Host ordering, close is a no-op and create later commits an orphaned process.

### STS-006 — terminal dispose still is not quiescent (high, residual)

**Defect.** `dispose()` aborts lifetime and detaches but does not await the connector task, consume loop, detached stream cleanup, or input pump. `detach()` aborts/cancels pieces without tracking/joining cleanup. Callers can observe late frames/input completion after unload, contrary to the oracle guarantee.

**Exact candidate evidence.**

- `u004c/model.rs:723-728` `dispose()` sets unmounted, aborts lifetime, calls detach, returns.
- `u004c/model.rs:730-762` `detach()` aborts/cancels pieces and clears pending render but has no join/await or detached-cleanup collection.
- Excerpt: `excerpts/rust-terminal-close-dispose-detach.txt`.

**Oracle reference.** `packages/api/terminal-controller/src/client/model.ts:327-331` awaits `Promise.all(this.detaching)`; `334-343` populates that set with stream disposal cleanup. Excerpt: `excerpts/oracle-terminal-close-dispose.txt`.

**Reproduction.**

1. Mount a terminal and produce slow input/render or detach during output.
2. Dispose the view/plugin.
3. Native dispose returns immediately after abort/cancellation signals rather than after active and previously detached stream iterators have closed.

### STS-007 — dropping a controlling `TerminalAttachment` still misses controller-state broadcast (medium, residual)

**Defect.** Explicit async `detach()` broadcasts state when the controlling attachment detaches, but `Drop` clears the controller without broadcasting. Because dropping the attachment is part of the public Rust contract, other clients can retain stale writable/controller state.

**Exact candidate evidence.**

- `u004b/terminal.rs:783-820` explicit `detach()` removes follower, clears controller, and calls `broadcast_state()` at `803-808`.
- `u004b/terminal.rs:831-844` `Drop` removes follower and clears controller at `840-843`, but no `broadcast_state()` follows.
- Excerpt: `excerpts/rust-terminal-attachment-detach-drop.txt`.

**Oracle reference.** `packages/api/terminal-controller/src/terminal.ts:108-120` always executes the finally cleanup: remove follower, close it, clear controller, call `broadcastState()`, then join input cleanup. Excerpt: `excerpts/oracle-terminal-attachment-finally.txt`.

**Reproduction.**

1. Attach two clients so the newer attachment owns input.
2. Drop the controlling `TerminalAttachment` without awaiting `detach()`.
3. Controller is cleared internally but no state frame tells other clients; they keep stale writability/controller state.

### STS-101 — native model catalog still is not invalidated on model/settings/credential events or Host reset (medium, residual)

**Defect.** The native model picker loads `session/modelCatalog` only when `ModelPickerEvent::Open` or `RetryLoad` fires. There is no subscription that invalidates/reloads that shell catalog on `llm/adapters-updated`, `llm/models-updated`, `settings/document-updated`, `credentials/record-updated`, or `credentials/reference-updated`; `llm/models-updated` has no match anywhere in `rust/apps/dsh-gpui/src`. The shell's `settings/document-updated` consumer refreshes settings describe state, and `ModelsSettingsStore` has its own partial invalidation bridge, but neither reloads nor generation-fences the shell `model_catalog`/`select_model` operations. There is also no oracle-style `connection/reset` equivalent that clears Host-generation picker catalog state or invalidates an in-flight `selectModel`/`modelCatalog` completion. Local `model_catalog_generation`/`model_selection_generation` fence only later user requests, not Host connection generations.

**Exact candidate evidence.**

- `main.rs:5918-5919` maps only `Open | RetryLoad` to `request_model_catalog` and `Select` to `select_model`.
- `main.rs:6798-6835` implements `request_model_catalog`; it stores the result in `model_catalog` when the local request generation still matches.
- `main.rs:6838-6875` implements `select_model`; it clears pending/sets error when the local selection generation still matches.
- `main.rs:7055-7085` forwards a few host events to plugin/subagent surfaces, not the model picker catalog.
- `main.rs:7196-7199` handles `settings/document-updated` by refreshing settings describe state only.
- `model_picker.rs:25-34` defines exactly three host-facing events: `Open`, `RetryLoad`, `Select`.
- `models_host.rs:242-249` is the separate settings-page invalidation predicate and omits `llm/models-updated`; `289-310` refreshes only `ModelsSettingsStore`, not the shell's `model_catalog`.
- `negative-grep-evidence.txt` shows no `llm/models-updated`, `resetConnected`, `resetGeneration`, or functional `connection/reset` integration for this picker path.
- Excerpts: `excerpts/rust-main-model-picker-events.txt`, `excerpts/rust-main-model-catalog-selection.txt`, `excerpts/rust-main-shell-settings-event-consumer.txt`, `excerpts/rust-model-picker-events.txt`, `excerpts/rust-models-host-events.txt`.

**Oracle reference.**

- `packages/client/ui-model-selection/src/client/service.ts:46-59` eagerly loads the shared catalog, resets it and every per-session directory on `connection/reset`, and refreshes it on `llm/adapters-updated`, `llm/models-updated`, `settings/document-updated`, `credentials/record-updated`, and `credentials/reference-updated`.
- `packages/client/ui-model-selection/src/client/catalog.ts:47-106` fences catalog completion by Host-generation invalidation, clears prior-generation values on reset, and reloads the replacement generation.
- `packages/client/ui-model-selection/src/client/directory.ts:92-143` fences `selectModel` completion and implements `resetConnected()` to invalidate prior-generation pending selections.
- Excerpts: `excerpts/oracle-model-service-invalidation-reset.txt`, `excerpts/oracle-model-catalog-generation.txt`, `excerpts/oracle-model-directory-select-reset.txt`.

**Reproduction.**

1. Open the native model picker once so `model_catalog` becomes Ready.
2. From another client, change model settings or credentials such that `session/modelCatalog` changes; include the `llm/models-updated` case.
3. While the native picker remains open, observe no catalog reload because only Open/RetryLoad call `request_model_catalog`. The open menu can keep stale provider/model/routability/effort metadata instead of tracking the multi-client settings change.
4. Alternatively start `selectModel` or `modelCatalog` and force a Host connection reset. A late pre-reset settlement can still clear pending or install catalog state in the replacement generation because no reset boundary invalidates it.

### STS-102 — native `session/selectModel` still sends explicit `reasoningEffort:null` instead of omitting the key (high, residual)

**Defect.** `select_model()` hand-builds request JSON with `"reasoningEffort": selection.reasoning_effort`. When the selection has no explicit effort, `serde_json::json!` emits `null`. Both the oracle and the Rust ui-model-selection wire contract require the key to be absent for `None`/`undefined`; the Rust `SelectModelRequest` type even carries `skip_serializing_if = "Option::is_none"`, but the GPUI shell does not use it. For a model without reasoning support, the Host oracle treats `null` as an explicit unsupported effort because `null !== undefined` and rejects selection; for reasoning-capable models it accidentally behaves like omission only because null is nullish. Provider-default/non-reasoning model selection therefore fails or crosses the Host boundary with the wrong wire shape, preventing the durable model-selection projection from synchronizing correctly.

**Exact candidate evidence.**

- `main.rs:6851-6856` builds the outbound object; `6855` is `"reasoningEffort": selection.reasoning_effort`, which serializes `None` as JSON `null`.
- `rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:681-694` defines the exact flattened wire body with `skip_serializing_if = "Option::is_none"`.
- `u142b/mod.rs:2094-2114` states that composer model rows submit with no effort field and that `None` omits `reasoningEffort` on the wire.
- Excerpts: `excerpts/rust-main-model-catalog-selection.txt`, `excerpts/rust-select-model-wire-contract.txt`, `excerpts/rust-select-model-contract-test.txt`.

**Oracle reference.** `packages/client/ui-model-selection/src/client/ModelSelect.tsx:426-438` constructs provider-default effort selection with the conditional spread `...effort === undefined ? {} : { reasoningEffort: effort }`; `packages/client/ui-model-selection/src/client/directory.ts:99-106` uses the same omission rule in the submitted RPC request. `packages/llm/llm/src/index.ts:901-910` rejects any requested value that is not `undefined` for a non-reasoning model; JSON `null` is not `undefined` on the TypeScript side. Excerpts: `excerpts/oracle-model-select-effort-omit.txt`, `excerpts/oracle-model-directory-select-reset.txt`, `excerpts/oracle-llm-reasoning-null-validation.txt`.

**Reproduction.**

1. Open the native model picker in a session.
2. Pick a model row whose selection has no reasoning effort, or choose the provider-default effort row so `composer_effort_decision` returns `reasoning_effort: None`.
3. Observe the outbound `session/selectModel` args: native sends `reasoningEffort:null` instead of omitting the key.
4. The oracle sends no `reasoningEffort` key for the same selection; depending on Host validation/resolution the native selection is rejected or no longer represents the dynamic provider default.

## STS-002 fixed check

STS-002 remains fixed: `remote.rs:896-926` aborts the prior task, sends `true` on the old stop channel, replaces the watch channel, and passes the fresh receiver into the replacement `follow()` task. `remote.rs` is byte-identical between fleet45 central028 and exact fleet47 candidate, so no regression was introduced. This is a pass check, not counted as a defect.

## Exact commands used

No broad test suites, cargo builds, dependency installs, or extra worktrees were run. The exact command ledger is machine-readable in `commands.json` (57 entries), including every exact-candidate `git show` extraction range, oracle extraction range, freshness hash/stat command, fleet45 diff command, and negative/positive grep control. Exact extraction outputs are in `excerpts/`; grep/diff transcripts are in `logs/` and top-level text artifacts.

Representative exact forms (the complete non-placeholder ledger is `commands.json`):

```sh
git -C /Users/devin/repos/deepseek-harness-gpui show a70f8725f89a66a9ba425bb05e98adaf4003fe28:rust/apps/dsh-gpui/src/remote.rs | nl -ba | sed -n '660,945p'
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=8 94dca89161d346718661593dcac0d0b06be36273 a70f8725f89a66a9ba425bb05e98adaf4003fe28 -- rust/apps/dsh-gpui/src/main.rs
nl -ba /Users/devin/repos/deepseek-harness/packages/api/session-controller/src/client/transport.ts | sed -n '190,260p'
shasum -a 256 /Users/devin/dsh-fleet47-runtime/dsh /Users/devin/dsh-fleet47-runtime/dsh-gpui
```

No runtime process was started, so no `/tmp/dsh47-runtime-lock` mkdir was attempted. No lock was stolen or removed.

## Artifact and cleanup discipline

- Artifact contents are JSON, Markdown, grep/diff output, and small numbered source excerpts only.
- No binaries, `node_modules`, isolated-home payload caches, `.tmp` extraction trees, target dirs, screenshots of runtime state, or large runtime state were copied here.
- No product source files were edited; no commits/pushes/PRs; no branch switches; no cargo builds/tests/dependency installs/extra worktrees.
- No lane-private runtime root was created, so no runtime cleanup was required.
