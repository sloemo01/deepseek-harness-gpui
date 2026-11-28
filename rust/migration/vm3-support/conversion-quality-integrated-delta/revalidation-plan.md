# Conversion-quality integrated delta revalidation plan

Integrated head audited: `57a22bc1c9747bb065bf72aa8a7435697f503641` (`57a22bc1c9`). Pre-integration pipeline baseline: `4e26708c6bbcd74823115e1e50aa333a6556a00e`. Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

This pass was read-only. It did not edit production `rust/crates`, manifests, workspace/ownership files, `rust/tools`, oracle files, or git state, and it did not run broad compilation.

## 1. What 57a22bc1c9 already answers

- **Pipeline semantics are current evidence, not stale.** `pipeline-ir-construct-coverage` was rerun at `57a22bc1c9`; its README records an empty diff for `rust/tools/TS2RUST.md`, `ts2rust-extract.mjs`, `ts2rust-skeleton.mjs`, and `ts2rust_bundle.py` from `4e26708c6` to integrated head. Independently, `git diff --name-only 4e26708c6..57a22bc1c9 -- rust/tools` has **0 files**.
- **Broad pre-integration placeholder scans are stale.** At integrated head, **418/427 principal lanes.json target rows (97.89%)** are substantive static content; **0** are placeholder-only. Nine are small surfaces requiring review and two substantive rows retain stale placeholder comments.
- **Named former placeholders now have substantive content.** Examples: `boot/plugin-manager u094a` 2101 lines, `ui-settings-models u150a` 3243 lines, `ui-settings-account u152a` 219 lines, `remote-connection u134a` 1281 lines, `ui-schedule u148a` 9492 lines, `ui-plugin-manager u151a` 517 lines, plus preset registry/persona/UI units.
- **Marker-only status is unreliable.** `client-ui-forge u048a` (12,701 lines) and `webworker-runtime u052a` (1,099 lines) still contain the exact placeholder sentence in `mod.rs` but are substantive; conversely many four-line placeholder units are real gaps.

## 2. What is stale in the pipeline reports

The stale portions are implementation-dependent production-scope conclusions, especially broad target-scope placeholder/product-parity rows in:

- `pipeline-conversion-experimental-b` — pre: 24/49 broad targets placeholder; integrated: broad principal scopes are substantive or small, though fine chunks remain defective.
- `pipeline-conversion-plugin-apps-shell` — pre: 16 broad placeholder defects; integrated: broad principal scopes non-placeholder, but boot/plugin split chunks and runtime composition remain blockers.
- `pipeline-conversion-ui-conversation-tools` — pre: 6 exact broad placeholder scopes; integrated: all 56 principal scopes substantive, but 38 nonprincipal rows remain placeholder-only.
- `pipeline-conversion-ui-settings-workspace` and downstream Settings parity summaries that cite `u150a`, `u152a`, `u151a`, `u134a`, or `u148a` as placeholders. Those citations are stale at 57a.

Do not use those rows to close or re-open implementation status without a fresh fine-grained ownership scan.

## 3. What remains valid pipeline/source-extraction evidence

Because `rust/tools` is unchanged, these remain valid and blocking:

1. **Nondeterminism:** `ts2rust-extract.mjs:136` emits wall-clock `generatedAt`; repeated IR bytes differ.
2. **Export identity/topology:** export declarations/assignments are raw-only; variable exports collapse to `FirstStatement`; no dependency graph, cycle detection or topological order exists.
3. **Callable coverage:** classes, constructors, methods/accessors, arrows, object-literal methods, generators and overload relationships are extracted incompletely or not rendered.
4. **Type semantics:** unions/intersections/brands/generics/utility types/discriminated unions/optional and function types are corrupted or erased; the 41-case corpus passed only 8 cases.
5. **TSX/JSX:** the `</`/`/>` heuristic misclassifies `.ts` files; expression-contained JSX remains opaque; CSS/assets are filtered without an asset manifest.
6. **Fixtures:** the pipeline emits zero behavior fixtures and lane inputs carry zero test/spec files.
7. **Silent omissions:** skeleton outputs lack a complete machine-readable coverage ledger, source spans, owner IDs and fail-loud diagnostics.

## 4. Integrated-head delta that blocks deterministic migration

The central new finding is **ownership compression without traceability**:

- Manifest rows scanned: **662 target-scope rows** across **472 implementation units**.
- Placeholder-only rows: **222/662 (33.53%)**, covering **310,418/691,152 oracle LOC (44.91%)**.
- Principal rows: **427**; 418 substantive/static, 9 small-surface, **0 placeholder-only**.
- Nonprincipal fine rows: **235**; **222 placeholder-only (94.47%)**, covering **310,418/329,558 nonprincipal oracle LOC (94.19%)**.
- Placeholder rows span **222 unique unit IDs** and **64 crates/source packages**.

This means integration made broad package-entry scopes look complete while leaving most fine split chunks formally empty. In sampled cases (`ui-settings-general`, `ui-settings-models`, `boot/app-boot`, `plugin-manager`, core session/tools), portions of the missing chunk behavior appear compressed into sibling principal units. That may be useful implementation work, but it is not deterministic migration ownership: an auditor cannot mechanically prove which Rust file implements each assigned oracle file.

