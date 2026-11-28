# UI foundation overlap reconciliation

Read-only reconciliation evidence for `origin/devin/lane-ui-foundation` against the UI-foundation scopes reassigned to support lanes. No implementation file, manifest, ownership file, TypeScript oracle file, or git ref was modified. Regenerate the machine-readable evidence with:

```sh
python3 rust/migration/vm3-support/overlap-ui-foundation/validate_overlap.py
```

Inputs and outputs are pinned in `overlap-report.json`; file-level rows are in `overlap-files.csv`; scope rows are in `scope-summary.csv`.

## Verified snapshot

- Lane ref inspected: `origin/devin/lane-ui-foundation` = `2ad91680d80c8ecb3b78f53355cb13d499d23ce3` (`2026-11-27T18:54:43-08:00`).
- Integration/base ref inspected: `origin/gpui-rust-rewrite` = `11b690809265bc02b50f6e292a51bba4e64243bd`.
- Ownership snapshot: `rust/migration/vm3-support/ownership/dsh-ownership-report.json`, generated `2026-11-28T02:57:49.734247Z`.
- The ownership map carves **16 UI-foundation scopes** into five support lanes. Those scopes cover **468 TypeScript oracle files / 69,146 oracle LOC**.
- In the lane branch diff under `rust/crates/client`, **73 files** changed. **32 are inside support-owned UI-foundation scopes** (20 Rust files and 12 READMEs; 19 additions, 13 modifications). **41 files are outside those support scopes** and belong to the lane's retained residual work.
- Lane overlap touches **13 of 16** support scopes. The three support scopes with no visible lane diff are:
  - `rust/crates/client/remote-connection/src/units/u134a` (`vm1-ui-connection-theme`)
  - `rust/crates/client/ui-trajectory/src/units/u132a` (`vm1-ui-trajectory-dockkit`)
  - `rust/crates/client/ui-tool/src/units/u127a` (`support-ui-toolkit`)
- The overlap grew after the ownership snapshot. The snapshot recorded 25 overlap files at lane head `ad25fba56795cd7441b34b210e6baf749dc64f88`; the current lane head is 13 commits newer and has 32 overlap files. The seven newly visible overlap paths are:
  - `rust/crates/client/ui-dockkit/src/units/u128a/layout.rs`
  - `rust/crates/client/ui-input-trigger/src/units/u141b/README.md`
  - `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs`
  - `rust/crates/client/ui-model-selection/src/units/u142b/README.md`
  - `rust/crates/client/ui-model-selection/src/units/u142b/mod.rs`
  - `rust/crates/client/ui-session-status/src/units/u145c/README.md`
  - `rust/crates/client/ui-session-status/src/units/u145c/mod.rs`
- `origin/devin/lane-ui-foundation:rust/crates/client/ui-layout/src/units/u147a/README.md:9` itself states that ownership is the original lane **minus support assignments** and that earlier files in reassigned scopes remain available to their new owners.

## Support implementation visibility

This is the limiting fact for a literal lane-versus-support-code comparison:

| support lane | ownership snapshot head | snapshot changed files | object visible locally |
|---|---:|---:|---|
| `vm1-ui-primitives` | `11b690809265bc02b50f6e292a51bba4e64243bd` | 0 | yes |
| `vm1-ui-connection-theme` | `11b690809265bc02b50f6e292a51bba4e64243bd` | 0 | yes |
| `support-ui-toolkit` | `11b690809265bc02b50f6e292a51bba4e64243bd` | 0 | yes |
| `vm1-ui-trajectory-dockkit` | `7bfd6b98f32aab161b601eb739db7217792277ee` | 13 | **no** |
| `support-ui-panels` | `318c625c68391e209b023735a942c14cd64c27cc` | 9 | **no** |

The sparse worktrees named in the snapshot (`/Users/devin/dsh-29support-worktrees/...`) are not present on this VM. Therefore the only directly inspectable support heads for primitives, connection/theme, and toolkit are the unmodified base commit. Direct behavioral comparison against the two lanes that had real changes at the snapshot (`vm1-ui-trajectory-dockkit`, `support-ui-panels`) is impossible from the visible object store.

## Exact overlapping files

