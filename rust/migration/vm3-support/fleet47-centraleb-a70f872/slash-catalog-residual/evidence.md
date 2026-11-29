# fleet47 slash-catalog-residual evidence

Lane: `slash-catalog-residual`  
Exact candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Manifest integrated central: `eb495ec39`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 10 residual defects; no new slash-catalog defect identified.**

## Method and freshness

- Static candidate evidence used only immutable `git show` / `git grep` at exact commit `a70f8725f89a66a9ba425bb05e98adaf4003fe28` in `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not switched or edited.
- Oracle evidence was read from the recorded oracle checkout. Key excerpts with exact line numbers are in `oracle-excerpts.txt`.
- `/Users/devin/dsh-fleet47-runtime/build-manifest.json` names candidate/validation head `a70f8725f89a66a9ba425bb05e98adaf4003fe28` and `built_at` `2026-11-29T06:54:46.166035+00:00`.
- Both runtime binary SHA-256 values and sizes match that manifest (`binary-verification.json`): `dsh` `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, `dsh-gpui` `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`.
- Runtime visual interaction was **not run**: `/tmp/dsh47-runtime-lock` was owned by other active lanes at acquisition attempts (`runtime-lock-check.txt`). No lock was stolen, no dsh/dsh-gpui process was launched, no screenshot was captured, and no stale binary evidence was used. Static exact-source evidence is decisive for every reported defect.

## What changed since fleet45 — and what did not

The candidate now contains substantial wave26 support code: u141b menu generations/frozen support and view projection, u144b canonical catalog/contribution/popup/directory support, and u142b model popup behavior. Those are real implementation advances, but they are **not wired into the production GPUI slash composer**:

- `exact-source-grep.txt` finds zero `u144b` or `PopupSelectController` references under `rust/apps`.
- It finds zero production use of `project_trigger_menu` / `render_trigger_menu`.
- It finds zero production use of `MODEL_COMMAND_NAME`, `MODEL_COMMAND_ICON_GLYPH`, or `ModelPopupBehavior`.
- `rust/apps/dsh-gpui/src/main.rs` imports only `GuardTier`, `TriggerGuard`, and `detect_trigger` from u141b.

Most importantly, `function-continuity.json` proves these five production functions are byte-identical to fleet45: `ensure_command_catalog`, `ensure_skill_catalog`, `pick_command_candidate`, `command_menu_overlay`, and `toggle_composer_command_menu`. Therefore the old product behavior remains directly applicable rather than copied by inference.

## Mechanical source facts at exact candidate

1. `/model` is never synthesized in the production slash catalog. Exact grep finds no `name: "model"` construction in `main.rs`; only ordering literal `"model" => 12` at line 13393. `/file` is synthesized as a hard-coded partial row at `main.rs:13324-13335`: `definition_id: None`, empty description, `input: None`, no availability check.
2. `PopupSelectController` exists only in `u144b` implementation/tests (`u144b/mod.rs:269` onward). Production menu pick remains `main.rs:12787-12812`: file action, textual input claim, or immediate execute. No permission popup/decoration implementation is referenced.
3. Canonical identity is only half-used. `main.rs:1322-1411` carries/resolves `definitionId`, but menu localization (`13344-13359`), ordering (`13384-13400`), icons (`13455-13463`), menu-pick claims (`12796-12806`), and chip display (`19127-19153`) still match exact names. Correct canonical support in `u144b/surface.rs:236-307` is unwired.
4. Commands and skills are fetch-once caches. `main.rs:12402-12440` and `12442-12469` return whenever entries exist; errors insert empty vectors/catalogs at `12429` and `12461-12464`. Exact grep finds no invalidation event subscription or cache removal/clear in production main.
5. Skills are merged into the command vector and same-name skills are skipped at `main.rs:19251-19276`, instead of forming the oracle's independent `skill` source group.
6. Typed filtering uses u078a at `main.rs:13374-13382`. `u078a/mod.rs` is byte-identical to fleet45 (`unit-hashes.txt`); its alignment approximation is at lines 141-188. Re-running the mechanical comparison produced `textsearch-comparison.json`: query `mdl` ranks oracle `[model,big-model,model-list,mxoxdxexl]` vs Rust `[model-list,model,big-model,mxoxdxexl]`.
7. Slash artwork is hard-coded at `main.rs:13455-13463`: permission is `shield-outline`; file/model have no production glyph branch; renamed built-ins receive none. Correct icon identities exist in unwired `u144b/catalog.rs:129-165`.
8. Trigger detection always passes `GuardTier::Plain` at `main.rs:18966-18972` (and in the plus toggle at `13829-13859`); `blocked` is hard-coded false at `main.rs:19174`. u119c treats machine-busy separately from locked (`input_bar.rs:163-170`), while overlay rendering is gated only by locked (`input_bar.rs:894-897`, `main.rs:19303-19308`).
9. The plus launcher mutates the draft at `main.rs:13829-13859` by appending whitespace plus `/` when no trigger is active; oracle `apply.ts:546-558` toggles a synthetic hit over the existing selection.
10. Loading is aggregate: `main.rs:19249-19250` ORs command/skill loading and `13417-13429` renders skeletons only when the combined row vector is empty. The correct independent generation machinery exists in u141b but is not used by production.

