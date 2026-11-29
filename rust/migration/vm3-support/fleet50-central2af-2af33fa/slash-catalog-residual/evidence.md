# Slash catalog residual — fleet50 validation evidence

Lane: `slash-catalog-residual`  
Exact Rust/GPUI candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Generated: 2026-11-29T08:52Z

This revalidation uses exact candidate source (`git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` and exact-tree `git grep`/`git diff`) as authority. fleet45/fleet48 outputs were reread only for continuity and overlap classification; no old conclusion was copied as current evidence. The mutable parent checkout was not used as product evidence, no source was edited, no branch was switched, and no commit/PR was created.

## Runtime freshness and serialization

Runtime validation is **blocked by missing fleet50 build output**, not by inference from an old binary.

- Required manifest: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`.
- The directory and manifest were absent at every once-per-minute poll recorded in `manifest-poll.log` (attempts 0–11, 2026-11-29T08:41Z–08:52Z).
- `runtime-status.json` records: `binary_built_at` empty, `launch_time` empty, `screenshot_time` empty.
- No fleet48/fleet49 binary was substituted. No `dsh`, `dsh-gpui`, or app process was launched, so `/tmp/dsh50-runtime-lock` was not acquired.
- The poller was stopped after static validation completed with the manifest still absent.

Static evidence is therefore the sole behavior authority. Every pass-static/partial row in `pass-fail-matrix.json` explicitly means source-shaped only, not runtime proven.

## Scope note: adjacent WASM browser implementation

The exact commit also contains `rust/crates/client/web/src/browser_app.rs`, but `rust/crates/client/web/src/lib.rs:7-10` compiles that module only for `target_arch = "wasm32"` and `browser_app.rs:10` repeats the same cfg. This lane's inherited fleet45 defect set concerns the native GPUI production surface `rust/apps/dsh-gpui`. The parallel wasm implementation does not execute inside the native GPUI production path and cannot clear or worsen the native defects evaluated here. It was not runtime validated because the required manifest was absent.

## Mechanical artifacts

- `candidate-main-excerpts.txt` — production GPUI candidate excerpts.
- `candidate-u144b-popup-excerpt.txt`, `candidate-u144b-surface-excerpt.txt`, `candidate-u144b-directory-excerpt.txt`, `candidate-u144b-skill-menu-excerpt.txt` — expanded support-core excerpts.
- `candidate-u141b-trigger-menu-excerpt.txt` — trigger detection and menu reducer excerpts.
- `candidate-u142b-model-popup-excerpt.txt` — model popup support-core excerpts.
- `candidate-u078a-textsearch-excerpt.txt` — Rust fuzzy-search implementation excerpt.
- `candidate-inputbar-decision-excerpt.txt` — input decision/overlay/key capture excerpts.
- `candidate-app-cargo-excerpt.txt` — exact GPUI app dependency evidence.
- `oracle-excerpts.txt` and `oracle-version-hashes.txt` — oracle excerpts and immutable oracle HEAD/file hashes.
- `exact-source-grep.txt` — positive/negative exact-tree grep evidence.
- `diff-and-hashes.txt` and `fleet48-to-fleet50-regression-hunks.diff` — continuity/regression evidence.
- `textsearch-comparison.json`, `compare-textsearch.mjs` — mechanical oracle-vs-Rust ranking comparison.
- `defects.json`, `pass-fail-matrix.json`, `result.json` — machine-readable conclusions.

## Defect conclusions

### SLASH-CATALOG-001 — residual, changed/worsened: client contributions absent; `/model` missing and `/file` fully removed

Oracle refs:

- `packages/client/ui-commands/src/client/service.ts:238-248` appends available registered contributions with label/description/icon.
- `packages/client/ui-conversation/src/client/apply.ts:302-310` registers `/file` with `IconPaperclipOutlineRegular` and `inputHub.canPickFiles` availability.
- `packages/client/ui-model-selection/src/client/index.ts:124-164` registers `/model` as `popupSelect` with `IconDataOutlineRegular` and availability rules.

Candidate refs:

- `rust/apps/dsh-gpui/src/main.rs:12741-12777` builds menu rows only from host/skill `NativeCommandDescriptor` values.
- `exact-source-grep.txt` has no production synthesis of `name: "file"` or `name: "model"` and no `ui-commands` use in `rust/apps/dsh-gpui`.
- `rust/apps/dsh-gpui/Cargo.toml` includes `ui-model-selection`/`ui-input-trigger` but not `ui-commands` (`candidate-app-cargo-excerpt.txt`).
- `fleet48-to-fleet50-regression-hunks.diff` shows the leading hard-coded `/file` row and its pick-file invocation were removed without replacement.
- `main.rs:12791` and `12797` retain vestigial file/model ordering arms, proving intended contribution positions but no producer.
- `rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:1773-1845` has model popup behavior support, but it is not wired into production slash picking.

Impact/reproduction: open `/` in a normal native GPUI session. The oracle can show file and model contribution rows when available. Candidate source has no production path that creates either row; `/file` regressed from a partial hard-coded row at fleet48 to complete absence.

### SLASH-CATALOG-002 — residual: popupSelect remains unintegrated in GPUI slash

Oracle refs:

- `packages/client/ui-model-selection/src/client/index.ts:129-164` — `/model` popupSelect.
- `packages/client/ui-permission-presets/src/client/index.ts:186-201` — `/permission` popup decoration.
- `packages/client/ui-commands/src/client/popup.ts:132-189` — popup pending/ready/failed/retry/select state behavior.
- `packages/client/ui-commands/src/client/service.ts:254-277`, `370-388` — menu/Enter invocation routes through popup behavior.

Candidate refs:

- `exact-source-grep.txt`: no production `PopupSelectController`, `PopupSelectBehavior`, `ModelPopupBehavior`, or command decision-surface use in `rust/apps/dsh-gpui`.
- `main.rs:12215-12229` only inserts input-command claims or immediately executes bare commands.
- `u144b/mod.rs:260-525` and `u142b/mod.rs:1773-1845` contain expanded support, but those are library-only and unreachable from the app.
- The separate composer model/permission menu seats are not slash `popupSelect` integration.

Reproduction: type `/` and pick `permission` (or attempt absent `model`). The oracle opens a searchable popup; candidate inserts/executes command text with no popup surface.

### SLASH-CATALOG-003 — residual, changed/worsened: canonical `definitionId` support was deleted from production

Oracle refs:

- `packages/interaction/commands/src/types.ts:56-66` — optional `definitionId`.
- `packages/interaction/commands/src/builtin.ts:27-49` — canonical built-in identity and aliases.
- `packages/client/ui-commands/src/client/directory.ts:55-59` — exact-name then alias resolution through `definitionId`.
- `packages/client/ui-commands/src/client/presentation.ts:57-63` — canonical label/description/icon through `builtinCommandName`.

Candidate refs:

- `main.rs:1344-1349` deserializes only `name`, `description`, and `input`; there is no `definition_id` field.
- `exact-source-grep.txt` finds no `definitionId`/`resolve_native_command` in production main.
- `main.rs:5016-5029` typed command resolution compares exact command names or localized spellings chosen by exact `command.name`.
- `main.rs:12748-12804` and `12859-12866` localize/order/icon only exact English names.
- `fleet48-to-fleet50-regression-hunks.diff` shows `definition_id`, `resolve_native_command`, token spellings, and tests were deleted between fleet48 and this exact candidate.
- Correct canonical support exists in unused `u144b/surface.rs:64-78`, `242-307` and `u144b/directory.rs:158-181`.

Reproduction: serve goal with `definitionId` `@deepseek-ai/dsh-command-goal` but a scoped/renamed command name. Oracle renders canonical presentation and resolves `/goal`/`/`; candidate cannot even deserialize the identity, so canonical presentation and typed alias resolution fail.

### SLASH-CATALOG-004 — residual: catalogs are fetch-once caches and failures poison them empty

Oracle refs:

- `packages/client/ui-commands/src/client/service.ts:127-132` — invalidates on `commands/change`, preset selection, connection reset.
- `packages/client/ui-commands/src/client/directory.ts:61-88`, `107-147` — repulls after invalidation and retries failures/cold entries.
- `packages/client/ui-skill/src/client/index.ts:143-157`, `247-255` — failed fetches are evicted and preset/plugin/connection changes invalidate.

Candidate refs:

- `main.rs:12030-12033` returns if a command entry exists or is loading.
- `main.rs:12047-12049` inserts `Vec::new()` on `commands/list` error.
- `main.rs:12070-12083` uses the same fetch-once shape for skills and `unwrap_or_default()` swallows errors into empty rows.
- `exact-source-grep.txt` finds no catalog removal/clear or `commands/change`/preset invalidation.
- Correct invalidating directory support exists only in unused `u144b/directory.rs:91-131`.

Reproduction: open `/` once, install/remove a command or change preset, then reopen `/`: stale rows persist. Or fail the first catalog RPC, restore backend, and reopen `/`: candidate reuses cached empty rows.

### SLASH-CATALOG-005 — residual: skills are merged into commands and same-name skills vanish

Oracle refs:

- `packages/client/ui-skill/src/client/index.ts:167-183` — separate slash source named skill with order 2.
- `packages/client/ui-input-trigger/src/client/MenuView.tsx:137-154` — independent source groups.
- `packages/client/ui-skill/src/client/index.ts:223-232` — skill picking inserts plain `/name ` text.

Candidate refs:

- `main.rs:18876-18899` appends skills into the command vector and skips any same-name skill at `18878-18881`.
- `main.rs:18894-18897` fabricates `input: Some(...)` for skills.
- Because `main.rs:12743-12746` hides input-bearing rows outside leading position, every skill is hidden from inline triggers even though oracle skill rows carry no hint/input concept.
- Correct independent projection exists only in unused `u144b/skill_menu.rs:57-80`, `125-174`.

Reproduction: define a user-invocable skill sharing a command name and type `/`; oracle can render separate rows, candidate keeps only command. Type text before inline `/skill`; oracle skill rows remain candidates, candidate filters them out.

### SLASH-CATALOG-006 — residual: fuzzy ranking mechanically differs from oracle fuzzysort

Oracle refs:

- `packages/client/ui-commands/src/client/service.ts:250-251` — `TextSearchIndex` fuzzy keys `[name,label]`.
- `packages/util/text-search/src/index.ts:183-230` — subsequence scoring delegated to `fuzzysort`.

Candidate refs:

- `main.rs:12778-12786` uses `rust/crates/util/text-search` u078a.
- `u078a/mod.rs:141-188` is explicitly a dynamic-programming approximation.
- `diff-and-hashes.txt` shows the Rust unit is byte-identical to fleet45.
- `textsearch-comparison.json` reproduces the mismatch.

Concrete reproduction: names `[model,big-model,model-list,mxoxdxexl]`, query `mdl`: oracle order `[model,big-model,model-list,mxoxdxexl]`; Rust order `[model-list,model,big-model,mxoxdxexl]`. First-highlight and Enter/Tab selection can therefore diverge.

### SLASH-CATALOG-007 — residual: wrong/incomplete row artwork

Oracle refs:

- `packages/client/ui-commands/src/client/presentation.ts:41-47` — canonical glyphs, with permission using `PermissionIconFullAccessRegular`.
- `apply.ts:304-309` — file uses `IconPaperclipOutlineRegular`.
- `ui-model-selection/src/client/index.ts:129-134` — model uses `IconDataOutlineRegular`.

Candidate refs:

- `main.rs:12859-12866` hard-codes exact `goal`, `plan`, `feedback`, `compact`, `permission`, `export` only.
- permission uses `shield-outline`; no file/model branches exist; renamed built-ins receive no canonical glyph.
- Correct icon identities exist only in unused `u144b/catalog.rs:129-165` and u142b constants.

Reproduction: inspect `/` rows. Oracle permission/file presentation differs from candidate shield/missing-file presentation.

### SLASH-CATALOG-008 — residual: blocked/frozen state semantics wrong

Oracle refs:

- `packages/client/ui-conversation/src/client/input/facade.ts:96-102` — adjudicating/submitting/sending maps to frozen.
- `facade.ts:256-260`, `498-500` — tracking uses that tier and force-tracks frozen on submit.

Candidate refs:

- `main.rs:18612-18618` always passes `GuardTier::Plain` to `detect_trigger`.
- `main.rs:18820` hard-codes `blocked: false`.
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:156-166` keeps `locked` separate from `machine_busy`; overlay rendering passes only locked (`input_bar.rs:807-810`, `main.rs:18932`).
- u141b has the improved Frozen-aware core but production never derives that tier.

