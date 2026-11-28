# Memory/leak static risk scan

Lane: `memory-leak-static-risk-scan`  
Mode: read-only lexical scan. No production files, manifests, tests, or implementation directories were edited. No builds or Rust compilation were run.

## Inputs

- Rust migration checkout: `/Users/devin/repos/deepseek-harness-gpui`
- TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness`
- Rust scan scope: `rust/crates/**/*.rs`, excluding test directories
- TypeScript scan scope: `packages/**/src/**/*.ts`, excluding test directories

## Artifacts

- `scan_lifecycle_risks.py` — owned, syntax-checked scanner and static-risk validator.
- `pattern-inventory.csv` — aggregate lexical counts by tree/category.
- `scan-results.json` — inventory, first examples per category, and machine-readable validation evidence.
- `risks.json` — curated prioritized risks with verified facts separated from inference.

Validation performed here:

```text
python3 -m py_compile scan_lifecycle_risks.py
python3 scan_lifecycle_risks.py
```

The validator confirmed all five encoded static preconditions:

- `listener_buffer_drop_dispose_missing`: true
- `oracle_listener_has_finally_dispose`: true
- `projection_listener_arc_cycle_preconditions`: true
- `oracle_projection_pattern_is_same_but_js_gc`: true
- `prompt_receipts_strong_map_no_eviction`: true

These are source-pattern validations, not runtime proofs.

## Inventory snapshot

| tree | source files scanned | listeners | timers | tasks/processes | streams/queues | watchers | caches/collections | cleanup |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Rust | 1,667 | 81 matches / 35 files | 5 / 4 | 65 / 25 | 28 / 19 | 24 / 10 | 243 / 64 | 190 / 56 |
| TypeScript oracle | 2,870 | 1,404 / 525 | 162 / 113 | 191 / 90 | 746 / 203 | 67 / 37 | 4,999 / 1,012 | 1,932 / 653 |

Counts are lexical and are not comparable as defect rates: TypeScript and Rust use different idioms, the oracle is much larger, and one line can contain multiple matches.

## Prioritized risks

### P0 — R1: `ListenerBuffer` lacks a Rust drop/dispose bridge

Verified facts:

- `rust/crates/api/session-controller/src/units/u002/listeners.rs:77-85` stores queued inputs, transform ids, outputs, failures, and cleanup callbacks.
- `rust/crates/api/session-controller/src/units/u002/listeners.rs:280-303` implements explicit `dispose()` that closes the buffer, clears queues, wakes consumers, clears transforms, and runs cleanup.
- `rust/crates/api/session-controller/src/units/u002/listeners.rs:315-335` input handles share `Arc<BufferCore>` and can append/prepend while `closed` is false.
- `rust/crates/api/session-controller/src/units/u002/history_controller.rs:243-267` and `277-283` move the listener into `stream::unfold` values returned as `BoxStream`; that file contains no `.dispose()` call.
- No `Drop for ListenerBuffer` implementation appears in `listeners.rs` (validated negative textual condition).
- Oracle comparison: `packages/api/session-controller/src/history/listener.ts:254-275` wraps iteration in `try/finally` and finally invokes `this[Symbol.dispose]()`; `293-301` clears state and runs cleanup.

Inference: dropping the Rust stream before exhaustion can leave the buffer open because producer input handles keep `Arc<BufferCore>` alive. Producers can continue enqueueing unbounded data and registered cleanup may never execute. This was not runtime-tested.

### P0 — R2: control streams retain dead senders until unrelated broadcast/global close

Verified facts:

- `rust/crates/api/session-controller/src/units/u002/control.rs:29-33` stores `Vec<UnboundedSender<SessionControlFrame>>`.
- `rust/crates/api/session-controller/src/units/u002/control.rs:46-55` creates an unbounded channel, pushes `sender.clone()` into that vector, and returns only the receiver.
- `rust/crates/api/session-controller/src/units/u002/control.rs:106-109` prunes senders only during broadcast when `send` fails.
- `rust/crates/api/session-controller/src/units/u002/control.rs:74-80` has global `close_streams`, but no per-receiver drop guard is visible.
- Oracle comparison: `packages/api/session-controller/src/control.ts:42-52` deletes each queue in `finally`; `103-119` also removes the abort listener and ends the queue in `finally`.

Inference: repeated connect/disconnect cycles in quiet periods can accumulate dead senders because receiver drop cannot remove the vector entry. The next broadcast does prune, but no broadcast may occur.

### P0 — R3: projection listener creates an `Arc` reference cycle

Verified facts:

- `rust/crates/api/session-controller/src/units/u003/manager.rs:392-419` creates a `ProjectionValueStore`, clones it into `projections`, registers `store.subscribe_any`, and captures that clone in the listener closure.
- `rust/crates/api/session-controller/src/units/u003/projections.rs:34-44` stores listeners inside `ProjectionInner`, shared through `Arc<RwLock<ProjectionInner>>`.
- `rust/crates/api/session-controller/src/units/u003/projections.rs:115-128` pushes `listener.clone()` into `inner.any_listeners`; the returned closure must be invoked to remove it.
- `rust/crates/api/session-controller/src/units/u003/manager.rs:833-834` removes the store/subscription handle from maps without invoking the subscription closure.
- `rust/crates/api/session-controller/src/units/u003/manager.rs:361-384` manager disposal clears sessions/cancellation state but not `projection_stores` or `projection_subscriptions`.
- Oracle comparison: `packages/api/session-controller/src/client/sessions/manager.ts:318-330` has the same lexical closure shape, and `692-695` deletes the store without an unsubscribe call.

Inference: the Rust cycle is `ProjectionInner -> listener Arc -> closure -> ProjectionValueStore clone -> ProjectionInner`. Rust `Arc` does not collect cycles. The same object shape is collectable by JavaScript GC once externally unreachable, so this is a migration-specific ownership hazard even though the TypeScript text looks similar.

### P1 — R4: prompt receipt cache changed from `WeakMap` to strong unbounded `HashMap`

Verified facts:

- Oracle `packages/api/session-controller/src/commands.ts:87-94` uses `WeakMap<Session, { offset, messages, requests }>`.
- Rust `rust/crates/api/session-controller/src/units/u002/commands.rs:236` stores `prompt_receipts` as `Mutex<HashMap<String, (usize, HashSet<String>, HashSet<String>)>>`.
- Rust `commands.rs:275` initializes it in the controller constructor.
- Rust `commands.rs:870-885` inserts by agent id, scans events, mutates message/request `HashSet`s, and reads membership.
- No `prompt_receipts` removal/eviction line was found; this negative condition is encoded in the validation script.

Inference: entries and id sets can grow with session/agent count and prompt traffic for the controller lifetime. Oracle entries are collectible with their `Session` keys. Rust needs explicit lifecycle eviction because a direct `WeakMap` equivalent is not available for this keying design.

### P1 — R5: host child process lacks a visible drop safety net

Verified facts:

- `rust/crates/host/src/supervisor.rs:189-203` configures `kill_on_drop(true)` and spawns the child.
- `rust/crates/host/src/supervisor.rs:226-232` detaches a writer task without retaining its `JoinHandle`.
- `rust/crates/host/src/supervisor.rs:235-258` moves the `Child` into a detached monitor task that waits for exit.
- `rust/crates/host/src/supervisor.rs:397-422` implements explicit `stop()` with graceful shutdown, SIGTERM, and SIGKILL escalation.
- `rust/crates/host/src/supervisor.rs:894-899` stores the process in `OnceCell<HostProcess>`; `933-937` delegates backend stop to `process.stop(false)`.
- No `impl Drop for ProcessBackend` or `impl Drop for HostProcess` appears in this file.

Inference: if integration drops the backend without close/stop while the app continues, dropping the backend does not necessarily drop the task-owned `Child`; therefore `kill_on_drop` may not protect this path. Application-level shutdown may correctly close it, but this scan did not verify that integration owner.

### P2 — R6: unbounded logical stream queues remain memory-risk surfaces

Verified facts:

- `rust/crates/api/session-controller/src/units/u002/control.rs:46-60` explicitly documents unbounded slow-consumer behavior as oracle parity.
- Oracle `packages/api/session-controller/src/control.ts:82-115` uses an unbounded `Deque` for `ControlQueue`.
- Rust `rust/crates/api/gateway/src/units/u001/client_stream.rs:176-225` uses unbounded `VecDeque` uplink state; `312-337` uses unbounded inbox frames.
- Oracle `packages/api/gateway/src/client/stream-client.ts:422-447` and `452-505` similarly use `Deque` for inbox/uplink state.
- Rust server mitigation exists: `rust/crates/api/gateway/src/units/u001/stream_server.rs:96-103` documents connection-wide byte accounting and `171-178` pauses producers over the configured limit.

Inference: this is mostly inherited oracle risk rather than a migration regression. Slow consumers, hostile input, or oversized frames can still amplify memory. Server byte accounting mitigates one path but does not make the channel bounded.

### P2 — R7: detached fire-and-forget session tasks retain owner `Arc`s

Verified facts:

- `rust/crates/api/session-controller/src/units/u003/session.rs:1018-1028` spawns `session.resync()` without retaining a `JoinHandle`.
- `rust/crates/api/session-controller/src/units/u003/session.rs:968-992` shows `resync()` awaits stream disposal and `open()`.
- `rust/crates/api/session-controller/src/units/u003/session.rs:1612-1620` spawns deferred `finish_submission` without retaining a `JoinHandle`.
- `rust/crates/api/session-controller/src/units/u003/session.rs:1682-1684` spawns `stream.dispose()` without retaining a `JoinHandle`.
- Additional detached disconnect/refresh spawns are visible at `rust/crates/api/session-controller/src/units/u003/service.rs:515` and `manager.rs:902-905`.

Inference: these may be intentional short-lived operations. If a remote disposal/open/refresh blocks, the task retains large session/manager state beyond the initiating operation. No blocked operation was verified.

## Positive controls observed

These examples show lifecycle patterns already present and useful as templates:

- `rust/crates/api/gateway/src/units/u001/remote_stream.rs:224-250` — `dispose()` waits for the supervisor and `Drop` cancels generation/lifetime.
- `rust/crates/api/gateway/src/units/u001/host_events.rs:895-899` — client stream drop removes broker registration; `948-951` detaches source registration on drop.
- `rust/crates/subprocess/subprocess-local/src/local.rs:50-62` — bounded output tails and bounded broadcast channel; `117-121` kills the child in `Drop`.
- `rust/crates/ui-prelude/src/composer.rs:36` plus `273-276` — undo history is bounded by `HISTORY_LIMIT`.

## Coverage gaps and non-goals

- This was lexical, not a runtime heap/profile/census analysis.
- No compilation, tests, or broad workspace checks were run, per VM contention constraints.
- TypeScript oracle counts include mature code unrelated to the current Rust port; they establish lifecycle idioms and parity evidence, not a one-to-one implementation denominator.
- Watchers were scanned lexically. No `notify::`/filesystem watcher implementation hit appeared in the Rust scan output beyond `tokio::sync::watch` usage, so filesystem-watcher migration coverage may simply be absent/incomplete rather than leaky.
- The scanner cannot prove absence globally in the repository; negative claims in this report are limited to the named files and are machine-validated only there.
