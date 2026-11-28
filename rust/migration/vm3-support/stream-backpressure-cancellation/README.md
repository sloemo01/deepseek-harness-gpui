# Stream backpressure/cancellation validation lane

Lane: `stream-backpressure-cancellation`  
Output owner: `rust/migration/vm3-support/stream-backpressure-cancellation/`  
Snapshot inspected: 2026-11-28 local checkouts

This lane is validation/support only. It does not edit implementation `src/units`, crate manifests, migration ownership files, TypeScript sources, or git state. The material here is a test design, machine-readable scenario/risk catalog, fixtures, and source-only validation tooling.

## Bottom line

1. The highest-value native behavioral tests are **SV-BP-003** and **CL-CX-001**. Source inspection shows two potential P0 parity defects:
   - Rust server stream pumps wait for each `Outbox::send` acknowledgement before reaching the cancellation-aware backlog wait. The TypeScript oracle explicitly does **not** wait for a stream's own previous write except through connection-wide backpressure. See inference risk `R-BP-001`.
   - Rust client cancellation is checked when `LogicalRemoteStream::poll_next` is entered, but a pending downlink wait appears to listen only to the inbox `Notify`. The TypeScript oracle fails/wakes the inbox immediately from an abort listener. See inference risk `R-CX-001`.
2. These are **inferences from source, not yet behavioral verdicts**. They need controlled writer/socket tests; do not patch implementation from this lane.
3. Queue bounds are mixed by design: server uplink and server connection backlog have byte bounds, while client downlink inboxes and pre-open client uplink queues are unbounded in both the TypeScript oracle and Rust. Validation must measure memory high-water and release behavior rather than inventing a hard cap.
4. `terminal-controller` runtime migration units are still placeholders, so TerminalFollower validation is blocked until the owning implementation lane lands behavior.
5. Core Rust gateway stream modules currently have little or no direct behavioral test coverage in the inspected files. The TypeScript oracle has extensive behavior tests that can be ported as validation scenarios.

## Verified source facts

### Gateway server mux

- `rust/crates/api/gateway/src/units/u001/stream_server.rs:96-103` documents a connection-wide ordered outbox with byte accounting; `:131-168` serializes frames, increments queued bytes, and waits for per-frame acknowledgement; `:171-178` waits while queued bytes exceed the configured limit unless cancellation occurs; `:180-190` decrements bytes and notifies waiters.
- `stream_server.rs:575-590` reads downlink source items and sends them through that outbox. The cancellation check is after the `Outbox::send(...).await`.
- `stream_server.rs:391-404` handles client `cancel` by cancelling the logical token and failing the uplink inbox.
- `stream_server.rs:425-457` socket cleanup cancels active streams, fails inboxes, aborts/awaits stream tasks, and gives an already queued close frame a bounded 1000 ms writer flush before aborting the writer.
- TypeScript oracle `packages/api/gateway/src/stream-server.ts:165-168` says frames enter one connection-wide queue in production order and a stream does **not** wait for its own previous frame; `:293-301` only awaits written completion at terminal/non-cancelled boundaries; `:297-300` cancellation escapes backlog waiting; `:343-351` backlog waiting also escapes on socket close or abort.
- Oracle tests at `packages/api/gateway/tests/stream-server.host.spec.ts:412-537` cover production order, connection-wide pause/resume, and cancellation while another stream keeps backlog over its bound.

### Server uplink byte bounds

- Rust `rust/crates/api/gateway/src/units/u001/uplink.rs:83-127` accounts complete encoded frame bytes, accepts until `state.bytes + frame_bytes > max_bytes`, and uses `gateway/protocol` for item-after-end or `gateway/uplink-overflow` for overflow while clearing queued data.
- Rust `uplink.rs:195-243` drains queued items before end and selects cancellation while waiting.
- Rust `stream_server.rs:545-553` computes uplink frame overhead from the serialized item envelope.
- TypeScript oracle `packages/api/gateway/src/stream-server.ts:410-414` states the same bounded single-consumer contract; tests at `stream-server.host.spec.ts:649-738` cover pre-open buffering, item-after-end, overflow, and dropped later items.

### Gateway client mux, cancellation, and reconnect

- Rust `rust/crates/api/gateway/src/units/u001/client_stream.rs:458-480` owner-requested reconnect closes the current socket with code 4000 and fails current logical streams; `:483-520` close/dispose fails streams, closes with 1000/`disposed`, aborts connecting work, and awaits recorded connection tasks.
- Rust `client_stream.rs:688-752` waiting for a physical socket selects cancellation and removes the waiter.
- Rust `client_stream.rs:774-781` terminal downlink frames cancel the uplink pump immediately; `:936-981` pumps uplink items and closes the queue when done.
- Rust `client_stream.rs:1051-1061` checks caller cancellation when `poll_next` is entered; `:1152-1166` pending reads wait on the inbox notification future.
- TypeScript oracle `packages/api/gateway/src/client/stream-client.ts:152-153` registers an abort listener that fails the inbox; `:175-184` sends `cancel` for nonterminal opened streams and joins the uplink pump; `:187-243` interrupt/release semantics for uplink pumps; `:354-369` malformed/binary frames invalidate the physical carrier.
- Oracle tests at `packages/api/gateway/tests/gateway.client.spec.ts:2400-2876` cover cancellation, uplink termination, disposal, and stray-frame behavior; `:3046-3225` covers reconnect lifecycle, close idempotence, replacement sockets, and shared in-flight connection use.

