# Conversion-quality report — TS2RUST pipeline, lane `ui-foundation`

**Baseline:** `gpui-rust-rewrite@4e26708c6b` (extractor resolves oracle TypeScript itself via `createRequire`; no symlink needed or used).
**Oracle:** `/Users/devin/repos/deepseek-harness`. **Rewrite checkout:** `/Users/devin/repos/deepseek-harness-gpui`.

## Command and result

```
cd /Users/devin/repos/deepseek-harness-gpui
python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane ui-foundation \
  --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui \
  --out /tmp/ts2rust-validation-ui-foundation
```

Exit 0 on first attempt (no workaround needed at this baseline). Output: `587 files` in IR; `598 interfaces, 0 enums, 421 aliases, 1258 functions, 482 jsx roots`. The `/tmp` bundle was deleted after analysis per instructions; all metrics are preserved in `conversion-quality.json` / `crate-unit-coverage.csv`.

## Lane scope (from `rust/migration/lanes.json`)

40 packages, 695 assigned file entries, 87,509 declared loc — the largest UI lane: all of `packages/client/*` plus `packages/client/web`, dominated by `dsh-client-ui-primitives` (161 files, 18,997 loc), `dsh-client-ui-trajectory` (42 files, 13,870 loc), `dsh-client-ui-tool` (53 files, 6,293 loc), `dsh-client-ui-dockkit` (26 files, 5,457 loc).

## Headline metrics

| Metric | Count | Notes |
|---|---|---|
| Assigned file entries | 695 | 40 packages, no duplicates across packages |
| Non-TS files excluded by bundle | 108 | all `.module.css` — **entirely outside the pipeline** |
| TypeScript files assigned | 587 | 441 `.ts` + 146 `.tsx` |
| Files extracted into IR | **587/587 (100%)** | zero failures, zero parse diagnostics |
| Source lines/bytes extracted | 73,379 / 3,378,003 | per-file sums verified in IR |
| Interfaces extracted / rendered | 598 / 598 | but **51 render as empty zero-field structs (8.5%)** |
| Interface method signatures dropped | **190 (+4 call signatures)** | never rendered anywhere |
| Type aliases extracted / rendered | 421 / 421 | 362 as `pub type`, 59 literal-unions as enums |
| Enums in source / skeleton | 0 / 0 | verified correct parity — grep of all 587 sources finds zero enum declarations |
| Function declarations extracted / rendered | 1258 / 1258 (100%) | all as `todo!()` bodies; async parity exact (19/19) |
| Variable statements extracted / rendered | 972 / **0** | incl. 68 arrow-function behaviors, 25 of them JSX components |
| Classes extracted / rendered | 75 / **0** | 611 methods/constructors have no skeleton representation |
| Generics stripped | 32 interfaces + 80 aliases | e.g. `SyncedConfigRef<T>`, `RpcRequest<T>`, `ResourceSnapshot<T>` |
| JSX roots mapped | 482 | trees preserved; prop expressions are raw text |
| Struct fields collapsed to `serde_json::Value` | 70 / 2,220 (3.2%) | plus all inline-object-typed fields |
| Oracle test files in lane packages | 357 files / 84,807 lines | not consumed by the pipeline at all |

## Assessment

**The pipeline is reliable as a file-level extraction front-end and unreliable as a skeleton generator for this lane.** Extraction coverage is genuinely complete — every assigned TypeScript file parses cleanly into a faithful IR with imports, exports, signatures and bodies preserved as text. But the rendered skeletons (`types.generated.rs`, `functions.generated.rs`) cover only a fraction of the lane's semantic surface:

