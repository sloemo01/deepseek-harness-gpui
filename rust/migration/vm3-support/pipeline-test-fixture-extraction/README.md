# Pipeline test fixture extraction audit

Lane: `pipeline-test-fixture-extraction`  
Rewrite baseline validated: `/Users/devin/repos/deepseek-harness-gpui` at `4e26708c6bbcd74823115e1e50aa333a6556a00e` (`gpui-rust-rewrite`).  
TypeScript oracle inspected: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Headline metrics

- Required domain coverage: **5/5 (100.0%)** — core runtime, model/streaming, plugin lifecycle, persistence/session format, and UI state mapping.
- Fixture extraction result: **15 compact fixtures in 5 JSON files**:
  - core runtime: 2
  - model/streaming: 3
  - plugin lifecycle: 3
  - persistence/session format: 3
  - UI state mapping: 4
- Conversion modes: **7 directly executable (46.7%)**, **8 transliterated (53.3%)**, **0 manual** among extracted fixtures. Manual/oracle-less cases are tracked in `gap-matrix.csv` rather than represented as executable fixtures.
- Selected validation surfaces: **7/7 packages (100.0%) have colocated oracle test files**; those packages contain **94 oracle test files** against **68 assigned source files**.
- Repository-wide assignment scan: **390/414 assigned rows (94.20%) have colocated test files**. Restricted to `packages/*`, **384/397 rows (96.73%) have colocated test files**; **13/397 (3.27%) do not**.
- Across all assignment rows the scan found **2,788 unique colocated oracle test files** for **3,862 assigned source files**. Test-file presence is not behavioral coverage; it is only oracle availability.
- Pipeline automation denominator: **0 fixture emitters** and **0 fixture outputs** in the current bundle/skeleton probe. The only fixture support is the prose instruction at `rust/tools/TS2RUST.md:17`.
- Probe extraction: **7 input implementation files**, **122 top-level declarations**, **5 classes**, **91 class methods**, **4 constructors**, **22 class properties**. Skeleton output contained **24 interfaces, 0 enums, 7 aliases, 60 functions, 0 JSX roots, 0 classes, 0 fixtures**.
- Determinism probe: repeated identical extractor invocations produced different IR SHA-256 hashes (`9f711036...` versus `4bb8313b...`) because `generatedAt` is wall-clock metadata at `rust/tools/ts2rust-extract.mjs:133-138`.

## Commands used

Read-only validation commands, run from `/Users/devin/repos/deepseek-harness-gpui` unless noted:

```sh
git rev-parse HEAD
node rust/tools/ts2rust-extract.mjs \
  --root /Users/devin/repos/deepseek-harness \
  --out /tmp/vm3-ts2rust-probe/a/ir.json \
  packages/core/agent-loop/src/index.ts \
  packages/core/scope/src/index.ts \
  packages/llm/llm/src/assistant-stream.ts \
  packages/session/session-format-v3-to-v4/src/index.ts \
  packages/session/session-persistence-jsonl/src/index.ts \
  packages/client/store/src/index.ts \
  packages/client/ui-session-status/src/client/model.ts
# repeated with --out /tmp/vm3-ts2rust-probe/b/ir.json
node rust/tools/ts2rust-skeleton.mjs \
  --ir /tmp/vm3-ts2rust-probe/a/ir.json \
  --out /tmp/vm3-ts2rust-probe/a/skeleton
shasum -a 256 /tmp/vm3-ts2rust-probe/a/ir.json /tmp/vm3-ts2rust-probe/b/ir.json
grep -RInE 'vitest|fixture|expect\(|it\.each|test\(' \
  rust/tools/TS2RUST.md rust/tools/ts2rust-extract.mjs \
  rust/tools/ts2rust-skeleton.mjs rust/tools/ts2rust_bundle.py
```

Additional read-only Python scans counted assignment rows, colocated `tests/**/*.{spec,test}.{ts,tsx}` files, declaration kinds in the probe IR, and skeleton index counts. No production implementation files, crate manifests, ownership files, lane files, or `rust/tools` files were modified. Temporary probe output was confined to `/tmp/vm3-ts2rust-probe`.