### Reconnecting logical streams and journals

- Rust `rust/crates/api/gateway/src/units/u001/remote_stream.rs:272-385` supervises generations and retryable carrier failures; `:387-409` implements the retry rule: connected first loss retries immediately, later consecutive loss is terminal, disconnected waits for a connected generation.
- Rust `remote_stream.rs:51-70` acceptance is revision-checked and inert for superseded generations.
- Rust `rust/crates/api/gateway/src/units/u001/client_journal.rs:268-279` dispose cancels the lifetime and awaits the consumer; `:336-364` rejects resumed cursors behind the applied window; `:384-458` deduplicates complete overlap, rejects partial overlap, repairs gaps through pages, and only then publishes.
- Oracle journal tests at `packages/api/gateway/tests/journal-stream.client.spec.ts:440-544` cover replacement-generation repair and live-gap repair; `:851-927` covers disposal suppression.

### Subprocess output and process shutdown

- Rust `rust/crates/subprocess/subprocess/src/execution.rs:73-107` implements bounded output tails with loss reporting by byte offset.
- Rust `rust/crates/subprocess/subprocess-local/src/local.rs:14-16` uses 8192-byte pipe chunks and broadcast capacity 32; `:149-172` chooses the first stop reason and kills the Unix process group; `:244-289` drains stdout/stderr while applying drain grace.
- Existing Unix tests at `subprocess-local/src/local.rs:327-386` cover dual-pipe output/tails, cancellation of a running process group, and pre-expired deadline behavior.
- Rust `rust/crates/host/src/shutdown.rs:5-6` uses a 5 s process shutdown grace; `:37-61` selects disposal completion, timeout, or repeated interruption and returns `Complete`/`Force`.
- TypeScript oracle `apps/cli/src/process-shutdown.ts:1-69` uses 5000 ms grace, coalesces disposal, force-exists on failure/timeout/repeated interrupt, and force-exists even after successful signal-initiated disposal.

### Terminal follower

- TypeScript `packages/api/terminal-controller/src/stream.ts:5-34` defines a follower byte queue where slow followers fail explicitly; `:46-87` finishes by draining queued frames, closes/discards on detach, wakes waiting readers, and throws follower failure after drain/close semantics.
- Oracle tests `packages/api/terminal-controller/tests/stream.spec.ts:10-97` cover exact byte boundary, accumulated overflow, detach, pre-aborted reads, wake-on-output/finish/cancel, consumer early return, and late input failure.
- Rust `rust/crates/api/terminal-controller/src/units/u004b/mod.rs:1-4` and `u004c/mod.rs:1-4` are placeholders. `u004a/mod.rs:1-9` says that unit is only TypeScript bundle metadata. Runtime validation is therefore blocked, not failing.

## Priority test order

Run these first when an owner can add native tests or instrumentation:

| Order | Scenario | Why first |
|---:|---|---|
| 1 | `SV-BP-003` | Can confirm or clear suspected P0 `R-BP-001`: cancellation pinned behind a blocked write. |
| 2 | `CL-CX-001` | Can confirm or clear suspected P0 `R-CX-001`: caller cancellation not waking a pending read. |
| 3 | `SV-QB-001` | Exact byte-boundary correctness is cheap and protocol-visible. |
| 4 | `SV-BP-001` / `SV-BP-002` | Establishes production order and the intended connection-wide backpressure baseline. |
| 5 | `MEM-QB-001` | Quantifies unbounded client-inbox memory behavior under a slow consumer. |
| 6 | `CL-RC-001` / `CL-RC-002` | Reconnect correctness and offline cancellation are central remote-stream behavior. |
| 7 | `JR-RC-001` / `JR-CX-001` | Cursor continuity is where reconnect bugs become durable-data corruption. |
| 8 | `SS-SD-001` / `APP-SD-001` | Shutdown must be bounded and must not strand tasks/processes. |
| 9 | `SP-CX-001` | Validates flood draining, offset resync, cancellation, and process-group cleanup. |
| 10 | `TM-QB-001` | P0 but blocked until terminal-controller runtime exists. |
| 11 | `AS-RC-001` | Large-assistant reconnect performance/memory port; needs native benchmark calibration. |

## Harness design

### 1. Static audit (usable now)

`scripts/audit_stream_statics.py` validates the lane JSON files, evidence paths, implementation hook presence, and risk probes. It performs no compilation and writes nothing.

```sh
python3 rust/migration/vm3-support/stream-backpressure-cancellation/scripts/audit_stream_statics.py --json
```

