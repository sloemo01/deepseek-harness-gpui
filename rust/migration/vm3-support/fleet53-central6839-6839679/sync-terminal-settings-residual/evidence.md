# fleet53 sync-terminal-settings-residual evidence

Lane: `sync-terminal-settings-residual`  
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Result: **fail — 8 open defects**; one fleet45 defect is fixed.

## Validation method and freshness

- Rust evidence was read only at exact candidate `6839679c8d6163bd9a392e397c242a1b385b661f` with `git show <commit>:<path>` and `git grep <pattern> <commit> -- <path>` in `/Users/devin/repos/deepseek-harness-gpui`. The mutable parent checkout branch was not used as evidence.
- Oracle evidence was read with line numbers from `/Users/devin/repos/deepseek-harness`.
- No product source was edited; no commits, pushes, PRs, branch switches, cargo builds, dependency installs, or extra worktrees were performed.
- Binary manifest `/Users/devin/dsh-fleet53-runtime/build-manifest.json` names the exact candidate and `build_exit: 0` at `2026-11-29T10:56:56.692688+00:00`.
- Both binary SHA256 values and sizes match the manifest exactly (`freshness.json`). Filesystem mtimes are earlier than the manifest copy mtimes, as recorded there; SHA256 is the freshness binding.
- Runtime launch was **not** used because `/tmp/dsh53-runtime-lock` was continuously owned by other fleet53 lanes at acquisition attempts. The lock was never stolen. Static exact-source mismatches below are decisive without runtime amplification. Lock observations are in `runtime-lock-observations.log`; initial acquisition attempt output is preserved in `runtime-smoke.log`.

## Mechanical evidence inventory

- `source-object-hashes.json` — exact git blob and SHA256 for candidate source files used here.
- `negative-grep-evidence.txt` — exact positive/negative grep output. Key empty matches at candidate: `waterfall`, `$events/result`, `RemoteEventDownlink|parse_remote_event`, `revision` in `u003/assistant_stream.rs`, `self.failed` invocation in GPUI `remote.rs`, and `resetConnected|resetGeneration` in `rust/apps/dsh-gpui/src`.
- `diff-fleet45-to-candidate.txt` — scoped diff from fleet45 central028 `94dca89161d346718661593dcac0d0b06be36273` to this candidate.
- `pass-fail-matrix.json` and `result.json` — machine-readable verdicts.
- `c9ff-relevant-blob-comparison.txt` — all lane-relevant blobs are byte-identical between fleet52 candidate c9ff5b7 and this candidate; findings were still rechecked directly at 6839679c.
- `excerpts/` — small exact source excerpts only; no binaries, target dirs, node_modules, payload caches, or runtime state were copied.

## Pass/fail matrix summary

| ID | Verdict | Classification | Surface |
|---|---:|---|---|
| STS-001 | fail | residual | per-session event stream reconnect/stale client |
| STS-002R | fail | new regression after fleet45, residual now | session follow restart/rebaseline generation |
| STS-003 | fail | residual-changed | journal continuity validation/repair/older buffering |
| STS-004 | fail | residual | owner `$events` waterfall/cancel answers |
| STS-005 | pass | fixed at candidate | terminal close/create ordering |
| STS-006 | fail | residual | terminal dispose quiescence/stale attachment cleanup |
| STS-007 | fail | residual | terminal controller-state broadcast on attachment drop |
| STS-101 | fail | residual-changed | model catalog/settings invalidation and reconnect generation |
| STS-102 | fail | residual | `session/selectModel` reasoningEffort wire shape |
| POS-SETTINGS-RESYNC | pass/scope note | improved | settings document invalidation does reconnect/re-describe; effect-row write defects belong to another lane |

## Defect findings

### STS-001 — per-session event stream silently becomes stale after carrier loss (critical, residual)

`NativeSessionEventStream` owns one physical `session/follow` websocket generation per `open()`/`restart()`. At exact candidate:

- `rust/apps/dsh-gpui/src/remote.rs:681-705` stores `failed: StreamFailureListener`.
- `remote.rs:749-865` consumes one websocket generation. `remote.rs:857-859` converts carrier disconnect to `gateway/internal: session/follow carrier disconnected` and returns it.
- `remote.rs:868-888` spawns that one follow task in `open()`.
- `remote.rs:929-935` `dispose()` aborts the task without awaiting it.
- The exact grep in `negative-grep-evidence.txt` finds no `self.failed`/`(self.failed)` invocation in GPUI `remote.rs`.
- `rust/crates/api/session-controller/src/units/u003/session.rs:695-700` constructs the callback that would invoke `fail_event_stream`; `session.rs:1680-1699` implements the terminal error surface, but the transport never calls it.
- `rust/crates/api/session-controller/src/units/u003/manager.rs:879-907` `handle_connected()` clears/refreshes list and projection state only; it does not resynchronize open per-session event streams. `session.rs:980-1005` `resync()` is only used for address replacement (`session.rs:1030-1041`), not connection repair.

