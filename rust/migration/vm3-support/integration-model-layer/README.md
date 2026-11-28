# Integration readiness: model layer

Lane: `integration-model-layer`

Scope: read-only analysis of `origin/devin/lane-api-model`, `origin/devin/support-llm-typert`, the migration manifests, and the TypeScript oracle for LLM/Typert integration order, missing exports, streaming/type contracts, manifest conflicts, and compile blockers. No production implementation files were edited. No git mutation or Rust compilation was run.

## Verdict

**Not ready to integrate as-is.** The two implementation branches are not an incremental stack. They overlap in the core LLM vocabulary and make incompatible type-ownership choices. `lane-api-model` has the better attachment identity and branded-ID direction, but does not export its own `u085a` implementation. `support-llm-typert` is broader and fixes that unit-local omission, but copies attachment types, compresses several separately owned migration units into `u085a`/`u087a`/`u084a`/`u086a`, leaves their real target units as placeholders, omits the runtime interception seam, and implements a wire-incompatible DeepSeek provider.

A safe integration should treat both branches as source material for a deliberate semantic merge, not cherry-pick one wholesale over the other.

## Inputs and exact revisions

- Rewrite checkout inspected read-only: `/Users/devin/repos/deepseek-harness-gpui`
- TypeScript oracle inspected read-only: `/Users/devin/repos/deepseek-harness`
- `origin/main`: `0d376f500048e17aebc1cd098b1e34ea8d4f93a0`
- `origin/devin/lane-api-model`: `6a3eb7fa64eb0faaebaef6a136174c38ae1a6936`
- `origin/devin/support-llm-typert`: `23016aadc765f3f46acc17003e00cef72dd09e2a`
- Lane/support merge base observed earlier: `523892642c4e59f0cf62cba89a390bd59cd19aed`

Machine-readable output:

- `integration-model-layer-audit.json` — generated, pattern/line evidence.
- `integration-order.csv` — recommended sequencing and blockers.
- `validate_integration_model_layer.py` — read-only validator/generator. It was syntax-checked with `python3 -m py_compile` and executed; it performs no compilation.

## Verified facts

### 1. The branches overlap materially in LLM core

`git diff --name-only` between `main` and each branch, limited to llm/typert/workspace paths, intersects in exactly these seven files:

- `rust/Cargo.lock`
- `rust/crates/llm/llm/Cargo.toml`
- `rust/crates/llm/llm/src/units/u085a/assembler.rs`
- `rust/crates/llm/llm/src/units/u085a/content.rs`
- `rust/crates/llm/llm/src/units/u085a/error.rs`
- `rust/crates/llm/llm/src/units/u085a/message.rs`
- `rust/crates/llm/llm/src/units/u085a/types.rs`

This proves overlapping diffs. It does not by itself prove textual conflict hunks because no merge-tree/checkout was run.

### 2. Lane core LLM implementation is unreachable

On `origin/devin/lane-api-model`, `rust/crates/llm/llm/src/units/u085a/mod.rs:1-3` remains the generated placeholder:

```rust
//! Migration unit `u085a`.
//!
//! Replace this placeholder with the Rust implementation owned by this unit.
```

There are no `pub mod assembler;`, `pub mod types;`, or re-export declarations. Rust does not compile files that are not reachable from a module declaration, so lane files such as `types.rs`, `assembler.rs`, and `message.rs` are dead on disk rather than crate API.

By contrast, `origin/devin/support-llm-typert` declares and glob-re-exports the unit modules in `rust/crates/llm/llm/src/units/u085a/mod.rs:3-19` (`pub use assembler::*;` is line 12). However, the crate root `rust/crates/llm/llm/src/lib.rs:8` still only exposes `pub mod units;`; there is no stable crate-root `pub use units::u085a::*` or flattened API. Consumers must use migration-layout paths such as `dsh_llm_llm::units::u085a::StreamChunk`.

### 3. The branches disagree about attachment identity

`lane-api-model`:

- `rust/crates/llm/llm/Cargo.toml:9` depends on `dsh-attachment-attachment`.
- `rust/crates/llm/llm/src/units/u085a/types.rs:3` imports `dsh_attachment_attachment::units::u009a::{FileAttachmentRef, ImageAttachmentRef}`.

`support-llm-typert`:

- `rust/crates/llm/llm/Cargo.toml` no longer contains that dependency.
- `rust/crates/llm/llm/src/units/u085a/types.rs:49` defines a local `ImageAttachmentRef`.
- The same file defines a local `FileAttachmentRef` at line 62.

These are distinct Rust types even if their serde fields align. This is a core identity fork, not a cosmetic dependency difference.

