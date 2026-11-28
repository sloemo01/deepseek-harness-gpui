# Harness SDK/ACP compatibility extraction

Lane: `harness-sdk-acp-compat`. This directory contains validation/support artifacts only. It does not modify any owned implementation `target_scope`, crate manifest, TypeScript source, or migration ownership file.

## Artifacts

- `compatibility-inventory.json` — standalone machine-readable extraction of the DSH SDK and ACP wire/type contracts, including verbatim selected ACP JSON Schema definitions from `@agentclientprotocol/sdk` 1.4.0, source evidence, and explicit inference separation.
- `fixtures.json` — canonical positive/negative JSON-RPC frames and semantic fixtures for both protocols.
- `requirements-matrix.csv` — requirement IDs suitable for test names, reviews, and rewrite parity tracking.
- `validate_inventory.py` — standard-library-only consistency validator for the three artifacts.
- `build_inventory.py` — provenance utility used to extract the ACP schema subset and regenerate the JSON inventory from the TypeScript oracle checkout.

Current self-check:

```text
python3 -m py_compile build_inventory.py validate_inventory.py
python3 validate_inventory.py
# ok: compatibility-inventory.json and fixtures.json are internally consistent
```

## Verified extraction highlights

Facts below are corroborated in `compatibility-inventory.json` with exact file/line evidence.

### DeepSeek Harness SDK protocol

1. The SDK runtime protocol is newline-delimited JSON-RPC 2.0 over stdio. Frames are classified as request (`id` + `method`), response (`id` without `method`), or notification (`method` without `id`); string and numeric ids are accepted. Malformed lines are ignored, there is no batching, missing handlers produce `-32601`, and handler failures produce `-32603` (`packages/sdk/protocol/src/transport.ts:1-5,57-64,181-275`).
2. Client-to-server methods are exactly `initialize`, `session/prompt`, `session/query`, `session/resume`, `session/wait`, `session/working-directory/get`, `session/working-directory/set`, and `shutdown` (`packages/sdk/protocol/src/types.ts:215-225`).
3. `initialize` validates `approvalRequests`, non-empty `reasoningEffort`, and positive-safe-integer `maxTokens`; the stable server name is `deepseek-harness-sdk-runtime` (`packages/sdk/server/src/server.ts:282-331`).
4. `session/query` has strict envelope validation, recognizes only the Desktop-compatible compact/permission/plan/goal command forms, and command input may contain only one command text block plus encoded image blocks (`packages/sdk/server/src/server.ts:371-415,618-630`; `packages/sdk/server/src/query-input.ts:14-27`; `packages/sdk/server/src/query-content.ts:12-74`).
5. `session.event` is a full pass-through `SessionEvent` envelope. Because `SessionEventMap` and `ContentBlockMap` are merge-extensible, an initial Rust compatibility layer should treat the event as JSON-preserving rather than as a permanently closed enum (`packages/core/session/src/types.ts:297-446,493-534`; `packages/llm/llm/src/types.ts:139-157`).
6. Reverse traffic comprises `approval/request`, `user-question/ask`, and notifications `user-question.cancelled`, `session.event`, `session.status`, `session.query.completed`, `subagent.started`, and `subagent.finished` (`packages/sdk/protocol/src/types.ts:35-62,157-248`).
7. Command completion is not just the RPC result: clients correlate `command/run`, `command/done`, and `session.query.completed` by `commandId` (`packages/sdk/client/src/api.ts:267-301`; `packages/sdk/server/src/query-activity.ts:130-158`).
8. Python and TypeScript clients share the wire but have verified differences: initialize-result strictness, shutdown `params` omission versus `{}`, environment merge versus replacement, session-handle startup behavior, legacy assistant-content fallback, nested `turn/end` validation, and default timeout values. These are enumerated in `verifiedFacts.dshSdk.typescriptPythonCompatibility` rather than flattened into a guess.

### ACP bridge

1. The bridge depends on `@agentclientprotocol/sdk` 1.4.0 and protocol version 1 (`packages/acp/acp/package.json:34-37`). The upstream transport is newline-delimited JSON, emits `-32700`/`-32600` protocol errors for malformed input, and includes JSON-RPC batch handling (`node_modules/.pnpm/@agentclientprotocol+sdk@1.4.0_zod@4.6.6/node_modules/@agentclientprotocol/sdk/dist/stream.js:13-91`; `dist/jsonrpc.js:31-75`).
2. The registered automation surface is only `initialize`, `authenticate`, `session/new`, `session/list`, `session/resume`, `session/close`, `session/set_config_option`, `session/prompt`, and `session/cancel`; outbound client traffic is `session/update` and `session/request_permission` (`packages/acp/acp/src/index.ts:373-390`). Other methods present in the upstream 1.4.0 schema are explicitly inventoried as unimplemented surface, not as accidental requirements.
3. Initialization returns `deepseek-harness-acp` version `0.0.1`, no auth methods, HTTP MCP support, no audio or embedded context, close/list/resume session capabilities, and dynamically computed image support (`packages/acp/acp/src/index.ts:179-193`; `packages/acp/acp/src/content.ts:89-104`).
4. ACP schema conformance is necessary but insufficient. The bridge intentionally rejects schema-valid inputs such as non-empty `additionalDirectories`, audio, embedded resources, SSE/ACP MCP transports, whitespace/noncanonical base64, empty prompts, and concurrent prompts (`packages/acp/acp/src/index.ts:508-518`; `packages/acp/acp/src/content.ts:123-203`; `packages/acp/acp/src/mcp.ts:35-73`; `packages/acp/acp/src/session.ts:223-310`).
5. Content projection is precise: reasoning becomes `agent_thought_chunk`; text/image becomes `agent_message_chunk`; tool calls start as `tool_call` with `kind: other` and `status: in_progress`; results become `tool_call_update`; usage is emitted only when usage, context size, and token-meter facts all exist (`packages/acp/acp/src/updates.ts:16-111`).
6. Stop mapping is `completed -> end_turn`, `max-tokens -> max_tokens`, `aborted/blocked -> end_turn`, `interrupted -> cancelled`; error terminal turns become internal-error responses. Explicit cancellation settles as `cancelled` (`packages/acp/acp/src/codec.ts:14-35`; `packages/acp/acp/src/session.ts:482-536`).
7. Permission requests carry exactly one-shot allow/reject options; selected `allow-once` maps to DSH `allowed-once`, any other selected option to `rejected`, and cancelled to `cancelled` (`packages/acp/acp/src/index.ts:155-176`).
8. Session config uses ids `model` and `reasoning_effort`; model values are opaque JSON strings encoding `[provider, model]`; the provider-default reasoning value is the empty string; mutations are serialized (`packages/acp/acp/src/model-control.ts:8-11,61-91,146-177,192-195`).
9. Session listing is filtered and keyset-paginated with canonical unpadded base64url compact JSON `[createdAt, sessionId]` cursors; default page size is 100 (`packages/acp/acp/src/index.ts:57,293-331,467-505`).

