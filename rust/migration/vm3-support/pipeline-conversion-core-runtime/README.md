# TS2RUST conversion-quality report — `core-runtime`

## Scope and provenance

- Rewrite baseline: `gpui-rust-rewrite` at `4e26708c6bbcd74823115e1e50aa333a6556a00e`.
- Oracle checkout: `/Users/devin/repos/deepseek-harness`.
- Assignment source: `/Users/devin/repos/deepseek-harness-gpui/rust/migration/lanes.json`, lane `core-runtime` (105 packages, 67 target unit ids, declared 92562 LOC).
- Pipeline command run from `/Users/devin/repos/deepseek-harness-gpui`:
  `python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane core-runtime --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-core-runtime`
- Result: exit 0; `489` manifest files, `489` IR files, `800` interfaces, `1` enum, `420` aliases, `1719` rendered functions, `5` JSX roots. Full log: `pipeline-run.log`.

## Executive finding

The pipeline is semantically deterministic apart from a wall-clock IR timestamp and successfully extracts **489/490 assigned unique files (99.80%)**, but the generated skeleton is **not yet a reliable conversion-quality oracle**. It nominally renders every top-level function declaration, yet top-level functions are only **1719/3109 (55.29%)** of the exact immediate callable surface (implemented top-level functions, implemented class methods/constructors/accessors, and direct top-level function-valued variables). Across **all 5361 implemented function-like AST sites**, including object-literal methods and nested callbacks, coverage is only **32.06%**. Type output is especially lossy: **4282/11867 annotation sites (36.08%)** carry at least one union, intersection, function type, utility type, branded/opaque type, promise/stream, inline object, type operator, missing inference, type predicate/assertion, runtime builtin, `never`, or precision-sensitive numeric feature; those features occur 5498 times in total.

The single missing assigned file is `packages/session/message-quotes/src/client/QuoteSelection.module.css`, filtered by `rust/tools/ts2rust_bundle.py:50`; no `.ts/.tsx/.js/.mjs` input failed extraction, and the compiler-AST inventory reported zero parse diagnostics.

Determinism validation: a repeated run produced byte-identical `types.generated.rs`, `functions.generated.rs`, `components.generated.jsxmap`, and `skeleton-index.json`, and IR content identical after removing `generatedAt`; however raw `ts2rust-ir.json` bytes differ because `rust/tools/ts2rust-extract.mjs:136` writes wall-clock `generatedAt`. See `determinism-check.json`.

## Exact coverage metrics

| Metric | Count / ratio | Percent |
|---|---:|---:|
| Assigned unique files | 490 | 100% |
| Extracted IR files | 489/490 | 99.80% |
| Missing assigned files | 1 | 0.20% |
| Source lines / bytes (assigned existing files) | 92562 / 4060874 | — |
| Imports / raw export entries | 2405 / 2111 | — |
| Interfaces / enums / aliases in IR | 800 / 1 / 420 | — |
| Top-level function declarations rendered | 1719/1719 | 100% |
| Callable surface represented | 1719/3109 | 55.29% |
| Classes omitted from skeleton | 207 | — |
| Implemented class callable members omitted | 1380 (1408 raw IR members including non-implemented declarations) | — |
| Direct function-valued top-level variables omitted | 10 | — |
| Object-literal methods omitted as first-class functions | 120 | — |
| All implementation function-like sites represented | 1719/5361 | 32.06% |
| Variable statements/constants omitted | 904 statements, 906 declarations | — |
| Interface method/index members dropped | 214/2 | — |
| Module declarations / re-exports / export assignments unrendered | 125 / 239 / 62 | — |

## Largest conversion surfaces by source lines