This also creates a compile-order constraint: `lane-api-model` implements `rust/crates/attachment/attachment/src/units/u009a/mod.rs` (`pub mod types;` at line 12 there), while `origin/main`'s `u009a/mod.rs:3` is still a placeholder. Therefore lane LLM code cannot compile against plain `main` until attachment `u009a` has landed.

### 4. The migration manifest assigns narrower unit boundaries than support implements

The manifest in `/Users/devin/repos/deepseek-harness-gpui/rust/migration/manifest.json` divides these packages into multiple atomic units:

- LLM core:
  - `u085a`: `adapter-failure.ts`, `assembler.ts`, `assistant-stream.ts`, `attribution.ts`, `brand.ts`, `call-config.ts`, `content.ts`, `error.ts`
  - `u085b`: `index.ts`, `message.ts`, `request-images.ts`, `retry-policy.ts`
  - `u085c`: `types.ts`
- DeepSeek:
  - `u087a`: adapter/config/defaults/file-store/files-api/host/images/index/listed-catalog and related first-half files
  - `u087b`: listing cache/model info/messages API/replay/request extensions/request files/request pricing/serialize/sse/translate/transport/types/upload-index/wire-types
- pi-ai:
  - `u084a`: provider-data generation script plus adapter/auth/catalog
  - `u084b`: config/context/discovery/image-policy/index/login
  - `u084c`: models/prefix-binding/provider-data/provider/replay/stream/types
- Typert generator:
  - `u086a`: artifact files/build-output guard/cordis catalog
  - `u086b`: emitter/index/model
  - `u086c`: renderer/tool-schema/tsdown-plugin/worker/workspace
  - `u088`: analyzer

On `support-llm-typert`, the residual units remain generated placeholders at line 3:

- `llm/src/units/u085b/mod.rs`
- `llm/src/units/u085c/mod.rs`
- `llm-deepseek/src/units/u087b/mod.rs`
- `llm-pi-ai/src/units/u084b/mod.rs`
- `llm-pi-ai/src/units/u084c/mod.rs`
- `typert/generator/src/units/u086b/mod.rs`
- `typert/generator/src/units/u086c/mod.rs`
- `typert/generator/src/units/u088/mod.rs`

Meanwhile, support's first units contain cross-unit material. Examples:

- `llm/src/units/u085a/runtime.rs` corresponds largely to oracle `index.ts` (`u085b`).
- `llm/src/units/u085a/message.rs` and `retry_policy.rs` correspond to `u085b` files.
- `llm/src/units/u085a/types.rs` corresponds to `u085c`.
- `llm-deepseek/src/units/u087a/mod.rs:144` has `serialize_messages`; line 299 has `translate_deepseek_event`; line 398 has `DeepSeekSseDecoder`; these oracle responsibilities are in `u087b` (`serialize.ts`, `translate.ts`, `sse.ts`).
- `typert/generator/src/units/u086a/mod.rs:232` defines `WorkspaceModel`, line 240 `TypeGraphRenderer`, line 401 `emit`, line 464 `WorkspaceAnalyzer`; these cross into `u086b`, `u086c`, and `u088` ownership.

This is not automatically wrong as an integration direction, but it means the support branch cannot be treated as a faithful completion of independent migration units. Applying lane and support changes by ownership boundaries will collide.

### 5. Support LLM runtime is a reduced contract, not the oracle runtime

The TypeScript oracle `packages/llm/llm/src/index.ts` has:

- `LlmAdapter.providerRetryPolicy` at line 205
- `imageRequestPricing` at line 218
- `imageRequestTarget` at line 230
- `listModels` at line 242
- `prepareCall` at line 272
- `LlmRuntime` at line 336
- the `llm/stream` event declaration at line 78 and runtime waterfall invocation at line 1162
- adapter iteration failure normalization at line 1107 (`yield adapterFailureChunk(...)`)

Support `rust/crates/llm/llm/src/units/u085a/runtime.rs:93` defines a smaller `LlmAdapter` trait. Its `stream` signature at line 118 returns `Result<BoxStream<'static, StreamChunk>, LlmError>`. That distinguishes setup failure from success, but stream items are bare `StreamChunk`, not `Result<StreamChunk, LlmError>`; mid-stream transport failure has no typed error channel. The file has `LlmAdapterRegistry` at line 133 but no `LlmRuntime` and no `llm/stream` waterfall hook.

Additional exact contract mismatch: support validation accepts `systemPromptUpdate` `"replace"` at `runtime.rs:440`; the oracle accepts only `"in-history"` (`packages/llm/llm/src/index.ts:792`).

### 6. Streaming and serde extensibility are at risk

