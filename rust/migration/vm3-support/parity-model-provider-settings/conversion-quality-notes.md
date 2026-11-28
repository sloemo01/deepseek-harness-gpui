# TS2RUST conversion quality notes — model/provider settings

## High-risk conversion patterns observed

1. **Generated data must not be hand-abridged.** The oracle’s pi-ai provider table is generated (`provider-data.generated.ts`) and the upstream installed catalog carries 1,614 models across 42 providers. Rust `provider_data()` is a 10-entry handwritten table. This is exactly the class of data that should be generated or mechanically projected, not manually rewritten.
2. **Cordis plugin effects do not map to loose helper functions.** Oracle behavior lives in `apply`, `ctx.effect`, volatile configuration listeners, service registration, waterfall listeners and disposal handles. Rust units often contain pure helper logic while the effectful owner is absent (`llm-pi-ai`, `llm-deepseek-*`, `llm-retry`, `token-meter`). TS2RUST needs an explicit effect/lifecycle IR node, not just function translation.
3. **Async iterator/streaming equivalence is unresolved.** Oracle adapters use `AsyncGenerator`, `AbortSignal.any`, fetch streams, watchdogs, cancellation fused with credential revocation, and terminal failure normalization. Rust uses `BoxStream`/reqwest in places, but the surrounding cancellation and error-semantics layer is absent or divergent.
4. **Schema shape is behavior.** Schemastery/zod volatile fields, discriminanted unions, nested `backoff`, exact optional fields and runtime schema introspection feed both validation and settings UI. Rust `retry_policy.rs` flattened the backoff shape while a closer `retry.rs` is orphaned and unexported — a conversion-IR ownership failure, not a small syntax issue.
5. **Provider-specific compatibility is not optional decoration.** pi-ai compat fields control developer roles, reasoning spelling, thinking budgets, cache control, strict tools, streaming usage, finish reasons, template kwargs and transport. These behavior-bearing TypeScript discriminated/optional shapes need schema-preserving conversion.
6. **React JSX cannot be reduced to state-machine extraction.** At integrated head `57a22bc1c9`, `ui-model-selection` expanded into an 878-line headless catalog/filter/menu state implementation, but it still lacks the actual menu/seat rendering, localization, slots, command/plugin binding and badges. `ui-settings-models` has substantially more GPUI view code, including the newly implemented `u150a` model-list editor, but `u150b`/`u150c` placeholders and host-binding seams keep end-to-end equivalence unproven.
7. **Opaque credential boundaries need first-class IR.** Oracle distinguishes credential references, transient discovery keys, ambient provider-native auth, OAuth records, write-only UI drafts, revocation signals, and endpoint origin constraints. Rust currently has good core credential pieces, but provider integrations either bypass them or are missing.
8. **Exact JS semantics matter in small validators.** Settings code ports often need trim, integer, dictionary ordering, exact optional, deep equality, structural sharing and locale behavior. Ad hoc Rust rewrites can drift even when function names look similar.
9. **Session projections require event-fidelity.** Model selection depends on `model/selection`, `request/header.config`, and `request/header.adapterDefaults`. The pre-integration port dropped `adapterDefaults`; `57a22bc1c9` fixes that projection read, but the model-switch notice producer remains absent. Projection conversion should carry schema/version/fold/view as one unit and test durable-event matrices.
10. **Facades hide missing seams.** Several Rust units define traits such as `LlmRegistryFacade`/`CustomProviderHost` but no production binding was found. A facade is evidence of an integration point, not parity. Validation should distinguish “algorithm present” from “bound in product.”

## Important unhandled or partially handled constructs

- Cordis service declaration merging, remote Typert methods, and waterfall semantics (`llm/stream`).
- Volatile config reload and atomic adapter re-registration.
- OAuth authorization sessions/prompts and provider-native auth fallback.
- Fetch/Headers semantics and bounded streaming response reads for discovery.
- Files API upload lifecycle, quota cleanup, file-id indexing, expiry and image-version fallback.
- `AbortSignal.any`-style fused cancellation and abort-aware stream finalization.
- Provider extension acceptor/contributor pipeline and once-per-route diagnostics.
- Session projection registration/replay and durable retry events.
- JSX/slot/command integration, localized copy dictionaries, focus/keyboard/search interaction.
- Exact endpoint/auth headers (`/anthropic` base path and `x-api-key`) — simple literals were already transcribed incorrectly.

## Recommended conversion oracle order

1. Data/schema parity: generated provider table, provider profile schema, retry schema, model catalog metadata.
2. Pure wire conversion: serializers, stream translators, error taxonomy, discovery parsers.
3. Effect lifecycle parity: service registration, volatile reload, atomic adapter replacement, disposal.
4. Durable behavior: request headers, model-selection projection, retry events, token projections.
5. UI integration: host catalog -> session projection -> selector/settings GPUI views -> credential writes.
