# ts2rust IR construct-coverage audit

**Status:** complete-with-gaps  
**Rewrite baseline:** `/Users/devin/repos/deepseek-harness-gpui`, branch `gpui-rust-rewrite`, commit `57a22bc1c9747bb065bf72aa8a7435697f503641`  
**TypeScript oracle:** `/Users/devin/repos/deepseek-harness` (oracle `typescript` package version `6.0.3`)  
**Pipeline audited:** `rust/tools/TS2RUST.md`, `rust/tools/ts2rust-extract.mjs`, `rust/tools/ts2rust-skeleton.mjs`, `rust/tools/ts2rust_bundle.py`

**Baseline note:** the audit initially started at `4e26708c6bbcd74823115e1e50aa333a6556a00e`, then the checkout was updated to the integrated head above. `git diff 4e26708c6bbcd74823115e1e50aa333a6556a00e..HEAD -- rust/tools/TS2RUST.md rust/tools/ts2rust-extract.mjs rust/tools/ts2rust-skeleton.mjs rust/tools/ts2rust_bundle.py` is empty, and the lane input inventory is unchanged, so the pipeline-semantics findings apply to the integrated head. The inventory/extractor/skeleton validation commands were rerun at `57a22bc1c9747bb065bf72aa8a7435697f503641`. No implementation-dependent findings are made.

No production implementation, crate manifest, ownership file, migration assignment, or `rust/tools` file was edited. Full generated IR/skeleton output was kept only in `/tmp` during validation and is not included here.

## Scope and method

The inventory denominator is **3,783 unique `.ts`/`.tsx` migration input files** across **8 lanes** (`3,283 .ts` + `500 .tsx`). The complete lane input set has 4,144 file references; excluded from this TypeScript/TSX construct denominator are 278 `.css`, 58 `.mjs`, 16 `.py`, and 9 `.js` references.

Lane distribution of the 3,783 files:

| lane | files |
|---|---:|
| api-model | 343 |
| core-runtime | 489 |
| experimental-a | 415 |
| experimental-b | 508 |
| plugin-apps-shell | 382 |
| ui-conversation-tools | 494 |
| ui-foundation | 587 |
| ui-settings-workspace | 565 |

The audit combined:

1. an exhaustive AST construct inventory of all 3,783 `.ts`/`.tsx` files, parsed by file extension;
2. an empirical run of the unmodified extractor and skeleton renderer over a construct-rich representative set of **60 files**;
3. comparison of source constructs to the generated IR and skeleton index;
4. a focused scan of the extractor's TSX-detection heuristic.

The 60-file validation set was intentionally construct-rich, not random. It was selected greedily from files containing priority constructs, then augmented with the two persistent-shell files that demonstrate parse corruption. It represents 6/8 lanes (41 plugin-apps-shell, 9 api-model, 6 ui-foundation, 2 ui-conversation-tools, 1 core-runtime, and 1 experimental-b file); the exhaustive construct inventory, rather than the empirical sample, is the all-lane denominator. Exact files and argv arrays are in `validation-files.json` and `validation-command-lines.json`.

## Exact commands run

From `/Users/devin/repos/deepseek-harness-gpui`:

```sh
git rev-parse HEAD
git diff --stat 4e26708c6bbcd74823115e1e50aa333a6556a00e..HEAD -- rust/tools/TS2RUST.md rust/tools/ts2rust-extract.mjs rust/tools/ts2rust-skeleton.mjs rust/tools/ts2rust_bundle.py
```

From this artifact directory:

```sh
node audit-constructs.mjs
python3 run_validation_extract.py
node analyze-validation-ir.mjs
node scan-scriptkind.mjs
python3 scan-oracle-inputs.py
python3 generate_final_artifacts.py
```

`run_validation_extract.py` invoked the unmodified pipeline commands below; the complete exact argv arrays, including all 60 file arguments, are machine-readable in `validation-command-lines.json`:

```text
node /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust-extract.mjs \
  --root /Users/devin/repos/deepseek-harness \
  --out /tmp/ts2rust-validation-ir.json \
  <60 representative source files>

node /Users/devin/repos/deepseek-harness-gpui/rust/tools/ts2rust-skeleton.mjs \
  --ir /tmp/ts2rust-validation-ir.json \
  --out /tmp/ts2rust-validation-skeleton
```