The oracle streaming contract in `packages/llm/llm/src/types.ts:496-508` is a discriminated sequence of:

- `block-start`
- text/reasoning/tool-call deltas
- `block-end`
- `usage`
- `finish` with optional `replayState`

The oracle's `ContentBlockMap` starts at `types.ts:144` and is merge-extensible. Support models `ContentBlock` as a closed internally tagged serde enum at `rust/crates/llm/llm/src/units/u085a/types.rs:86`, with no catch-all/unknown variant in the enum body. That conflicts with the same file's claim of lossless unknown-block retention: an unknown future `type` will fail deserialization rather than round-trip.

This matters beyond serde taste: replay, request reconstruction, session-log fidelity, and Typert/remote transport all depend on preserving model-visible data exactly.

### 7. Support DeepSeek is wire-incompatible with the TypeScript Messages adapter

Support `rust/crates/llm/llm-deepseek/src/units/u087a/mod.rs:625` posts to:

```rust
format!("{}/chat/completions", connection.base_url)
```

The TypeScript oracle is a Messages API adapter, not an OpenAI-compatible chat-completions adapter:

- `packages/llm/llm-deepseek/src/adapter.ts:156` sends `anthropic-version: 2023-06-01` and optional beta headers.
- `packages/llm/llm-deepseek/src/translate.ts:124` handles Messages `content_block_start` events.
- `translate.ts:175` finishes with `replayState` built from block replay data.
- `packages/llm/llm-deepseek/src/sse.ts:14` uses `TextDecoderStream` for incremental UTF-8 decoding.

The support implementation:

- emits `replay_state: None` at `u087a/mod.rs:388` and terminal error paths around lines 675-707.
- converts each arbitrary network byte chunk independently with `std::str::from_utf8(&bytes)` at line 667. Network chunks can split multibyte UTF-8 sequences, so valid streams can be misclassified as malformed.
- translates `choices`/`delta` chat-completions events rather than Messages `content_block_*` events.
- does not depend on `dsh-llm-deepseek-llm-api-extensions`; the extension registry exists in `rust/crates/llm/deepseek-llm-api-extensions/src/units/u089a/mod.rs`, but the provider request path does not invoke it.

Some support pieces are useful (model/catalog constants, error normalization scaffolding, token/reasoning option mapping, image budget sketches), but the network/request/response core must be rewritten or reconciled to the Messages oracle before integration.

### 8. Credential-route crates are not provider registrations yet

The TypeScript account/API-key packages are effectful plugins. Examples:

- `packages/llm/llm-deepseek-account/src/index.ts:99` calls `ctx.llm.registerConfigurableProviders`; line 111 calls `registerDeepSeekProvider`.
- `packages/llm/llm-deepseek-api-key/src/index.ts:89` calls `ctx.llm.registerConfigurableProviders`; line 92 calls `registerDeepSeekProvider`.
- Both integrate `deepseekAuth`, model listing caches, credential rejection, and route-specific error codes.

Support Rust `llm-deepseek-account` and `llm-deepseek-api-key` contain config/auth helper types and logic but no Cordis lifecycle or runtime registration seam. This is expected as partial migration material, but they cannot be integrated as functioning providers before the LLM runtime/service registry and auth capability seams exist.

### 9. Typert protocol duplicates carrier contracts owned by api/gateway

Support `rust/crates/typert/protocol/src/units/u089b/mod.rs` embeds Typert descriptors plus transport contracts:

- `TYPERT_REMOTE_MUX_PATH` at line 17 (`/api/remote.mux`)
- unary `ClientRequest` at line 212
- `RemoteStreamClientMessage`/`RemoteStreamServerMessage` around lines 287-322

But main already has an api/gateway implementation:

- `rust/crates/api/gateway/src/units/u001/protocol.rs:13-18` defines stream item/result/mux constants including `REMOTE_STREAM_MUX_PATH`.
- `protocol.rs` around line 268 implements stream frames with `has_value` absence/null fidelity.
- `rust/crates/api/gateway/src/lib.rs` explicitly describes this crate as carrying unary envelopes, Remote failures, `/api/remote.mux`, forwarded events, resource resolution, and admission seams.

The TypeScript ownership matches that separation: `/api/remote.mux` belongs to `packages/api/gateway/src/stream-protocol.ts:7`, while unary `client-request`/`server-response` belongs to `packages/client/connection/src/rpc.ts` and `rpc-schema.ts`.

Support's `ServerResult::Ok(Value)` also cannot represent the oracle's absent success value (`undefined`) distinctly from JSON `null`; api/gateway already handles that distinction with an explicit `has_value` representation. This must be resolved before Typert remote/client integration.

