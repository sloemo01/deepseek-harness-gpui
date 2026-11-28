# Harness model error/retry matrix

Lane: `model-error-retry-matrix`  
Output scope: `rust/migration/vm3-support/model-error-retry-matrix/` only  
Oracle checkout: `/Users/devin/repos/deepseek-harness`  
Target checkout (read-only): `/Users/devin/repos/deepseek-harness-gpui`

This directory is validation analysis, not implementation. It does not edit any Rust production unit, manifest, lockfile, original TypeScript, test, or ownership file.

## Files

- `model-error-retry-matrix.json` — primary machine-readable parity matrix (21 rows).
- `model-error-retry-matrix.csv` — compact row index for review spreadsheets.
- `validation-fixtures.json` — 26 reusable oracle fixtures and expected outcomes.
- `validate_matrix.py` — self-contained structural validator for those artifacts.
- `validation-report.txt` — output produced by the validator in this workspace.

Run the validator from any directory:

```sh
python3 validate_matrix.py
```

It validates schema shape, duplicate ids, fixture references, citation path existence, line-range syntax, and CSV/JSON consistency. It does not compile Rust or execute behavior.

## Scope and disjointness

The ownership report says all 472 implementation scopes are already owned and directs extra agents to disjoint validation/tooling work (`/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/ownership/dsh-ownership-report.md:4-5`). This lane therefore stays outside implementation `target_scope` directories. It is narrower than the existing broad stream/cancellation and persistence lanes: it covers model-request failure taxonomy, retry eligibility/scheduling/backoff, provider classification, partial-model-output isolation, fallback absence, and retry-specific user-visible outcomes.

Relevant migration ownership is in `/Users/devin/repos/deepseek-harness-gpui/rust/migration/manifest.json`: `u029a` owns core `agent-loop` files; `u085a/u085b/u085c` own core `llm`; `u087a/u087b` own DeepSeek provider; `u089a` owns `llm-retry`; `u084a/u084b/u084c` own pi-ai. Those implementation units are not modified here.

## Oracle architecture: verified facts

### 1. Policy resolution and ownership

The TypeScript oracle resolves an omitted model retry policy to immutable normal defaults:

- `maxRetries`: 5 retries after the first request
- retryable built-in codes: `EMPTY_RESPONSE`, `RATE_LIMIT`, `SERVER`, `TIMEOUT`, `TRANSPORT`
- `initialDelayMs`: 500
- `maxDelayMs`: 10000
- `jitterRatio`: 0.1

Verified at `packages/llm/llm/src/retry-policy.ts:15-25` and asserted at `packages/llm/llm/tests/retry-policy.spec.ts:13-27`. `STREAM_CLOSED` is an offered retry choice but deliberately not in those defaults (`packages/llm/llm/src/error.ts:31-64`; `packages/llm/llm/tests/retry-policy.spec.ts:119-138`).

Validation is fail-loud. Normal mode rejects negative/fractional retry counts, empty/duplicate/unknown retryable codes, nonpositive or over-timer-limit delays, `initialDelayMs > maxDelayMs`, out-of-range jitter, bad mode, and unknown keys. Always mode carries only mode plus backoff; layered normal-only fields are tolerated but ignored after the mode switch. Verified at `packages/llm/llm/src/retry-policy.ts:82-109,121-147,168-200` and `packages/llm/llm/tests/retry-policy.spec.ts:55-117`.

The retry executor itself is intentionally configless. A `retryPolicy` key under `dsh-llm-retry` is a load error directing the user to provider-owned policy configuration; unknown executor keys also fail. Verified at `packages/llm/llm-retry/src/index.ts:25-38` and `packages/llm/llm-retry/tests/retry.spec.ts:1058-1074`. Provider registration carries immutable policy, and `prepareCall` captures the policy with the exact adapter registration (`packages/llm/llm/src/index.ts:150-156,971-998`).

### 2. Failure normalization and recovery decision point

Adapter selection/dispatch/iteration failures at the final adapter boundary become one terminal `finish` stream chunk. The chunk is `aborted` if the caller signal is already aborted or failure code is `ABORTED`; otherwise it is `error`. Middleware and downstream consumer failures remain thrown plugin/consumer errors rather than recovery decisions. Verified at `packages/llm/llm/src/index.ts:1045-1077,1169-1177` and `packages/llm/llm/src/adapter-failure.ts:17-29,63-109`.

In the agent loop, `finish.kind` `error` or `aborted` first durably settles `assistant/attempt`; then the loop dispatches the `agent/request-error` waterfall with turn, step, provider, failure, prepared retry policy, and cancellation signal. Only `{ kind: 'retry' }` repeats the same step. Otherwise the failure becomes the terminal turn error. Verified at `packages/core/agent-loop/src/agent.ts:531-554`. The action type is exactly `{ kind: 'retry' } | undefined` at `packages/core/agent/src/runtime-types.ts:148-149`.

