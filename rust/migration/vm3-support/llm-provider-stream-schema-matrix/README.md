# LLM provider stream schema matrix

Lane: `llm-provider-stream-schema-matrix`

This directory inventories the TypeScript Harness LLM request/response/stream/error schemas and compares them with the current read-only Rust/GPUI target checkout. It is analysis tooling only: no production source, manifest, migration ownership file, test, or implementation directory was edited, and no Rust build or broad `cargo check` was run.

## Artifacts

- `schema-matrix.json` — structured canonical schemas, provider schemas, 24 comparison rows, evidence citations, and critical findings.
- `schema-matrix.csv` — flattened form of the same 24 comparison rows for spreadsheet/diff use.
- `build_matrix.py` — data-only generator for the JSON and CSV. Syntax-checked with `python3 -m py_compile`.
- `validate_matrix.py` — consistency validator for unique row ids, parity vocabulary, citation shape/existence on this VM, and JSON/CSV row agreement. Syntax-checked with `python3 -m py_compile`.

Validation result on this VM: `ok: 24 matrix rows, 6 critical findings`.

## Verification discipline

Rows and evidence distinguish:

- `verified-source`: directly stated or implemented in a cited source file.
- `inference`: derived from multiple cited facts.
- `unverified-live-provider`: catalog/configuration/source fact only; no live endpoint test was performed.

No real DeepSeek, NVIDIA NIM, or OpenAI-compatible endpoint was contacted. NVIDIA/NIM behavior is therefore source/catalog evidence, not live-provider verification.

## Highest-priority verified findings