### 10. Typert registry/loader are useful partial seams but depend on unresolved contract ownership

Support `rust/crates/typert/registry/src/units/u090c/mod.rs` implements a lifetime-owned in-process registry with atomic manifest validation, package/face keys, lookup wire uniqueness, endpoint collision detection, and disposal. Support `rust/crates/typert/loader/src/units/u089a/mod.rs` implements package artifact discovery, `./typert` export resolution, cache behavior, manifest validation, and configured package resolution.

These are potentially integrable support implementations. However, both re-export `dsh_typert_protocol::units::u089b::*`, so they inherit the duplicated remote/unary contracts and narrowed JSON value model. They should not be merged before deciding whether Typert protocol owns descriptors only or also copies carrier wire contracts.

## Inference and recommended integration order

This ordering is inference from verified dependencies and ownership boundaries, not a mandate found in the branches.

1. **Integrate attachment `u009a` before lane LLM.** This is a static compile-order blocker for the lane implementation.
2. **Resolve Typert carrier ownership before registry/loader/generator.** Prefer one canonical representation for unary RPC and `/api/remote.mux`; keep absence/null fidelity. Descriptors can stay in Typert protocol, but carrier wire contracts should not fork.
3. **Merge LLM core vocabulary/runtime deliberately.** Use lane's attachment type identity and branding direction as the baseline; port support's missing exports and useful assembler/message/content/error/runtime material only after mapping each piece back to `u085a`/`u085b`/`u085c` ownership or explicitly amending those boundaries.
4. **Create the stable crate-root API only after the semantic merge.** Decide whether the public API is flat (`dsh_llm_llm::StreamChunk`) or intentionally nested during migration; do not let consumers proliferate `units::u085a` imports accidentally.
5. **Integrate DeepSeek request-extension registry before the provider.** The provider must actually invoke extension preparation/acceptance.
6. **Rewrite/reconcile DeepSeek provider wire implementation to Messages API before integration.** Preserve replay state, incremental UTF-8/SSE decoding, content-block event ordering, request files/images, attribution headers, identity headers, and adapter error normalization.
7. **Integrate API-key/account only after provider host registration and deepseekAuth capability seams exist.** Their current Rust material is configuration/auth helper logic, not a mounted provider plugin.
8. **Defer pi-ai provider integration.** `u084b`/`u084c` are placeholders; `u084a` is partial utility/translation material and synthesizes tool-call IDs such as `toolu-{index}` rather than preserving exact provider identity/replay behavior.
9. **Integrate llm-retry after `LlmRuntime` captures provider retry policy and the agent-loop failed-step extension point exists.** The current support trait omits the oracle's provider retry-policy surface.
10. **Integrate token-meter after pricing/image access/session projection dependencies are stable.** Pure estimator/projection helpers can be reviewed independently, but they are not the complete capability seam.
11. **Integrate Typert generator last among Typert crates.** `u086b`, `u086c`, and analyzer unit `u088` are placeholders while `u086a` contains cross-boundary model/renderer/emitter/analyzer facade code. Decide whether the Rust native path needs the TypeScript analyzer/compiler architecture or consumes externally generated manifests before merging.

## Compile-blocker status

No compiler-confirmed errors are claimed. Per task constraints, neither `cargo check` nor a broad build was run. The compile blockers below are static/read-only findings:

- **Confirmed structural compile-order blocker:** lane LLM imports attachment `u009a`, which is empty on main. Integrating lane LLM before lane attachment `u009a` leaves the referenced module contents absent.
- **Confirmed module-reachability blocker:** lane `u085a/mod.rs` is a placeholder, so lane LLM implementation modules are not compiled/exported.
- **Potential compile/integration conflict, not compiler-verified:** lane and support both edit the same core files and `Cargo.lock`; applying both patches without a semantic merge is unsafe.
- **No claim about support branch compile success:** support may or may not compile in isolation; this audit did not test that. Static inspection found no definitive rustc error proof, so all support compile concerns should be treated as unverified until a focused check is explicitly authorized.

## How to reproduce the audit

From any directory:

```sh
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/integration-model-layer/validate_integration_model_layer.py
```

The script rewrites `integration-model-layer-audit.json` in this same directory. It uses only `git show`, `git diff --name-only`, and file reads. It performs no checkout, commit, merge, or cargo invocation.

## Files in this owned output directory

- `README.md` — this report.
- `integration-model-layer-audit.json` — machine-readable evidence generated by the validator.
- `integration-order.csv` — concise integration sequence.
- `validate_integration_model_layer.py` — self-contained read-only validation script.
