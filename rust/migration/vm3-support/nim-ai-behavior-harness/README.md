# NVIDIA NIM AI behavior validation harness

Lane: `nim-ai-behavior-harness`. This directory is validation/support tooling only; it intentionally contains no Rust production implementation and no migration-unit edits.

## Fixed target

| Setting | Value |
| --- | --- |
| Base URL | `https://integrate.api.nvidia.com/v1` |
| Operation | `POST /chat/completions` (full URL: `https://integrate.api.nvidia.com/v1/chat/completions`) |
| Model | `mistralai/mistral-large-4-1t-a52b` |
| Credential source | environment variable `NVIDIA_NIM_API_KEY` |
| Wire shape | OpenAI-compatible Chat Completions over data-only SSE |

Never print, commit, paste or persist the API key. The validator reports status, structured error code/type, timings, counts and small non-secret output previews only; it does not copy raw provider error bodies or `Authorization` values into reports.

## Artifacts

- `nim-validation-plan.json` — authoritative machine-readable scenario, assertion, evidence and UI-checkpoint plan.
- `validate_nim_stream.py` — stdlib-only live validator emitting JSONL scenario results.
- `scenarios.csv` — review-friendly scenario matrix aligned row-for-row with the JSON plan.
- `check_harness_contract.py` — offline consistency, syntax and token-shaped-secret check; performs no network access.
- `live-validation-observations.json` — redacted machine-readable results and cross-scenario findings from the focused live runs already executed.

## Commands

```sh
cd /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/nim-ai-behavior-harness
python3 check_harness_contract.py
python3 validate_nim_stream.py --list

# Required non-probe scenarios. Set NVIDIA_NIM_API_KEY in the environment first;
# do not put the key in a file or command output.
python3 validate_nim_stream.py

# Include exploratory probes.
python3 validate_nim_stream.py --include-probes

# Focused examples.
python3 validate_nim_stream.py --scenario text-stream-basic
python3 validate_nim_stream.py --scenario auth-missing,auth-invalid
python3 validate_nim_stream.py --scenario stream-options-usage-probe

# JSONL artifact output; still redacted.
python3 validate_nim_stream.py --include-probes --output nim-report.jsonl
```

Required failures exit nonzero. Probe mismatches are reported but do not affect the process exit status because they measure uncertain provider compatibility rather than hard requirements.

## Verified facts

### Rewrite checkout facts

1. `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions.rs:1-7` explicitly documents the OpenAI-compatible client as a **configuration seam, not a verified NIM route** and names the NVIDIA base URL plus `NVIDIA_NIM_API_KEY` for later validation.
2. `ChatConfig` contains `base_url`, `model`, `api_key_env`, `retry` and `read_timeout` at `chat_completions.rs:25-33`.
3. The constructor validates the URL/config and appends `chat/completions` at `chat_completions.rs:75-113`; the existing NIM seam test verifies `https://integrate.api.nvidia.com/v1/` becomes `https://integrate.api.nvidia.com/v1/chat/completions` without resolving the key during construction at `chat_completions/tests.rs:251-265`.
4. `stream()` forcibly inserts `model`, `stream: true` and `n: 1` at `chat_completions.rs:115-127`; `open()` sends a sensitive bearer header and `Accept: text/event-stream` at `chat_completions.rs:137-158`.
5. `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/stream.rs:10-23` defines `ReasoningDelta`, `TextDelta`, `ToolCallDelta`, completed `ToolCall`, `Usage` and `Finish`; delta decoding accepts `reasoning_content`, `reasoning` and `reasoning_text` at `stream.rs:67-74` and emits events in SSE frame order at `stream.rs:100-151`.
6. The decoder terminates on `data: [DONE]`, rejects malformed JSON/in-band errors, concatenates tool argument fragments, validates complete tool arguments as a JSON object, emits usage before finish, and treats outputless stop as `EmptyResponse` at `stream.rs:115-212`.
7. `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/error.rs:6-32` defines the provider error taxonomy; retryability is limited to rate-limit/server/network/timeout/empty-response at `error.rs:51-60`; HTTP 401/403 map to `Auth`, 402 to `Quota`, 429 to `RateLimit`, 408 to `Timeout` and 5xx to `Server` at `error.rs:113-181`.
8. Existing unit tests cover retry only before first publication at `chat_completions/tests.rs:156-208` and cancellation during open, response body and backoff at `chat_completions/tests.rs:210-233`.
9. `/Users/devin/repos/deepseek-harness-gpui/rust/crates/core/agent-loop/src/contracts.rs:254-286` defines the agent-loop stream chunk enum, and `PreparedModel::stream` documents that dropping the stream releases pending provider work at `contracts.rs:463-473`.
10. `/Users/devin/repos/deepseek-harness-gpui/rust/crates/core/agent-loop/src/driver.rs:247-281` races model chunks against cancellation, drops the stream, and preserves content with `interrupted` when cancelled.
11. In the inspected checkout, `ChatCompletions` is exported from `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/lib.rs:7`, but repository grep found no production use of `ChatCompletions` outside `chat_completions.rs` and its tests. This is evidence of an integration gap in this checkout, not proof about other active worktree branches.

