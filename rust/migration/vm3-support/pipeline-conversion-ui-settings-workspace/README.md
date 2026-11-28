# TS2RUST conversion-quality report — `ui-settings-workspace`

## Verdict

**Status: complete-with-gaps.** The deterministic pipeline ran successfully and extracted every TypeScript/TSX file it accepted, but it is **not yet a reliable conversion pipeline for this UI/settings/workspace lane**. It is currently a useful inventory/transcription aid with critical rendering and semantic gaps: flat duplicate Rust identifiers, omitted classes/service methods/variables, lossy type algebra, excluded CSS assets, opaque JSX expressions, no extraction diagnostics/source spans, and no validation gate.

## Exact validation setup

- Rewrite baseline: `4e26708c6bbcd74823115e1e50aa333a6556a00e` (required baseline `4e26708c6b`).
- Oracle checkout: `/Users/devin/repos/deepseek-harness`.
- TypeScript resolver: baseline `rust/tools/ts2rust-extract.mjs:5,14-15` uses `createRequire` anchored at the oracle `package.json`; `/Users/devin/repos/deepseek-harness-gpui/node_modules/typescript` was absent and was **not** recreated.
- Command, run from `/Users/devin/repos/deepseek-harness-gpui`:
  ```sh
  python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane ui-settings-workspace --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-ui-settings-workspace
  ```
- Result: exit status `0`; stderr/stdout summary: `565 files`, `503 interfaces`, `0 enums`, `431 aliases`, `1075 functions`, `444 jsx roots`.
- Temporary bundle inspected at `/tmp/ts2rust-validation-ui-settings-workspace` and removed after report generation.

## Coverage and denominators

- Lane packages/crates/target scopes: **31**.
- Assigned files in `rust/migration/lanes.json`: **652** across **91076 declared LOC**.
- Pipeline input after extension filtering: **565**; excluded assigned files: **87** (**13.34%**, all `.css`).
- IR extracted files: **565** / **652** assigned (**86.66%**) and **565** / **565** pipeline inputs (**100.0%**).
- Manifest/IR/skeleton source sets are internally consistent: `True` / `True` / `True`.
- Source volume represented in IR: **76146 lines**, **3820265 bytes**, **2735 imports** (**1453 type-only**), **1867 export entries**.
- Extracted declarations: **503 interfaces**, **431 type aliases**, **1075 function declarations**, **62 classes**, **715 variable statements**, **123 export declarations**, **32 export assignments**, **129 module declarations**.
- Oracle evidence available in package-local tests: **404 test-tree files**, including **311 specs** and **50 expected-fixture files**. Recorded-session oracle inventory additionally includes **23 relevant web scenarios** with **59 expected-output files**.

## Largest target scopes by extracted source lines

| package | crate | target scope | lines | files extracted/input | JSX roots |
|---|---|---|---:|---:|---:|
| `packages/client/ui-schedule` | `dsh-client-ui-schedule` | `rust/crates/client/ui-schedule/src/units/u148a` | 8465 | 49/49 | 53 |
| `packages/client/ui-plugin-manager` | `dsh-client-ui-plugin-manager` | `rust/crates/client/ui-plugin-manager/src/units/u151a` | 7763 | 21/21 | 55 |
| `packages/client/ui-workspace` | `dsh-client-ui-workspace` | `rust/crates/client/ui-workspace/src/units/u163a` | 7205 | 28/28 | 33 |
| `packages/client/ui-sidebar-documentpreview` | `dsh-client-ui-sidebar-documentpreview` | `rust/crates/client/ui-sidebar-documentpreview/src/units/u164a` | 6568 | 85/85 | 44 |
| `packages/client/ui-settings-models` | `dsh-client-ui-settings-models` | `rust/crates/client/ui-settings-models/src/units/u150a` | 6472 | 30/30 | 25 |
| `packages/client/ui-sidebar-right` | `dsh-client-ui-sidebar-right` | `rust/crates/client/ui-sidebar-right/src/units/u161a` | 4794 | 31/31 | 21 |

## Critical objective findings

