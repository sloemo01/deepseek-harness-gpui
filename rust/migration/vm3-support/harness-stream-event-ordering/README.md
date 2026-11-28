# Harness stream/event ordering support lane

Standalone validation harness for assistant streaming, cancellation, ordering,
retry, reconnect, and event-sequence parity. This directory is deliberately
outside every implementation `target_scope`; it contains no production modules
and mutates neither checkout.

## Contents

- `stream_event_checker.py` — dependency-free Python checker for normalized
  JSON traces. It validates live assistant-frame topology, dense revisions and
  chunk indexes, commit-before-end ordering, exact compact-stream equality,
  cancellation lifecycle ordering, retry isolation, follow-stream reconnect
  baselines, dense post-reconnect assistant revisions, and durable sequence
  contiguity.
- `source_parity_probe.py` — read-only static tripwire comparing high-risk
  TypeScript oracle seams with the native Rust checkout. It does not compile or
  mutate either tree.
- `source-parity-report.json` — report generated on this VM at the inspection
  snapshot. Its nonzero probe outcome is intentional because gaps were found.
- `oracle-invariants.json` — machine-readable invariant catalog with exact
  oracle/Rust source citations and a column describing current checker coverage.
- `scenarios/*.json` — positive and negative executable oracle corpus. Negative
  files encode the expected violation in `expect.errors`.

## Quick start

```sh
python3 stream_event_checker.py --self-test
python3 stream_event_checker.py --json path/to/trace.json
python3 source_parity_probe.py \
  --ts-root /Users/devin/repos/deepseek-harness \
  --rust-root /Users/devin/repos/deepseek-harness-gpui
```

`--self-test` exits zero when positive scenarios validate and negative scenarios
fail with their expected diagnostics. A trace without an `expect` object exits
nonzero on any validation error. Use `--json` for machine-readable reports.

## Normalized trace format

The input schema is `dsh-stream-event-trace/v1`:

```json
{
  "schema": "dsh-stream-event-trace/v1",
  "name": "example",
  "options": {
    "initialRevision": 1,
    "requireCompleteAttempts": true,
    "requireDenseSessionSeq": false,
    "requireLifecycleClosure": false,
    "requireAssistantBaseline": true
  },
  "timeline": [
    {"kind": "assistant-frame", "frame": {"type": "start", "attemptId": "s:1", "revision": 1, "turn": 1, "step": 1}},
    {"kind": "durable-event", "event": {"type": "assistant/attempt", "seq": 0, "data": {"turn": 1, "step": 1, "stream": []}}},
    {"kind": "assistant-frame", "frame": {"type": "end", "attemptId": "s:1", "revision": 2, "index": 0, "outcome": {"kind": "committed", "eventType": "assistant/attempt", "seq": 0}}}
  ]
}
```

Timeline kinds:

- `assistant-frame`: process-local frame in the TypeScript internal shape
  (`start`/`chunk`/`end`; no `startedAfterSeq` on start). Capture one attached
  Agent lifecycle per trace unless `options.allowLifecycleRestart` is true.
- `durable-event`: committed Session event in wire/JSON shape. For committed
  live settlements, the event must appear before the matching end frame.
- `follow-open`: one physical follow-generation opening with `cursor` and,
  when assistant streaming is requested, `assistantStream` baseline.
- `follow-assistant-frame`: browser wire assistant frame. `start` includes
  `startedAfterSeq`; the first revision after an opening must be
  `baseline.revision + 1`.
- `follow-durable-event`: one physical follow durable event. The checker applies
  the Host listener rule that the first uncovered seq is `cursor + 1` and every
  later event is contiguous.

The compact stream expander is intentionally strict like the TypeScript oracle:
exact record keys, safe IEEE integer timestamps/indexes/deltas, non-empty runs,
non-empty tool ids/names, and exact expansion of packed delta boundaries.

## Verified oracle facts

These are source/test facts, not inference:

1. Internal frames are `start`, `chunk`, and `end`; revisions are monotone
   within one attached Agent lifecycle, chunk indexes are dense, and end index
   is the chunk count (`packages/core/agent/src/runtime-types.ts:154-188`,
   `packages/core/agent-loop/tests/loop.spec.ts:99-125`).
2. `AssistantStreamAttempt.settle()` synchronously appends the durable event
   before publishing the end frame; append failure publishes an abandoned end
   (`packages/core/agent-loop/src/assistant-stream.ts:74-109`). Rust currently
   preserves this ordering in
   `rust/crates/core/agent-loop/src/assistant_stream.rs:213-228`.
3. No durable `assistant/chunk` exists; the durable settlement embeds one exact
   compact stream (`packages/core/agent-loop/tests/loop.spec.ts:107-120`).
4. Retry settles the failed attempt as `assistant/attempt`, then starts a new
   dense attempt whose final message contains only its own stream
   (`packages/core/agent-loop/src/agent.ts:531-554`,
   `packages/core/agent-loop/tests/loop.spec.ts:189-213`,
   `packages/core/agent-loop/tests/cancel.spec.ts:748-781`).