`A` means the lane adds the file relative to the visible base; `M` means it modifies a base file. Every modified Rust `mod.rs` base blob is the three-line migration placeholder, while the lane blob is substantive implementation. Hashes, line counts, symbols, and tests are machine-readable in `overlap-files.csv` and `overlap-report.json`.

### `vm1-ui-connection-theme`

- `A rust/crates/client/connection/src/units/u139a/README.md`
- `M rust/crates/client/connection/src/units/u139a/mod.rs`
- `A rust/crates/client/connection/src/units/u139a/recovery.rs`
- `A rust/crates/client/locale/src/units/u145a/README.md`
- `A rust/crates/client/locale/src/units/u145a/dictionaries.rs`
- `M rust/crates/client/locale/src/units/u145a/mod.rs`
- `A rust/crates/client/modules/src/units/u137a/README.md`
- `M rust/crates/client/modules/src/units/u137a/mod.rs`
- `A rust/crates/client/shortcuts/src/units/u144a/README.md`
- `M rust/crates/client/shortcuts/src/units/u144a/mod.rs`
- `A rust/crates/client/shortcuts/src/units/u144a/persistence.rs`
- `M rust/crates/client/store/src/units/u139b/mod.rs`
- `A rust/crates/client/ui-theme/src/units/u138a/README.md`
- `A rust/crates/client/ui-theme/src/units/u138a/dictionaries.rs`
- `M rust/crates/client/ui-theme/src/units/u138a/mod.rs`

### `vm1-ui-primitives`

- `A rust/crates/client/ui-primitives/src/units/u129a/README.md`
- `M rust/crates/client/ui-primitives/src/units/u129a/mod.rs`

### `vm1-ui-trajectory-dockkit`

- `A rust/crates/client/ui-dockkit/src/units/u128a/README.md`
- `A rust/crates/client/ui-dockkit/src/units/u128a/layout.rs`
- `M rust/crates/client/ui-dockkit/src/units/u128a/mod.rs`

### `support-ui-toolkit`

- `A rust/crates/client/ui-commands/src/units/u144b/README.md`
- `A rust/crates/client/ui-commands/src/units/u144b/directory.rs`
- `M rust/crates/client/ui-commands/src/units/u144b/mod.rs`
- `A rust/crates/client/ui-commands/src/units/u144b/popup.rs`
- `A rust/crates/client/ui-input-trigger/src/units/u141b/README.md`
- `M rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs`
- `A rust/crates/client/ui-model-selection/src/units/u142b/README.md`
- `M rust/crates/client/ui-model-selection/src/units/u142b/mod.rs`
- `A rust/crates/client/ui-slots/src/units/u143b/README.md`
- `M rust/crates/client/ui-slots/src/units/u143b/mod.rs`

### `support-ui-panels`

- `A rust/crates/client/ui-session-status/src/units/u145c/README.md`
- `M rust/crates/client/ui-session-status/src/units/u145c/mod.rs`

## Divergent behavior and completeness evidence

### Verified behavior in the lane overlap

The lane implementations are not broad copies of the TypeScript packages. They are adapter-free native cores plus integration contracts:

