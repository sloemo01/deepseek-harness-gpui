# fleet45 slash-catalog-residual evidence

Lane: `slash-catalog-residual`  
Candidate: `94dca89161d346718661593dcac0d0b06be36273`  
Oracle checkout head: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 10 residual defects; no new slash-catalog defect identified.**

## Method and freshness

- Static candidate evidence used only `git show` / `git grep` / `git diff` at exact commit `94dca89161d346718661593dcac0d0b06be36273` in `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not switched or edited.
- Oracle evidence was read from `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Runtime manifest `/Users/devin/dsh-fleet45-runtime/build-manifest.json` names the exact candidate and `built_at` `2026-11-29T06:01:22.763363+00:00`.
- Both runtime binary SHA-256 values match the manifest (`binary-verification.json`): `dsh` `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, `dsh-gpui` `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`.
- Runtime interaction was **not run**: `/tmp/dsh45-runtime-lock` was owned by other active lanes at each acquisition attempt (`runtime-lock-check.txt`). No lock was stolen, no dsh/dsh-gpui process was launched, no screenshot was captured, and no stale binary evidence was used. Static evidence is decisive for every reported defect.
- Static validation finished at `2026-11-29T06:08:08Z` (`static-finished-at.txt`).

## What changed since fleet44

`fleet44-to-candidate-main.diff` is only 241 lines and consists of the central028 separate composer model picker addition plus line-number movement. It contains no edit to `ensure_command_catalog`, `ensure_skill_catalog`, `command_menu_overlay`, `pick_command_candidate`, `toggle_composer_command_menu`, the slash trigger guard, skill merging, or slash icon mapping. The ui-commands, ui-input-trigger, and text-search units are byte-identical to fleet44 (`unit-hashes.txt`).

The new `model_picker.rs` and `main.rs:19161-19163` implement a separate composer model seat. This does **not** close the slash-catalog defect: the oracle has both a `/model` slash contribution and a composer seat; the candidate still lacks the `/model` slash contribution and all slash `popupSelect` wiring.

## Mechanical source facts

1. `/model` is never synthesized in the slash catalog. `contribution-grep.txt` finds only the ordering arm `"model" => 12`; no `name: "model"` construction exists.
2. `/file` is synthesized as a hard-coded partial row at `main.rs:13048-13060`: `definition_id: None`, empty description, `input: None`, no availability check. `main.rs:12517-12520` hard-codes invocation.
3. `PopupSelectController` and `dispatch_menu_pick` occur only inside `rust/crates/client/ui-commands` implementation/tests, never in `rust/apps/dsh-gpui` production wiring (`exact-source-grep.txt`). `main.rs:12520-12535` instead claims input commands or immediately executes bare commands.
4. Commands and skills are fetch-once caches. `main.rs:12135-12136` and `12175-12177` return whenever an entry exists; errors insert empty vectors/catalogs at `12152-12157` and `12185-12188`. No invalidation/removal/clear path exists (`exact-source-grep.txt`).
5. Canonical identity is only half-used. `main.rs:1322-1403` carries/resolves `definitionId`, but menu localization (`13068-13083`), sections/ordering (`13084-13124`), icons (`13179-13187`), menu-pick claim spelling (`12521-12529`), and chip display (`18980-18988`) still match exact names.
6. Skills are merged into the command vector and same-name skills are skipped at `main.rs:19095-19119`, instead of forming the oracle's independent `skill` source group.
7. Fuzzy filtering uses the shared Rust text-search index at `main.rs:13098-13106`, but `u078a/mod.rs:141-188` is an approximation of fuzzysort. Re-running the mechanical comparison produced `textsearch-comparison.json`: query `mdl` ranks oracle `[model,big-model,model-list,mxoxdxexl]` vs Rust `[model-list,model,big-model,mxoxdxexl]`.
8. Slash artwork is hard-coded at `main.rs:13179-13187`: permission is `shield-outline`; file/model have no glyph branch; renamed built-ins receive none.
9. Trigger detection always passes `GuardTier::Plain` at `main.rs:18809-18816`; `blocked` is hard-coded false at `main.rs:19018`. `input_bar.rs:163-170` keeps machine-busy separate from locked, while overlay rendering is gated only by locked (`input_bar.rs:894-897`, `main.rs:19148-19151`).
10. The plus launcher mutates the draft at `main.rs:13553-13583` by appending whitespace plus `/` when no trigger is active; oracle `apply.ts:546-558` toggles a synthetic hit over the existing selection.
11. Loading is aggregate: `main.rs:19093-19095` ORs command/skill loading and `13141-13152` renders skeletons only when the combined row vector is empty. There is no independent source generation comparable to oracle `core/menu.ts:94-129` and `MenuView.tsx:137-154`.

## Oracle comparison anchors

- Contributions/filtering: `packages/client/ui-commands/src/client/service.ts:238-251`; `/file` registration `packages/client/ui-conversation/src/client/apply.ts:302-310`; `/model` popupSelect registration `packages/client/ui-model-selection/src/client/index.ts:124-164`.
- `/permission` popup decoration: `packages/client/ui-permission-presets/src/client/index.ts:186-201`.
- Catalog invalidation/failure semantics: `packages/client/ui-commands/src/client/service.ts:127-132`, `directory.ts:61-88` and `107-147`; skills `packages/client/ui-skill/src/client/index.ts:143-146`, `247-255`.
- Built-in identity/artwork: `packages/interaction/commands/src/types.ts:57-65`, `builtin.ts:27-49`, `packages/client/ui-commands/src/client/presentation.ts:41-47`, `57-63`.
- Skill source separation: `packages/client/ui-skill/src/client/index.ts:167-183`; independent rendering `packages/client/ui-input-trigger/src/client/MenuView.tsx:137-154`.
- Frozen tracking: `packages/client/ui-conversation/src/client/input/facade.ts:96-102`, `258-260`, `498-500`.
- Plus launcher: `packages/client/ui-conversation/src/client/apply.ts:546-558`.
- Text search: oracle `packages/util/text-search/src/index.ts:183-230`; Rust `rust/crates/util/text-search/src/units/u078a/mod.rs:141-188`.

Full excerpts are in `oracle-excerpts.txt`, `oracle-command-directory-excerpt.txt`, `oracle-command-identity-excerpt.txt`, `oracle-skill-excerpt.txt`, `candidate-main-excerpts.txt`, `candidate-command-identity-execute-excerpt.txt`, `candidate-menu-render-icons.txt`, `candidate-menu-pick-excerpt.txt`, `candidate-trigger-blocked-excerpt.txt`, `candidate-inputbar-guard-excerpt.txt`, and `candidate-u144b-popup-excerpt.txt`.

## Defect disposition

- Residual: SLASH-CATALOG-001 through SLASH-CATALOG-010 (details and reproduction steps in `result.json` / `defects.json`).
- Fixed but unreachable in product: SLASH-CATALOG-011 (the popup filtering core structurally uses the shared text-search contract, but production never wires popupSelect; shared ranking remains defective under SLASH-CATALOG-006).
- New defects: none identified in the assigned slash-catalog surface.