## 5. Product-critical samples at 57a22bc1c9

| Surface | Integrated evidence | Verdict |
|---|---|---|
| Agent presets | `preset/agent-preset u102a` 216 lines; registry `u103b` 1800; UI `u154a` 3516/`u154b` 4587. `register_presets` has no production caller outside tests; `dsh-gpui` has zero `AgentPreset` references. | static implementation present; runtime parity unproven/blocking |
| Built-in plugins | `boot/plugin-manager u094a` 2101 and UI units substantive, but `u094b/u094c` and `u151b` placeholder-only; `rust/apps/dsh` starts only `HostState::default` host service. | incomplete composition/activation |
| Models/providers | pi-ai `u084a` 431 lines but `u084b/u084c` placeholders; Rust has 10 hardcoded provider entries vs oracle 42 and misses NVIDIA; DeepSeek endpoint/auth diverge. | critical parity defect |
| Models settings | `u150a` 3243, `u155b` 7369, `u155c` 4694 substantive; `u150b/u150c` placeholders; `u155b/README.md:5-9` still requires host adapters. | substantial fragments, unbound/unvalidated |
| General settings | `u158a` 2330 substantive; `u158b` 1775 oracle LOC and `u158c` 763 oracle LOC remain 4-line placeholders; no `settings` reference in `dsh-gpui`. | ownership compression + unreachable surface |
| Settings/More | `dsh-gpui/Cargo.toml:12-16` has only prelude/gpui/host/tokio; `main.rs:23-33` actions omit Settings/More; keybindings `main.rs:873-880` have no `settings.open`. | product runtime absent |
| Core runtime | agent-loop `u029a` 373 lines for 2066 oracle LOC; session `u023b/u023c` and tools `u022b` placeholders. | compressed/incomplete |
| API gateway | `u001` 7956 lines/16 files substantive; integrated baseline audit still reports compression, binary attachment and negative-zero drift. | requires behavioral correction/validation |

## 6. Revalidation sequence

### P0 — accountability before more conversion

1. Generate an oracle-file → manifest unit → owner lane/support lane → implementing Rust file matrix for all 4,144 manifest file references.
2. For each of the 222 placeholder-only rows, choose exactly one disposition:
   - implement in-place;
   - document supersession by an exact implementing Rust file/range and update ownership metadata through the owning process;
   - or explicitly retire the oracle behavior with product approval (not expected for required scope).
3. Fail validation on undocumented cross-unit compression. Line count is not evidence of parity.

### P1 — deterministic conversion pipeline

1. Remove wall-clock bytes from deterministic IR or isolate nondeterministic metadata.
2. Implement structured export/import graph and stable topological/cycle output.
3. Add a complete construct coverage ledger: every AST behavior/type/UI construct gets `converted`, `deferred`, `unsupported`, or `rejected` plus owner/source span/reason.
4. Replace type fallthrough with explicit lowering and hard diagnostics.
5. Parse TS/TSX by extension; structurally recurse into JSX expressions; carry CSS/asset manifests.
6. Emit oracle fixture references and machine-readable validation harness manifests.

### P1 — compile and product wiring

1. Run owned compile/test validation outside this constrained support lane. Start with the crates implicated above, then the workspace gate.
2. Wire native composition: base/web/headless profile boot, built-in plugin registry, preset registry/mounter, conditional `!!js` bridge, and service/tool registration.
3. Mount Settings/More in `dsh-gpui`; add dependencies/routes/actions/keybindings and preserve dynamic slot/factory composition.

### P1 — Nehal-required product surfaces

- **Agent presets:** all four presets (`standard`, `ptc`, `minimal`, `cordis`), persona, remote list/read/select, blank-session locking, composition inventory, analytics, Settings/Create-plugin UI and disposal.
- **Built-in plugins:** all 230 inventoried plugin surfaces/271 bundle rows, conditional rows, tools/services/settings exposure, plugin manager/market lifecycle.
- **Models/providers:** all 42 providers/1,614 catalog models including NVIDIA, DeepSeek `/anthropic` + `x-api-key` behavior, Files/discovery/auth/retry/runtime and model-switch notices.
- **General settings and Settings/More:** complete 118-surface matrix with reachability, persistence, accessibility, keyboard/focus, loading/error/empty states and localization.

### P2 — behavior oracle replay

Use focused oracle-derived fixtures rather than broad uncontrolled tests:

- core session snapshots/model-visible reconstruction;
- gateway wire-protocol frames including compression/binary/negative-zero/cancellation;
- LLM provider recorded streams and error/retry matrices;
- plugin lifecycle/HMR/disposal composition tests;
- UI interaction screenshots and accessibility matrix after mounting.

## 7. Acceptance gates

A deterministic migration claim should not be accepted until all are true:

- 0 unexplained placeholder-only target rows; every supersession explicit and machine-readable.
- Byte-identical repeated pipeline output for identical input.
- 100% construct accountability; 0 silent drops.
- Export/specifier/default/type-only coverage 100% in controlled and oracle barrel fixtures.
- Type corpus: 0 invalid Rust and 0 silent semantic corruption.
- Native boot composes required profiles/presets/plugins and exposes Settings/More in `dsh-gpui`.
- Focused oracle behavior fixtures pass for the product-critical surfaces above.