1. **Official direct DeepSeek is not just OpenAI Chat Completions.** The first-party TypeScript adapter implements a DeepSeek-supported subset of Anthropic Messages. Its wire request requires `model`, `stream: true`, `max_tokens`, `messages`, and `thinking`, with optional `system`, `output_config`, `temperature`, `stop_sequences`, and tools. Content includes text, base64/file-referenced images, tool addition/removal references, signed thinking, `tool_use`, and `tool_result`. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek/src/wire-types.ts:1-41`.
2. **The pi-ai DeepSeek and NVIDIA routes are separate OpenAI-completions routes.** The installed pi-ai DeepSeek provider uses `openai-completions` at `https://api.deepseek.com`; NVIDIA uses `openai-completions` at `https://integrate.api.nvidia.com/v1`. Sources: `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai/dist/providers/deepseek.js:5-13` and `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai/dist/providers/nvidia.js:5-13`.
3. **The Rust target currently has only a raw-JSON OpenAI Chat Completions transport subset.** `ChatCompletions::stream` accepts a `serde_json::Map`, inserts `model`, `stream: true`, and `n: 1`, and returns `Result<ChatEvent, ProviderError>`. It has no typed canonical content blocks, message roles, provider/model catalog, files/images seam, tool-update projection, or replay envelope. Source: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions.rs:115-159` and `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/stream.rs:10-50`.
4. **The Rust NIM route is explicitly unverified and has an env-var discrepancy.** Rust docs say the NIM seam is “not a verified NIM route” and name `NVIDIA_NIM_API_KEY`; TypeScript pi-ai provider data names `NVIDIA_API_KEY`. Sources: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions.rs:1-8`, `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/src/provider-data.generated.ts:32`, and `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/tests.rs:251-265`.
5. **NVIDIA DeepSeek V4.1 Flash has explicit compatibility facts that generic OpenAI handling does not imply.** The generated pi-ai catalog entry declares `maxTokensField: "max_tokens"`, `supportsReasoningEffort: false`, `supportsStrictMode: false`, `requiresReasoningContentOnAssistantMessages: true`, `thinkingFormat: "deepseek"`, text+image input, context window 1,000,000, max tokens 384,000, high/max thinking levels, and image resize bounds. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai/dist/providers/data/nvidia.json:1` (generated JSON is one line).
6. **Canonical token accounting is disjoint.** `inputTokens` excludes cached input; cache read/write are separate and billed input is their sum. Direct DeepSeek derives total as input+output+cache-read+cache-write. pi-ai/OpenAI parses cache and reasoning details, but the Harness pi-ai adapter's `mapUsage` currently copies input/output/total/cache fields and not `reasoningTokens`. Sources: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/types.ts:174-196`, `/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek/src/translate.ts:35-44` and `157-175`, `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/src/stream.ts:18-32`, `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai/dist/api/openai-completions.js:1173-1202`.
7. **Canonical stream semantics are richer than the Rust decoder.** The Harness protocol has indexed `block-start`, text/reasoning/tool-call deltas, `block-end`, `usage`, then terminal `finish` with optional replay state. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/types.ts:488-508`. Rust instead emits unindexed text/reasoning deltas, tool deltas, completed tools after the stream ends, optional usage, and finish. Source: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/tests.rs:46-64`.
8. **Cancellation semantics differ at the boundary.** The TypeScript runtime normalizes adapter failure to terminal `aborted`/`error` finish chunks, and interrupted assembly retains only non-whitespace text/reasoning while omitting tool calls. Sources: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/index.ts:1169-1178`, `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/assembler.ts:162-179`. Rust cancellation interrupts open/body/backoff and yields `Err(Cancelled)`. Source: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/tests.rs:210-232`.
9. **Retry ownership is currently divergent.** The TypeScript pi-ai adapter sets SDK `maxRetries: 0` because the agent recovery layer owns visible attempts. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/src/adapter.ts:149-166`. The Rust transport retries transient errors up to five times, but only before the first published event. Source: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions.rs:35-64` and `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/tests.rs:156-208`.
10. **Target migration units are still placeholders.** The inspected unit files for core LLM, direct DeepSeek, and pi-ai say “Replace this placeholder with the Rust implementation owned by this unit.” Examples: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/units/u085a/mod.rs:1-3`, `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs:1-3`, `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm-pi-ai/src/units/u084a/mod.rs:1-3`.

## Canonical schema summary

The machine-readable JSON contains exact field-level detail. Key Oracle facts:

- Content blocks: `text`, `reasoning`, `image`, `file`, `tool-call`, `tool-addition`, `tool-removal`; merge-extensible through `ContentBlockMap`. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/types.ts:68-157`.
- Message roles: closed `system`, `developer`, `user`, `assistant`, `tool` map. Tool messages carry `toolCallId` and optional `isError`; assistant source carries provider/model/replay metadata. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/message.ts:163-221`.
- `GenerateOptions`: required `provider`, `model`, `messages`; optional reasoning effort, system, tools/toolHistory, temperature, maxTokens, stop, signal, sessionId, purpose. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/types.ts:564-606`.
- Tool schema: `name`, `description`, JSON Schema `parameters`, optional `deferLoading`. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/types.ts:510-528`.
- Failure shape: required `message`/`code`, optional status, provider retry delay, request id, image offload count. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/types.ts:47-66`.
- Replay envelope: adapter-private response metadata plus optional index-aligned block metadata. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/types.ts:467-486`.
- Runtime projections: files always become handle text; images become text for text-only routes; dynamic tool declarations are route-capability projected. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/index.ts:1082-1104` and `/Users/devin/repos/deepseek-harness/packages/llm/llm/src/content.ts:352-437`.

## Provider behavior summary

### Direct DeepSeek Messages

