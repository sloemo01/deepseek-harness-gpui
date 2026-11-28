# TS2RUST conversion-quality report — lane `experimental-a`

Validation baseline: rewrite checkout `4e26708c6bbcd74823115e1e50aa333a6556a00e` (`gpui-rust-rewrite` current baseline); lane definition starts at `rust/migration/lanes.json:2395`. The exact pipeline command was:

```sh
cd /Users/devin/repos/deepseek-harness-gpui
python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane experimental-a --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-experimental-a
```

The command completed successfully. No implementation scope was edited. Full generated IR/skeletons were analyzed only under `/tmp` and are not reproduced here.

## Headline result

The deterministic bundle is useful as a navigation and transcription aid, but it is **not yet a reliable conversion pipeline** for this lane. It received only **421/451 assigned files (93.35%)**. By exact newline-counted source size it covered **79,211/83,474 lines (94.89%)** and **3,762,966/3,905,973 bytes (96.34%)**. The 30 omitted inputs are 29 CSS files plus `packages/experimental/cua-macos/native/build_app.py`; they total **4,263 lines / 143,007 bytes**. The cause is the extension filter at `rust/tools/ts2rust_bundle.py:50`.

The IR itself has no parse failures in this run: the validation probe reproduced extractor parsing for 421/421 files with **0 syntax diagnostics**. The pipeline does not record those diagnostics itself. Extraction captured **642 interfaces, 316 type aliases, 1,403 top-level functions, 136 classes, 739 variable declarations and 194 JSX roots**. However, the Rust skeleton rendered only those 1,403 top-level function signatures (all with `todo!()` bodies) and data-oriented type items. It rendered **0/136 classes**, including **875 methods, 110 constructors, 571 properties and 17 getters**, and **0/739 variable declarations**. It also omitted **239 interface method signatures, 9 call signatures and 1 index signature**.

## Exact inventory

| Metric | Count |
|---|---:|
| Assigned packages / target rows | 55 |
| Assigned files | 451 |
| Files in bundle manifest / IR / skeleton index | 421 / 421 / 421 |
| Missing assigned inputs | 30 |
| Imports / IR export entries | 2113 / 1804 |
| Interfaces / aliases / enums | 642 / 316 / 0 |
| Functions extracted / rendered | 1,403 / 1403 |
| Classes extracted / rendered | 136 / 0 |
| Variable declarations extracted / rendered | 739 / 0 |
| JSX roots | 194 across 57 `.tsx` assigned files |
| Decorator source lines / structured IR metadata | 76 / 0 |
| Oracle executable spec/e2e files found | 560 across 48 packages |

`ir_export_entries` is intentionally labeled as an IR inventory rather than a semantic export count: variable statements record the kind string `FirstStatement`, and 118 `ExportDeclaration` re-export statements are not structurally expanded.

## Highest-impact deterministic gaps

1. **Input coverage gap:** 30 files never reached the extractor because `ts2rust_bundle.py:50` admits only `.ts/.tsx/.js/.mjs`. These are not extraction failures; they are filtered inputs. Largest examples: `packages/experimental/timeline/src/client/timeline.css` (42,175 bytes), `packages/experimental/client-ui-stats/src/client/stats.module.css` (19,161 bytes), `packages/experimental/client-ui-forge/src/client/Forge.module.css` (10,757 bytes).
2. **Decorator loss:** 76 `@Remote` decorator lines in 5 files are absent from structured IR member metadata (though they remain embedded only in raw class text). Example: `packages/experimental/api-speech-to-text/src/index.ts:53` has `@Remote({ mode: 'stream' })`, but the extracted `follow` member modifiers are only `AsyncKeyword`.
3. **Variable skeleton mismatch:** TypeScript enum reverse lookup emits `FirstStatement` for variable statements, while `ts2rust-skeleton.mjs:99-106` accepts only `VariableStatement` or `FunctionDeclaration`. Result: all 739 variables, including zod schemas and 65 variables containing arrow/function tokens, have no skeleton.
4. **Class behavior absent:** `ts2rust-extract.mjs:119-120` preserves class members, but `ts2rust-skeleton.mjs:116-121` has no class rendering branch. This deletes lifecycle/disposal and service behavior from the mechanical starting point.
5. **Type-semantics corruption:** 174 aliases contain unions and 43 contain intersections. Generated examples include `pub type TunnelInboundFrame = TunnelInitFrameTunnelRequestFrame...` and `pub type CuaApplicationId = Branded;` rather than valid sum/newtype representations. Generics are erased: 8 interfaces, 10 aliases, 9 classes and 31 top-level functions have type parameters in source but no generic parameter data in IR/skeleton.
6. **Namespace collisions:** concatenating the whole lane into two files yields 34 extra duplicate type declarations and 64 extra duplicate function declarations. `Config` appears 17 times and `apply` 25 times.
7. **Async semantics flattened:** `rustType` unwraps every `Promise<T>` at `ts2rust-skeleton.mjs:49`; 12 non-async top-level functions return promises and 118 interface method signatures return promises. 22 async-generator constructs across 12 files and widespread `AsyncIterable`/`AbortSignal` use require explicit stream/cancellation design.

## Package coverage outliers

Largest missing-input line counts:

| Package | Missing files | Missing lines | Extracted/assigned lines |
|---|---:|---:|---:|
| `packages/experimental/client-ui-forge` | 18 | 2,255 | 14,578/16,833 |
| `packages/experimental/client-ui-stats` | 1 | 965 | 2,931/3,896 |
| `packages/experimental/timeline` | 1 | 349 | 3,664/4,013 |
| `packages/experimental/session-inspector` | 1 | 181 | 2,710/2,891 |
| `packages/experimental/deepseek-chat-import` | 1 | 166 | 963/1,129 |
| `packages/experimental/cua-macos` | 1 | 141 | 853/994 |
| `packages/experimental/liveshare` | 5 | 131 | 11,093/11,224 |
| `packages/experimental/client-ui-voice-input` | 1 | 55 | 1,778/1,833 |
| `packages/experimental/client-ui-cot-translation` | 1 | 20 | 768/788 |


Packages without a direct executable TypeScript/Python spec/e2e oracle in the oracle checkout: `packages/experimental/badge-skill-bundle`, `packages/experimental/cot-translation-bundle`, `packages/experimental/forge-bundle`, `packages/experimental/plugin-market-bundle`, `packages/experimental/session-search`, `packages/experimental/session-titles-bundle`, `packages/experimental/terminal-bundle`. These are mostly bundle/composition packages, but the gap must be explicit in implementation planning.

## Interpretation by evidence class

- **Extractor coverage gaps:** filtered CSS/Python inputs, decorators, structured re-export/default-export details, method-signature parameters, type parameters and parse diagnostics/operator metadata.
- **Skeleton/rendering gaps:** classes, variables/constants/schemas, interface callables, destructured parameters, default/optional/rest parameter semantics, per-package namespacing and asset-aware JSX mapping.
- **Semantic conversion risks:** branded/opaque types, discriminated wire unions, zod validation versus serde shape, async streams/cancellation, class disposal/effects, coded errors, process/worker boundaries, persistence formats, localization and exact CSS.
- **Missing test/oracle evidence:** 560 executable oracle files exist (543 TypeScript/JavaScript spec/e2e plus 17 Python native tests), but they are unevenly distributed and the pipeline does not collect them. Seven packages have no direct executable oracle.

See `unhandled-constructs.json` for severity-ranked exact counts and evidence, `semantic-conversion-risks.md` for the concrete risk register, `crate-unit-coverage.csv` for per-package/target-scope rows, and `oracle-fixture-plan.json` for compact oracle references.