The validation extractor wrote IR for **60 files**, producing **678 declarations**. The skeleton indexer reported **105 interfaces, 2 enums, 43 type aliases, 194 functions, and 12 JSX roots**.

## Headline findings

The pipeline is useful as a deterministic navigation aid, but the current IR is **not yet an authoritative structured contract** as claimed by `rust/tools/TS2RUST.md:14`. Most unsupported constructs remain available only because the extractor stores the enclosing top-level statement's raw text at `rust/tools/ts2rust-extract.mjs:110`; consumers must re-parse that text to recover semantics. Exterior comments are the major exception and are dropped outright.

| finding | global inventory | validation evidence | severity |
|---|---:|---:|---|
| `.ts` files misclassified as TSX by the `</`/`/>` string heuristic at `ts2rust-extract.mjs:101-102` | **41/3,283 .ts files (1.25%; 1.08% of all TS/TSX)** | **2 files, 116 parse diagnostics** | critical |
| `export ... from` / export declarations raw-only at `ts2rust-extract.mjs:109-127` | **1,520 declarations in 462 files (12.21%)**; 1,461 are re-exports; named re-exports carry **3,731 specifiers** | **124/124** marked `exported:false`; **264** named re-exported symbols absent from `exports[]` | critical |
| interface method parameters omitted by `members()` at `ts2rust-extract.mjs:87-95` | **1,935 interface methods in 416 files**, carrying **2,495 params** | **38** top-level interface methods in IR; **0/38** have `params` | critical |
| exported variable names absent from export surface | **2,986 exported variable names in 1,039 files (27.46%)** | **0/32** correct names in validation `exports[]`; 26 became `FirstStatement` placeholders and 6 were lost after parse corruption | high |
| export assignments raw-only | **324 files (8.56%)** | **9/9** marked `exported:false` and omitted from `exports[]` | high |
| generic type parameters not structured | **1,043 declarations / 1,261 type params in 384 files (10.15%)** | **0** `typeParameters` keys for **33** validation generic declarations | high |
| decorators not structured | **266 decorated nodes / 268 usages in 50 files** | **0** decorator keys for **16** validation decorated nodes | high |
| object-literal methods/accessors raw-only | **700 in 277 files (7.32%)**, including 42 getters | **39** in validation; no structured params/return/body | high |
| arrow/function expressions raw-only | **23,328 arrows in 2,280 files (60.27%)** plus **220 function expressions in 146 files**; **2,879** arrows are variable initializers | **716** arrows, **4** function expressions, and **9** exported arrow variables in validation; skeleton emits none | high |
| async generators/iterators not marked | **110 async generators in 85 files**; 225 total generator function-likes in 167 files; **98** `for await` consumers in 86 files; **274** async-iterator type refs in 123 files | **0** generator keys for **9** validation async generators | high |
| constructor parameter properties lose field-generation semantics | **1,169 in 507 files (13.40%)** | **48** in validation; parameter modifiers absent | high |
| classes/methods extracted but not rendered | **1,086 top-level classes in 825 files**; **7,147** class methods/accessors | validation IR had 40 classes and 259 source class methods/accessors; skeleton index has no class collection | high |
| JSX inside expression containers not structured | **4,134 nodes in 324 files (8.56%)** | **23** validation embedded JSX nodes opaque inside expression strings | high |
| behavior oracle/test inputs absent from bundles | **0/4,144** lane input references are tests/specs | bundle writes only IR/skeleton/manifest | high |
| CSS/asset oracle inputs excluded from bundles | **278/4,144 inputs (6.71%)** are CSS | filtered out by `ts2rust_bundle.py:50`; no asset manifest | medium |
| overloads not linked to implementations | **85 overload signatures in 26 files** (54 with implementations, 31 signature-only/ambient) | 18 in validation; represented only as separate same-name members | medium |
| exterior comments dropped | **19,241/38,646 comments (49.79%)**, affecting **95.06%** of files | **314/676** validation comments exterior; zero comment fields | medium |
| static blocks and advanced signatures incomplete | 3 static blocks, 36 call signatures, 4 construct signatures, 44 index signatures | kind/raw text only | medium |
| `.js`/`.mjs` accepted without JS ScriptKind handling | **67/4,144 inputs (1.62%)** | not part of the TS/TSX denominator; no explicit JS parse branch | medium |
| `declare` statements | **663 in 516 files (13.64%)** | 14/14 validation cases preserve `DeclareKeyword` in modifiers, but ambient module contents stay raw-only | low |