1. **The dominant constructs of a cordis/React UI lane are exactly the ones the skeleton cannot render**: classes (service lifecycle), variable-statement exports (arrow components, constants, artwork, locale dictionaries), interface methods (service contracts), generics, and `extends` heritage. A porter trusting `types.generated.rs` would inherit empty structs for `AuthenticationProvider`, `ConnectionGenerationState`, `SyncedConfigRef<T>` — the core wire/service contracts of `dsh-client-connection`.
2. **The most damaging defect is silent, not loud**: nothing in the output marks dropped members, dropped heritage, stripped generics, or unrendered declarations. `skeleton-index.json` lists interfaces/functions as "covered" even when the rendering is empty. The bundle README's manual-review warning is generic; there is no per-construct checklist.
3. **The IR itself is sound** (it preserves full declaration text), so the correct strengthening path is in the renderer: emit `impl` blocks for classes, trait definitions for method-bearing interfaces, generic parameters, heritage as comments or flattened fields, and variable statements as const/fn skeletons — plus a coverage diff that fails loudly when a declaration kind has no renderer.
4. **CSS, locale data, assets, and test oracles are entirely outside the deterministic pipeline** despite TS2RUST.md step 4 requiring exact CSS/locale translation. For this lane that is 108 CSS files, 8 locale dictionaries, and 357 test files of oracle evidence left to manual navigation — the exact "blind migration" the process update forbids.

## Strengthening proposals (patch-level, priority order)

1. **skeleton: render variable statements** — fix the `FirstStatement`/`VariableStatement` kind-string mismatch (`ts.SyntaxKind` enum aliasing in `ts2rust-extract.mjs` line 21) *and* implement the missing `VariableStatement` branch in `functionParts` (currently returns `null` unconditionally): emit `pub fn` for arrow-function initializers, `pub const`/`static` for data.
2. **skeleton: render classes** as `pub struct` (fields) + `impl` blocks (methods with `todo!()`), preserving `extends` as a comment annotation for manual trait/composition design.
3. **skeleton: render interface methods** — method-only interfaces should become `pub trait` blocks; mixed interfaces need a documented struct+trait split. Emit a `// DROPPED:` marker whenever any member kind is not rendered, so omissions are loud.
4. **skeleton: preserve generics** — carry type parameter lists from declaration text into struct/trait/fn renderings; at minimum emit `// GENERIC: original had type parameters <...>` markers.
5. **extractor: check `sf.parseDiagnostics`** and fail or annotate the IR per-file; today silent corruption is possible. Also use the real extension for script kind, or at minimum record `scriptKindUsed` per file in the IR.
6. **extractor: structured params for MethodSignature** members (treat like MethodDeclaration).
7. **bundle: carry non-code assets deterministically** — copy `.module.css` content and locale dictionaries into the bundle (even as opaque text with a manifest) so "exact CSS/locale" translation has an in-pipeline oracle; add a test-file inventory referencing `<package>/tests/`.
8. **index: make `skeleton-index.json` a true coverage checklist** — per-declaration rendered/not-rendered status with reason, so lane owners can diff coverage mechanically instead of trusting counts.

Detailed evidence per finding: `unhandled-constructs.json` (severity-ranked, exact file/line citations). Semantic risk register: `semantic-conversion-risks.md`. Machine metrics: `conversion-quality.json`, `crate-unit-coverage.csv`. Fixture mining plan: `oracle-fixture-plan.json`. Analysis scripts (rerunnable): `analyze.py`, `parsecheck.mjs`.

## Verification notes

- Extraction-completeness and zero-parse-diagnostic claims verified by re-parsing all 587 files with both script kinds (`parsecheck.mjs`, using the oracle's own TypeScript via `createRequire`, same resolution mechanism as the baseline extractor).
- Empty-struct sample verified against source: `packages/client/config/src/types.ts` line 19 (`SyncedConfigRef<T> extends Volatile<T>, ObservableSnapshot<VolatileSnapshot<T>> {}` → `pub struct SyncedConfigRef {\n\n}` in `types.generated.rs`).
- 5 `.ts` files are parsed as TSX by the heuristic (HTML-in-string artifacts in `packages/client/remote-connection/src/login-page.ts` lines 50/151/153 and others) — zero diagnostics in this lane, but no corruption detection exists; see EXTRACT-TSX-HEURISTIC-008.
- Generated IR/skeletons were **not** copied into this artifact directory (too large); `/tmp/ts2rust-validation-ui-foundation` was deleted after analysis.