| Package | Crate | Unit | Lines | Files extracted/assigned | Callable coverage |
|---|---|---|---:|---:|---:|
| `packages/session/session-persistence-jsonl` | `dsh-session-session-persistence-jsonl` | `u020a` | 5244 | 14/14 | 42.45% |
| `packages/subagent/subagent` | `dsh-subagent-subagent` | `u021a` | 5106 | 22/22 | 42.96% |
| `packages/core/tools` | `dsh-core-tools` | `u022a` | 3811 | 11/11 | 50.48% |
| `packages/core/session` | `dsh-core-session` | `u023a` | 3786 | 13/13 | 53.66% |
| `packages/schedule/schedule` | `dsh-schedule-schedule` | `u024a` | 3584 | 9/9 | 59.85% |
| `packages/session/session-format-v0-to-v1` | `dsh-session-session-format-v0-to-v1` | `u025a` | 2892 | 11/11 | 96.33% |
| `packages/session-query/session-query` | `dsh-session-query-session-query` | `u026b` | 2285 | 13/13 | 59.09% |
| `packages/session/session-persistence-sqlite` | `dsh-session-session-persistence-sqlite` | `u027b` | 2219 | 10/10 | 21.74% |
| `packages/context/agent-instructions` | `dsh-context-agent-instructions` | `u028b` | 2114 | 6/6 | 100.00% |
| `packages/core/agent-loop` | `dsh-core-agent-loop` | `u029a` | 2066 | 7/7 | 14.29% |
| `packages/session-query/session-log-export` | `dsh-session-query-session-log-export` | `u030b` | 2020 | 11/11 | 74.29% |
| `packages/core/agent` | `dsh-core-agent` | `u031b` | 1817 | 9/9 | 32.56% |

## Lowest callable-skeleton coverage

This exact ratio uses implemented top-level function declarations, implemented class callable members, and direct top-level function-valued variables as denominator. It intentionally excludes object-literal methods and nested callbacks; lane-wide coverage across all implementation function-like sites is lower.

| Package | Unit | Rendered functions | Callable surface | Coverage |
|---|---|---:|---:|---:|
| `packages/session/working-directory` | `u030c` | 0 | 10 | 0.00% |
| `packages/workspace/workspace` | `u036b` | 4 | 59 | 6.78% |
| `packages/session/session-projection` | `u038a` | 2 | 23 | 8.70% |
| `packages/jobs/jobs-local` | `u039c` | 4 | 44 | 9.09% |
| `packages/storage/storage` | `u034c` | 1 | 9 | 11.11% |
| `packages/core/agent-loop` | `u029a` | 11 | 77 | 14.29% |
| `packages/plan/plan-mode` | `u032b` | 2 | 13 | 15.38% |
| `packages/storage/storage-domain` | `u032c` | 5 | 30 | 16.67% |
| `packages/session/session-persistence-sqlite` | `u027b` | 25 | 115 | 21.74% |
| `packages/storage/storage-sqlite` | `u028c` | 5 | 23 | 21.74% |
| `packages/telemetry/otel` | `u040c` | 5 | 22 | 22.73% |
| `packages/connector/cli-account` | `u028a` | 8 | 33 | 24.24% |

## Objective gap categories

1. **Extractor coverage gaps** — one assigned non-TypeScript asset is filtered silently; exported variable statements lose their exported names (`rust/tools/ts2rust-extract.mjs:127`); IR line metadata is inflated by 489 total lines because `split('\n').length` counts terminal empty lines (`rust/tools/ts2rust-extract.mjs:103`).
2. **Skeleton/rendering gaps** — classes, variable constants/arrow functions, module declarations, re-exports, interface methods/index signatures, and generic type parameters are not rendered. Flat generated files also contain 79 duplicate function identifiers and 24 duplicate type identifiers (for example `apply` occurs 60 times).
3. **Semantic conversion risks** — see `semantic-conversion-risks.md`; critical densities are in persistence formats/migrations, plugin effects, event maps, process/wire boundaries, async/cancellation, branded identities and exact serde shapes.
4. **Missing oracle evidence in pipeline output** — generated artifacts contain no test/fixture manifest. The oracle checkout has 566 lane-local test artifacts (451 unit specs, 34 e2e files) across 104 packages plus 2254 files in 369 recorded cases under `snapshots/`; see `oracle-fixture-plan.json`. One lane package currently has no lane-local test artifacts: `packages/core/tool-executor-native`.

## Artifact guide

- `conversion-quality.json` — full machine-readable aggregate and per-package metrics.
- `crate-unit-coverage.csv` — one row per package/target scope.
- `unhandled-constructs.json` — severity-ranked gaps with exact pipeline/source evidence.
- `semantic-conversion-risks.md` — concrete semantic risk register with source citations.
- `oracle-fixture-plan.json` — compact reusable TypeScript oracle/snapshot evidence plan.
- `determinism-check.json` — repeated-run byte/normalized equality evidence.
- `pipeline-strengthening-proposals.md` — ordered validation-only proposals; `rust/tools` was not edited.
- `analyze_conversion_quality.py` and `ast-inventory.mjs` — reproducible analyzers used for all counts in this report.
- `pipeline-run.log` — exact stdout/stderr from the validation run.

No full IR or generated skeleton content is copied into this artifact directory.