5. Cancellation finalizes only safe visible text/reasoning prefixes as
   interrupted `assistant/message`; tool calls are dropped whole, and settlement
   precedes `step/end` and `turn/end`
   (`packages/llm/llm/src/assembler.ts:162-176`,
   `packages/core/agent-loop/tests/cancel.spec.ts:606-640, 699-722`).
6. Follow opening includes an assistant-stream baseline when opted in; later
   assistant revisions must be dense after that baseline
   (`packages/api/session-controller/src/types.ts:492-562`,
   `packages/api/session-controller/src/client/transport.ts:212-250`).
7. Durable follow events resume exactly at `cursor + 1`; a skipped durable seq
   is a protocol error (`packages/api/session-controller/src/history/listener.ts:64-78,100-125`).
8. The logical journal rejects reconnect openings behind the last applied entry
   and repairs forward gaps before publishing replacement state
   (`packages/api/gateway/src/client/journal-stream.ts:269-343,346-403`).

## Current parity findings in the inspected Rust checkout

### Verified source-level gaps

1. **Assistant revision gaps are classified differently.** TypeScript throws
   `RemoteStreamCarrierError` for `session assistant stream skipped revision`
   (`packages/api/session-controller/src/client/transport.ts:241-249`), and the
   Gateway retries only `gateway/carrier-lost`
   (`packages/api/gateway/src/client/stream-client.ts:16-45`). Rust emits
   `RemoteError::internal` for the same text in
   `rust/crates/api/session-controller/src/units/u002/transport.rs:277-284`.
   Rust's supervisor defines retryable carrier loss as exactly
   `gateway/carrier-lost` in
   `rust/crates/api/gateway/src/units/u001/remote_stream.rs:20-31`. Therefore a
   skipped assistant revision is not just differently labelled: it is terminal
   rather than reconnectable under the current Rust classification.
2. **The oracle retry seam is absent at this snapshot.** TypeScript has an
   `agent/request-error` recovery waterfall in
   `packages/core/agent-loop/src/agent.ts:538-553`, and `llm-retry` writes
   durable `llm/retry` before waiting plus `llm/retry-started` before retrying
   (`packages/llm/llm-retry/src/index.ts:147-189`). The Rust retry unit is still
   an explicit placeholder (`rust/crates/llm/llm-retry/src/units/u089a/mod.rs:1-3`),
   and no `request-error`/`request_error` recovery hook occurs in
   `rust/crates/core/agent-loop/src/driver.rs`; its model-failure path settles
   and returns error at lines 274-312.
3. **Rust low-level chat retry is not event-parity equivalent.** It retries only
   while `published` is false (`rust/crates/llm/llm/src/chat_completions.rs:172-215`,
   especially line 201) and emits no `llm/retry`/`llm/retry-started` durable
   events. This is a verified structural difference. Whether it is an intentional
   temporary layering choice is inference, not established fact.

### Static mismatch needing owner review

The TypeScript compact-stream durable-boundary validator enforces exact keys
and IEEE safe integers (`packages/llm/llm/src/assistant-stream.ts` `validateRecord`,
especially exact-key validation and `safeTime`/`safeIndex`). The Rust expander in
`rust/crates/api/session-controller/src/units/u002/assistant_stream.rs:261-389`
uses `as_i64()` and does not visibly enforce exact record keys or the 2^53-1
safe-integer bound. This is a source-level mismatch in validation strictness;
this lane did not execute a runtime differential because compilation was prohibited.

## Coverage boundaries and inference

Verified by local execution here:

- `python3 -m py_compile stream_event_checker.py source_parity_probe.py`
- `python3 stream_event_checker.py --self-test` — all nine scenarios pass,
  including five expected-violation scenarios.
- `python3 source_parity_probe.py --output source-parity-report.json` — generated
  the report and exited 1 because the current Rust snapshot has the gaps above.

Not done, deliberately:

- No Rust/TypeScript compilation, broad build, git mutation, production edit, or
  ownership-file edit.
- No claim that the static probe proves absence elsewhere in the workspace. Its
  report explicitly scopes absence to inspected files.
- The checker does not yet simulate the complete Web `ClientAssistantStream`
  publication fold (pending settlement release, rebaseline decisions, transient
  retirement at `step/end`). That oracle rule is catalogued in
  `oracle-invariants.json` as `client-settlement-fold`; implementing a fold
  harness is the highest-value follow-up.

## Suggested integration use

Emit the normalized timeline from either runtime with seq-preserving interleaving
of `assistant-frame` and `durable-event` items. For reconnect tests, restart the
physical follow capture at each `follow-open` and keep the logical client window
in the test harness. Then compare reports, not raw timing: frame order, compact
stream content, settlement sequence, retry event order, and cursor/revision
continuity are the parity surface.
