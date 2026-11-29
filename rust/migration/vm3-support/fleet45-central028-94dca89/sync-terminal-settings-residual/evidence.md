# sync-terminal-settings-residual — fleet45 central028 validation evidence

Lane: `sync-terminal-settings-residual`  
Exact candidate validated: `94dca89161d346718661593dcac0d0b06be36273`  
Integration central commit: `028c2cb85b1ba5c96cf2d330b1a6189f4fbe397d`  
Rust clone inspection method: `git show` / `git grep` / `git diff` at the exact candidate only; the mutable parent checkout was not switched or edited.  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact dir: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/sync-terminal-settings-residual`  
Validation timestamp: `2026-11-29T06:07:37Z`

## Verdict

**FAIL — 8 current defects.** All six fleet44 current defects remain residual at the exact candidate. The only fleet44→candidate change in the relevant files is the central028 `main.rs` model-picker integration; it does not repair the prior session/event/terminal defects and introduces two new model-selection synchronization defects (`STS-101`, `STS-102`). The prior fleet40/fleet44 `STS-002` dead restart token remains fixed.

## Freshness, runtime serialization, and execution scope

| fact | value |
|---|---|
| manifest | `/Users/devin/dsh-fleet45-runtime/build-manifest.json`, copied to `build-manifest-copy.json` |
| manifest `candidate_commit` | `94dca89161d346718661593dcac0d0b06be36273` — exact match |
| manifest `built_at` | `2026-11-29T06:01:22.763363+00:00` |
| `dsh` sha256 | `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e` — exact match, size 59,586,688 |
| `dsh-gpui` sha256 | `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f` — exact match, size 58,362,464 |
| binary mtimes | both `2026-11-29T06:01:22` UTC; details in `freshness.json` |
| runtime lock | **not acquired**: no `dsh`/`dsh-gpui`/GUI process was launched |
| runtime launch / screenshot | none — static-only lane because the exact-source oracle mismatches below are decisive |
| temp/runtime cleanup | no lane runtime state was created; `/tmp/dsh45-runtime-lock` was not removed or stolen |

A lock-free probe at `2026-11-29T06:01:48Z` showed `/tmp/dsh45-runtime-lock` was available, but the probe immediately removed only its own test mkdir. Because no measurement process was launched afterward, the lane did not hold the shared lock while other lanes needed it.

## fleet44 overlap classification

| fleet44/fleet40 item | fleet45 classification | evidence |
|---|---|---|
| STS-001 session event synchronization / stale client | **residual, unchanged** | `remote.rs` byte-identical; negative grep still shows no `(self.failed)` invocation |
| STS-002 dead restart stop token | **fixed, remains fixed** | `remote.rs:896-926` still replaces the watch channel and passes the fresh receiver |
| STS-003 journal ordering/repair/assistant validation | **residual, unchanged** | `assistant_stream.rs`, `session.rs`, `wire.rs`, `remote.rs` unchanged; no revision use in folding/transport |
| STS-004 forwarded remote waterfall multi-client behavior | **residual, unchanged** | `$events` streams still filter ready/emit only; no `$events/result`/`waterfall` in GPUI app |
| STS-005 terminal close/create race | **residual, unchanged** | `u004c/model.rs` byte-identical |
| STS-006 terminal dispose quiescence | **residual, unchanged** | `u004c/model.rs` byte-identical |
| STS-007 terminal attachment Drop controller-state broadcast | **residual, unchanged** | `u004b/terminal.rs` byte-identical |
| STS-101 model catalog settings/reconnect synchronization | **new at central028** | central028 added the picker integration in `main.rs`; oracle event/reset invalidation chain is absent |
| STS-102 `session/selectModel` optional effort wire shape | **new at central028** | the same integration hand-serializes `reasoningEffort:null` where oracle and Rust wire contract omit the key |

`diff-fleet44-to-candidate.txt` mechanically shows that among the relevant prior-defect files only `rust/apps/dsh-gpui/src/main.rs` changed, with the model-picker integration. This evidence was not blindly copied from fleet44: every negative grep and source excerpt below was regenerated at exact candidate `94dca89161d346718661593dcac0d0b06be36273`.

## Pass/fail matrix

Machine-readable form: `pass-fail-matrix.json` and `result.json`.

| surface | result | notes |
|---|---|---|
| manifest exactness and binary hashes | **pass** | `freshness.json` |
| exact-source static comparison | **pass** | excerpts generated with `git show <candidate>:<path>` |
| ordinary `settings/document-updated` emit invalidation resync | **pass-static, caveated** | `main.rs:3454-3588` coalesces this emit, reconnects the listener, and requests `settings/describe`; no runtime exercise, and model catalog synchronization still fails as STS-101 |
| session/follow reconnect and stale-client notification | **fail** | STS-001 |
| journal ordering/repair/assistant transport validation | **fail** | STS-003 |
| forwarded remote waterfall/cancel/result behavior | **fail** | STS-004 |
| terminal close/create ordering | **fail** | STS-005 |
| terminal dispose quiescence | **fail** | STS-006 |
| terminal attachment drop controller-state broadcast | **fail** | STS-007 |
| model catalog settings invalidation and reconnect generation | **fail** | STS-101 |
| `session/selectModel` optional `reasoningEffort` wire shape | **fail** | STS-102 |
| runtime interaction/reconnect experiment | **not run** | static-only; no old/stale binary used |

## Defects and exact reproduction

### STS-001 — per-session event stream silently becomes stale after carrier loss (critical, residual)

**Defect.** `NativeSessionEventStream` owns one physical `session/follow` websocket generation per `open()`/`restart()`. When that carrier disconnects or ends, `follow()` returns an error, but no automatic reconnect loop runs and the stored `StreamFailureListener` is never invoked. `dispose()` aborts the task without waiting for quiescence. The per-session event source can therefore remain open in UI state while receiving no further events.

**Exact candidate evidence.**

- `rust/apps/dsh-gpui/src/remote.rs:672-679` stores `failed: StreamFailureListener`.
- `remote.rs:745-861` is one websocket generation; `853-855` turns carrier disconnect into `gateway/internal: session/follow carrier disconnected` and simply returns the error.
- `remote.rs:866-884` spawns one follow task in `open()`.
- `remote.rs:896-926` manually restarts only when called by the object layer; `921-925` intentionally discards startup failure.
- `remote.rs:928-936` `dispose()` sends stop/aborts but does not await the task.
- `rust/crates/api/session-controller/src/units/u003/session.rs:676-691` constructs the failure callback that would mark the session stream failed; `1667-1685` implements that terminal failure surface. The transport never invokes it.
- `rust/crates/api/session-controller/src/units/u003/manager.rs:898-926` `handle_connected()` refreshes list/projection state only; it does not resynchronize open per-session event streams.
- `negative-grep-evidence.txt` shows no `(self.failed)`/`self.failed(` invocation at the candidate.

**Oracle reference.** `packages/api/gateway/src/client/remote-stream.ts:35-160` reopens one logical Remote stream across carrier generations and quiesces the active generation on dispose. `packages/api/gateway/src/client/journal-stream.ts:222-241` keeps one logical journal across physical restart/disposal; `243-267` invokes the failure callback on stream consumption failure; `277-325` validates replacement cursors and starts repair on discontinuity.

**Reproduction.**

1. Open a native session.
2. Restart the Host or close the `session/follow` websocket after the opening snapshot.
3. Append an event from another client.
4. The native per-session follow task has exited; no failure listener or automatic reconnect replaces it, so the client remains stale until unrelated manual recovery.

### STS-003 — journal/assistant transport validation and repair still missing (critical, residual)

**Defect.** The wire adapter still forwards `SessionFollowFrame::Event` and `AssistantStream` directly without validating oracle transport invariants:

- `revision` does not appear in `assistant_stream.rs` even though every `SessionAssistantStreamFrame` variant carries it (`wire.rs:857-877`);
- generic durable events are not checked for duplicate, overlap, or sequence gaps before append;
- bounded Host-page repair is absent;
- a replacement snapshot is not checked against the last applied cursor;
- `buffer_older()` remains an explicit no-op.

Assistant presentation folding can request rebaseline for some in-stream inconsistencies, but that is not a substitute for the oracle's transport continuity validation, durable journal repair, or older-entry buffering.

**Exact candidate evidence.**

- `remote.rs:825-830` directly publishes `Append` and `AssistantStream` frames.
- `remote.rs:890-894` keeps no shadow older buffer.
- `assistant_stream.rs:121-136` updates `durable_cursor` with `max(entry.seq)` and publishes ordinary entries; no overlap/gap rejection.
- `assistant_stream.rs:139-255` destructures frame revisions into `..` and never uses them; chunks without an active attempt return `None` at `167-177`.
- `session.rs:1196-1207` accepts append/assistant frames into the object layer; `1358-1367` appends live durable events directly.
- `negative-grep-evidence.txt` shows no `revision` match in `assistant_stream.rs`.
- Although an unused `u002/transport.rs` port contains a revision checker, `negative-grep-evidence.txt` also shows `translate_follow` has no caller in `rust`; the GPUI production path is the `NativeSessionEventStreamFactory` wiring at `remote.rs:1999`.

**Oracle reference.** `packages/api/session-controller/src/client/transport.ts:199-203` buffers older entries; `241-249` throws a carrier error when an assistant-stream revision is skipped. `packages/api/gateway/src/client/journal-stream.ts:277-325` rejects backward replacement snapshots/overlap and starts repair when continuity is broken.

**Reproduction.**

1. Drop, reorder, or duplicate one websocket item, or reconnect after missing durable events.
2. The native adapter does not classify the discontinuity before appending. A missed assistant `Start` can make later chunks inert, while durable sequence gaps are not repaired.
3. Trim older history and scroll upward; the no-op older buffer cannot supply entries the oracle retains locally.

### STS-004 — GPUI owner `$events` streams still never answer waterfalls (critical, residual)

**Defect.** The GPUI process still opens several independent owner `$events` streams: the general shell stream, permission/settings listener, Models invalidation listener, and session-control mux. These listeners look only for `ready`/`emit` frames. `waterfall` and `cancel` frames are ignored, and there is no `$events/result` use or `RemoteEventDownlink`/interaction integration anywhere in `rust/apps/dsh-gpui/src`. Scoped Host waterfalls delivered to this owner client can remain unanswered until disconnect, and first-result/delegation semantics differ from the oracle.

**Exact candidate evidence.**

- General shell stream: `main.rs:3227-3321`; opens `$events` at `3261`, filters non-`emit` values at `3291-3294`.
- Permission/settings listener: `main.rs:3454-3588`; handles `ready` and selected `emit` events at `3507-3547`.
- Models listener: `models_host.rs:252-345`; handles `ready`/`emit` at `289-310` and reconnects at `326-345`.
- Session-control mux: `remote.rs:1882-1885` opens `$events` plus `session/control`; `1938-1951` handles only `emit`.
- `negative-grep-evidence.txt` shows no `$events/result`, no `waterfall`, and no `parse_remote_event`/`RemoteEventDownlink`/`interaction::` in `rust/apps/dsh-gpui/src` at the candidate.

**Oracle reference.** `packages/api/gateway/src/client/remote-events.ts:147-167` parses cancel/emit/waterfall frames and starts answer tasks; `211-224` posts every result/delegation/rejection to `$events/result`. `packages/api/gateway/src/index.ts:474-490` accepts those results only from live owner peers and active streams.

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

**Oracle reference.** `packages/api/terminal-controller/src/client/model.ts:308-320`, especially `313-315`: `await this.creation` before remote close because even a refused/lost creation response may leave an allocation to close.

**Reproduction.**

1. Start terminal creation against a slow Host/shell.
2. Close the tab before the create RPC settles.
3. Native close is concurrent with create rather than ordered after it. Depending on Host ordering, close is a no-op and create later commits an orphaned process.

### STS-006 — terminal dispose still is not quiescent (high, residual)

**Defect.** `dispose()` aborts lifetime and detaches but does not await the connector task, consume loop, detached stream cleanup, or input pump. `detach()` aborts/cancels pieces without tracking/joining cleanup. Callers can observe late frames/input completion after unload, contrary to the oracle guarantee.

**Exact candidate evidence.**

- `u004c/model.rs:723-728` `dispose()` sets unmounted, aborts lifetime, calls detach, returns.
- `u004c/model.rs:730-762` `detach()` aborts/cancels pieces and clears pending render but has no join/await or detached-cleanup collection.

**Oracle reference.** `packages/api/terminal-controller/src/client/model.ts:327-331` awaits `Promise.all(this.detaching)`; `334-343` populates that set with stream disposal cleanup.

**Reproduction.**

1. Mount a terminal and produce slow input/render or detach during output.
2. Dispose the view/plugin.
3. Native dispose returns immediately after abort/cancellation signals rather than after active and previously detached stream iterators have closed.

### STS-007 — dropping a controlling TerminalAttachment still misses controller-state broadcast (medium, residual)

**Defect.** Explicit async `detach()` broadcasts state when the controlling attachment detaches, but `Drop` clears the controller without broadcasting. Because dropping the attachment is part of the public Rust contract, other clients can retain stale writable/controller state.

**Exact candidate evidence.**

- `u004b/terminal.rs:783-820` explicit `detach()` removes follower, clears controller, and calls `broadcast_state()` at `803-808`.
- `u004b/terminal.rs:831-844` `Drop` removes follower and clears controller at `840-843`, but no `broadcast_state()` follows.

**Oracle reference.** `packages/api/terminal-controller/src/terminal.ts:108-120` always executes the finally cleanup: remove follower, close it, clear controller, call `broadcastState()`, then join input cleanup.

**Reproduction.**

1. Attach two clients so the newer attachment owns input.
2. Drop the controlling `TerminalAttachment` without awaiting `detach()`.
3. Controller is cleared internally but no state frame tells other clients; they keep stale writability/controller state.

### STS-101 — new native model catalog is not invalidated on settings/model/credential events or connection reset (medium, new at central028)

**Defect.** The central028 `main.rs` integration adds a native model picker whose shell state loads `session/modelCatalog` only when `ModelPickerEvent::Open` or `RetryLoad` fires. There is no subscription that invalidates/reloads that catalog on `llm/adapters-updated`, `llm/models-updated`, `settings/document-updated`, `credentials/record-updated`, or `credentials/reference-updated`; `llm/models-updated` has no match anywhere in `rust/apps/dsh-gpui/src`. There is also no `connection/reset` equivalent that clears Host-generation catalog state or invalidates an in-flight `selectModel`/`modelCatalog` completion. Local `model_catalog_generation`/`model_selection_generation` fence only later user requests, not Host connection generations.

**Exact candidate evidence.**

- `main.rs:5756-5761` maps only `Open | RetryLoad` to `request_model_catalog` and `Select` to `select_model`.
- `main.rs:6598-6634` implements `request_model_catalog`; it stores the result in `model_catalog` when the local request generation still matches.
- `main.rs:6640-6675` implements `select_model`; it clears pending/sets error when the local selection generation still matches.
- `model_picker.rs:25-34` defines exactly three host-facing events: `Open`, `RetryLoad`, `Select`; `139-200` emits `Open` only when the menu toggles open and `RetryLoad` only from the retry control.
- `models_host.rs:242-249` is a separate settings-page invalidation predicate and omits `llm/models-updated`; in any case it refreshes `ModelsSettingsStore`, not the shell's `model_catalog`.
- `negative-grep-evidence.txt` shows no `llm/models-updated` in `rust/apps/dsh-gpui/src`.

**Oracle reference.**

- `packages/client/ui-model-selection/src/client/service.ts:46-59` eagerly loads the shared catalog, resets it and every per-session directory on `connection/reset`, and refreshes it on `llm/adapters-updated`, `llm/models-updated`, `settings/document-updated`, `credentials/record-updated`, and `credentials/reference-updated`.
- `packages/client/ui-model-selection/src/client/catalog.ts:47-106` fences catalog completion by Host-generation invalidation, clears prior-generation values on reset, and reloads the replacement generation.
- `packages/client/ui-model-selection/src/client/directory.ts:92-143` fences `selectModel` completion and implements `resetConnected()` to invalidate prior-generation pending selections.

**Reproduction.**

1. Open the native model picker once so `model_catalog` becomes Ready.
2. From another client, change model settings or credentials such that `session/modelCatalog` changes; include the `llm/models-updated` case.
3. While the native picker remains open, observe that no catalog reload is triggered because only Open/RetryLoad call `request_model_catalog`. The open menu and seat can keep stale provider/model/routability/effort metadata instead of tracking the multi-client settings change.
4. Alternatively start `selectModel` or `modelCatalog` and force a Host connection reset. The native shell has no `resetConnected`/`resetGeneration` equivalent, so a late pre-reset settlement can still clear pending or install catalog state in the replacement generation.

### STS-102 — native `session/selectModel` sends explicit `reasoningEffort:null` instead of omitting the key (high, new at central028)

**Defect.** `select_model()` hand-builds request JSON with `"reasoningEffort": selection.reasoning_effort`. When the selection has no explicit effort, `serde_json::json!` emits `null`. Both the oracle and the Rust ui-model-selection wire contract require the key to be absent for `None`/`undefined`; the Rust `SelectModelRequest` type even carries `skip_serializing_if = "Option::is_none"`, but the GPUI shell does not use it. For a model without reasoning support, the Host oracle treats `null` as an explicit unsupported effort because `null !== undefined` and rejects selection (`packages/llm/llm/src/index.ts:904-909`); for reasoning-capable models it accidentally behaves like omission only because null is nullish. Provider-default/non-reasoning model selection therefore fails or crosses the Host boundary with the wrong wire shape, preventing the durable model-selection projection from synchronizing correctly.

**Exact candidate evidence.**

- `main.rs:6647-6657` builds the outbound object; `6655` is `"reasoningEffort": selection.reasoning_effort`, which serializes `None` as JSON `null`.
- `rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:681-694` defines the exact flattened wire body with `skip_serializing_if = "Option::is_none"`.
- `u142b/mod.rs:2094-2114` states that composer model rows submit with no effort field and that `None` omits `reasoningEffort` on the wire.
- Excerpts: `excerpts/rust-main-model-catalog-selection.txt`, `excerpts/rust-select-model-wire-contract.txt`.

**Oracle reference.** `packages/client/ui-model-selection/src/client/ModelSelect.tsx:426-438` constructs provider-default effort selection with the conditional spread `...effort === undefined ? {} : { reasoningEffort: effort }`; `packages/client/ui-model-selection/src/client/directory.ts:99-106` uses the same omission rule in the submitted RPC request.

**Reproduction.**

1. Open the native model picker in a session.
2. Pick a model row whose selection has no reasoning effort, or choose the provider-default effort row so `composer_effort_decision` returns `reasoning_effort: None`.
3. Observe the outbound `session/selectModel` args: native sends `reasoningEffort:null` instead of omitting the key.
4. The oracle sends no `reasoningEffort` key for the same selection; depending on Host validation/resolution the native selection is rejected or no longer represents the dynamic provider default.

## Exact command classes used

No broad test suites, cargo builds, dependency installs, or extra worktrees were run. Exact extraction outputs are in `excerpts/`; command transcripts are preserved in the artifact files named below.

```sh
mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/sync-terminal-settings-residual
cat /Users/devin/dsh-fleet45-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet45-runtime/dsh /Users/devin/dsh-fleet45-runtime/dsh-gpui
stat -f '%N mtime=%Sm size=%z' -t '%Y-%m-%dT%H:%M:%SZ' /Users/devin/dsh-fleet45-runtime/dsh /Users/devin/dsh-fleet45-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse --verify 94dca89161d346718661593dcac0d0b06be36273^{commit}
git -C /Users/devin/repos/deepseek-harness rev-parse HEAD
git -C /Users/devin/repos/deepseek-harness-gpui diff --name-status 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 94dca89161d346718661593dcac0d0b06be36273 -- <relevant-files>
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=5 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 94dca89161d346718661593dcac0d0b06be36273 -- rust/apps/dsh-gpui/src/main.rs
git -C /Users/devin/repos/deepseek-harness-gpui show 94dca89161d346718661593dcac0d0b06be36273:<path> | nl -ba | sed -n <ranges>
git -C /Users/devin/repos/deepseek-harness-gpui grep -n <pattern> 94dca89161d346718661593dcac0d0b06be36273 -- <paths>
nl -ba /Users/devin/repos/deepseek-harness/<oracle-path> | sed -n <ranges>
mkdir /tmp/dsh45-runtime-lock   # one probe only; immediately removed because it was owned by this probe; no runtime process launched
```

## Artifact and cleanup discipline

- Artifact contents are JSON, Markdown, grep/diff output, and small numbered source excerpts only.
- No binaries, `node_modules`, isolated-home payload caches, `.tmp` extraction trees, target dirs, screenshots of runtime state, or large runtime state were copied here.
- No product source files were edited; no commits/pushes/PRs; no branch switches; no cargo builds/tests/dependency installs/extra worktrees.
- No lane-private runtime root was created, so no runtime cleanup was required. The shared runtime lock was never held during measurement and never stolen.