## Validation harness design for the rewrite

The inventory is designed for a future harness outside implementation unit directories. A suitable location is the existing validation area (for example a new `rust/migration/validation/sdk-acp-compat/` harness), but this lane did not create it because implementation ownership is explicitly closed.

### Layer 0: artifact gate

Run `validate_inventory.py` in CI or as a pre-harness check. It verifies internal method/fixture references, duplicate ids, NDJSON single-line serializability, canonical base64/cursor fixtures, stable protocol constants, schema-extract presence, and CSV matrix hygiene. This layer needs no Rust build and no network.

### Layer 1: schema/type conformance

Feed every `fixtures.json` object through the Rust decoder/encoder for the relevant protocol:

- assert valid fixtures decode and re-encode without changing required semantic fields;
- assert invalid fixtures fail at the documented boundary;
- compare unknown fields by pass-through policy rather than schema closure;
- snapshot serialized frames as single NDJSON lines;
- use requirement IDs from `requirements-matrix.csv` in test names.

For ACP, the extracted schemas in `compatibility-inventory.json` are the outer wire schema. Bridge-specific validators must then apply the stricter inventory rules. Do not validate merely against upstream schema and call the result compatible.

### Layer 2: byte transport oracle matrix

Use a small byte-level fake peer rather than the full agent runtime:

1. DSH SDK server transport tests: malformed line, blank line, split UTF-8/frame across reads, unknown method, handler failure, late response, close with pending request, numeric and string ids.
2. DSH SDK client interop tests: TypeScript client -> Rust server and Rust client -> TypeScript server; Python client -> Rust server and Rust client -> Python server. Record frame sequences, not only final API results.
3. ACP transport tests: malformed line error response, invalid non-object JSON, batch request/response ordering, `$/cancel_request` behavior, unknown method error, reverse request interleaving.
4. Assert stdout discipline: no non-protocol bytes may appear on stdout in SDK server mode (`packages/sdk/server/src/index.ts:1-7`).

### Layer 3: behavioral state-machine fixtures

Implement scripted in-memory harness dependencies like the TypeScript ACP test harness (`packages/acp/acp/tests/harness.ts:1-31,222-240`) without touching production units:

- SDK prompt lifecycle: inbox receipt -> assistant/message -> turn/end -> idle; verify `RunResult` event collection and notification ordering.
- SDK command lifecycle: native result -> command/run -> optional model activity -> command/done -> `session.query.completed`; include overlapping unrelated notifications and descendant sessions.
- Reverse flows: approval allowed/rejected/cancelled, user question answer/dismiss/cancel, duplicate question ids, late answers.
- ACP prompt lifecycle: one-flight rejection, cancellation before admission, cancellation after queueing, output conversion failure, descendant work, and ordered update drain.
- ACP content matrix: text merge, resource-link exact text projection, image ordering/base64/MIME/capability, audio/resource rejection, empty prompt.
- ACP permission/config/MCP/session-list matrices using the exact fixtures and negative cases in `fixtures.json`.

### Layer 4: cross-oracle differential replay

When implementation crates exist, run the same scenario against:

- TypeScript oracle server/client (read-only oracle checkout);
- Python oracle client where applicable;
- Rust rewrite client/server.

Normalize only nondeterministic ids, timestamps, durations, process ids, and workspace paths. Do not normalize event ordering, field presence versus absence, `null` versus omission, error codes, capability object shape, or stop/finish reasons; those are compatibility signals.

### Initial acceptance gate

A minimum credible first pass is all `must` rows in `requirements-matrix.csv`, all valid fixtures in `fixtures.json`, and negative fixtures for canonical base64, null optional command fields, invalid ACP content, non-empty additionalDirectories, and exact permission shapes. `should` rows document deliberate TypeScript/Python parity choices and need an explicit migration decision before implementation.

## Explicit inference, not fact

The following are recommendations inferred from the verified contracts, not observed requirements:

1. Keep `session.event` JSON-preserving in the first Rust compatibility layer because upstream type maps are merge-extensible.
2. Treat DSH SDK batching as an extension, not a parity requirement, while treating ACP batch behavior as dependency-observable behavior.
3. Emit modern assistant content as `data.message.content`; optionally accept Python's legacy `data.content` fallback only in a deliberately permissive reader.
4. Put bridge-specific ACP rejection rules in a separate validator layer after upstream schema validation so error responsibility remains diagnosable.

These statements are duplicated in `compatibility-inventory.json` under top-level `inference` with confidence labels.