`gap-matrix.csv` and `coverage-report.json` contain row-level machine-readable details, including crate and target unit identifiers.

## Empirical examples

### Parse corruption is not theoretical

`packages/shell/tool-bash-persistent/src/index.ts` contains the valid generic arrow at line 405:

```ts
const serialized = async <T>(owner: Agent, operation: () => Promise<T>): Promise<T> => {
```

Because the file contains the string `</NOTE>` earlier, `ts2rust-extract.mjs:101-102` parses the `.ts` file as TSX. The scan records **58 parse diagnostics** for this file and another 58 for `packages/shell/tool-pwsh-persistent/src/index.ts` at line 415. In the validation IR, the bash file has `exports: []` even though the source exports `name`, `inject`, `Config`, and `apply` near the end of the file. It also gains a spurious JSX root whose tag is `T`.

Crate/unit evidence: `dsh-shell-tool-bash-persistent`, target `rust/crates/shell/tool-bash-persistent/src/units/u113a`.

### Re-export surface is structurally absent

Example: `apps/desktop/scripts/desktop-edgeone.ts:8`:

```ts
export type { DesktopPurgeConfig } from '@deepseek-ai/dsh-desktop-publisher/desktop-purge-types.ts'
```

In IR this is only an `ExportDeclaration` with `name:null`, `exported:false`, and raw `text`; there is no module/clause/specifier structure and no entry in `exports[]`. Crate/unit: `dsh-app-desktop`, target `rust/apps/desktop/src/units/u012a`.

### Exported variables become placeholder export names

`packages/client/ui-input-trigger/src/core/menu.ts:94` exports `menuReduce` as an arrow function. The validation IR exports list contains repeated `"FirstStatement"` placeholders rather than `MENU_CLOSED`, `menuReduce`, and `exactMatch`. Crate/unit: `dsh-client-ui-input-trigger`.

This comes from two interacting behaviors:

- `ts.SyntaxKind` reverse lookup at `ts2rust-extract.mjs:23` emits the alias `FirstStatement` for `VariableStatement`.
- `file.exports.push(declaration.name ?? declaration.kind)` at `ts2rust-extract.mjs:127` uses that kind because variable statements have no single `name`.

### Interface methods lose their parameters and skeletons drop them entirely

`apps/cli/src/process-shutdown.ts:9` declares:

```ts
shutdown(code: number): Promise<void>
```

The IR member has kind/name/type but no `params`. The skeleton renderer's interface path at `rust/tools/ts2rust-skeleton.mjs:59-66` emits only `PropertySignature`; during validation it rendered `ProcessShutdown` as an empty struct. Crate/unit: `dsh-app-cli`, target `rust/apps/cli/src/units/u019a`.

### Decorator semantics are invisible in structured members

`packages/account/deepseek-account/src/index.ts` contains multiple `@Remote` methods, including stream-mode methods at lines 627 and 661. Validation found 16 decorated nodes but zero `decorators` fields anywhere in the IR. The enclosing class raw text contains the decorator text, but member objects do not, so a consumer transforming individual members cannot mechanically detect the remote/stream contract. Crate/unit: `dsh-account-deepseek-account`, target `rust/crates/account/deepseek-account/src/units/u010a`.

### JSX root discovery works, but expression-contained render trees are opaque

Example: `apps/desktop/src/client/WelcomePage.tsx:176` nests `<Toast ... />` inside `{expiryNotice && ...}`. The extractor represents the expression as a flat string through `jsxTree()` at `ts2rust-extract.mjs:61`; the nested JSX is not a structured child. Globally 4,134 JSX nodes occur inside expression containers. Crate/unit: `dsh-app-desktop`, target `rust/apps/desktop/src/units/u012a`.

