# TS2RUST conversion quality audit — integrated head fe4a6a311b
## Method
Read-only audit of rewrite checkout `/Users/devin/dsh-integrated-audit-fe4a6a311b` at exactly `fe4a6a311b4462f759e848d44f13435995e67ab2`, using the TypeScript oracle at `/Users/devin/repos/deepseek-harness`. I ran the hardened `rust/tools/ts2rust-extract.mjs` and `rust/tools/ts2rust-skeleton.mjs` without patching them for six representative manifest units: settings `u041a`, models/providers `u087b`, session/runtime `u023a`, terminal `u114b`, workspace `u036b`, and conversation UI `u115a`. I then compared oracle exports/classes/callables/JSX/type notes with declaration-oriented static inspection of the declared Rust unit scopes. No production files were edited; no cargo commands or broad compilation were run.
Supporting evidence in this directory: `unit-index.json`, `ir/*.json`, `skeletons/*`, `coverage-summary.csv`, `coverage-details.json`, `type-note-summary.json`, `line-evidence.txt`, `defects.json`, and `structured-output.json`.
## Coverage snapshot (lexical, target-scope)
These counts are conservative declaration matches, not semantic parity. They include oracle reexports and do not credit behavior displaced into neighboring units or `ui-core`.
| unit | area | oracle files | exports covered | callables covered | classes covered | types covered | JSX roots | type notes |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| u023a | session-runtime | 8 | 14/45 | 6/21 | 3/5 | 1/7 | 0 | 24 |
| u036b | workspace | 9 | 40/43 | 10/11 | 10/10 | 27/28 | 0 | 12 |
| u041a | settings | 7 | 22/36 | 17/28 | 5/6 | 9/19 | 0 | 23 |
| u087b | models-providers | 17 | 50/51 | 50/54 | 4/5 | 27/29 | 0 | 54 |
| u114b | terminal | 10 | 31/66 | 11/46 | 3/4 | 20/40 | 0 | 26 |
| u115a | conversation-ui | 6 | 0/9 | 1/23 | 0/0 | 1/16 | 40 | 39 |
| **total** |  | **57** | **157/250** | **95/183** | **25/30** | **85/139** | **40** | **178** |

## Confirmed findings
### TS2RUST-FE4A6A311B-001 — SettingsForms service lifecycle, enumeration, legacy import, and persistence boundary are missing (critical, high confidence)
- Area: `settings`; lane: `settings-service-completion` (large).
- Rust: `rust/crates/settings/settings/src/units/u041a/mod.rs`
- Oracle: `packages/settings/settings/src/index.ts`, `packages/settings/settings/src/types.ts`
- Evidence: Oracle `SettingsForms` is a Cordis `Service` with `configEditor`/`profileContext` injection, close/invalidation handling, config-reload subscription, and loader-settled legacy import at packages/settings/settings/src/index.ts:223-235.
- Evidence: Oracle imports `settings.yaml` by renaming it before section import at packages/settings/settings/src/index.ts:241-258, enumerates live plugin form descriptors and emits revision updates at lines 302-340, and writes through `configEditor.edit` with revision checks at lines 391-423.
- Evidence: Rust u041a implements only in-memory `SettingsDocument` merge/update/mutate behavior at rust/crates/settings/settings/src/units/u041a/mod.rs:447-656 plus a wire view at lines 658-672. Static inspection found no `SettingsForms`, `configure`, `describe`, `importLegacyDocument`, `documentPath`, or `prepareDocument` implementation in that unit.
- User impact: Settings surfaces cannot enumerate live plugin configuration, preserve/import legacy settings, interact with the active profile document, or publish correct revision/document updates through the service contract; edits represented by the in-memory port are not sufficient for product settings behavior.

