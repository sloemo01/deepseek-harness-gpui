# TS2RUST conversion-quality report — plugin-apps-shell

## Verdict

**Status: complete-with-gaps.** The deterministic pipeline ran successfully at rewrite baseline `4e26708c6bbcd74823115e1e50aa333a6556a00e` and extracted every supported TypeScript/JavaScript input, but it is **not yet a safe conversion pipeline for this lane**. It is currently a useful inventory/IR generator with major skeleton-rendering and semantic-contract gaps.

## Exact command and coverage

Run from `/Users/devin/repos/deepseek-harness-gpui`:

```sh
python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane plugin-apps-shell --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-plugin-apps-shell
```

Observed output: `441` IR files; `460` interfaces, `4` enums, `204` aliases, `1283` functions, `16` JSX roots; bundle manifest `441` files.

- Lane assignment: **38 packages**, **463 unique assigned files**, **85,683 assigned physical lines**, **4,476,902 bytes**.
- Supported TS/JS inputs: **441 files**, all **441/441 (100.0%)** present in IR.
- Unsupported assigned inputs omitted by the bundle filter: **22/463 files (4.75%)** — **7 CSS** and **15 Python** files, **3,606 lines (4.21%)** and **126,692 bytes**.
- No supported-file extraction failure occurred. Independent parse validation using the extractor's exact script-kind heuristic found **0 parse diagnostics in 441 files**. One file (`apps/web/src/vite-env.d.ts`) is validly declaration-free in the IR.
- IR line metadata reports **82,518** lines versus **82,077** physical supported-source lines: exactly **+441** (one per file) due to `source.split('\n').length` at `rust/tools/ts2rust-extract.mjs:101`.

## Machine-extracted inventory

| Metric | Count / coverage |
|---|---:|
| Imports / export-array entries | 2104 / 1363 |
| Interfaces / enums / type aliases | 460 / 4 / 204 |
| Interface properties / non-property members | 1691 / 167 |
| Top-level function declarations rendered | 1283 / 1283 |
| Callable inventory (top-level functions + arrow initializers + class callable members) | 2069 |
| Function-signature coverage against that inventory | 62.01% |
| Recursive implementation-bearing function-like constructs / implementation-signature coverage | 4876 / 26.17% |
| Classes / class callable members / class properties | 113 / 720 / 415 |
| Variable declarations / initializers / arrow-function initializers | 698 / 685 / 66 |
| Top-level effect statements / export assignments / module declarations | 200 / 28 / 58 |
| JSX roots / TSX files with JSX | 16 / 7 |

## Critical objective gaps

1. **Flat generated namespaces collide.** `types.generated.rs` has 25 extra duplicate type-item definitions across 17 names (`Config` appears 9 times); `functions.generated.rs` has 109 extra duplicate function definitions across 57 names (`apply` 18, `main` 16). Example generated evidence is embedded in `unhandled-constructs.json`.
2. **Most implementation-bearing callables are not conversion units.** Recursive validation finds 4876 implementation-bearing function-like constructs, while the skeleton renders only 1276 implementation-bearing top-level signatures (**26.17%**), leaving 3600 closures/methods/constructors/nested functions outside the conversion checklist.
3. **Classes are absent.** 113 classes and 720 constructors/methods/accessors, including `PluginManager` (`packages/boot/plugin-manager/src/index.ts:325`) and `DynamicCordisRunnerService` (`packages/extensions/cordis-host-runner/src/index.ts:145`), have no skeleton representation.
4. **Variables can never render.** 698 variable declarations are labeled `FirstStatement`; the renderer checks `VariableStatement` (`rust/tools/ts2rust-skeleton.mjs:100-106`), so all constants and 66 top-level arrow/function initializers are omitted.
5. **Top-level execution is absent.** 200 effect statements plus 28 export assignments are not given executable conversion stubs; these include signal registration, Electron IPC registration, and plugin mounting.
6. **TypeScript type algebra is erased.** 144/204 type aliases (70.59%) are complex. Generated examples fabricate names such as `MExtendsVolatileVolatile` for `SchemaOutput` and erase `T`/`Promise` callback structure in `cosOperation`.

A separate **high-severity lane-coverage gap** is that assigned Python/CSS inputs are silently outside the bundle. This is not an extraction crash, but those inputs are explicitly assigned.

There are **6 critical** and **5 high** severity items in `unhandled-constructs.json`.

## Semantic conversion risks