### 3. Retry budget, composition, and durable ordering

Normal mode retries only configured codes. Retry count is projected per provider plus canonical policy key. `maxRetries` counts retries after the first request; when `previousRetry >= maxRetries`, recovery delegates and the turn terminates. Projection state resets at `step/start` and `turn/end`, so a later step or different provider+policy key starts a fresh budget. Verified at `packages/llm/llm-retry/src/index.ts:123-135,213-223` and `packages/llm/llm-retry/tests/retry.spec.ts:341-374,557-607`.

Always mode retries every model-request failure until success, caller cancellation, or disposal. It first settles downstream recovery listeners: a downstream retry decision wins; downstream thrown failure is logged and always retry acts as fallback. Verified at `packages/llm/llm-retry/src/index.ts:198-212` and tests `packages/llm/llm-retry/tests/retry.spec.ts:687-725,760-807`.

Before waiting, recovery appends durable non-surface `llm/retry` containing retry id, turn, step, provider, mode, policy key, retry count, normal-mode max retry budget, exact delay, and full failure. Only after the cancellable wait completes does it append `llm/retry-started`; then the model request repeats in the same step with no additional `step/start`. Verified payload types at `packages/llm/llm-retry/src/types.ts:15-48`, scheduling at `packages/llm/llm-retry/src/index.ts:159-188`, and event assertions at `packages/llm/llm-retry/tests/retry.spec.ts:207-255`. JSONL round-trip behavior is verified at `packages/llm/llm-retry/tests/persistence.spec.ts:27-69`.

### 4. Backoff and provider-requested delay

For retry `n`, local delay is:

1. exponent `min(n - 1, 1024)`;
2. base `min(initialDelayMs * 2**exponent, maxDelayMs)`;
3. jitter multiplier `1 - jitterRatio + 2 * jitterRatio * random()`;
4. final `min(base * multiplier, maxDelayMs)`.

Verified at `packages/llm/llm-retry/src/index.ts:60-65`. With the default 500/10000/0.1 policy and random sequence `[0, 1]`, retry 1 waits 450ms and retry 2 waits 1100ms (`packages/llm/llm-retry/tests/retry.spec.ts:341-374`). Jitter ratio 1 with random 0 can produce a zero wait (`retry.spec.ts:376-395`).

A positive finite `providerRetryAfterMs` at or below `maxDelayMs` is used verbatim with no jitter. In normal mode, an over-cap provider delay is not retried. In always mode, over-cap provider delay falls back to local jittered backoff. Verified at `packages/llm/llm-retry/src/index.ts:224-236` and `packages/llm/llm-retry/tests/retry.spec.ts:397-452`.

### 5. Provider classification and timeout classes

DeepSeek Messages classification is explicit and stable:

- 401/403 or authentication/permission type => `AUTH`
- quota wording or 402 => `QUOTA`
- 429 or `rate_limit_error` => `RATE_LIMIT`
- context-window wording => `CONTEXT_WINDOW_EXCEEDED`
- 400/413 or invalid-request type => `INVALID_REQUEST`
- 5xx/api/overloaded type => `SERVER`
- otherwise `HTTP_<status>` when a status exists, or `SERVER` for in-band errors without status

Verified at `packages/llm/llm-deepseek/src/transport.ts:34-54`; matrices are asserted at `packages/llm/llm-deepseek/tests/stream.spec.ts:132-146` and `packages/llm/llm-deepseek/tests/runtime.spec.ts:1400-1570`.

DeepSeek parses numeric or HTTP-date `retry-after` only when positive and finite, and preserves request identity from `request-id`, `x-request-id`, or `x-deepseek-request-id` (`transport.ts:18-26,48-54`). Invalid/zero/past retry values are omitted (`runtime.spec.ts:1456-1528`).

DeepSeek uses rearmable `idleWatchdog` code `MESSAGES_IDLE` around every outstanding iterator demand. Default stream idle timeout is 300000ms. Deadline => `TIMEOUT`; caller cancellation => `ABORTED`; other transport failures => `TRANSPORT`. Verified at `packages/llm/llm-deepseek/src/adapter.ts:70-85`, `packages/llm/llm-deepseek/src/defaults.ts:5-6`, and watchdog contract `packages/util/timeout/src/index.ts:65-87,135-212`.