### TS2RUST-FE4A6A311B-002 — Two divergent public Session surface/tool-history ports coexist in sibling units (critical, high confidence)
- Area: `session-runtime`; lane: `session-surface-unification` (large).
- Rust: `rust/crates/core/session/src/units/u023a/mod.rs`, `rust/crates/core/session/src/units/u023a/surface.rs`, `rust/crates/core/session/src/units/u023a/tool_history.rs`, `rust/crates/core/session/src/units/u023b/mod.rs`, `rust/crates/core/session/src/units/u023b/surface.rs`, `rust/crates/core/session/src/units/u023b/tool_history.rs`
- Oracle: `packages/core/session/src/index.ts`, `packages/core/session/src/surface.ts`, `packages/core/session/src/tool-history.ts`, `packages/core/session/src/types.ts`
- Evidence: u023a claims the full runtime port including surface/tool-history/preparation at rust/crates/core/session/src/units/u023a/mod.rs:1-4 and publicly reexports its own `fold_surface`/`ToolHistoryProjection` at lines 30-35.
- Evidence: u023a/surface.rs explicitly says plugin-owned projection callbacks are outside the unit at lines 3-8 and exposes a standalone `fold_surface` at line 361.
- Evidence: u023b publicly exports a different surface API with `SessionMessageProjection`, shared projection registries, `SurfaceManager`, `derive_event_message`, and `fold_surface` at rust/crates/core/session/src/units/u023b/mod.rs:9-18; the trait is at u023b/surface.rs:43-61 and the richer fold starts at line 899.
- Evidence: u023a/tool_history.rs and u023b/tool_history.rs define same-named but structurally different `ToolHistoryProjection` types over different event/sequence representations (u023a lines 24-41; u023b lines 56-70).
- User impact: Consumers can silently choose incompatible folds of the same durable session log. One path lacks plugin-owned message projection semantics, so image offload or future projection events can produce different model-visible history, tool availability, or validation failures depending on the import path.

### TS2RUST-FE4A6A311B-003 — SessionPreparation unpublished-session lifetime is absent (high, high confidence)
- Area: `session-runtime`; lane: `session-preparation-lifetime` (small).
- Rust: `rust/crates/core/session/src/units/u023a/mod.rs`
- Oracle: `packages/core/session/src/preparation.ts`
- Evidence: Oracle `SessionPreparation` owns one exact unpublished `Session`, supports optional provider release state, and implements idempotent synchronous disposal at packages/core/session/src/preparation.ts:9-45.
- Evidence: Repository-wide static search in the audited Rust crates found no `SessionPreparation` or equivalent preparation type. Rust u023a instead exposes `LiveSession::new` and `SessionStore::register` directly at rust/crates/core/session/src/units/u023a/mod.rs:390-413 and 573-631 without an unpublished/release lifetime object.
- User impact: Provider-owned state attached to an unpublished session can leak or be released at the wrong time during setup/rollback, especially when publication fails after provider resources were prepared.

### TS2RUST-FE4A6A311B-004 — DeepSeek opaque file/attachment identities are erased to plain String aliases (high, high confidence)
- Area: `models-providers`; lane: `deepseek-identity-newtypes` (medium).
- Rust: `rust/crates/llm/llm-deepseek/src/units/u087b/types.rs`, `rust/crates/llm/llm-deepseek/src/units/u087b/upload_index.rs`
- Oracle: `packages/llm/llm-deepseek/src/file-id.ts`, `packages/llm/llm-deepseek/src/upload-index.ts`, `packages/llm/llm-deepseek/src/types.ts`
- Evidence: Oracle defines opaque branded `DeepSeekFileId` and `DeepSeekFileScope` at packages/llm/llm-deepseek/src/file-id.ts:5-27, and upload records carry branded scope/attachment/variant/file identities at packages/llm/llm-deepseek/src/upload-index.ts:12-23.
- Evidence: Rust uses `pub type DeepSeekFileId = String`, `DeepSeekFileScope = String`, `ImageVariantId = String`, `AttachmentId = String`, and `AnonymousUserId = String` at rust/crates/llm/llm-deepseek/src/units/u087b/types.rs:22-26.
- Evidence: Rust upload APIs then accept unbranded `&str` scope/variant values, for example `DeepSeekUploadIndex::get` at rust/crates/llm/llm-deepseek/src/units/u087b/upload_index.rs:258-266 and `remove` at lines 317-322.
- User impact: Compile-time separation between provider file ids, endpoint/credential namespaces, normalized attachment ids, and image variant ids is lost. Integration code can interchange lookalike strings and address the wrong upload cache entry or remote generation without type assistance.