## Oracle comparison anchors

- Contributions/filtering: `packages/client/ui-commands/src/client/service.ts:238-251`; `/file` registration `packages/client/ui-conversation/src/client/apply.ts:302-310`; `/model` popupSelect registration `packages/client/ui-model-selection/src/client/index.ts:124-164`.
- `/permission` popup decoration: `packages/client/ui-permission-presets/src/client/index.ts:186-201`.
- Catalog invalidation/failure semantics: `packages/client/ui-commands/src/client/service.ts:127-132`, `directory.ts:61-88` and `107-147`; skills `packages/client/ui-skill/src/client/index.ts:143-146`, `247-255`.
- Built-in identity/artwork: `packages/interaction/commands/src/types.ts:57-65`, `builtin.ts:27-49`, `packages/client/ui-commands/src/client/presentation.ts:41-47`, `57-63`.
- Skill source separation: `packages/client/ui-skill/src/client/index.ts:167-183`; independent rendering `packages/client/ui-input-trigger/src/client/MenuView.tsx:137-154`.
- Frozen tracking: `packages/client/ui-conversation/src/client/input/facade.ts:96-102`, `258-260`, `498-500`.
- Plus launcher: `packages/client/ui-conversation/src/client/apply.ts:546-558`.
- Text search: oracle `packages/util/text-search/src/index.ts:183-230`; Rust `rust/crates/util/text-search/src/units/u078a/mod.rs:141-188`.

## Defect disposition

- Residual: SLASH-CATALOG-001 through SLASH-CATALOG-010. Full details and reproduction steps are in `result.json` / `defects.json`.
- Fixed but unreachable in product: SLASH-CATALOG-011. The popup filtering core structurally uses the shared text-search contract, but production never wires popupSelect; shared u078a ranking remains defective under SLASH-CATALOG-006.
- New defects: none identified in the assigned slash-catalog surface.

## Files

- `result.json` — machine-readable verdict, defect classification, oracle/candidate references
- `defects.json`, `pass-fail-matrix.json`, `static-analysis.json` — machine-readable evidence
- `binary-verification.json`, `build-manifest-copy.json` — runtime freshness proof
- `function-continuity.json`, `unit-hashes.txt`, `exact-source-grep.txt` — fleet45-to-candidate mechanical continuity and unwired-support proof
- `candidate-main-excerpts.txt`, `candidate-support-unit-excerpts.txt`, `oracle-excerpts.txt` — exact line-numbered source evidence
- `compare-textsearch.mjs`, `textsearch-comparison.json`, `textsearch-comparison.stdout` — fuzzy ranking oracle comparison
- `runtime-lock-check.txt` — runtime serialization evidence