## Fixture inventory

Fixture JSON files are under `fixtures/`:

- `core-runtime.agent-loop.fixtures.json` — fixed deterministic instances of the FIFO/turn invariants in `packages/core/agent-loop/tests/properties.spec.ts:113-196`; target `rust/crates/core/agent-loop/src/units/u029a`.
- `model-streaming.assistant-stream.fixtures.json` — exact stream compaction/expansion, visibility classification, and packed-run timing oracles in `packages/llm/llm/tests/assistant-stream.spec.ts:24-369`; target `rust/crates/llm/llm/src/units/u085a`.
- `plugin-lifecycle.scope.fixtures.json` — exact disposal ordering, scoped routing, and parent-chain cycle invariants in `packages/core/scope/tests/scope.spec.ts:74-171`; target `rust/crates/core/scope/src/units/u041a`.
- `persistence-session-format.fixtures.json` — exact generation filename, path escaping, and canonical V4 migration invariants in `packages/session/session-persistence-jsonl/tests/jsonl.spec.ts:380-439` and `packages/session/session-format-v3-to-v4/tests/canonical.spec.ts:41-57`; targets `rust/crates/session/session-persistence-jsonl/src/units/u020a` and `rust/crates/session/session-format-v3-to-v4/src/units/u034b`.
- `ui-state-mapping.fixtures.json` — snapshot-store structural sharing, shallow equality, and session read-model command/concurrency mappings in `packages/client/store/tests/store.client.spec.ts:18-294` and `packages/client/ui-session-status/tests/model.client.spec.ts:25-69`; targets `rust/crates/client/store/src/units/u139b` and `rust/crates/client/ui-session-status/src/units/u145c`.

Each fixture includes oracle path, oracle line range, behavior, compact input, expected evidence, target crate/unit surface, conversion mode, determinism notes, and extraction notes.

## Principal findings

1. **No deterministic fixture pipeline exists.** `rust/tools/TS2RUST.md:17` tells lanes to extract behavior fixtures, but the extractor, skeleton renderer, and bundler have no Vitest/expect model, no fixture schema, no fixture output, and no validation comparison loop. `rust/tools/ts2rust_bundle.py:62-70` records only IR and skeleton artifacts.
2. **The IR is not byte deterministic.** `generatedAt` at `rust/tools/ts2rust-extract.mjs:136` changes every run; the two probe hashes differed despite identical inputs.
3. **Variable statements are misclassified.** In the probe, 13 variable statements appeared as `FirstStatement` because TypeScript enum reverse lookup returns the first alias (`rust/tools/ts2rust-extract.mjs:23`). None was labeled `VariableStatement`.
4. **Stateful class surfaces are extracted but not rendered.** The probe IR contained `AgentLoop`, `AssistantStreamAccumulator`, `JsonlSessionPersistence`, `SessionReadModel`, and `FactoryOwnership` (5 classes), but `rust/tools/ts2rust-skeleton.mjs:114-127` renders only interfaces/enums/aliases/functions.
5. **Important semantic conversion risks remain silent.** `number` becomes `f64` at `rust/tools/ts2rust-skeleton.mjs:37`, conflicting with safe-integer sequence/time/turn contracts; branded/opaque ids are not modeled as Rust newtypes; `.ts` files are treated as TSX by content sniffing at `rust/tools/ts2rust-extract.mjs:101`.
6. **Oracle availability is good but not universal.** 384/397 assigned `packages/*` rows (96.73%) have colocated test files. High-impact exceptions include `vendor/cordis` (no colocated tests for the lifecycle runtime itself) and `packages/core/tool-executor-native` (no colocated test file).

See `coverage-report.json` for machine-readable evidence and `gap-matrix.csv`/`gap-matrix.json` for severity-ranked gaps. See `patch-recommendations.md` for proposed pipeline patches.