The highest-risk semantic areas are branded/opaque IDs, serde/discriminated wire shapes, async streams and cancellation, class disposal, Cordis plugin registration effects, error typing, declaration-merged event maps, durable file formats, React-to-GPUI render behavior, localization/assets, and process/wire boundaries. See `semantic-conversion-risks.md` for exact source-path evidence and required oracle evidence.

## Oracle evidence

The lane has **693 nearby test files** and **609 fixture files** under package-level `tests/` trees, but coverage is uneven. Strong compact starting points include:

- `packages/boot/plugin-manager/tests/versions.spec.ts` (20 lines)
- `packages/boot/plugin-market/tests/parse.spec.ts` (20 lines)
- `packages/preset/agent-preset-registry/tests/composition-inventory.spec.ts` (27 lines)
- `apps/desktop/tests/locale-cache.spec.ts` (62 lines)
- `apps/desktop-host/tests/quit-inspection.spec.ts` (104 lines) and `file-drag.spec.ts` (87 lines)

Vendored Cordis foundation packages have **zero nearby package-level tests** in this oracle tree, so their conversion requires additional upstream or downstream integration oracles. Recorded-session oracle roots also relevant to this lane include `snapshots/web/plugin-recommendations`, `snapshots/web/cordis-tool-round`, and `snapshots/sdk/desktop-context`. See `oracle-fixture-plan.json` for compact extraction plans.




## Product-surface parity update — presets, plugins, models, General, Settings/More

Nehal's updated requirement is explicit: **agent presets, built-in plugins, model/provider settings, General settings, and Settings/More surfaces are all required; none is optional**. `product-surface-parity.json` is now the machine-readable register.

- **16 lane production target scopes are explicit placeholders** (`Replace this placeholder` or equivalent). These are now classified as blocking parity defects with owning crate/unit and oracle evidence. They include `dsh-app-web` (`rust/apps/web/src/units/u017b/mod.rs:3`), `dsh-boot-plugin-manager` (`rust/crates/boot/plugin-manager/src/units/u094a/mod.rs:3`), `dsh-boot-plugin-market` (`rust/crates/boot/plugin-market/src/units/u099b/mod.rs:3`), the four dynamic-Cordis crates, and the vendored runtime foundations.
- **Agent presets are a parity defect even where Rust code exists.** The oracle exposes `@Remote` `list`/`read`/`select` at `packages/preset/agent-preset-registry/src/index.ts:209`, `:232`, `:363`, and `selectedDefault` is Settings-edited at `src/preset.ts:16`. Production `rust/crates/preset/agent-preset-registry/src/units/u103b/mod.rs:389` only provides an in-process service; no equivalent remote/select/Settings wiring or composition-inspection surface was found.
- **Built-in plugin management is absent.** `PluginManager` (`packages/boot/plugin-manager/src/index.ts:325`) and Plugin Market Settings-driven index behavior (`packages/boot/plugin-market/src/index.ts:46`, `:195`) both map to three-line placeholder scopes.
- **Model/provider and General/Settings/More UI ownership is cross-lane, but this lane owns mandatory infrastructure.** The oracle slot catalog in `packages/extensions/cordis-client-runner/src/client/slot-catalog.ts:4095` (`settings.general.item`), `:4560` (`settings.section`), `:4307`/`:4315` (model settings slots), and `:6164` (SettingsRoot) maps to placeholder `rust/crates/extensions/cordis-client-runner/src/units/u092/mod.rs:3`; `rust/apps/web/src/units/u017b/mod.rs:3` is also a placeholder.
- **Desktop shell settings persistence is missing.** Oracle `apps/desktop/src/settings-file.ts:1` and `apps/desktop/src/settings.ts:14` define validated settings/channel persistence with oracles in `apps/desktop/tests/settings-file.spec.ts:189`; a scoped production scan found no settings symbols in `rust/apps/desktop/src/units/u012a`.

## Artifact guide

- `conversion-quality.json` — aggregate and per-package machine-readable metrics.
- `crate-unit-coverage.csv` — one row per package/crate/target scope.
- `unhandled-constructs.json` — severity-ranked extractor/skeleton gaps with targeted generated excerpts.
- `semantic-conversion-risks.md` — risk register tied to exact source paths/lines.
- `oracle-fixture-plan.json` — reusable compact oracle fixture plan.
- `analyze_pipeline.py`, `validate_parse.mjs`, and `validate_function_inventory.mjs` — validation scripts used to compute these artifacts.

Temporary generated output under `/tmp/ts2rust-validation-plugin-apps-shell` is intentionally not copied into final artifacts and should be deleted after validation.