1. **Generated Rust is not namespace-safe.** Flat output contains **99 duplicate extra function definitions** across **24 duplicated names** (`apply` appears **68** times) and **21 duplicate extra type definitions** across **11 duplicated type names** (`Config` appears **7** times). Evidence: `rust/tools/ts2rust-skeleton.mjs:114-127` concatenates every file into flat output.
2. **All variables/data tables are absent from skeletons.** **715 variable statements** / initializers are captured in IR but none are represented as conversion units. These include locale dictionaries, stores, action objects, constants, and **22 direct callable initializers**. Evidence: extraction at `rust/tools/ts2rust-extract.mjs:121-122`; rendering logic at `rust/tools/ts2rust-skeleton.mjs:99-107`.
3. **Class/service lifecycle is absent.** **62 classes** and **532 class constructor/method members** are extracted but produce no Rust `impl`, trait, ownership, or drop skeleton. Examples include `packages/client/file-upload/src/client/runtime.ts:164`, `packages/client/file-upload/src/index.ts:58`, and `packages/client/ui-agent-preset/src/client/seat-store.ts:65`.
4. **Service contracts collapse.** **122 non-property interface members** are dropped; **24 generated structs are empty**. `FileUploadService` in `packages/client/file-upload/src/client/contract.ts:16-54` becomes an empty struct because `rust/tools/ts2rust-skeleton.mjs:59-60` only keeps `PropertySignature`.
5. **Type conversion is materially lossy.** Under the deterministic first-match shape classifier in `analyze_pipeline.py`, alias shapes include **130 unions**, **88 intersections**, **20 mixed union/intersections**, **30 keyof/typeof queries**, **47 indexed accesses**, **51 function types**, and **30 generic declarations**. Example output degenerates `Blob | ReadableStream<Uint8Array>` to `BlobReadableStream`, `Branded<'file-upload-receipt-id'>` to `Branded`, and `keyof typeof guideEn` to `KeyofTypeofGuideEn` (see `types.generated.rs` observations encoded in `conversion-quality.json`; temporary generated file removed). Generated output contains **373 remaining `pub type` aliases**, **58 literal-union `pub enum`s**, and **503 `pub struct`s**.
6. **UI conversion evidence is incomplete.** The lane has **444 JSX roots**, **1308 element nodes**, **828 expression nodes**, **418 expression nodes containing embedded JSX as raw text**, and **77 spread props**. Separately, **87 assigned CSS modules** are excluded before extraction by `rust/tools/ts2rust_bundle.py:50`.
7. **Extraction is not diagnostically robust.** No source spans or extraction failure records exist; `rust/tools/ts2rust-extract.mjs:24-26` converts text extraction failure to an empty string. Export declarations/re-exports (**123**) and export assignments (**32**) remain raw opaque declarations.
8. **No validation gate.** `rust/tools/ts2rust_bundle.py:59-70` only invokes extraction/rendering and writes a manifest; it does not parse Rust output, detect duplicates, classify unsupported constructs, or link oracle fixtures.

## Recommended strengthening order

1. Add a machine-readable validation artifact and fail the bundle on duplicate identifiers, unsupported type algebra, omitted declaration classes, missing files, and parse/extraction diagnostics.
2. Emit source-spanned, module-qualified IR; normalize imports/re-exports/exports and include first-class variable/class members.
3. Split type generation into serde data structs, service traits, typestate/newtype brands, algebraic enums, and explicitly unsupported type nodes.
4. Render per-crate/per-module outputs rather than one flat file; include variable/static/store/action conversion units and class impl/drop skeletons.
5. Add a CSS-module/locale/asset extraction artifact and structural JSX expression extraction.
6. Bind every generated unit to compact TypeScript oracle fixtures before manual porting; start with the priority fixtures in `oracle-fixture-plan.json`.

## Artifacts

- `conversion-quality.json`: aggregate and per-package machine-readable metrics.
- `crate-unit-coverage.csv`: one row per package/target scope.
- `unhandled-constructs.json`: severity-ranked extractor/skeleton gaps with pipeline evidence.
- `semantic-conversion-risks.md`: concrete semantic risk register tied to source paths/lines.
- `oracle-fixture-plan.json`: compact reusable oracle/fixture plan.
- `analyze_pipeline.py`: reproducible analysis script used to generate these artifacts.

Full IR and generated skeletons were intentionally not copied here because they are large and ephemeral.
