# ts2rust import/export graph validation

Lane: `pipeline-import-export-graph`  
Status: **complete-with-gaps**  
Baseline validated: `/Users/devin/repos/deepseek-harness-gpui` at `4e26708c6b` (the required updated baseline). Oracle: `/Users/devin/repos/deepseek-harness`.

## Headline result

The pipeline reliably records that static import declarations exist, but it does **not** yet provide a correct export surface or dependency graph. In the controlled fixture, 8/8 import declarations (100%) were present in IR. In the real two-file oracle probe, 12/12 import declarations were present. However:

- The `webworker-runtime` barrel (`packages/experimental/webworker-runtime/src/index.ts:5-56`) contains **19** `ExportDeclaration` statements, **91** named re-export specifiers, and **1** namespace re-export. Its IR `exports` array is **empty: 0/92 explicit re-export entries (0.0%)**.
- `export const localValue` in the controlled fixture became the export name **`FirstStatement`**, not `localValue`, because variable statements are not expanded (`rust/tools/ts2rust-extract.mjs:121-127`).
- `export default function fallback` was exported as plain `fallback` with no default-export record; `export default SettingsForms` at `packages/settings/settings/src/index.ts:432` was absent.
- Across `packages/*/*/src` (**3,300** `.ts`/`.tsx` files, `.d.ts` excluded), there are **16,279** import declarations, **14,250** direct exported declarations, **1,498** `ExportDeclaration` statements and **152** default-expression assignments.
- **2,927/14,250 direct exported declarations (20.54%)** are exported variable statements and therefore vulnerable to the `FirstStatement` defect.
- **1,909/27,804 named import specifiers (6.87%)** are inline `type` specifiers; the IR does not mark specifier-level type-only imports.
- **6,312/16,279 imports (38.77%)** explicitly use `.ts`/`.tsx` extension specifiers, and **9,547/16,279 (58.65%)** are package-like specifiers; neither is resolved or classified.
- Independent graph scanning resolved **7,612** relative import/re-export edges and found **61 static dependency strongly connected components covering 195 files** (conservative scan: import and re-export edges included).
- `ts2rust_bundle.py` sorts input lexicographically (`rust/tools/ts2rust_bundle.py:50-51`). Across all 8 migration lanes, **3,290/5,753 internal dependency edges (57.19%)** place a consumer before its dependency; all 8 lanes have inversions.
- The skeleton renderer ignores every import/export edge (`rust/tools/ts2rust-skeleton.mjs:114-127`) and concatenates declarations into flat files. No dependency order, cycle, package boundary, barrel, or public API surface reaches the generated artifacts.
- No ts2rust-specific golden test/oracle was found. `rust/migration/validation/tests/fixtures.rs` is backend-parity validation, not extractor/graph validation. `rust/tools/TS2RUST.md:14` currently overclaims that exports are preserved.

## Commands used

```sh
git -C /Users/devin/repos/deepseek-harness-gpui rev-parse --short=10 HEAD
cd /Users/devin/repos/deepseek-harness-gpui && node rust/tools/ts2rust-extract.mjs --root /Users/devin/repos/deepseek-harness --out /tmp/ts2rust-import-fixture/ir.json ../../../../tmp/ts2rust-import-fixture/a.ts ../../../../tmp/ts2rust-import-fixture/b.ts ../../../../tmp/ts2rust-import-fixture/c.ts ../../../../tmp/ts2rust-import-fixture/d.ts ../../../../tmp/ts2rust-import-fixture/e.ts ../../../../tmp/ts2rust-import-fixture/f.ts ../../../../tmp/ts2rust-import-fixture/g.ts ../../../../tmp/ts2rust-import-fixture/side-effect.ts
cd /Users/devin/repos/deepseek-harness-gpui && node rust/tools/ts2rust-skeleton.mjs --ir /tmp/ts2rust-import-fixture/ir.json --out /tmp/ts2rust-import-out
cd /Users/devin/repos/deepseek-harness-gpui && python3 rust/tools/ts2rust_bundle.py --assignments /tmp/ts2rust-mini-assignments.json --lane import-export-validation-mini --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-mini-bundle
node /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-import-export-graph/scan-import-export-graph.mjs --repo /Users/devin/repos/deepseek-harness --rewrite /Users/devin/repos/deepseek-harness-gpui --out /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/pipeline-import-export-graph
```

No production implementation scope, crate manifest, lane ownership file, or TypeScript oracle file was edited. Temporary pipeline output was confined to `/tmp/ts2rust-import-*` and removed after extraction; final outputs are in this artifact directory.

## Targeted controlled evidence

The primary controlled source is copied as `fixture-import-export.ts` (17 lines); all eight tiny fixture files, including the circular `a.ts`/`b.ts` pair, are preserved in `controlled-fixture.json`. Key lines:

```ts
import './side-effect.ts'                 // line 1, side-effect-only import
import { type TypeF, valueF }        // line 6, inline type-only case
export const localValue = 1            // line 10
export default function fallback()     // line 12
export { localValue as renamedValue, type LocalType }  // line 13
export * from './b.ts'                 // line 14
export * as namespaceReexport from './c.ts'              // line 15
export { x as reexportedX } from './d.ts'              // line 16
```

Observed IR exports for that file were exactly:

```json
["FirstStatement", "LocalType", "fallback"]
```

This demonstrates three separate defects in one compact case: variable-export misnaming, default-export semantic loss, and total omission of `ExportDeclaration` forms.

## Real oracle evidence

`packages/settings/settings/src/index.ts`:

- imports: 12 source declarations, 12 IR records;
- inline type-only specifiers at lines 6, 8 and 11 are not marked per specifier;
- re-exports at lines 15-17 (4 specifiers) are absent from `exports`;
- direct declarations account for the five names in `exports`;
- `export default SettingsForms` at line 432 is absent.

`packages/experimental/webworker-runtime/src/index.ts`:

- 19 `ExportDeclaration` statements appear as raw declarations in IR;
- 91 named re-export specifiers plus `export * as posixPath` at line 21 produce zero entries in `exports`.

## Interpretation by gap type

### Extractor coverage gaps

Import declaration capture is a good foundation, but import records lack resolution and inline type-only detail. Export capture is not correct enough to serve as an authoritative contract: export lists, named/star/namespace re-exports, export-default expressions, type-only export detail, and variable binding names are missing or wrong.

### Skeleton/rendering gaps

The renderer consumes only declarations and JSX roots. It emits no modules, `use` edges, re-export mapping, crate/package boundary, export index, or cycle annotations. Even perfect extraction would still leave the skeleton unable to reconstruct API topology.

### Semantic conversion risks

The highest-risk semantic losses are barrel APIs collapsing to empty surfaces, runtime-versus-type import confusion, circular initialization order becoming invisible, and default exports being renamed or omitted. These risks directly affect Rust module structure and public crate API parity.

### Missing test/oracle evidence

There is no committed ts2rust import/export fixture matrix or golden IR/graph output. The validation here is external evidence and should be converted into pipeline tests before implementation migration lanes depend on it.

## Artifact guide

- `coverage-report.json` — machine-readable metrics, commands, controlled and real probe evidence.
- `gap-matrix.csv` — row-per-validation-case gap matrix with severity, counts, evidence and recommendations.
- `corpus-graph-scan.json` — full independent corpus scan and lane-order metrics.
- `scan-import-export-graph.mjs` — read-only scanner used to produce the corpus scan.
- `fixture-import-export.ts` and `controlled-fixture.json` — compact controlled fixture copies.
- `patch-recommendations.md` — exact proposed pipeline changes with unified-diff fragments.
