# fleet54 sync-terminal-settings-residual evidence

Lane: `sync-terminal-settings-residual`  
Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`  
Result: **fail — 8 open defects**; fleet45/fleet53 terminal close/create ordering remains fixed, and the model-catalog invalidation half of STS-101 is materially improved but the reconnect-generation defect remains open.

## Validation method and freshness

- Rust evidence was read only at exact candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` with `git show <commit>:<path>` and `git grep <pattern> <commit> -- <path>` in `/Users/devin/repos/deepseek-harness-gpui`. The mutable parent checkout branch was not used as evidence.
- Oracle evidence was read with line numbers from `/Users/devin/repos/deepseek-harness`; excerpts are under `excerpts/oracle-*.txt`.
- No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, broad test suites, or extra worktrees were performed.
- Runtime manifest `/Users/devin/dsh-fleet54-runtime/build-manifest.json` names exact candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`, `build_exit: 0`, and `built_at: 2026-11-29T11:33:17.537254+00:00`.
- `/tmp/dshcentralrel-target/release/dsh` and `/tmp/dshcentralrel-target/release/dsh-gpui` both match the manifest SHA256 and size exactly (`freshness.json`). Filesystem mtimes are earlier than manifest copy mtimes; SHA256 is the freshness binding.
- Runtime launch was **not** used because `/tmp/dsh54-runtime-lock` was occupied by `lane=memory-payload-node-attribution pid=92867 acquired=2026-11-29T11:33:59Z` at the acquisition attempt. The lock was not stolen and no `dsh`/`dsh-gpui` process was launched by this lane. This is a runtime-scope omission, not a pass: every failing verdict below is decisive from exact candidate source mechanically compared with the oracle.

## Mechanical evidence inventory

- `source-object-hashes.json` — exact git blob and SHA256 for candidate source files used here.
- `blob-comparison-fleet53-to-candidate.txt` — `remote.rs`, all relevant session-controller files, both terminal-controller files, `models_host.rs`, and `u142b/mod.rs` are byte-identical to fleet53; `main.rs` and `model_picker.rs` changed.
- `diff-fleet53-to-candidate.txt` — scoped diff for the two changed lane-relevant GPUI files.
- `negative-grep-evidence.txt` — exact positive/negative grep output. Key empty matches at candidate: `waterfall`, `$events/result`, `RemoteEventDownlink|parse_remote_event`, `resetConnected|resetGeneration`, `revision` in `assistant_stream.rs`, `self.failed` invocation in GPUI `remote.rs`, and `llm/models-updated` in `models_host.rs`.
- `pass-fail-matrix.json` and `result.json` — machine-readable verdicts.
- `commands.txt` — command shapes used.
- `excerpts/` — small exact source excerpts only. No binaries, target dirs, node_modules, payload caches, `.tmp` extraction trees, or large runtime state were copied.

## Pass/fail matrix summary

| ID | Verdict | Classification | Surface |
|---|---:|---|---|
| STS-001 | fail | residual | per-session event stream reconnect/stale client |
| STS-002R | fail | residual | session follow restart/rebaseline generation |
| STS-003 | fail | residual | journal continuity validation/repair/older buffering |
| STS-004 | fail | residual | owner `$events` waterfall/cancel answers |
| STS-005 | pass | fixed, still passing | terminal close/create ordering |
| STS-006 | fail | residual | terminal dispose quiescence/stale attachment cleanup |
| STS-007 | fail | residual | terminal controller-state broadcast on attachment drop |
| STS-101 | fail | residual-narrowed | model catalog/settings reconnect generation |
| STS-102 | fail | residual | `session/selectModel` reasoningEffort wire shape |
| POS-SETTINGS-RESYNC | pass/scope note | improved | settings document invalidation/resync |

## Defect findings

### STS-001 — per-session event stream silently becomes stale after carrier loss (critical, residual)

`NativeSessionEventStream` owns one physical `session/follow` websocket generation per `open()`/`restart()`. At exact candidate:

- `rust/apps/dsh-gpui/src/remote.rs:681-705` stores `failed: StreamFailureListener`.
- `remote.rs:749-865` consumes one websocket generation. `remote.rs:857-859` converts carrier disconnect to `gateway/internal: session/follow carrier disconnected` and returns it.
- `remote.rs:868-888` spawns that one follow task in `open()`.
- `remote.rs:929-935` `dispose()` aborts the task without awaiting it.
- Exact grep finds no `self.failed`/`(self.failed)` invocation in GPUI `remote.rs`.
- `rust/crates/api/session-controller/src/units/u003/session.rs:672-710` constructs the callback that would invoke `fail_event_stream`; `session.rs:1680-1699` implements the terminal error surface, but the transport never calls it.
- `rust/crates/api/session-controller/src/units/u003/manager.rs:879-907` `handle_connected()` clears/refreshes list and projection state only; it does not resynchronize open per-session event streams. `session.rs:980-1005` `resync()` is only used for address replacement, not connection repair.

Oracle contrast: `packages/api/gateway/src/client/remote-stream.ts:1-170` reopens one logical stream across physical generations, and `packages/api/gateway/src/client/journal-stream.ts:214-335` quiesces generation consumption and invokes failure/repair behavior.

Reproduction: open a native session; restart the Host or close its `session/follow` websocket after the opening snapshot; append events from another client. The native follow task has exited and no replacement/failure surface appears, so the client remains stale.

### STS-002R — restart/rebaseline generation is poisoned by an already-true stop watch (critical, residual)

At candidate `rust/apps/dsh-gpui/src/remote.rs:900-927`:

1. `self.stop.send_replace(true)` writes `true` into the original immutable channel.
2. `(stop, _) = watch::channel(false)` creates a fresh false channel but immediately discards it (`let _ = stop`).
3. The old task is not directly aborted.
4. The replacement task receives `self.stop.subscribe()`, whose initial value is already `true`.

The follow loop checks that stop value before parsing the first websocket message (`remote.rs:790-793`), so a replacement generation cannot install its snapshot. `rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315` calls `stream.restart()` precisely when the assistant fold returns `Rebaseline`, making this a live repair-path failure. `remote.rs` is byte-identical to fleet53, so this remains unchanged.

### STS-003 — journal/assistant transport validation and repair still missing (critical, residual)

The candidate still forwards wire data without oracle transport validation:

- `remote.rs:809-834` directly publishes `Replace`, `Append`, and `AssistantStream` frames.
- `wire.rs:885-938` decodes a `revision` on assistant frames, but exact grep finds no `revision` use in `assistant_stream.rs`; variants destructure it into `..` at `assistant_stream.rs:143-200`.
- `assistant_stream.rs:121-136` accepts durable events by seq max/assistant presentation logic, with no duplicate/overlap/gap transport rejection.
- `remote.rs:894-898` keeps `buffer_older()` as a no-op even though `session.rs:1081-1118` forwards older entries to it.
- `session.rs:1308-1315` can request rebaseline, but STS-002R makes that restart ineffective.

Oracle contrast: `packages/api/session-controller/src/client/transport.ts:190-285` buffers older entries and rejects skipped assistant revisions; `packages/api/gateway/src/client/journal-stream.ts:214-335` validates replacement cursor/overlap and repairs discontinuities through bounded pages.

Reproduction: drop/reorder/duplicate a durable websocket item or skip one assistant revision. Native code appends or ignores without the oracle's carrier error/repair. Trim older history and scroll upward; entries passed to `buffer_older` are discarded.

### STS-004 — GPUI owner `$events` streams still never answer waterfalls (critical, residual)

The candidate still ignores non-emit frames on owner `$events` streams:

- General shell stream: `main.rs:3201-3303`; only `type=item` with inner `type=emit` is forwarded at `3269-3284`.
- Permission/settings listener: `main.rs:3435-3570`; only `ready` and selected `emit` events are handled at `3489-3528`.
- Models listener: `models_host.rs:253-355`; only `ready`/`emit` are handled at `290-310`.
- Exact negative grep finds no `waterfall`, `$events/result`, `RemoteEventDownlink`, or `parse_remote_event` in `rust/apps/dsh-gpui/src`.

Oracle contrast: `packages/api/gateway/src/client/remote-events.ts:130-225` parses cancel/emit/waterfall frames and starts answer tasks, posting results/delegations/rejections to `$events/result`. `packages/api/gateway/src/index.ts:468-500` accepts those results only from the live owner peer/active stream.

Reproduction: start native shell, trigger a scoped forwarded waterfall visible to owner clients, and observe waterfall frames with no corresponding `$events/result` RPC. The Host waterfall can remain pending for this client generation.

### STS-005 — terminal close/create race remains fixed (high, pass)

This fleet45 defect remains **fixed**. `rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-725` detaches, then joins `operation_lock` at `706-710` before calling `remote.close`, matching the oracle ordering at `packages/api/terminal-controller/src/client/model.ts:304-320`. The Rust blob is byte-identical to the fleet53 fixed implementation.

### STS-006 — terminal dispose still is not quiescent (high, residual)

`u004c/model.rs:727-732` `dispose()` sets unmounted state, aborts lifetime, calls `detach()`, and returns. `u004c/model.rs:734-766` `detach()` aborts/cancels connection, connector task, attachment, and pending render but has no join/await or detached-cleanup collection. The oracle requires `dispose()` to await active and previously detached stream cleanup (`packages/api/terminal-controller/src/client/model.ts:323-343`).

Reproduction: mount a terminal with slow input/render or detach during output, then dispose. Native disposal returns after cancellation signals, not after stream/input quiescence, so late work can complete after unload.

### STS-007 — dropping a controlling TerminalAttachment still misses controller-state broadcast (medium, residual)

`u004b/terminal.rs:787-824` explicit async `detach()` removes the follower, clears controller, and calls `broadcast_state()` at `801-812`. `u004b/terminal.rs:835-849` `Drop` also removes the follower and clears controller, but no broadcast follows. Oracle `packages/api/terminal-controller/src/terminal.ts:93-125` performs controller cleanup in `finally` and always broadcasts before joining input cleanup.

Reproduction: attach two clients so the newer attachment owns input, then drop the controlling `TerminalAttachment` without awaiting `detach()`. Other clients keep stale writable/controller state.

### STS-101 — model catalog invalidation is materially improved, but reconnect/settings synchronization remains open (medium, residual-narrowed)

Fleet54 contains real remediation not present in fleet53:

- `main.rs:6875-6879` `refresh_model_catalog` clears `model_catalog`, resets status to idle, and calls `request_model_catalog`.
- `main.rs:6881-6919` increments `model_catalog_generation`, eagerly loads `session/modelCatalog`, ignores responses from superseded generations, projects the picker, and notifies.
- `main.rs:7143-7152` calls `refresh_model_catalog` for `llm/adapters-updated`, `llm/models-updated`, `settings/document-updated`, `credentials/record-updated`, and `credentials/reference-updated`.
- Backend readiness also refreshes the catalog at `main.rs:6428-6445`.

That fixes much of fleet53's stale-picker invalidation race. The defect is still open because reconnect generation semantics remain wrong:

- `main.rs:3254-3260` synthesizes `connection/reset` when the owner `$events` stream is replaced.
- `main.rs:7177-7178` handles it only with `goal_activation_bus.notify_reset()`.
- Exact grep finds no `resetConnected` or `resetGeneration` equivalent in `rust/apps/dsh-gpui/src`.
- `select_model` uses `model_selection_generation` (`main.rs:6921-6958`), but no connection-reset path increments it or clears pending state; a pre-reset selection can settle into the replacement generation.
- The shared catalog is likewise not reset on the synthesized connection reset unless an unrelated backend-ready transition happens to occur.
- The separate Models settings listener predicate still omits `llm/models-updated` (`models_host.rs:243-250`), while the oracle refreshes on that event.

Oracle contrast: `packages/client/ui-model-selection/src/client/service.ts:43-59` eagerly loads, resets on `connection/reset`, and refreshes on all five invalidation events; `catalog.ts:88-106` generation-fences invalidation/reset; `directory.ts:131-143` implements `resetConnected()` for in-flight selections.

### STS-102 — `session/selectModel` still sends `reasoningEffort:null` instead of omitting it (high, residual)

`main.rs:6931-6939` hand-builds:

```json
{
  "sessionId": "...",
  "provider": "...",
  "model": "...",
  "reasoningEffort": selection.reasoning_effort
}
```

When `reasoning_effort` is `None`, `serde_json::json!` emits `null`. The Rust wire contract itself requires omission when absent: `rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:681-694` declares `skip_serializing_if = "Option::is_none"`; `u142b/mod.rs:2094-2131` documents that `None` omits the wire field.

Oracle `packages/client/ui-model-selection/src/client/directory.ts:99-106` spreads `reasoningEffort` only when not `undefined`, and `ModelSelect.tsx:426-442` does the same for effort rows. `packages/llm/llm/src/index.ts:893-925` treats a non-`undefined` requested effort as explicit and rejects it for non-reasoning models, so `null` is not equivalent to omission across the Host boundary.

Reproduction: pick a model with no explicit effort or choose provider default. Native sends `reasoningEffort:null`; oracle omits the key. Non-reasoning providers can reject the selection or lose dynamic-default semantics, preventing the durable model-selection projection from synchronizing as expected.

## Settings synchronization scope note

The settings document path remains improved: the permission/settings event listener coalesces `settings/document-updated` (`main.rs:3505-3528`), the listener reconnects (`main.rs:3551-3570`), and the shell requests a fresh describe on that event (`main.rs:7317-7321`). That positive evidence does not close STS-101 because model catalog/selection connection-reset fencing remains wrong. Optimistic row-level transcript/link/performance behavior and expected-revision details are separately owned by the `settings-chat-effects-popovers` lane and are not counted here.

## Runtime status

Runtime evidence is not needed to prove these exact-source mismatches. No GUI or `dsh` process was launched by this lane because the mandatory mkdir lock was occupied at the acquisition attempt. Binary freshness was nevertheless verified against the exact fleet54 manifest in `freshness.json`.
