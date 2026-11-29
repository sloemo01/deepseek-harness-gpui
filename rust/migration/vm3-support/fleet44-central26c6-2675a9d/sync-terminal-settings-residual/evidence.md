# sync-terminal-settings-residual validation evidence

- Lane: `sync-terminal-settings-residual`
- Candidate/validation commit: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`
- Central integration commit named by manifest: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`
- Result: **fail** — 6 residual defects; fleet40 STS-002 is fixed, but the other six fleet40 defects remain reproducible by mechanical source/oracle comparison.
- Validated at: `2026-11-29T05:25:31Z`
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Rust evidence: read only with `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable checkout was not used as evidence.

## Runtime freshness and serialization

`/Users/devin/dsh-fleet44-runtime/build-manifest.json` exists and describes the exact candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`:

| Binary | Manifest sha256 | Verified sha256 | Size | Manifest/build mtime |
|---|---|---:|---:|---|
| `/Users/devin/dsh-fleet44-runtime/dsh` | `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53` | same | 59587392 | `2026-11-28T21:19:42Z` local stat / manifest `2026-11-29T05:19:42.987199+00:00` |
| `/Users/devin/dsh-fleet44-runtime/dsh-gpui` | `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` | same | 57649424 | `2026-11-28T21:19:43Z` local stat / manifest `2026-11-29T05:19:43.028807+00:00` |

Manifest `built_at`: `2026-11-29T05:19:43.209565+00:00`. Freshness verification time: `2026-11-29T05:20:29Z`.

No `dsh`, `dsh-gpui`, or GUI process was launched by this lane because `/tmp/dsh44-runtime-lock` was continuously owned by other lanes at every attempt:

- `2026-11-29T05:20:29Z` owner `commands-goal-plan-permission-residual`, acquired `05:20:15Z`; child process evidence existed, so the lock was not treated as stealable.
- `2026-11-29T05:23:42Z` owner `right-sidebar-panels-residual`, acquired `05:23:25Z`.
- `2026-11-29T05:25:08Z` owner `prompt-error-cancel-surface`, acquired `05:24:55Z`.

The lock was never stolen or removed. There are therefore no screenshots and no runtime behavior claims. This does not weaken the fail result: the six defects below are direct mechanical mismatches at exact candidate source.

## Pass/fail matrix

| Surface | Result | Evidence |
|---|---:|---|
| Terminal roster sharing/reconnect baseline | pass-static | Candidate retains the fleet40-passing reconnecting roster structure; no contradictory change found. Not runtime-confirmed. |
| Terminal broadcast/input-control core | pass-static with lifecycle failures | `u004b/terminal.rs` still mirrors the oracle attach ordering; close/drop lifecycle defects STS-005..007 remain. |
| Settings revision fencing/conflict vocabulary | pass-static | `u006b/settings.rs:570-600` tests expected/actual conflict details; oracle `settings-controller/src/index.ts:108-158`. |
| Settings describe mirror freshness | pass-static | `ui-settings/u155a/settings_mirror.rs:136-225` coalesces/reruns/fences reads; oracle `settings-mirror.ts:114-190`. |
| Settings invalidation reconnect | pass-static, not runtime-confirmed | Candidate now reconnects permission/settings event generations (`main.rs:3563-3581`), republishes ready, and requests settings describe on `permissionPresets/events-ready` (`main.rs:6824-6829`). Models invalidation also reconnects (`models_host.rs:326-345`). |
| Session event reconnect/stale-client behavior | **fail** | STS-001 residual. |
| Session journal ordering/repair/assistant transport validation | **fail** | STS-003 residual, although the presentation fold and restart token were improved. |
| Forwarded remote event waterfall multi-client behavior | **fail** | STS-004 residual. Reconnect was added, but waterfall/cancel frames are still ignored and no `$events/result` integration exists in the GPUI app. |
| Terminal close/create race | **fail** | STS-005 residual. |
| Terminal dispose quiescence | **fail** | STS-006 residual. |
| Terminal controller-state broadcast on attachment drop | **fail** | STS-007 residual. |
| Runtime fresh-binary validation | not-run | fresh hashes verified; launch blocked by continuously held runtime lock. |

## Fleet40 overlap classification

| fleet40 defect | classification at 2675a9d | Notes |
|---|---|---|
| STS-001 session event synchronization / stale client | **residual** | Failure listener is still stored but never invoked; per-session follow still has no reconnect loop; dispose still aborts without quiescence. |
| STS-002 dead restart stop token | **fixed** | `remote.rs:896-926` now replaces the watch channel and passes the fresh receiver to the replacement task. The remaining startup-error/failure-notification problem is tracked under STS-001, not this dead-token defect. |
| STS-003 journal ordering/repair/assistant validation | **residual, changed** | Assistant presentation folding was added and `restart()` can now physically restart, but transport revision validation, durable overlap/gap repair, resume-cursor protection, and older buffering are still absent. |
| STS-004 unanswered duplicated owner `$events` waterfalls | **residual, changed** | `$events` streams now reconnect, but all GPUI listeners still filter emit frames only; no waterfall dispatch/cancel/result path is wired in the app. |
| STS-005 terminal close/create race | **residual** | Refresh/create is serialized by `operation_lock`, but `close()` does not join or await that creation operation before Host close. |
| STS-006 terminal dispose not quiescent | **residual** | `dispose()` still aborts and returns without joining detached stream/input cleanup. |
| STS-007 terminal attachment Drop misses controller-state broadcast | **residual** | Drop still clears controller without `broadcast_state()`. |