- Connection: RPC target validation, unary/multipart response framing, mux uplink/downlink state, and recovery generation/deadline logic. Public symbols include `Target` at `connection/src/units/u139a/mod.rs:58`, `UnaryCall` at `:103`, `Mux` at `:284`, and `recovery::Controller` at `recovery.rs:100`. The README explicitly leaves authentication and socket I/O to callers (`connection/.../README.md:5`).
- Locale: ordered language selection, dictionary registration/unregistration, interpolation, and preference recovery. `LocaleRuntime` is at `locale/src/units/u145a/mod.rs:55`; `DICTIONARIES` is at `dictionaries.rs:2`.
- Modules: graph validation and release-gated roster planning, not execution. `Graph` is at `modules/src/units/u137a/mod.rs:69`; `Roster` at `:175`. The README explicitly says runtime loading, activation rollback, and disposal are not provided (`modules/.../README.md:5`).
- Shortcuts: physical-key bindings, conflict projection, document validation, and serialized preference writes. `Binding` is at `shortcuts/src/units/u144a/mod.rs:97`; `effective` at `:457`; `Preferences` at `persistence.rs:49`.
- Store: observable snapshots plus scoped persistence. `SnapshotStore` is at `store/src/units/u139b/mod.rs:67`.
- Theme: settings parsing, font normalization/resolution, and eight `settings.theme` dictionaries. `ThemeSettings` is at `ui-theme/src/units/u138a/mod.rs:57`; `ResolvedTheme` at `:167`; `DICTIONARIES` at `dictionaries.rs:2`. Shell resolution/application is explicitly caller-owned (`ui-theme/.../README.md:3`).
- Primitives: only a small GPUI control facade is visible in the overlap: `button` at `ui-primitives/src/units/u129a/mod.rs:31`, `checkbox` at `:100`, `switch` at `:150`, `menu_surface` at `:187`, `relative_time` at `:208`, and `file_size_text` at `:228`. The README explicitly says menu surfaces do **not** implement OS backdrop blur or popup routing (`ui-primitives/.../README.md:5`).
- Dockkit: geometry/hit-testing, constraints, spring behavior, split tree, operations, focus/undo sequencing. `Rect` is at `ui-dockkit/src/units/u128a/mod.rs:61`; `clamp_sizes` at `:189`; `Dock` at `layout.rs:68`; `Sequencer` at `layout.rs:600`. View construction, content IDs, measured rectangles, and frame-time driving are shell-owned (`ui-dockkit/.../README.md:3-5`).
- Commands: command directory refresh/fencing and popup selection state, not views/RPC/draft writes (`ui-commands/.../README.md:5`). Key types are `Directory` at `directory.rs:41` and `Popup` at `popup.rs:77`.
- Input trigger: UTF-8 caret detection and async menu candidate state. `detect` is at `ui-input-trigger/src/units/u141b/mod.rs:33`; `Menu` at `:97`.
- Model selection: shared catalog loading and projection-fenced picker state. `Directory` is at `ui-model-selection/src/units/u142b/mod.rs:84`; `Picker` at `:214`. Adapter-owned projection subscription, RPC, analytics, and GPUI views are explicit (`ui-model-selection/.../README.md:5`).
- Slots: registration ownership, authorization, shadowing, and dispatch ordering. `Registry` is at `ui-slots/src/units/u143b/mod.rs:197`; view/factory/store instantiation is explicitly outside the registry (`ui-slots/.../README.md:5`).
- Session status: committed reading state, reminder suppression, and acknowledgement bookkeeping. `Reading` is at `ui-session-status/src/units/u145c/mod.rs:32`; `Acknowledgements` at `:99`. Access grants, stream lifetimes, and RPC stay adapter-owned (`ui-session-status/.../README.md:5`).

The overlap contains **34 lane test functions**; names and line numbers are in `overlap-report.json`. No compilation was run because of the VM resource constraint, so test presence is not evidence that the branch builds.

### TypeScript-oracle spot checks

These are verified source comparisons, not exhaustive port audits:

- **Connection route shape differs.** The TypeScript browser caller intentionally strips the leading slash: `packages/client/connection/src/client/rpc.ts:43-45` comments that a page posts the document-relative form and line 45 uses `` `${channel}/${endpoint}`.slice(1) ``. The lane test instead expects `"/api/$events/result"` at `rust/crates/client/connection/src/units/u139a/mod.rs:387`. This may be a deliberate native-carrier adaptation, but it is a real externally visible divergence that the support owner must adjudicate rather than merge accidentally.
- **Connection validation is closely aligned.** TypeScript target patterns are at `packages/client/connection/src/client/rpc.ts:8-9` and `assertTarget` at `:173-180`; the lane mirrors the channel and segment rules in `Target::new` at `rust/crates/client/connection/src/units/u139a/mod.rs:64-84`.
- **Menu material deliberately diverges.** TypeScript `MenuSurface` is explicitly the shared material plus “the macOS backing that lets Chromium blur transparent windows” at `packages/client/ui-primitives/src/MenuSurface.tsx:1`, with transitions exported at `:8`. The lane README states that OS backdrop blur and popup routing are not implemented (`rust/crates/client/ui-primitives/src/units/u129a/README.md:5`). This is an intentional/incomplete native boundary, not a hidden equivalent.
- **Button taxonomy is aligned but narrow.** TypeScript exports `ButtonVariant = 'primary' | 'ghost' | 'outline' | 'toolbar'` at `packages/client/ui-primitives/src/Button.tsx:9`; lane `ButtonKind` has the same four variants at `rust/crates/client/ui-primitives/src/units/u129a/mod.rs:16-22`. Alignment of these variants does not imply the remaining primitive surface is ported.
- **Dock constants and core geometry are closely aligned.** TypeScript `zoneInRect` and `insertionIndex` are at `packages/client/ui-dockkit/src/engine/geometry.ts:44-62`, `SPLIT_MINIMUMS` at `:105`, `halvesFit` at `:127-138`, and spring constants at `packages/client/ui-dockkit/src/engine/spring.ts:23-30`. The lane carries matching constants and logic around `rust/crates/client/ui-dockkit/src/units/u128a/mod.rs:250-282` and has an oracle-order test at `:360-373`. The lane API splits `halves_fit` by axis rather than returning TypeScript's `{ row, column }` pair, so API shape is not one-to-one.