### NVIDIA API facts

Retrieved from `https://docs.api.nvidia.com/nim/reference/mistralai-mistral-large-4-1t-a52b-infer` on 2026-11-28:

1. The documented operation is `POST /v1/chat/completions` on server `https://integrate.api.nvidia.com` with bearer authentication.
2. The documented request model enum is exactly `mistralai/mistral-large-4-1t-a52b`.
3. The endpoint supports text, up to eight images, function tools and streaming. Streaming is documented as data-only SSE events until `data: [DONE]`; reasoning, content and tool calls arrive as deltas.
4. `reasoning_effort` is `none` or `high`. `high` reasons first and carries `reasoning_content` separately from final content; an omitted field is served as `none`.
5. `max_tokens` ranges from 1 through 262144 and includes reasoning plus final answer. The document says small budgets may end during reasoning with null content and `finish_reason=length`.
6. Documented error statuses include 400, 401, 402, 422 and 429.
7. The retrieved published request schema does **not** list `stream_options`. Therefore usage behavior in streaming mode is a probe, not assumed.

### Live observations already collected

1. `validate_nim_stream.py --scenario auth-missing,auth-invalid --timeout 15` passed on 2026-11-28: missing auth returned HTTP 401 in 53 ms and the deliberately invalid credential returned HTTP 401 in 42 ms. No key was printed.
2. Direct parameter isolation with the real key on 2026-11-28 found that omitting `reasoning_effort` returns HTTP 200, `reasoning_effort: "high"` returns HTTP 200 and streams `delta.reasoning_content`, but `reasoning_effort: "none"` returns HTTP 400 Invalid request. This conflicts with the retrieved schema's `none` enum, so required scenarios omit the field unless they explicitly use `high`.
3. The same isolation found `seed`, `temperature` and `top_p` accepted when `reasoning_effort` was omitted.
4. Focused live runs then passed `text-stream-basic`, `reasoning-stream-high`, `tool-call-stream`, `length-small-budget`, `cancellation-client-close`, `malformed-missing-messages`, `auth-missing` and `auth-invalid`. Probe runs found: invalid model HTTP 404; `reasoning_effort: "none"` HTTP 400; no usage by default; usage present with `stream_options.include_usage: true` (`prompt_tokens=25`, `completion_tokens=100`, `total_tokens=125` in the recorded run).
5. Two behavioral consequences matter for the rewrite: requests that omit `reasoning_effort` still emitted reasoning in the live service, and small token budgets can be consumed before visible content. Detailed redacted evidence is in `live-validation-observations.json`.

### TypeScript UI oracle facts

1. `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx:37-59` carries streaming/interrupted state and separates assistant blocks; `AssistantMarkdown.tsx:73-108` renders text separately from reasoning and gives running reasoning a distinct disclosure state.
2. `AssistantMarkdown.tsx:41-42` defines interrupted content as a frozen partial rendered with a stopped marker.
3. `/Users/devin/repos/deepseek-harness/packages/client/ui-conversation/src/client/stop-sequence.ts:1-12` and `stop-sequence.ts:33-52` require two independent Escape presses against the same live turn before cancellation runs.
4. `/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/contract/chat-nodes.ts:37-46` gives assistant rows `running`, `settled` or `interrupted` status; `chat-nodes.ts:76-103` defines exact turn token usage and route attribution shape.
5. The inspected GPUI `ui-chat` migration unit remains a placeholder at `/Users/devin/repos/deepseek-harness-gpui/rust/crates/client/ui-chat/src/units/u115a/mod.rs:1-3`; consequently the UI items below are observation checkpoints for the integrated product, not claims that this checkout already automates them.

## Inference and open questions