Oracle contrast: `packages/api/gateway/src/client/remote-stream.ts:34-160` reopens one logical stream across physical generations and `packages/api/gateway/src/client/journal-stream.ts:222-267` quiesces generation consumption and invokes the failure callback.

Reproduction: open a native session; restart the Host or close its `session/follow` websocket after the opening snapshot; append events from another client. The native follow task has exited and no replacement/failure surface appears, so the client remains stale.

### STS-002R — restart/rebaseline generation is poisoned by an already-true stop watch (critical, new regression after fleet45, residual)

At candidate `rust/apps/dsh-gpui/src/remote.rs:900-927`:

1. `self.stop.send_replace(true)` writes `true` into the original immutable channel.
2. `(stop, _) = watch::channel(false)` creates a fresh false channel but immediately discards it (`let _ = stop`).
3. The old task is not directly aborted.
4. The replacement task receives `self.stop.subscribe()`, whose initial value is already `true`.

The follow loop checks that stop value before parsing the first websocket message (`remote.rs:790-793`), so a replacement generation cannot install its snapshot. `rust/crates/api/session-controller/src/units/u003/session.rs:1308-1315` calls `stream.restart()` precisely when the assistant fold returns `Rebaseline`, making this a live repair-path failure.

This is not merely copied from fleet45. The direct central028 excerpt in `excerpts/restart-regression-central028-to-candidate.txt` shows the older implementation aborted the old task, replaced the stop watch with a fresh false channel, and passed that receiver. The regression is still present at 6839679c.

### STS-003 — journal/assistant transport validation and repair still missing (critical, residual-changed)

The candidate still forwards wire data without oracle transport validation:

- `remote.rs:809-834` directly publishes `Replace`, `Append`, and `AssistantStream` frames.
- `wire.rs:885-905` decodes a `revision` on every assistant frame, but `assistant_stream.rs` has no `revision` grep hit; each variant destructures it into `..` at `assistant_stream.rs:143-200`.
- `assistant_stream.rs:121-136` accepts durable events by seq max/assistant presentation logic, with no duplicate/overlap/gap transport rejection.
- `remote.rs:894-898` keeps `buffer_older()` as a no-op even though `session.rs:1081-1118` now forwards older entries to it.
- `session.rs:1308-1315` can request rebaseline, but STS-002R makes that restart ineffective.

Oracle contrast: `packages/api/session-controller/src/client/transport.ts:199-254` buffers older entries and rejects skipped assistant revisions; `packages/api/gateway/src/client/journal-stream.ts:277-335` validates replacement cursor/overlap and repairs discontinuities through bounded pages.

Reproduction: drop/reorder/duplicate a durable websocket item or skip one assistant revision. Native code appends or ignores without the oracle's carrier error/repair. Trim older history and scroll upward; entries passed to `buffer_older` are discarded by the transport implementation.

### STS-004 — GPUI owner `$events` streams still never answer waterfalls (critical, residual)

The candidate still ignores non-emit frames on owner `$events` streams:

- General shell stream: `main.rs:3289-3378`; only `type=item` with inner `type=emit` is forwarded at `3357-3363`.
- Permission/settings listener: `main.rs:3520-3657`; only `ready` and selected `emit` events are handled at `3577-3601`.
- Models listener: `models_host.rs:253-355`; only `ready`/`emit` are handled at `291-310`.
- Exact negative grep finds no `waterfall`, `$events/result`, `RemoteEventDownlink`, or `parse_remote_event` in `rust/apps/dsh-gpui/src`.

Oracle contrast: `packages/api/gateway/src/client/remote-events.ts:140-168` parses cancel/emit/waterfall frames and starts answer tasks; `remote-events.ts:186-224` posts every result/delegation/rejection to `$events/result`. `packages/api/gateway/src/index.ts:474-494` accepts those results only from the live owner peer/active stream.

Reproduction: start native shell, trigger a scoped forwarded waterfall visible to owner clients, and observe waterfall frames with no corresponding `$events/result` RPC. The Host waterfall can remain pending for this client generation.

### STS-005 — terminal close/create race is fixed (high, fixed)

This fleet45 defect is **fixed** at the candidate. `rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-725` now detaches, then joins `operation_lock` at `706-710` before calling `remote.close`. That matches the oracle ordering at `packages/api/terminal-controller/src/client/model.ts:313-315` (`await this.creation` before close). The exact central028-to-candidate diff is in `diff-fleet45-to-candidate.txt`.

### STS-006 — terminal dispose still is not quiescent (high, residual)

`u004c/model.rs:727-732` `dispose()` sets unmounted state, aborts lifetime, calls `detach()`, and returns. `u004c/model.rs:734-766` `detach()` aborts/cancels connection, connector task, attachment, and pending render but has no join/await or detached-cleanup collection. The oracle requires `dispose()` to await active and previously detached stream cleanup (`packages/api/terminal-controller/src/client/model.ts:327-343`).