- Endpoint: `POST {messagesApiRoot(baseURL)}/messages`; public default base URL is `https://api.deepseek.com/anthropic`. Sources: `/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek/src/adapter.ts:150-177`, `/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek/src/config.ts:124-128`.
- Headers include JSON content type, SSE accept, `anthropic-version: 2023-06-01`, optional beta flags for files/tool changes, Harness attribution, DeepSeek auth, harness user/session ids, and compaction marker. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek/src/adapter.ts:150-161`.
- SSE input uses `message_start`, content block start/delta/stop, `message_delta`, `message_stop`, and in-band `error`. Stop mappings are `end_turn`/`stop_sequence` → stop, `tool_use` → tool-calls, `max_tokens` → max-tokens, and refusal → `CONTENT_REFUSED`. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek/src/translate.ts:91-180`.
- Files API is a distinct image-support capability: multipart upload with expiry, list/retrieve/delete operations, 128 MiB upload cap, 1 hour to 30 day expiry, 10k file count and 25 GiB storage constants. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-deepseek/src/files-api.ts:11-20` and `221-307`.

### pi-ai/OpenAI-compatible, including NVIDIA NIM

- Request construction is compatibility-table driven, not uniform OpenAI. It can emit `stream_options.include_usage`, `store`, `max_tokens` vs `max_completion_tokens`, tools/tool choice, cache keys/retention, reasoning extensions, and arbitrary sampling params. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai/dist/api/openai-completions.js:572-758`.
- Message projection uses system/developer/user/assistant/tool roles; user images are `image_url` data URLs; tool-result images become following user image content when supported. Assistant content is deliberately plain string in normal reasoning replay because array content caused recursive structure mirroring in DeepSeek V3.2 via NVIDIA NIM. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai/dist/api/openai-completions.js:875-1140`, especially `998-1005`.
- Usage parsing understands OpenAI cached-token details, DeepSeek `prompt_cache_hit_tokens`, Kimi top-level `cached_tokens`, cache-write tokens, and reasoning-token details. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai/dist/api/openai-completions.js:1173-1202`.
- Finish mappings: `stop`/`end` → stop, `length` → length, `function_call`/`tool_calls` → toolUse, `content_filter`/`network_error`/unknown → error. Source: `/Users/devin/repos/deepseek-harness/packages/llm/llm-pi-ai/node_modules/@earendil-works/pi-ai/dist/api/openai-completions.js:1203-1224`.

### Current Rust target

- Implemented stream input fields: choice delta `content`, `reasoning_content`, `reasoning`, `reasoning_text`, `tool_calls`; chunk or choice usage; in-band `error`; `[DONE]`. Source: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/stream.rs:52-87`.
- Finish mapping: `stop`/`end` → Stop, `length` → Length, `tool_calls`/`function_call` → ToolCalls, `content_filter` → ContentFilter, other preserved as `Other`. Source: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/stream.rs:175-184`.
- Usage is only `prompt_tokens` → `input_tokens`, `completion_tokens` → `output_tokens`, optional `total_tokens`. Source: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/stream.rs:43-50`.
- Errors are `ProviderErrorKind::{Configuration,Auth,Quota,RateLimit,ContextLength,InvalidRequest,Server,Network,Timeout,Parse,EmptyResponse,Cancelled}` with optional status/retry-after. Source: `/Users/devin/repos/deepseek-harness-gpui/rust/crates/llm/llm/src/chat_completions/error.rs:6-40`.

## Main migration implications

1. Build canonical Rust types first: content blocks, messages/sources, generate options, stream chunks, finish/failure, usage, replay envelope.
2. Keep direct DeepSeek Messages and OpenAI-completions as separate serializers/transports.
3. Model OpenAI-compatible behavior as explicit per-provider/per-model compat data. Do not assume one OpenAI-compatible lowest common denominator.
4. Implement projections before dispatch: file-to-text, image capability/offload/targets, system-update projection, and tool-update projection.
5. Preserve tool-call raw JSON streaming and execution-safety rules: max-token tool calls dropped; interrupted tool calls omitted.
6. Implement cancellation as both transport teardown and canonical terminal semantics.
7. Resolve the NVIDIA credential-env discrepancy (`NVIDIA_API_KEY` vs `NVIDIA_NIM_API_KEY`) and treat live NIM behavior as unverified until tested.
8. Decide whether Rust's pre-publication transport retry is an internal transport detail or remove it in favor of Harness-visible retry policy.

## Rebuild/validate

```sh
python3 build_matrix.py
python3 validate_matrix.py
```

Only these owned scripts were syntax-checked with `python3 -m py_compile`; no production code was compiled.