### Completeness scale by scope

The following is a scale signal, **not a semantic completion percentage**: Rust is denser and the native port intentionally splits adapter responsibilities. Still, the gap is too large in several scopes to treat the lane files as wholesale ports.

| scope | owner | lane Rust lines | oracle LOC | lane Rust/oracle | lane tests |
|---|---|---:|---:|---:|---:|
| `ui-primitives/u129a` | `vm1-ui-primitives` | 261 | 18,997 | 0.014 | 1 |
| `ui-trajectory/u132a` | `vm1-ui-trajectory-dockkit` | 0 | 13,870 | 0 | 0 |
| `ui-tool/u127a` | `support-ui-toolkit` | 0 | 6,293 | 0 | 0 |
| `ui-dockkit/u128a` | `vm1-ui-trajectory-dockkit` | 1,134 | 5,457 | 0.208 | 5 |
| `remote-connection/u134a` | `vm1-ui-connection-theme` | 0 | 3,736 | 0 | 0 |
| `modules/u137a` | `vm1-ui-connection-theme` | 366 | 3,464 | 0.106 | 2 |
| `ui-theme/u138a` | `vm1-ui-connection-theme` | 709 | 2,994 | 0.237 | 2 |
| `connection/u139a` | `vm1-ui-connection-theme` | 831 | 2,315 | 0.359 | 5 |
| `ui-input-trigger/u141b` | `support-ui-toolkit` | 329 | 2,126 | 0.155 | 2 |
| `ui-model-selection/u142b` | `support-ui-toolkit` | 345 | 2,085 | 0.166 | 2 |
| `ui-slots/u143b` | `support-ui-toolkit` | 481 | 2,061 | 0.233 | 2 |
| `ui-commands/u144b` | `support-ui-toolkit` | 554 | 2,001 | 0.277 | 2 |
| `locale/u145a` | `vm1-ui-connection-theme` | 841 | 1,344 | 0.626 | 3 |
| `shortcuts/u144a` | `vm1-ui-connection-theme` | 832 | 1,262 | 0.659 | 4 |
| `ui-session-status/u145c` | `support-ui-panels` | 245 | 742 | 0.330 | 2 |
| `store/u139b` | `vm1-ui-connection-theme` | 254 | 399 | 0.637 | 2 |

Concrete example: the TypeScript `ui-primitives` oracle scope lists 161 files, including `AnimatedRows`, `DiffBlock`, `ImageLightbox`, `InlineEditor`, `Input`, `JsonTree`, `Menu`, `Modal`, `SearchBlock`, `TerminalBlock`, `Toast`, and `Tooltip` implementations/styles. The overlapping lane file visibly implements only the six function areas listed above plus re-exports. That is verified file-name/symbol evidence, but it is not proof of absence if equivalent functionality exists in `dsh_ui_prelude`; a support owner must audit that dependency before deciding completeness.

## Merge/reconciliation guidance

### Hard ownership posture

1. Treat the 16 scopes as support-owned. `lane-ui-foundation` should not continue adding to them, even though its retained `ui-layout` README says earlier reassigned files remain available to new owners.
2. Do **not** merge `devin/lane-ui-foundation` wholesale. It contains 41 retained-residual files interleaved with 32 support-scope files, so wholesale merge imports ownership collisions.
3. Preserve the lane's overlapping work as reference material. It contains substantive state machines and tests that were written before/around reassignment; deleting it would lose evidence and potentially useful behavior.