### TS2RUST-FE4A6A311B-005 — Core session header/event contracts collapse precise oracle types into serde_json::Value (high, medium confidence)
- Area: `session-runtime`; lane: `session-vocabulary-type-modeling` (large).
- Rust: `rust/crates/core/session/src/units/u023a/request_header.rs`, `rust/crates/core/session/src/units/u023b/types.rs`
- Oracle: `packages/core/session/src/types.ts`, `packages/core/session/src/request-header.ts`
- Evidence: Oracle `EpochHeader` is precise: `config: LlmCallConfig`, optional adapter defaults, and `tools?: ToolSchema[]` at packages/core/session/src/types.ts:256-263; `canonicalHeader` preserves that type at packages/core/session/src/request-header.ts:17-28.
- Evidence: Rust u023a request-header functions operate on untyped `serde_json::Value`: `canonical_header(header: &Value) -> Value` at rust/crates/core/session/src/units/u023a/request_header.rs:30-49 and `fold_request_header(... Option<Value>)` at lines 72-83.
- Evidence: Rust u023b repeats the erosion in durable vocabulary: `EpochHeader.config` is `Value`, adapter defaults are `Option<Value>`, and tools are `Option<Vec<Value>>` at rust/crates/core/session/src/units/u023b/types.rs:338-342; generic event payloads are `Value` at lines 503-505 and 528.
- Evidence: The hardened skeleton itself emitted 24 type-conversion notes for u023a, including 5 union-erasure and 8 unrepresented-type entries; see skeletons/u023a/type-conversion-notes.json.
- User impact: Malformed request headers, tool schemas, and event payloads can cross typed native boundaries until late runtime validation, increasing the chance of corrupt durable session rows or provider requests and making downstream refactors unable to rely on Rust types.

### TS2RUST-FE4A6A311B-006 — Session statistics pill derivation and rendering did not survive conversion (high, high confidence)
- Area: `conversation-ui`; lane: `chat-stats-pills` (medium).
- Rust: `rust/crates/client/ui-chat/src/units/u115a/view.rs`, `rust/crates/client/ui-core/src/chat/format.rs`
- Oracle: `packages/client/ui-chat/src/client/chat/StatsPills.tsx`
- Evidence: Oracle exports `deriveStats` over legacy chat nodes at packages/client/ui-chat/src/client/chat/StatsPills.tsx:53-84, `formatDuration` at lines 91-99, `cacheHitPercent`/`billedInputTokens` at lines 108-120, and activity/usage pill renderers beginning around lines 181-345.
- Evidence: Rust has only an orphan `WindowStats` and `decode_speed` at rust/crates/client/ui-chat/src/units/u115a/view.rs:1896-1915. Static search across `rust/crates/client/ui-chat/src` found no `derive_stats` and no other use of `WindowStats`/`decode_speed`; only the primitive `format_cache_hit_percent` exists in ui-core.
- Evidence: Locale keys for `stats.dialog.*` were copied in multiple units, but copying strings is not render behavior.
- User impact: The composer/session statistics affordance is absent or dead: users lose whole-log activity timing, TTFT/decode speed, token totals, cache-hit readings, and their dialogs even though localized copy exists.

### TS2RUST-FE4A6A311B-007 — Turn navigator JSX behavior is reduced from a virtualized imperative rail to an unbounded static list (high, high confidence)
- Area: `conversation-ui`; lane: `chat-turn-navigator-parity` (medium).
- Rust: `rust/crates/client/ui-chat/src/units/u115a/view.rs`
- Oracle: `packages/client/ui-chat/src/client/chat/TurnNavigator.tsx`
- Evidence: Oracle declares a fixed-pitch virtual turn rail and `TurnNavigatorHandle` with `activateTurn`/`scrollToTurn` at packages/client/ui-chat/src/client/chat/TurnNavigator.tsx:1-39; virtualizer setup begins at lines 110-120 and imperative scrolling is wired at lines 575-603.
- Evidence: The oracle tracks preview/focus/busy states, pointer interaction, fade insets, resize observation, reduced-motion behavior, and overscan/range extraction.
- Evidence: Rust `navigator` at rust/crates/client/ui-chat/src/units/u115a/view.rs:1460-1535 simply returns empty for fewer than two items and otherwise materializes every item in a fixed-width flex column. There is no virtualization, imperative scroll handle, busy/unloaded mark state, preview/focus behavior, resize/fade logic, or reduced-motion equivalent in this implementation.
- User impact: Long conversations can render excessive rail nodes, fail to keep the active turn centered, and lose keyboard/pointer preview and loading feedback; visual and interaction parity with the oracle rail is not established.