## What the extractor already covers well

These are important positive findings and should be preserved:

- Correct extension-based parsing of all 3,783 `.ts`/`.tsx` inventory files produced **0 parse-diagnostic files** in the independent inventory scan. The parse problem is the heuristic, not the corpus.
- Imports are pervasive (**17,662 imports in 3,222 files, 85.17%**) and receive useful module/default/namespace/named structure.
- Top-level function declarations are pervasive (**10,635 in 2,652 files, 70.10%**) and receive params, return type, body, async flag, and modifiers. Generic and overload metadata remain gaps.
- Interface property signatures are pervasive (**31,317 in 2,346 files, 62.01%**) and receive name/type/optional/readonly data.
- Class methods, constructors, getters, and setters in top-level classes do receive structured params/return/body through `members()`; globally the inventory has 227 class getters and 1 class setter, and the validation IR captured all 15 validation getters plus the 1 setter. The main class gap is skeleton rendering plus decorators/generator metadata.
- Genuine outermost JSX roots in the validation UI files were found; the 12 IR roots consist of 10 genuine roots plus 2 spurious roots caused by the shell-file TSX parse corruption.

## Interpretation by category

### Extractor coverage gaps

The highest-impact gaps are re-exports/export assignments, variable export identity, generic type parameters, decorators, interface method params, object methods, arrow initializers, namespaces, generator markers, constructor parameter properties, and exterior comments. Raw statement text reduces transcription risk but does not make these machine-consumable structured IR.

### Skeleton/rendering gaps

Even where the extractor does preserve structure, the skeleton drops major surfaces: classes and methods are not rendered, interface methods are ignored, variable statements never produce functions/values, and advanced type members are omitted. Relevant code: `rust/tools/ts2rust-skeleton.mjs:56-107` and dispatch at lines 117-121.

### Semantic conversion risks

Async iterators/generators, constructor parameter properties, decorators, overload grouping, JSX conditional/repeated rendering, branded/opaque types, and Rust ownership/stream semantics require explicit modeling. A raw TypeScript body is necessary evidence but not sufficient conversion structure.

### Missing test/oracle evidence

`rust/tools/TS2RUST.md:17` requires behavior fixtures, but `rust/tools/ts2rust_bundle.py:57-70` produces no oracle manifest and the lane inputs contain **0 test/spec files out of 4,144 references**. This means a lane can mechanically transcribe APIs without carrying any behavioral oracle forward.

## Artifact guide

- `coverage-report.json` — machine-readable denominators, global counts, validation metrics, positive coverage, and 24 gap/validation rows.
- `construct-inventory.compact.json` — supplementary per-file inventory metadata and compact construct examples used to derive the report; it contains no generated IR or skeletons.
- `gap-matrix.csv` — compact row-per-gap matrix with severity, counts, evidence file/line, crate, target scope, impact, and recommendation.
- `patch-recommendations.md` — prioritized remediation plan with unified-diff fragments.
- `validation-command-lines.json` — exact extractor/skeleton argv arrays and validation file list.
- `validation-ir-analysis.json` — compact empirical validation metrics; no full IR.
- `scriptkind-heuristic-scan.json` — exact ScriptKind heuristic scan results.
- `oracle-input-scan.json` — exact migration-input extension and test/spec reference counts.
- `audit-constructs.mjs`, `analyze-validation-ir.mjs`, `scan-scriptkind.mjs`, `scan-oracle-inputs.py`, `run_validation_extract.py`, `generate_final_artifacts.py` — validation-only scripts used to reproduce the artifacts.

## Bottom line

The pipeline is a valuable deterministic extraction scaffold, but in its current form it is **not safe to treat `ts2rust-ir.json` as the authoritative machine-readable source contract**. The most urgent fixes are extension-based parsing with loud diagnostics, structured exports, canonical variable kinds, signature/generic/decorator extraction, and behavioral oracle bundling. Until those land, implementers must re-parse raw TypeScript text for many high-frequency constructs, which reintroduces the manual-transcription risk the pipeline is intended to eliminate.
