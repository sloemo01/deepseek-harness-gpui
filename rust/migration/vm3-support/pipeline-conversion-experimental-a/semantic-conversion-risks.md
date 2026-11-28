# Semantic conversion risks — lane `experimental-a`

These risks remain even when extraction succeeds because TypeScript/React semantics do not map one-to-one to Rust/GPUI. Counts from the validation scan are included where useful; exact pipeline gaps are in `unhandled-constructs.json`.

## R1-branded-opaque-identity — critical

- **Source evidence:** `packages/util/brand/src/index.ts:15-21`; `packages/experimental/cua/src/application-types.ts:2-5`; `packages/experimental/cua/src/application-access.ts:14-17`
- **Risk:** TypeScript brands are compile-time intersections over strings/numbers, while zod transforms validate and then cast values. The skeleton turns Branded into meaningless concatenated aliases, so cross-boundary identifiers can lose admission invariants.
- **Required conversion:** Use Rust newtypes or validated string types with serde transparent representation plus constructors/parsers preserving digest/shape checks.
- **Oracle evidence:** packages/util/brand/tests/brand.spec.ts; packages/experimental/cua/tests/access.spec.ts

## R2-wire-discriminated-unions — critical

- **Source evidence:** `packages/experimental/webworker-runtime/src/transport/frames.ts:58-66`; `packages/experimental/webworker-runtime/src/transport/frames.ts:144-155`; `packages/experimental/webworker-runtime/src/transport/frames.ts:161-207`
- **Risk:** postMessage frames are discriminated object unions with byte/stream payload variants and manual hostile-input validation. Concatenated aliases cannot represent them and serde defaults would not reproduce validation errors or header normalization.
- **Required conversion:** Internally/adjacently tagged Rust enums plus explicit validation at the worker boundary; preserve ArrayBuffer/Blob/stream distinctions as byte/stream channel types.
- **Oracle evidence:** packages/experimental/webworker-runtime/tests/protocol.spec.ts and transport/frame-focused specs listed in oracle-fixture-plan.json

## R3-async-streams-and-cancellation — critical