pi-ai uses code `LLM_STREAM_IDLE_TIMEOUT`, also defaulting to 300000ms, passes SDK `timeoutMs`/`websocketConnectTimeoutMs` through, and explicitly disables SDK retries because agent recovery owns visible attempts (`packages/llm/llm-pi-ai/src/adapter.ts:149-166,438-511`; config `packages/llm/llm-pi-ai/src/config.ts:47,377-379`). pi-ai's terminal error mapping is necessarily text-pattern based because upstream flattens errors before they reach the adapter. It recognizes auth/quota/rate-limit/invalid/server/timeout/transport wording and otherwise uses `PI_AI_ERROR`; a terminal stop with no content blocks is `EMPTY_RESPONSE`; EOF before done/error throws `STREAM_CLOSED`. Verified at `packages/llm/llm-pi-ai/src/stream.ts:34-77,88-153,225-253`. No structured `providerRetryAfterMs` is available through this path, which is a verified consequence of the flattened upstream error (`stream.ts:41-48`).

### 6. Partial-stream recovery and stream closure

Failed partial output is durable but isolated:

- failure settles `assistant/attempt` before recovery;
- no failed non-cancelled attempt commits `assistant/message`;
- no tool call is logged or executed;
- repeated request messages/bytes equal the first request;
- partial chunks and diagnostic failure text do not enter the retried model context.

Verified at `packages/core/agent-loop/src/agent.ts:489-553`; unit assertions at `packages/llm/llm-retry/tests/retry.spec.ts:292-339,727-758`; real-wire assertions at `packages/llm/llm-retry/tests/transport-recovery.spec.ts:131-166`.

DeepSeek wire behavior distinguishes three outcomes:

- socket/transport truncation => `TRANSPORT`, default-retried;
- clean EOF before `message_stop` => `STREAM_CLOSED`, retryable only by explicit policy and therefore terminal under defaults;
- syntactically valid stop with zero content blocks => `EMPTY_RESPONSE`, default-retried.

Verified translation at `packages/llm/llm-deepseek/src/translate.ts:157-179`; default-code distinction at `packages/llm/llm/src/retry-policy.ts:19-25` and `packages/llm/llm/tests/retry-policy.spec.ts:119-138`; real-wire tests at `packages/llm/llm-retry/tests/transport-recovery.spec.ts:131-218`.

`max-tokens` is not an error and never enters request recovery. It commits the assistant message, ends the step/turn as max-tokens, and receives a distinct amber UI warning. Verified at `packages/core/agent-loop/src/agent.ts:556-577` and `packages/client/ui-chat/src/client/chat/MessageItem.tsx:149-161`.

### 7. Cancellation and disposal

User cancellation aborts active work. During streaming, visible safe partial content is committed as an interrupted assistant message; otherwise the partial stream is compacted to `assistant/attempt`. Tool calls are excluded from interrupted committed content. Verified at `packages/core/agent-loop/src/agent.ts:85-108,189-198,489-530` and stream accumulation behavior at `packages/core/agent-loop/src/assistant-stream.ts:18-141`.

During retry backoff, cancellation makes the cancellable wait return false. No `llm/retry-started` event and no repeated provider request are produced; the turn closes aborted and timers are cleared. Verified implementation at `packages/llm/llm-retry/src/index.ts:84-97,185-188` and tests `packages/llm/llm-retry/tests/retry.spec.ts:985-1056`.

Plugin disposal removes the listener, aborts the executor lifetime, suppresses stale captured recovery, and awaits active recovery operations. Disposal during backoff leaves one provider request and one step. Registration-race behavior is tested in `packages/llm/llm-retry/tests/initialization.spec.ts:22-83`; implementation is `packages/llm/llm-retry/src/index.ts:195-198,241-257`.

### 8. Provider fallback

**Verified fact:** `RequestErrorAction` is closed to retry-or-delegate (`packages/core/agent/src/runtime-types.ts:148-149`), and model/provider config cannot be changed after step preparation (`packages/core/agent-loop/src/agent.ts:620-646`). Retry repeats the same serving provider route/policy. Adapter replacement under the same provider can affect later attempts, while explicit `agent.model.select` affects later steps and creates a fresh provider+policy retry budget (`packages/llm/llm-retry/tests/retry.spec.ts:493-685`).

**Inference, explicitly marked:** these facts imply there is no automatic alternate-provider failover in the oracle. The word “fallback” in always-mode tests means fallback to the executor after downstream recovery listeners, not failover to another provider. No single source line says “no provider failover”; this conclusion is inferred from the closed action type plus route immutability, not guessed.

### 9. User-visible outcomes

`llm/retry` and `llm/retry-started` correlate by retry id into a process-group `model-retry` row. The row accumulates attempts and transitions scheduled -> started, or becomes cancelled when its turn/step boundary closes before the wait finishes. Verified at `packages/client/ui-chat/src/client/conversation-nodes/retry.ts:16-88`. Rendering shows retry count/maximum (`∞` in always mode), exact countdown/delay, and failure detail at `packages/client/ui-chat/src/client/chat/MessageItem.tsx:64-129`.

