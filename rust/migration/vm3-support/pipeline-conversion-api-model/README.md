# TS2RUST conversion-quality report — lane `api-model`

## Verdict

**Status: `complete-with-gaps`.** The deterministic bundle ran end to end at the required rewrite baseline `4e26708c6b` and extracted every assigned file, but the generated skeleton is not yet a reliable conversion-quality gate for this lane. File extraction coverage is **343/343 (100.00%)**, while callable rendering coverage is only **1,134/2,714 (41.78%)** once extracted class callable members and direct function-valued constants are included. The largest gaps are class lifecycle rendering, Cordis module augmentation, constants/zod schemas, complex type algebra, and oracle execution.

This report validates the pipeline only. It does not migrate implementation code and does not inspect or edit `rust/crates` or `src/units`.

## Inputs and command

- Lane assignment: `/Users/devin/repos/deepseek-harness-gpui/rust/migration/lanes.json` (`api-model` starts at lines 4-10; package/file assignments were parsed programmatically).
- Rewrite baseline observed: `4e26708c6bbcd74823115e1e50aa333a6556a00e` (`git -C /Users/devin/repos/deepseek-harness-gpui rev-parse HEAD`).
- TypeScript oracle root: `/Users/devin/repos/deepseek-harness`.
- Extractor TypeScript resolution: `rust/tools/ts2rust-extract.mjs:12-15` uses `createRequire` rooted at the oracle `package.json`; no `node_modules/typescript` symlink existed or was used.
- Required command, run with cwd `/Users/devin/repos/deepseek-harness-gpui`:

```sh
python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane api-model --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-api-model
```

Observed output:

```text
wrote /tmp/ts2rust-validation-api-model/ts2rust-ir.json: 343 files
wrote /tmp/ts2rust-validation-api-model: 802 interfaces, 0 enums, 385 aliases, 1134 functions, 0 jsx roots
wrote /tmp/ts2rust-validation-api-model: 343 source files
```

## Aggregate coverage

| Metric | Count / ratio | Percent |
|---|---:|---:|
| Packages/crates/target scopes | 53 / 53 / 53 | 100.00% assignment parse |
| Assigned files | 343 | denominator |
| Manifest files | 343/343 | 100.00% |
| IR extracted files | 343/343 | 100.00% |
| Missing in manifest / IR | 0 / 0 | 0.00% |
| Extraction failures (missing files after successful run) | 0/343 | 0.00% |
| Declared lane LOC vs IR line count | 72,950 vs 73,293 | +343 |
| Source bytes | 3,125,261 | — |
| Imports / export entries | 1,765 / 1,715 | — |
| Interfaces | 802 | rendered as 802 structs |
| Type aliases | 385 | 346 aliases + 39 literal-union enums |
| Top-level functions | 1,134/1,134 | 100.00% signature rendering |
| Classes | 193 | 0 rendered as class/state machines |
| Class callable members | 1,567 | 0 rendered |
| Variable statements | 535 | 0 rendered |
| Direct function-valued variable initializers | 13 | 0 rendered |
| Zod schema variables | 86 | 0 rendered |
| Module augmentation declarations | 83 | 0 structurally rendered |
| Re-export declarations / default exports | 279 / 46 | no API graph rendering |
| Callable units represented in skeleton | 1,134/2,714 | 41.78% |
| Obvious omitted top-level statements | 1,136 | classes + variables + modules + export surface |
| TSX files / JSX roots | 0 / 0 | not applicable to this lane |

The +343 line delta is explained exactly by `source.split('\n').length` at `rust/tools/ts2rust-extract.mjs:103`: each trailing newline creates an extra empty final fragment. It is not missing source content.

## Generated skeleton inventory and validity signals

`types.generated.rs` contained 802 `pub struct`, 346 `pub type`, 39 `pub enum`, and 132 `serde_json::Value` occurrences. `functions.generated.rs` contained 1,007 sync functions, 127 async functions, 273 `serde_json::Value` occurrences, and exactly 1,134 `todo!("port exact TypeScript body from migration IR")` bodies. `components.generated.jsxmap` was only the 82-byte header because the lane has no JSX.

Representative compact evidence retained in `conversion-quality.json`:

- `types.generated.rs:85`: `pub type SignInAttemptId = Branded;` from `packages/account/deepseek-account/src/types.ts` — branded type erased.
- `types.generated.rs:9499`: `RemoteAccessResource` collapsed into `ReadonlyKindGlobalKindInTypertResourceKindReadonlyKindKindReadonlyIdTypertResourceId` from `packages/typert/protocol/src/remote-access.ts` — mapped/indexed type mangled.
- `functions.generated.rs:564`: `connection: Pick` from `packages/api/gateway/src/client/remote-stream.ts` — generic `Pick<ConnectionHandle, 'generation'>` erased.
- `functions.generated.rs:3972`: `-> AsyncGenerator` from `packages/llm/llm-deepseek/src/sse.ts` — generic item type and stream semantics erased.
- `types.generated.rs` repeats `pub struct Config` at lines 7, 761, 1107, 2060, 2906 and beyond.
- `functions.generated.rs` repeats `apply` at lines 240, 420, 888, 924 and 1026.