### TS2RUST-FE4A6A311B-008 — Win32 process conversion preserves selected helpers but not the exported FFI/process contract surface (medium, medium confidence)
- Area: `terminal`; lane: `win32-process-contract-parity` (large).
- Rust: `rust/crates/subprocess/win32-process/src/units/u114b/mod.rs`, `rust/crates/subprocess/win32-process/src/units/u114b/windows.rs`
- Oracle: `packages/subprocess/win32-process/src/index.ts`, `packages/subprocess/win32-process/src/ffi.ts`, `packages/subprocess/win32-process/src/control-stdio.ts`, `packages/subprocess/win32-process/src/process.ts`
- Evidence: Oracle public entry exports pointer/binding helpers (`allocPtrSlot`, `decodePtr`, `extendWin32ProcessBindings`, `loadWin32ProcessBindings`, error helpers), process/job operations (`waitForProcessExit`, `pollProcessExit`, `terminateJob`, `probeCurrentTokenJobSupport`), and exact types at packages/subprocess/win32-process/src/index.ts:1-31.
- Evidence: The u114b extraction contains 46 functions and 40 type declarations for the combined win32/terminal unit; declaration-oriented matching in the declared Rust scopes found 35 exported names uncovered (coverage-details.json).
- Evidence: Rust implements useful high-level `#cfg(windows)` types and helpers in rust/crates/subprocess/win32-process/src/units/u114b/mod.rs:1-130 and windows.rs, but does not expose the oracle FFI allocation/binding contract or the same named process-control functions. `TerminalSessionService` is also represented as `TerminalService` in rust/crates/terminal/terminal/src/units/u114b/registry.rs:221-240 rather than the oracle class name.
- User impact: Behavior may exist for common spawn paths, but consumers/tests written against the oracle process-control surface cannot be ported mechanically, and unvalidated differences in handle/job lifecycle semantics can hide behind renamed high-level APIs.

### TS2RUST-FE4A6A311B-009 — Workspace registry is a standalone state machine rather than the oracle service composition (medium, high confidence)
- Area: `workspace`; lane: `workspace-service-integration` (medium).
- Rust: `rust/crates/workspace/workspace/src/units/u036b/mod.rs`
- Oracle: `packages/workspace/workspace/src/index.ts`, `packages/workspace/workspace/src/entity.ts`
- Evidence: The Rust unit states it is deliberately independent of unfinished Cordis/storage migration units at rust/crates/workspace/workspace/src/units/u036b/mod.rs:6-8.
- Evidence: Oracle `WorkspaceRegistry` extends `Service`, statically injects `storageDomain` and `sessionPersistence`, opens the domain in service init, and requires stored persistence before bootstrap at packages/workspace/workspace/src/index.ts:702-767.
- Evidence: Rust exposes traits (`SessionCatalog`, `WorkspaceActivityProvider`, `WorkspacePersistence` at rust/crates/workspace/workspace/src/units/u036b/mod.rs:663-809) and manual constructors/open/start methods at lines 1413-1535, but no drop-in service lifecycle or Cordis event integration in this unit.
- User impact: The domain state machine is comparatively complete, but application composition can accidentally boot without the mandatory persistence dependency or diverge from event ordering/lifecycle cleanup, risking incorrect bootstrap and archive behavior.

### TS2RUST-FE4A6A311B-010 — u115a oracle code is fragmented across neighboring units, obscuring export and JSX coverage (medium, high confidence)
- Area: `conversation-ui`; lane: `chat-u115a-ownership-consolidation` (medium).
- Rust: `rust/crates/client/ui-chat/src/units/u115a/mod.rs`, `rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs`, `rust/crates/client/ui-chat/src/units/u115a/view.rs`, `rust/crates/client/ui-chat/src/units/u116b/assistant.rs`, `rust/crates/client/ui-core/src/chat/format.rs`
- Oracle: `packages/client/ui-chat/src/client/chat/AssistantMarkdown.tsx`, `packages/client/ui-chat/src/client/chat/ChatView.tsx`, `packages/client/ui-chat/src/client/chat/StatsPills.tsx`, `packages/client/ui-chat/src/client/chat/TurnNavigator.tsx`
- Evidence: The six u115a TSX oracle files contain 40 extracted JSX roots and 9 direct exported symbols; declaration-oriented matching in the declared target scope found none of those 9 export names and found 29 component-root names absent (coverage-details.json).
- Evidence: Some behavior is not absent but displaced: `local_path_media_url`, whose oracle is in u115a-owned AssistantMarkdown.tsx, is implemented in rust/crates/client/ui-chat/src/units/u116b/assistant.rs:108-114, while u115a format/projection/model/settings modules are often just reexports of `dsh_client_ui_core` (for example rust/crates/client/ui-chat/src/units/u115a/format.rs:1-3).
- Evidence: This does not prove all behavior is missing, but it means unit-level ownership and coverage evidence do not line up with the migration manifest.
- User impact: Integrated-head validation and future remediation can double-implement or accidentally drop behavior because the manifest owner, reexport layer, shared ui-core implementation, and neighboring u116b implementation do not form one auditable component contract.