## Defects and reproduction

### STS-001 — session event stream still silently becomes stale after carrier loss (critical, residual)

**Defect.** `NativeSessionEventStream` owns one `session/follow` websocket generation per `open()`/`restart()`. When that carrier disconnects or ends, `follow()` returns an error, but no automatic reconnect loop runs and the stored `StreamFailureListener` is never invoked. `dispose()` still aborts the task without waiting for stream/task quiescence. The per-session event source can therefore remain open in UI state while receiving no further events.

**Exact candidate evidence.**

- `rust/apps/dsh-gpui/src/remote.rs:672-679` stores `failed: StreamFailureListener`.
- `rust/apps/dsh-gpui/src/remote.rs:745-861` is one websocket generation; at `853-855` carrier disconnect returns `gateway/internal: session/follow carrier disconnected`.
- `remote.rs:866-884` spawns exactly one follow task for `open()`.
- `remote.rs:928-936` `dispose()` sends stop/aborts but does not await the task.
- Negative grep evidence (`negative-grep-evidence.txt`) shows `failed` appears only as a stored constructor field in the implementation region; there is no `(self.failed)(...)` call and no reconnect loop in `NativeSessionEventStream`.
- `remote.rs:1783-1793` does reconnect the separate `session/control` stream, but `manager.rs:899-926` `handle_connected()` only refreshes list/projection state; it does not resync open per-session event streams.

**Oracle reference.** `packages/api/gateway/src/client/journal-stream.ts:223-241` keeps one logical journal across physical restart and disposal; `243-267` invokes the failure callback on stream consumption failure. The reconnecting logical stream owner is in the oracle remote-stream layer.

**Reproduction.**

1. Open a session in the native client.
2. Restart the Host or close the `session/follow` websocket after the opening snapshot.
3. Append an event from another client.
4. The native per-session follow task has exited; no failure listener or automatic reconnect replaces it, so the client remains stale until some unrelated UI action manually resyncs/restarts it.

### STS-003 — journal/assistant transport validation and repair still missing (critical, residual/changed)

**Defect.** The candidate now has a settlement-aware presentation fold (`assistant_stream.rs`) and `restart()` is no longer dead, but the wire adapter still forwards `SessionFollowFrame::Event` and `AssistantStream` directly without validating the transport invariants the oracle enforces. In particular:

- `revision` does not appear anywhere in `assistant_stream.rs` despite being present on every `SessionAssistantStreamFrame` variant (`wire.rs:857-877`); skipped Start/Chunk/End revisions are not detected at the transport layer.
- generic durable events are not checked for duplicate, overlap, or sequence gaps before `append_live` appends them;
- there is no bounded Host-page repair path;
- a replacement snapshot is not checked against the last applied cursor;
- `buffer_older()` remains an explicit no-op.

**Exact candidate evidence.**

- `remote.rs:825-829` directly publishes `Append` and `AssistantStream` frames.
- `remote.rs:890-894` `buffer_older` intentionally keeps no shadow buffer.
- `session.rs:1196-1207` accepts append/assistant frames into the object layer.
- `assistant_stream.rs:122-136` updates `durable_cursor` with `max(entry.seq)` and publishes ordinary entries; it does not reject overlap/gaps.
- `session.rs:1359-1367` `append_live` appends the event directly.
- `negative-grep-evidence.txt` shows no `revision` use in `assistant_stream.rs`.

**Oracle reference.**

- `packages/api/session-controller/src/client/transport.ts:241-249` throws a carrier error if an assistant-stream revision is skipped.
- `packages/api/session-controller/src/client/transport.ts:199-206` implements older-entry buffering.
- `packages/api/gateway/src/client/journal-stream.ts:277-320` rejects backward resumed snapshots/overlap and starts repair when continuity is broken.

**Reproduction.**

1. Drop, reorder, or duplicate one websocket item, or reconnect after missing durable events.
2. The native adapter does not classify the discontinuity before appending. A missed assistant `Start` can make following chunks inert (`assistant_stream.rs:174` returns `None` with no active attempt), while durable sequence gaps are not repaired.
3. Scroll upward after trimming: the no-op older buffer cannot supply entries the oracle retains locally.

### STS-004 — GPUI still opens multiple owner `$events` streams but never answers waterfalls (critical, residual/changed)