Current local result: exit 0; all hooks present; three risk probes marked `behavioral-confirmation-required` (`R-BP-001` probe, `R-CX-001` probe, terminal placeholder probe).

### 2. JSONL stream-trace validator

`scripts/stream_trace_validator.py` is transport-neutral. Test-only wrappers around the native mux/client should emit JSONL events:

- `open`, `produce`, `enqueue_write`, `write_complete`
- `cancel_requested`, `cancel_propagated`, `source_cleanup`, `terminal`
- `reconnect`, `shutdown_started`, `shutdown_complete`

The validator checks writer FIFO order, per-stream sequence monotonicity, terminal uniqueness/no post-terminal production, cancellation latency, shutdown latency, queue high-water, and stale generations.

Examples:

```sh
python3 rust/migration/vm3-support/stream-backpressure-cancellation/scripts/stream_trace_validator.py \
  rust/migration/vm3-support/stream-backpressure-cancellation/fixtures/trace-valid.jsonl

python3 rust/migration/vm3-support/stream-backpressure-cancellation/scripts/stream_trace_validator.py \
  rust/migration/vm3-support/stream-backpressure-cancellation/fixtures/trace-cancel-violation.jsonl --json
```

Observed fixture results: `trace-valid.jsonl` passes with 14 events; `trace-cancel-violation.jsonl` fails as expected with cancellation latency and unfinished-write violations.

### 3. Scripted behavioral fixtures

The `fixtures/*.script.json` files are deterministic test scripts, not production code:

- `server-backpressure-cancel.script.json`: controlled writer congestion plus cancellation escape.
- `server-backpressure-order.script.json`: cross-stream production order and pause/resume measurement.
- `client-cancel-pending-read.script.json`: cancellation with no server frame, avoiding accidental wakeups.
- `terminal-follower.script.json`: oracle-derived terminal follower cases for use after the owning implementation lands.

A native test owner should implement the actor hooks in its own test scope. The fixtures intentionally do not prescribe sleeps as synchronization; use explicit gates/probes and emit the trace events above.

## Queue-boundary rules to preserve

- Server uplink overflow is strict `>`: exact `max_bytes` is accepted; `max_bytes + 1` fails. Account complete encoded wire-frame bytes, not payload length.
- Connection backlog pause is strict `>`: exact `stream_outbox_bytes` does not pause; over-bound pauses all producers until queued bytes are `<=` the bound.
- TerminalFollower exact encoded frame size is accepted in the oracle; accumulated overflow fails the follower, not the terminal.
- Client downlink inboxes and client pre-open uplink queues have no oracle hard byte cap. Do not assert a hard cap unless product owners choose a native behavior change; measure and report high-water instead.
- Broadcast subprocess output has capacity 32. Lagging consumers are expected to resynchronize using byte offsets; validation must distinguish explicit lag/loss from silent corruption.

## Coverage gaps and non-goals

- No Rust compilation was run for this lane, per resource constraints.
- These artifacts do not implement production modules or edit owning implementation scopes.
- Static marker checks are not proof of behavior. They only validate that the expected seams exist and keep the risk probes visible.
- Compression is a documented native parity limit in `rust/crates/api/gateway/src/units/u001/README.md:41-44`; heartbeat/backpressure behavior under permessage-deflate still needs a capable carrier or an approved exclusion.
- The parallel legacy/facade stream code in `rust/crates/api/gateway/src/stream.rs` has tests, but the active `units/u001` mux/client/supervisor modules are the validation target for migration behavior.

## Artifact inventory

- `validation-matrix.json` — 21 prioritized scenarios with oracle/Rust evidence, procedure, invariants, and status.
- `risk-register.json` — 12 prioritized risks separating verified facts from inference.
- `fixtures/server-backpressure-cancel.script.json` — congestion/cancellation script.
- `fixtures/server-backpressure-order.script.json` — production-order/backpressure script.
- `fixtures/client-cancel-pending-read.script.json` — pending-read cancellation script.
- `fixtures/terminal-follower.script.json` — future terminal follower cases.
- `fixtures/trace-valid.jsonl` — passing trace-contract example.
- `fixtures/trace-cancel-violation.jsonl` — intentionally invalid negative-control trace.
- `scripts/audit_stream_statics.py` — source-only audit.
- `scripts/stream_trace_validator.py` — JSONL runtime-trace invariant validator.

## Validation performed for this support output

Commands run inside this lane only (plus read-only source inspection):

```sh
python3 -m py_compile scripts/stream_trace_validator.py scripts/audit_stream_statics.py
python3 -m json.tool validation-matrix.json >/dev/null
python3 -m json.tool risk-register.json >/dev/null
python3 scripts/stream_trace_validator.py fixtures/trace-valid.jsonl
python3 scripts/stream_trace_validator.py fixtures/trace-cancel-violation.jsonl --json
python3 scripts/audit_stream_statics.py --json
```

Results: Python syntax valid; both JSON files valid; positive trace passes; negative trace fails with expected violations; static audit exits 0 with behavioral-confirmation probes reported.