Reproduction: open `/` then submit or enter adjudicating/submitting/sending. Oracle freezes/dismisses trigger tracking; candidate keeps evaluating Plain state and never marks owner-blocked composers blocked.

### SLASH-CATALOG-009 — residual: plus button mutates the draft

Oracle ref:

- `packages/client/ui-conversation/src/client/apply.ts:546-558` — plus calls `inputTriggers.toggleSource` with a synthetic hit over the existing selection and does not insert text.

Candidate refs:

- `main.rs:13534-13558` appends whitespace plus `/` into the draft if no trigger exists.
- `input_bar.rs:1036-1048` emits `ToggleCommandMenu`; `main.rs:5070-5074` invokes that mutating function.

Reproduction: with a nonempty draft not ending in whitespace, click plus. Oracle opens the menu without editing; candidate inserts ` /`.

### SLASH-CATALOG-010 — residual: aggregate loading/empty state, not independent source generations

Oracle refs:

- `packages/client/ui-input-trigger/src/core/menu.ts:94-129` — per-source settle/fail generation fencing.
- `MenuView.tsx:137-154` — independent groups and pending skeletons.

Candidate refs:

- `main.rs:18874-18875` ORs command and skill loading into one boolean.
- `main.rs:12821-12832` shows skeletons only when the combined row vector is empty.
- `main.rs:18876-18899` pre-merges skill rows into commands.
- `u141b/mod.rs:588-665` now contains an oracle-shaped reducer, but `exact-source-grep.txt` finds no production use of `menu_reduce`/`seed_groups`.