Reproduction: mount a terminal with slow input/render or detach during output, then dispose. Native disposal returns after cancellation signals, not after stream/input quiescence, so late work can complete after unload.

### STS-007 — dropping a controlling TerminalAttachment still misses controller-state broadcast (medium, residual)

`u004b/terminal.rs:787-824` explicit async `detach()` removes the follower, clears controller, and calls `broadcast_state()` at `801-812`. `u004b/terminal.rs:835-849` `Drop` also removes the follower and clears controller, but no broadcast follows. Oracle `packages/api/terminal-controller/src/terminal.ts:111-120` performs the same controller cleanup in `finally` and always broadcasts before joining input cleanup.

Reproduction: attach two clients so the newer attachment owns input, then drop the controlling `TerminalAttachment` without awaiting `detach()`. Other clients keep stale writable/controller state.

### STS-101 — model catalog invalidation improved but remains stale/unfenced (medium, residual-changed)

There is real remediation at this candidate, but it is incomplete:

- `main.rs:7253-7269` now matches `llm/adapters-updated`, `llm/models-updated`, `settings/document-updated`, `credentials/record-updated`, and `credentials/reference-updated`, clears `model_catalog` and `composer_model_catalog`, and calls `ensure_model_catalog`.
- However `ensure_model_catalog` (`main.rs:6517-6541`) loads only the separate composer catalog and has no generation fence.
- The picker catalog path remains `request_model_catalog` (`main.rs:6996-7034`), invoked only by picker Open/RetryLoad (`main.rs:6095-6099`; `model_picker.rs:25-34,139-200`). Invalidation does not increment `model_catalog_generation`, invoke a picker reload, reset status, or project the picker.
- A pre-invalidation picker request can pass the unchanged generation check at `main.rs:7014-7017` and reinstall stale catalog data after the invalidation.
- `connection/reset` is synthesized on shell `$events` replacement (`main.rs:3332-3348`) but handled only by `goal_activation_bus.notify_reset()` at `main.rs:7294-7295`; it does not reset catalog or in-flight selection generations.
- Exact grep finds no `resetConnected`/`resetGeneration` equivalent in `rust/apps/dsh-gpui/src`.
- The separate Models settings listener predicate still omits `llm/models-updated` (`models_host.rs:243-250`).

Oracle contrast: `packages/client/ui-model-selection/src/client/service.ts:46-59` eagerly loads, resets on `connection/reset`, and refreshes on all five invalidation events; `catalog.ts:47-106` generation-fences invalidation/reload; `directory.ts:92-143` generation-fences selection and implements `resetConnected()`.

### STS-102 — `session/selectModel` still sends `reasoningEffort:null` instead of omitting it (high, residual)

`main.rs:7046-7055` hand-builds:

```json
{
  "sessionId": "...",
  "provider": "...",
  "model": "...",
  "reasoningEffort": selection.reasoning_effort
}
```

When `reasoning_effort` is `None`, `serde_json::json!` emits `null`. The Rust wire contract itself says the field must be omitted when absent: `rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:681-694` declares `skip_serializing_if = "Option::is_none"`. Rust composer decision code explicitly documents that `None` omits the wire field (`u142b/mod.rs:2094-2131`).

Oracle `packages/client/ui-model-selection/src/client/directory.ts:99-106` spreads `reasoningEffort` only when not `undefined`, and `ModelSelect.tsx:426-438` does the same for effort rows. `packages/llm/llm/src/index.ts:898-922` treats a non-`undefined` requested effort as explicit and rejects it for non-reasoning models, so `null` is not equivalent to omission across the Host boundary.

Reproduction: pick a model with no explicit effort or choose provider default. Native sends `reasoningEffort:null`; oracle omits the key. Non-reasoning providers can reject the selection or lose dynamic-default semantics, preventing the durable model-selection projection from synchronizing as expected.

## Settings synchronization scope note

The settings document path did improve: the permission/settings event listener coalesces `settings/document-updated` (`main.rs:3593-3601`), reconnects its stream (`main.rs:3647-3656`), and the shell requests a fresh describe on that event (`main.rs:7434-7438`). That positive evidence does not close STS-101 because model catalog/selection generation fencing remains wrong. Optimistic row-level transcript/link/performance behavior and expected-revision details are separately owned by the `settings-chat-effects-popovers` lane and are not counted in this lane's defect count.

## Runtime status

Runtime evidence is not needed to prove these exact-source mismatches. No GUI or `dsh` process was launched by this lane because the mandatory mkdir lock was occupied by other lanes whenever attempted. This is a validation-scope runtime omission, not a pass: all fail verdicts above are static, exact-commit, mechanically compared defects.