No generated IR or generated skeleton is copied into this artifact directory.

## Determinism check

The same bundle command was run a second time to `/tmp/ts2rust-validation-api-model-repeat`. `bundle-manifest.json`, `types.generated.rs`, `functions.generated.rs`, `components.generated.jsxmap`, and `skeleton-index.json` were byte-identical. `ts2rust-ir.json` differed byte-for-byte only because `generatedAt` is `new Date().toISOString()` at `rust/tools/ts2rust-extract.mjs:133-138`; after removing `generatedAt`, the parsed IR documents were exactly equal. Thus the semantic extraction is deterministic for this input, but the IR artifact is not byte deterministic despite the deterministic-pipeline requirement in `rust/tools/TS2RUST.md:20`.

## Highest-risk extraction/rendering gaps

Severity-ranked details and exact evidence are in `unhandled-constructs.json`.

1. **Critical — classes:** 193 classes and 1,567 constructors/methods/accessors are extracted but never rendered. Examples begin at `packages/account/deepseek-account/src/index.ts:105` and `packages/api/gateway/src/client/remote-stream.ts:42`.
2. **Critical — module augmentation:** 83 `declare module` bodies are opaque raw text and absent from both skeletons. Examples: `packages/account/deepseek-account/src/index.ts:22-29`, `packages/account/deepseek-account/src/types.ts:101-111`.
3. **High — variable statements/constants:** 535 top-level variable statements, including 86 zod schema variables, are labelled `FirstStatement` and none are rendered. The label arises because `ts.SyntaxKind` aliases `VariableStatement`/`FirstStatement` at `rust/tools/ts2rust-extract.mjs:23`; the renderer checks `VariableStatement` at `rust/tools/ts2rust-skeleton.mjs:99-107`.
4. **High — interface methods:** 198 of 2,793 interface members (7.09%) are methods/call signatures rather than properties and are dropped by `renderInterface` (`rust/tools/ts2rust-skeleton.mjs:59-66`). Examples: `packages/account/deepseek-account/src/types.ts:118-130`.
5. **High — generics/type algebra:** 119 declarations use type parameters; 325/385 aliases (84.42%) hit at least one complex-type category. Examples: `packages/api/gateway/src/client/journal-stream.ts:17` and `packages/typert/protocol/src/remote-access.ts:27-31`.
6. **High — flattened names:** 15 duplicate type names and 20 duplicate snake-case function names were detected across the flattened files.
7. **Medium — numeric fidelity/Rust keywords:** 723 extracted `number` type occurrences all map toward `f64` under `rust/tools/ts2rust-skeleton.mjs:36-38`; 76 member/parameter names are Rust keywords (notably `type` wire discriminants).
8. **Medium — API surface:** 279 re-export declarations and 46 default exports are raw declarations only; no package export graph is generated.
9. **Medium — auditability:** no parse diagnostics, source spans, input hash, or per-file error records are emitted.

## Package hot spots

Full rows are in `crate-unit-coverage.csv` (53 data rows). Largest callable workloads:

| Package | Crate / target scope | Files | IR lines | Callable units | Callable render coverage |
|---|---|---:|---:|---:|---:|
| `packages/api/session-controller` | `dsh-api-session-controller` / `rust/crates/api/session-controller/src/units/u002` | 45 | 9,747 | 373 | 19.57% |
| `packages/typert/generator` | `dsh-typert-generator` / `rust/crates/typert/generator/src/units/u086a` | 12 | 7,610 | 293 | 44.71% |
| `packages/api/gateway` | `dsh-api-gateway` / `rust/crates/api/gateway/src/units/u001` | 13 | 5,757 | 260 | 32.31% |
| `packages/api/terminal-controller` | `dsh-api-terminal-controller` / `rust/crates/api/terminal-controller/src/units/u004a` | 17 | 2,881 | 176 | 10.23% |
| `packages/llm/llm` | `dsh-llm-llm` / `rust/crates/llm/llm/src/units/u085a` | 13 | 4,269 | 147 | 63.27% |
| `packages/llm/llm-deepseek` | `dsh-llm-llm-deepseek` / `rust/crates/llm/llm-deepseek/src/units/u087a` | 29 | 3,925 | 148 | 62.84% |