Reproduction: delay only `skills/list` after `commands/list` has returned. Oracle shows ready commands plus a pending Skills group; candidate exposes a partial combined roster without an independent skill-pending affordance.

### SLASH-CATALOG-011 — structurally fixed in unreachable core, not product-fixed

`rust/crates/client/ui-commands/src/units/u144b/mod.rs:225-242` groups options then uses shared `TextSearchIndex` fuzzy labels plus substring details, structurally matching oracle `popup.ts:99-101`. This closes the fleet45 algorithm-shape defect in the support core, but the production GPUI path does not instantiate that core (SLASH-CATALOG-002), and the shared ranking defect remains (SLASH-CATALOG-006). It is therefore not counted as a user-facing fix.

### SLASH-CATALOG-012 — newly identified residual: no-match query traps keyboard in an empty logical menu

Oracle refs:

- `packages/client/ui-input-trigger/src/core/menu.ts:111-129` — empty ready groups are removed/failed and the menu closes when all ready groups are empty.
- controller/keymap arbitration then lets Enter pass or handles closure appropriately.

Candidate refs:

- `main.rs:18638-18659` keeps `slash_trigger_open` true when the unfiltered catalog or skill catalog is nonempty.
- `main.rs:12778-12786` can filter rows to zero.
- `main.rs:18901-18904` suppresses the overlay only when the unfiltered merged command vector is empty.
- `input_bar.rs:753-764` intercepts enter/tab/escape/up/down/home/end whenever `command_menu_open` is true.
- `main.rs:12176-12179` returns before even the Escape arm when `command_menu_candidates` is empty.

Reproduction: warm a nonempty catalog and type `/zzz-no-such-command`. Oracle auto-closes once ready groups are empty. Candidate leaves a logical empty menu open because the unfiltered catalog is nonempty, captures keys, and drops them in the empty-candidate early return; Enter never reaches submission/adjudication. This shape appears pre-existing rather than proven introduced at 2af33fae, so it is a newly identified residual, not a central regression.

## Regression-focused conclusion

The central candidate does not merely leave old slash-catalog gaps untouched. Relative to fleet48 it removes production canonical identity/typed alias support and removes the partial hard-coded `/file` row. The simultaneous expansion of unused support cores is real and useful as migration groundwork, but because `rust/apps/dsh-gpui` never consumes `dsh-client-ui-commands`, those cores do not improve user-facing GPUI slash behavior.

## Overall verdict

**Fail.** 11 defect entries are recorded in `defects.json`: 10 fleet45 overlaps remain residual (two materially worsened/changed), one is newly identified residual. One fleet45 popup-filter core issue is structurally fixed only in unreachable support code. Runtime visual validation remains blocked by absent fresh build output.