### Textual conflict expectation

- All 13 `M` rows replace the same three-line placeholder `mod.rs` pattern. Any support implementation that also starts from the placeholder will textually conflict in `mod.rs` even if the semantics are complementary.
- The 19 `A` rows are add/add collision candidates where support chose the same file names (`README.md`, `dictionaries.rs`, `persistence.rs`, `recovery.rs`, `layout.rs`, `directory.rs`, `popup.rs`). They may merge cleanly only when support used disjoint file decomposition.
- `mod.rs` is the integration choke point for scopes split into multiple modules (`connection`, `shortcuts`, `ui-commands`, `ui-dockkit`, `ui-theme`, `locale`). Reconcile these files manually rather than using ours/theirs.

### Priority order

1. **Highest risk: `ui-dockkit/u128a`.** `vm1-ui-trajectory-dockkit` had 13 changed files at snapshot but its head object is unavailable locally. The lane now has overlapping `README.md`, `layout.rs`, and `mod.rs`; `layout.rs` appeared after the ownership snapshot. Obtain the support commit/objects before choosing any resolution.
2. **Highest risk: `ui-session-status/u145c`.** `support-ui-panels` had 9 changed files at snapshot but its head object is unavailable locally. Both lane overlap files appeared after the ownership snapshot. Obtain the support commit/objects before integration.
3. **Medium risk: `support-ui-toolkit` scopes.** Snapshot head was unchanged base, but the lane covers four of five toolkit scopes. Re-check current support work before adopting lane code. `ui-tool/u127a` is clean because the lane does not touch it.
4. **Medium risk: `vm1-ui-connection-theme` scopes.** Snapshot head was unchanged base, but the lane covers six of seven scopes. `remote-connection/u134a` is clean because the lane does not touch it.
5. **Seed-only: `ui-primitives/u129a`.** The lane's 261-line control facade is useful as a native styling/behavior seed, but it is self-evidently not a complete substitute for the 161-file oracle scope.

### Suggested owner review disposition

These are recommendations, not verified semantic equivalence:

- **Strong candidates for owner review/adoption:** connection framing/recovery, locale runtime/dictionaries, shortcut binding/persistence, store snapshot/persistence, dock geometry/layout sequencing, slot registry. They are substantive, test-bearing, adapter-free cores.
- **Candidates as model seeds only:** commands directory/popup, input-trigger menu, model-selection picker, session-status reading state. Their READMEs explicitly leave RPC, streams, GPUI views, analytics, draft writes, and lifecycle adaptation outside the model.
- **Do not treat as complete:** primitives, modules, theme. Each has explicit caller-owned integration or missing runtime/view responsibilities; primitives additionally has a very large uncovered oracle surface.
- **No lane reconciliation needed:** `remote-connection/u134a`, `ui-trajectory/u132a`, and `ui-tool/u127a` have no visible lane diff in the inspected refs.

### Integration protocol

1. Freeze further lane commits in support-owned scopes.
2. Recover or publish the missing support heads `7bfd6b98f32aab161b601eb739db7217792277ee` and `318c625c68391e209b023735a942c14cd64c27cc` before integrating dockkit or session-status.
3. For each overlapping scope, have its support owner compare lane symbols/tests against their implementation and the TypeScript oracle. Record one of: adopt lane file, port selected behavior, reject as superseded, or split adapter/model responsibilities.
4. Manually reconcile every overlapping `mod.rs`; never resolve by branch-wide ours/theirs.
5. After selection, run the narrowest feasible compile/test target for the touched crate, then broader validation off this constrained VM. This lane did not run compilation.
6. Keep retained lane work (the 41 nonoverlap files) separate. It includes integration contracts such as `ui-layout` and should be merged according to the original lane owner, not as part of support-scope adoption.

## Fact/inference boundary

Verified facts above come from the ownership JSON, read-only `git diff`/`git show` output, exact blob content, file names, line numbers, and object-store visibility. Inferences are explicitly labeled as recommendations or risk. No claim is made that lane behavior is correct, complete, compiling, or equivalent to the TypeScript oracle; those require owner review and validation.