**Defect.** The GPUI process still opens several independent owner `$events` streams: the general shell stream, permission/settings listener, Models invalidation listener, and session-control mux. These listeners look only for `emit` frames. `waterfall` and `cancel` frames are ignored, and there is no `$events/result` use anywhere in `rust/apps/dsh-gpui/src`. Although a Rust gateway client-events implementation exists in `rust/crates/api/gateway`, it is not integrated by the GPUI app. Consequently scoped Host waterfalls delivered to this owner client can remain unanswered until disconnect, and first-result/delegation semantics differ from the oracle.

**Exact candidate evidence.**

- General shell: `main.rs:3221-3315`, opens `$events` at `3255`, forwards only values whose type is `emit` at `3282-3296`.
- Permission/settings listener: `main.rs:3474-3540`, opens `$events` at `3477`, handles only `emit` at `3517-3540`; reconnect loop at `3563-3581`.
- Models listener: `models_host.rs:252-324`, opens `$events` at `271`, handles `ready`/`emit` only at `292-307`; reconnect loop at `326-345`.
- Session control mux: `remote.rs:1882-1885` opens `$events` plus `session/control`; `1938-1951` handles only `emit` frames.
- Negative grep evidence: no `$events/result` and no `waterfall` matches in `rust/apps/dsh-gpui/src` at the candidate.

**Oracle reference.** `packages/api/gateway/src/client/remote-events.ts:147-167` parses cancel/emit/waterfall frames and starts answer tasks; `211-224` posts every result/delegation/rejection to `$events/result`. `packages/api/gateway/src/index.ts:474-484` accepts those results only from live owner peers and active streams.

**Reproduction.**

1. Start the native shell so its owner event streams connect.
2. Trigger a scoped forwarded waterfall event visible to owner clients.
3. Observe the waterfall frame arriving on GPUI-owned streams with no corresponding `$events/result` RPC.
4. The Host waterfall remains pending for this client generation instead of receiving result/next/rejected as the oracle requires.

### STS-005 — terminal close still races in-flight creation (high, residual)

**Defect.** `refresh()`/`create()` run under `operation_lock`, but `close()` does not acquire that lock or otherwise await in-flight creation before sending Host close. It detaches and immediately calls `remote.close`. On a slow Host, close can arrive before create commits and be reported missing; creation can then complete afterward as an orphaned live terminal removed from the client inventory.

**Exact candidate evidence.**

- `u004c/model.rs:189-264` `refresh()` takes `operation_lock` and awaits create inside that operation.
- `u004c/model.rs:693-721` `close()` takes only `close_lock`, patches Closing, detaches, and immediately calls `remote.close`; it never joins `operation_lock`/creation.
- `u004c/model.rs:267-300` create can still be awaiting the Host when close starts.

**Oracle reference.** `packages/api/terminal-controller/src/client/model.ts:308-320`, especially `313-315`: `await this.creation` before remote close because even a refused/lost creation response may leave an allocation to close.

**Reproduction.**

1. Start terminal creation against a slow Host/shell.
2. Close the tab before the create RPC settles.
3. Native close is concurrent with create rather than ordered after it. Depending on Host ordering, close is a no-op and create later commits an orphaned process.

### STS-006 — terminal dispose still is not quiescent (high, residual)

**Defect.** `dispose()` aborts lifetime and detaches but does not await the connector task, consume loop, detached stream cleanup, or input pump. `detach()` aborts the connector `JoinHandle` and attachment cancellation token without tracking/joining cleanup. Callers can observe late frames/input completion after unload, contrary to the oracle guarantee.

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

**Oracle reference.** `packages/api/terminal-controller/src/terminal.ts:111-120` always executes the finally cleanup: remove follower, close it, clear controller, call `broadcastState()`, then join input cleanup.

**Reproduction.**

1. Attach two clients so the newer attachment owns input.
2. Drop the controlling `TerminalAttachment` without awaiting `detach()`.
3. Controller is cleared internally but no state frame tells other clients; they keep stale writability/controller state.

## Exact command classes used

```sh
cat /Users/devin/dsh-fleet44-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet44-runtime/dsh /Users/devin/dsh-fleet44-runtime/dsh-gpui
stat -f '%N mtime=%Sm size=%z' -t '%Y-%m-%dT%H:%M:%SZ' /Users/devin/dsh-fleet44-runtime/dsh /Users/devin/dsh-fleet44-runtime/dsh-gpui
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse --verify 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1^{commit}
git -C /Users/devin/repos/deepseek-harness-gpui show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path> | nl -ba | sed -n <ranges>
git -C /Users/devin/repos/deepseek-harness-gpui grep -n '<pattern>' 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 -- <paths>
git -C /Users/devin/repos/deepseek-harness-gpui diff --unified=3 b94d86436aaa20a324f00ddacd43788c1bc2ffb0 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1 -- <paths>
nl -ba /Users/devin/repos/deepseek-harness/<oracle-path> | sed -n <ranges>
mkdir /tmp/dsh44-runtime-lock   # attempts only; never acquired, never removed/stolen
```

No product source was edited; no commit/push/PR; no cargo build/test/dependency install/worktree; no files outside this artifact directory were created or deleted. Temporary shell output overflow files are tool-system artifacts, not product/runtime state.