`packages/api/remotes` is a different kind of hot spot: only 5 files but 77 obvious omissions, dominated by 70 re-export declarations. Omission counts therefore measure API-surface scaffolding as well as behavior.

## Semantic conversion risks

See `semantic-conversion-risks.md` for the full register. The lane is dominated by wire protocols, service lifecycles, streams, event maps, durable projections and error typing. The risk scan found:

- branded/opaque types: 113 lexical hits in 56 files;
- zod/schemastery validation shapes: 510 hits in 73 files;
- async streams/generators: 379 hits in 66 files;
- lifecycle/disposal: 215 hits in 88 files;
- plugin registration effects: 213 hits in 71 files;
- error typing: 756 hits in 120 files;
- event maps/module augmentation: 93 hits in 65 files;
- persistence/projection formats: 37 hits in 17 files;
- narrowed process/wire boundary operations: 113 hits in 35 files;
- localization/assets: 32 hits in 12 files;
- JSX/render behavior: 0 hits, 0 TSX files, 0 IR JSX roots.

Lexical counts are upper-bound pattern hits, not semantic proof; the register pairs them with exact source evidence.

## Oracle and fixture evidence

`oracle-fixture-plan.json` identifies **321 spec files, 10 e2e files, and 56 support files across all 53 packages**. Every package has at least one test/support file. Priority reusable groups are:

1. wire protocol/serialization (`packages/acp/acp/tests/codec.spec.ts`, `packages/api/workspace-files/tests/binary-rpc.spec.ts`, `packages/sdk/protocol/tests/transport.spec.ts`, `packages/typert/protocol/tests/protocol.spec.ts`);
2. streaming/backpressure (`packages/api/gateway/tests/echo-stream.host.spec.ts`, `packages/api/session-controller/tests/assistant-stream.client.spec.ts`, `packages/llm/llm/tests/assistant-stream.spec.ts`);
3. projection persistence (`packages/interaction/action-cards/tests/projection.spec.ts`, `packages/interaction/user-approval/tests/projection.spec.ts`, `packages/llm/token-meter/tests/token-usage-projection.spec.ts`);
4. process/worker boundaries (`packages/host/directory-picker-native/tests/built-worker.e2e.ts`, `packages/typert/protocol/tests/built-runtime.e2e.ts`);
5. recorded/session SDK oracles (`snapshots/acp/acp.snapshot.ts`, `snapshots/sdk/sdk.snapshot.ts`, `snapshots/session/headless.snapshot.ts`, `python/sdk/tests/expected/cot-translation-projection.json`).

The pipeline itself executes none of these oracles and emits no test-to-IR mapping. That is the largest validation gap after structural rendering coverage.

## Strengthening recommendations

1. Emit a stable IR: remove wall-clock `generatedAt` or isolate it from content; add input file hashes, tool version, TypeScript version, parse diagnostics and source spans.
2. Parse `declare module` bodies structurally, including `Context`, `Events`, `SessionEventMap` and `RemoteErrorDetailsMap` augmentation members.
3. Render or index classes, constructors, methods, properties, heritage, static injection/config, disposal effects, and object-literal plugin definitions per crate/unit.
4. Treat `FirstStatement` explicitly as TypeScript `VariableStatement`; extract constants, zod schemas and direct arrow/function values instead of dropping them.
5. Preserve export graphs (`export type *`, named re-exports, default exports) and produce per-package/per-target-scope skeleton modules rather than one flattened file.
6. Preserve type parameters/constraints and represent unions, intersections, mapped types, conditional types, indexed access, `keyof`, branded types, integer-like numbers, async iterables and utility types explicitly or as typed `unsupported` nodes.
7. Mark unsupported type conversions in the IR/index instead of silently producing names such as `Pick`, `Void`, `Branded`, or mangled composite identifiers.
8. Add a skeleton compile/lint smoke only after namespacing collisions are fixed; currently duplicate `Config`/`apply` names make compilation a misleading gate.
9. Generate a compact oracle matrix from the fixture plan and require behavioral comparisons before accepting any high-risk semantic conversion.

## Artifact inventory

- `analyze_conversion_quality.py` — reproducible analysis script used to generate the metrics.
- `conversion-quality.json` — aggregate and per-package machine metrics, targeted snippets, determinism evidence.
- `crate-unit-coverage.csv` — 53 rows, one per package/crate/target scope.
- `unhandled-constructs.json` — severity-ranked extraction/rendering gaps.
- `semantic-conversion-risks.md` — semantic risk register tied to exact source paths.
- `oracle-fixture-plan.json` — compact reusable test/oracle plan.
- `structured-output.json` — final structured result.

Temporary generated output under `/tmp/ts2rust-validation-api-model` and `/tmp/ts2rust-validation-api-model-repeat` is validation scratch only and is removed after artifact generation.