Terminal `turn/end` errors create a separate persistent red-dot `turn-error` row; retry history does not suppress it. Verified at `packages/client/ui-chat/src/client/conversation-nodes/turn-error.ts:32-111`. Copy is localized: auth, quota, account sign-in/sign-out, and interruption use special messages; other errors show provider message plus a code chip (`MessageItem.tsx:52-61,132-161`; English strings `packages/client/ui-chat/src/client/locale.ts:395-411`). Live quota failure also emits a frame-wide neutral notice only for live appended events in a retained conversation (`packages/client/ui-chat/src/client/apply.ts:105-131`).

## Rust target state: verified facts

The target migration units are placeholders:

- `rust/crates/llm/llm/src/units/u085a/mod.rs:1-3`
- `rust/crates/llm/llm/src/units/u085b/mod.rs:1-3`
- `rust/crates/llm/llm/src/units/u085c/mod.rs:1-3`
- `rust/crates/llm/llm-retry/src/units/u089a/mod.rs:1-3`
- `rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs:1-3`
- `rust/crates/llm/llm-deepseek/src/units/u087b/mod.rs:1-3`

Each says only “Migration unit … Replace this placeholder with the Rust implementation owned by this unit.” Therefore the migrated policy resolver, executor, DeepSeek adapter, pi-ai adapter, and provider classification are absent in their owned units.

The core event vocabulary already reserves `"llm/retry"` and `"llm/retry-started"` at `rust/crates/core/src/events.rs:42-43`, and failure data in `rust/crates/core/agent-loop/src/contracts.rs:10-29` includes optional provider retry-after and request id. `FinishReason` has `Aborted` and `Error` variants (`contracts.rs:216-224`). However `TurnEvent` in `contracts.rs:374-431` has no retry event variant, and `PreparedModel` (`contracts.rs:463-474`) carries no retry policy or recovery hook.

Most importantly, `rust/crates/core/agent-loop/src/driver.rs:274-319` directly converts stream/model failure into a work error. There is no `agent/request-error` waterfall, no `RequestErrorAction`, and no branch that repeats the same step after `llm/retry-started`. Thus even if event names are reserved, no durable retry behavior exists.

There is a standalone OpenAI-compatible `chat_completions` client at `rust/crates/llm/llm/src/chat_completions.rs`. It has a retry policy with the same numeric defaults (5, 500ms, 10s, 0.1) at lines 35-64 and retries transient errors only before the first published event at lines 201-215. Its cancellation tests cover open/body/backoff at `chat_completions/tests.rs:210-233`. It is exported through `rust/crates/llm/llm/src/lib.rs` but references outside its own module and tests were not found by targeted search. This is a verified static fact; whether it is transitional or intended permanent architecture is unknown and is not inferred here.

That standalone client is not oracle-equivalent:

- no durable `llm/retry`/`llm/retry-started` events;
- no agent-loop integration or same-step recovery;
- no post-publication partial-stream retry;
- no normal/always mode or configurable retryable code set;
- no downstream recovery composition;
- no provider-route policy-key budget;
- over-cap Retry-After has only normal-like no-retry behavior.

Its stream closure mapping also differs from DeepSeek Messages: EOF without finish becomes `Network`, while zero output at a stop finish becomes `EmptyResponse` (`rust/crates/llm/llm/src/chat_completions/stream.rs:187-189`). It does not implement the oracle's `STREAM_CLOSED` versus `TRANSPORT` distinction.

## Highest-priority validation gates for implementation lanes

The matrix rows marked `critical` are the minimum parity gates:

1. Policy schema/default/always-mode validation (`policy-defaults`, `policy-validation`, `executor-ownership`).
2. Adapter failure normalization plus request-error waterfall (`adapter-error-normalization`, `request-error-waterfall`).
3. Durable event ordering and persistence (`durable-schedule-order`).
4. Per-provider+policy retry budget and same-step repetition (`normal-eligibility-budget`).
5. Normal/always composition, cancellation, and disposal (`always-composition`, `cancellation-user`, `disposal-lifecycle`).
6. Partial-stream isolation on retry (`partial-stream-isolation`).
7. DeepSeek closure classes and retry eligibility distinction (`stream-closure-classes`).
8. Explicit non-feature guard: no automatic alternate-provider failover (`provider-fallback`).

`validation-fixtures.json` is intentionally implementation-neutral. Each fixture can be realized as a mock transport test, wire-level fake server test, or log-replay test once the owning implementation lanes expose suitable seams.

## Evidence discipline

- Statements in “Oracle architecture” and “Rust target state” are direct source/test reads and are marked verified.
- The only labeled inference is the absence of automatic alternate-provider failover; the underlying facts are directly verified.
- No compile, broad build, or behavioral test was run in this lane. Artifact structure was validated with the owned Python script only.
- UI target state is marked unknown rather than guessed because GPUI conversation ownership belongs to other lanes.