- **Source evidence:** `packages/experimental/api-speech-to-text/src/index.ts:53-56`; `packages/experimental/client-ui-forge/src/lenses.ts:89-105`; `packages/experimental/browser-use-runtime/src/index.ts:99-160`
- **Risk:** Async generators, AbortSignal composition, Promise queues, Promise.withResolvers and allSettled encode exact stream completion/cancellation/disposal order. rustType unwraps Promise and has no stream abstraction.
- **Required conversion:** Use explicit async stream types, cancellation tokens, owned task queues and settlement witnesses; do not model these as synchronous Vec/Option values.
- **Oracle evidence:** packages/experimental/browser-use-runtime/tests/*.spec.ts; client-ui-forge lens/state specs

## R4-class-lifecycle-and-plugin-effects — critical

- **Source evidence:** `packages/experimental/cua/src/application-access.ts:41-63`; `packages/experimental/cua/src/application-access.ts:88-107`; `packages/experimental/browser-use-runtime/src/index.ts:70-211`
- **Risk:** Constructors register ctx.effect disposal; classes own maps/sets/abort controllers and asynchronous quiescence. Skeletons omit classes entirely, deleting these lifecycle effects rather than mistranslating them.
- **Required conversion:** Translate ownership into explicit Rust structs with Drop/async close equivalents, registration disposers and tests proving no orphan work.
- **Oracle evidence:** dispose/cancellation/lifecycle specs in browser-use-runtime, cua, inspector and liveshare

## R5-remote-decorators-and-module-augmentation — critical

- **Source evidence:** `packages/experimental/api-speech-to-text/src/index.ts:12-17`; `packages/experimental/api-speech-to-text/src/index.ts:43-56`; `packages/experimental/api-speech-to-text/src/index.ts:88-109`
- **Risk:** @Remote exposure and stream mode are annotations, while declare module augments Context and RemoteErrorDetailsMap. Decorators and augmentation structure are not represented in the IR, so wire-visible methods and typed errors can vanish.
- **Required conversion:** Represent remote service registration explicitly in Rust wiring and wire error enums/details, independent of TypeScript decorator/module-merge syntax.
- **Oracle evidence:** packages/experimental/api-speech-to-text/tests/controller.spec.ts and loader/composition tests

## R6-zod-runtime-validation-and-serde-shape — high

- **Source evidence:** `packages/experimental/cua/src/application-access.ts:14-17`; `packages/experimental/api-speech-to-text/src/index.ts:30-33`; `packages/experimental/webworker-runtime/src/transport/frames.ts:161-207`
- **Risk:** Runtime schemas perform min/default/regex/transform validation; serde derive is shape translation only. Zod schema constants are variable initializers omitted from skeletons.
- **Required conversion:** Separate validated request/spec types from raw serde wire types; implement defaults/ranges/canonicalization exactly.
- **Oracle evidence:** provider/config/body/protocol validation specs identified in oracle-fixture-plan.json

## R7-process-and-worker-boundaries — high

- **Source evidence:** `packages/test-support/session-snapshot/src/launcher.ts:1-20`; `packages/experimental/speech-to-text-sensevoice/src/worker.ts`; `packages/experimental/cua-macos/native/build_app.py`
- **Risk:** Lane behavior crosses child processes, workers, postMessage, native helpers and JSON-RPC stdio. TypeScript process ownership and teardown do not map mechanically to Rust async tasks.
- **Required conversion:** Model process ownership, stdio framing, cancellation and teardown as explicit Rust runtime resources; carry native helper assets rather than dropping them.
- **Oracle evidence:** session-snapshot launcher/suite fixtures, speech-to-text worker tests, cua-macos protocol/e2e tests

## R8-persistence-and-session-fixture-formats — high

- **Source evidence:** `packages/test-support/session-snapshot/src/session-files.ts:1-38`; `packages/test-support/session-snapshot/src/identity.ts:1-29`; `packages/test-support/session-snapshot/src/workspace.ts:1-35`
- **Risk:** Recorded sessions use canonical jsonl generation filenames, deterministic redaction, binary/text/symlink workspace representation and trailing newline behavior. Type aliases and object shapes alone do not preserve these invariants.
- **Required conversion:** Implement exact canonicalization/redaction and golden-file behavior before relying on Rust snapshot output.
- **Oracle evidence:** packages/test-support/session-snapshot/tests/manifest.spec.ts, storage-policy.spec.ts, normalize.spec.ts and fixtures/suite/*

## R9-jsx-render-localization-assets — high

- **Source evidence:** `packages/experimental/client-ui-forge/src/client/Forge.module.css`; `packages/experimental/timeline/src/client/timeline.css`; `packages/experimental/client-ui-voice-input/src/client/VoiceInput.module.css`
- **Risk:** 194 JSX roots preserve tree shape/props, but 29 CSS files (including 42,175-byte timeline.css) are absent. Localization copy is routed through typed dictionaries and cannot be recreated from JSX text alone.
- **Required conversion:** Port render structure, style rules, class-state mapping and locale keys together; add visual/behavioral tests per component.
- **Oracle evidence:** *.client.spec.tsx and locales.client.spec.ts files in client-ui packages

## R10-error-typing-and-aggregation — high

- **Source evidence:** `packages/experimental/api-speech-to-text/src/index.ts:93-109`; `packages/experimental/cua/src/application-access.ts:101-107`; `packages/experimental/client-ui-forge/src/lenses.ts:12-19`
- **Risk:** RemoteError codes/details, named Error subclasses, cause chains and AggregateError cleanup semantics are user/wire-visible. serde_json::Value or anyhow-style erasure would lose exact behavior.
- **Required conversion:** Define coded error enums/structs and preserve aggregation/cause behavior at each boundary.
- **Oracle evidence:** controller/provider error-path specs and cleanup/disposal specs

## Pattern-scan totals

| Category | Matching lines | Files |
|---|---:|---:|
| `branded_opaque_types` | 13 | 6 |
| `schema_validation_and_serde` | 452 | 121 |
| `async_streams_cancellation` | 447 | 88 |
| `class_lifecycle_disposal` | 446 | 127 |
| `plugin_registration_effects` | 196 | 54 |
| `typed_errors` | 233 | 57 |
| `event_module_merging` | 128 | 54 |
| `persistence_format` | 54 | 14 |
| `process_wire_boundary` | 316 | 84 |
| `localization_assets` | 917 | 94 |

The scan counts matching source lines in the 421 extracted files and is a triage signal, not a proof of completeness.