## Prioritized remediation lanes
1. **Complete the SettingsForms service contract** (`settings-service-completion`, large): Implement Cordis service lifecycle, live descriptor enumeration/redaction, legacy settings.yaml import, configEditor-backed writes, revision publication, and oracle behavioral fixtures inside the settings lane. Defects: TS2RUST-FE4A6A311B-001.
2. **Unify Session surface/tool-history implementations** (`session-surface-unification`, large): Select one canonical surface/tool-history implementation, remove or quarantine the divergent duplicate, port projection registry semantics, and migrate consumers with parity fixtures. Defects: TS2RUST-FE4A6A311B-002.
3. **Implement preparation lifetime** (`session-preparation-lifetime`, small): Add a Rust SessionPreparation owner with idempotent release/drop semantics and wire publication/rollback call sites. Defects: TS2RUST-FE4A6A311B-003.
4. **Model DeepSeek opaque identities as newtypes** (`deepseek-identity-newtypes`, medium): Replace String aliases and &str boundaries with validated serde-transparent newtypes for file, scope, attachment, variant, and anonymous-user identities in the DeepSeek lane. Defects: TS2RUST-FE4A6A311B-004.
5. **Restore typed session vocabulary** (`session-vocabulary-type-modeling`, large): Model EpochHeader, call config, tool schema references, event payload discriminators, and serde compatibility explicitly instead of public serde_json::Value hotspots. Defects: TS2RUST-FE4A6A311B-005.
6. **Port session statistics pills** (`chat-stats-pills`, medium): Implement deriveStats, billed input/cache-hit calculations, activity/usage pill state, dialogs, formatting, and visual parity checks. Defects: TS2RUST-FE4A6A311B-006.
7. **Port virtual turn navigator behavior** (`chat-turn-navigator-parity`, medium): Implement bounded/virtual rail rendering, active-turn following, imperative scroll/activation, preview/focus/busy/unloaded states, fade geometry, and reduced-motion behavior. Defects: TS2RUST-FE4A6A311B-007.
8. **Close Win32 process contract gaps** (`win32-process-contract-parity`, large): Inventory oracle exports, decide static-windows-sys replacements or compatibility shims, complete process/job/handle control operations, and validate on Windows. Defects: TS2RUST-FE4A6A311B-008.
9. **Wire workspace registry into service composition** (`workspace-service-integration`, medium): Bridge the complete state machine to storageDomain/sessionPersistence lifecycles and Cordis waterfall/parallel events without forking business rules. Defects: TS2RUST-FE4A6A311B-009.
10. **Consolidate chat unit ownership and coverage inventory** (`chat-u115a-ownership-consolidation`, medium): Reconcile u115a/u116b/ui-core ownership, produce a definitive export/JSX mapping, and remove duplicate or misleading reexport layers. Defects: TS2RUST-FE4A6A311B-010.

## Validation notes and limits
- No production files were edited and no cargo check/build/test or broad compilation was run. Evidence comes from the hardened ts2rust-extract.mjs/ts2rust-skeleton.mjs outputs, static declaration matching, ripgrep searches, and exact line inspection.
- The lexical coverage counts are deliberately conservative target-scope declaration matches. They count oracle reexports and do not prove semantic absence because some behavior is displaced into ui-core or neighboring units; defects separate confirmed behavioral gaps from ownership/coverage ambiguity.
- UI JSX counts are structural oracle counts, not a claim that GPUI must preserve React component names. The two high UI defects are based on concrete absent behavior found by static inspection.
- Workspace coverage was comparatively strong at the state-machine level; its reported defect is lifecycle/composition integration rather than missing core ordering/archive logic.
- Terminal coverage includes substantial native Windows implementation; its reported defect is export/contract incompleteness and validation risk, not a claim that no spawn behavior exists.