- `stream_options.include_usage` compatibility is unknown because the retrieved NVIDIA schema omits `stream_options`. `usage-default-probe` and `stream-options-usage-probe` measure this instead of guessing.
- `reasoning_effort: "none"` is documented but was rejected live during the 2026-11-28 probe. `reasoning-effort-none-probe` keeps this as a provider/schema conformance measurement rather than assuming either behavior is permanent.
- Exact natural-language output remains model behavior even with `temperature: 0` and `seed`. A sentinel mismatch should be triaged as model instruction-following versus transport corruption before changing transport code.
- This lane did not inspect or modify active implementation worktrees owned by other lanes. The integration-gap statement applies only to `/Users/devin/repos/deepseek-harness-gpui` as inspected.

## Scenario design

The full executable payloads and assertions are in `nim-validation-plan.json`; `scenarios.csv` is the compact matrix. Required scenarios:

1. `text-stream-basic` — exact `NIM_OK` sentinel, one-choice SSE, no error frames, finish `stop`, `[DONE]` termination.
2. `reasoning-stream-high` — reasoning deltas exist, visible content exists, all reasoning precedes first visible content, finish `stop`.
3. `tool-call-stream` — forced `get_current_weather` call, stable tool index/id/name, concatenated arguments parse as a JSON object with nonempty `location`, finish `tool_calls`.
4. `length-small-budget` — `max_tokens: 1` plus `reasoning_effort: high` terminates with finish `length`.
5. `cancellation-client-close` — a long stream is closed after the first reasoning or visible-content output delta; close must complete within two seconds and the harness must not wait for `[DONE]`.
6. `auth-missing` — missing credential is HTTP 401.
7. `auth-invalid` — deliberately invalid credential is HTTP 401 or 403.
8. `malformed-missing-messages` — schema rejection is HTTP 400 or 422.

Probe scenarios:

- `invalid-model-probe` records exact rejection for a model outside the documented enum; expected statuses are 400/404/422.
- `reasoning-effort-none-probe` records whether the documented `none` value is accepted; HTTP 200, 400 or 422 are all recorded probe outcomes because documentation and live behavior currently disagree.
- `usage-default-probe` records whether usage appears in SSE without extensions.
- `stream-options-usage-probe` records whether the OpenAI usage extension is accepted and whether usage appears.

## Implementation assertions to apply when the adapter exists

These are validation requirements for the eventual Rust integration, not implementation code added here:

1. Nonempty `delta.content` frames become `ChatEvent::TextDelta` in order; reasoning fields become `ChatEvent::ReasoningDelta`, never visible answer text.
2. Tool fragments become `ToolCallDelta`; exactly one completed `ToolCall` is emitted per stable tool index only after arguments form valid JSON object text.
3. `Usage` is optional but, when present, is emitted before `Finish` with `prompt_tokens`/`completion_tokens` mapped to input/output usage.
4. `stop`, `length`, `tool_calls` and `content_filter` map to their corresponding finish variants; unknown values remain `Other`.
5. Cancellation during open, body or backoff yields `ProviderErrorKind::Cancelled` exactly once and then termination, consistent with `chat_completions/tests.rs:210-233`.
6. Dropping the stream must release the HTTP request without a background task, matching `chat_completions.rs:115-119` and `contracts.rs:467-473`.
7. A cancelled visible prefix must reach the user as interrupted exactly once; late provider chunks must not append after cancellation, matching the driver behavior at `driver.rs:247-281`.
8. Provider error text must not leak raw secrets or large provider bodies into UI/logs; the existing oracle test intentionally keeps provider message text out of the error string at `chat_completions/tests.rs:118-145`.

## UI observation checkpoints

The machine-readable checkpoint text is in `nim-validation-plan.json`. Manual or future GPUI automation should observe:

- incremental visible text without duplication after finish;
- reasoning visually separate, running only during streaming and expandable after settlement;
- double-Escape cancellation semantics, frozen partial answer and no late tokens;
- safe localized auth/request errors without bearer tokens or raw provider bodies;
- one stable tool row/card for the forced weather call, with execution only after valid complete arguments;
- exact usage display when usage exists and no synthetic zero usage when absent;
- distinct settled versus length-terminated versus interrupted end states.

## Validation status in this workspace

This package was designed, offline-checked and exercised through focused live runs. `check_harness_contract.py` passed, `validate_nim_stream.py --list` passed, and every required scenario passed in a focused live run after the payload adjustments documented above. Probe results are recorded in `live-validation-observations.json`; they are empirical observations at the recorded time, not permanent provider guarantees. No production implementation files, manifests, ownership files, git refs or TypeScript oracle files were edited.
