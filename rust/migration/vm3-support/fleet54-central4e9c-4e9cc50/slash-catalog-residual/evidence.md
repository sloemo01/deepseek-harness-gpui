# fleet54 slash-catalog-residual — evidence @ 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057

## Verdict

FAIL — all 10 fleet45/fleet53 slash-catalog defects remain residual at exact candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`. No new slash-catalog defect was identified. `SLASH-CATALOG-011` remains fixed structurally in the oracle-ported ui-commands library but unreachable in the GPUI product.

This is not a blind fleet53 copy: the current exact candidate was compared mechanically against fleet53. `rust/apps/dsh-gpui/src/main.rs` did change after fleet53 for native model/environment surfaces, but the slash-specific implementation did not:

- `ensure_command_catalog`, `ensure_skill_catalog`, `pick_command_candidate`, `command_menu_overlay`, and `toggle_composer_command_menu` are byte-identical to fleet53 (`surface-function-comparison.json`).
- The trigger-detection region is byte-identical (`render-region-comparison.json`).
- The surrounding slash-menu composition region differs only by deleting the obsolete local `model_label` binding; see the 11-line `menu-region.diff`.
- `ui-commands`, `ui-input-trigger`, and `text-search` library files are byte-identical (`unit-hashes.json`).

Runtime GUI interaction was not launched because `/tmp/dsh54-runtime-lock` was owned by other active lanes at acquisition attempts. The lock was never stolen. Fresh exact-candidate binary hashes were verified against the fleet54 manifest, but no screenshot evidence is used or required: the defects are structural absences/wiring gaps and the relevant exact-candidate implementation is mechanically unchanged.

## Binary freshness and runtime serialization

`binary-verification.json` records verification at `2026-11-29T11:38:36Z`:

- manifest candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (match)
- manifest built at: `2026-11-29T11:33:17.537254+00:00`
- `/tmp/dshcentralrel-target/release/dsh` sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58` (match)
- `/tmp/dshcentralrel-target/release/dsh-gpui` sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0` (match)

Observed `/tmp/dsh54-runtime-lock` owners: `right-sidebar-start-cards-residual` at approximately `11:37Z`, then `memory-base-light` at `11:39:31Z` (`runtime-lock-observations.txt`). No process was launched, no lock was stolen, and nothing outside this artifact directory/temp files was removed.

## Key exact-candidate GPUI evidence

Line references are exact candidate `rust/apps/dsh-gpui/src/main.rs`; excerpts are in `candidate-main-excerpts.txt`. Oracle excerpts with line numbers are in `oracle-excerpts.txt`.

1. **No client contribution rows.** Rows are built only from the host command cache plus converted skills at `18994-19025`. `exact-source-grep.txt` shows zero `name: "file"` or `name: "model"` synthesis and only two `NativeCommandDescriptor` construction sites: the struct declaration (`1336`) and skill conversion (`19011`). Stale sort keys `"file" => 0` (`12853`) and `"model" => 12` (`12859`) can never fire. Oracle refs: `service.ts:238-248`, `apply.ts:302-310`, `ui-model-selection/index.ts:124-140`.
2. **No popupSelect integration.** `gpui-popup-grep.txt` shows zero matches in `rust/apps/dsh-gpui` for `u144b`, `InputTriggerController`, `popupSelect`, `popup_select`, `dsh_client_ui_commands`, or `dsh-client-ui-commands`; `Cargo.toml` has no ui-commands dependency. Production remains hand-rolled `command_menu_overlay` (`12794`) and `pick_command_candidate` (`12271-12300`). Oracle `/permission` popup decoration: `ui-permission-presets/index.ts:186-201`; oracle `/model` popup: `ui-model-selection/index.ts:124-140`.
3. **definitionId supplied by backend but dropped by GPUI.** Backend `CommandDescriptor` serializes camelCase `definition_id` at `rust/crates/interaction/commands/src/units/u007c/types.rs:179-190`; `backend.rs:5426-5434` serves the live command runtime list. GPUI `NativeCommandDescriptor` at `1336-1343` contains only `name/description/input`; exact grep finds no `definition_id`/`definitionId`. Localization (`12810-12825`), sections/ordering (`12826-12864`), icons (`12921-12929`), submission matching (`5080-5116`), and pick tokens (`12271-12300`) all match exact English built-in names.
4. **Fetch-once stale failure semantics.** `ensure_command_catalog` returns when a cache entry exists (`12092-12095`) and inserts `Vec::new()` on error (`12109-12110`); skills use the same shape (`12132-12144`) with `unwrap_or_default`. Exact grep finds no `commands/change` or `agent-preset/selected` listener in GPUI. Both functions are byte-identical to fleet53.
5. **Skills merged/deduped and wrongly input-bearing.** `18997-19018` appends skills into the command vector; `18999-19001` drops a same-name skill. The conversion manufactures `input: Some` with an empty hint (`19014-19017`), so the host-command position filter at `12805-12807` incorrectly hides skills inline. Oracle uses an independent `skill` slash source.
6. **Fuzzy ranking mismatch.** `12840-12848` uses Rust `u078a::TextSearchIndex`. `u078a` is byte-identical to fleet53 and describes itself as an approximation using dynamic-programming sequence alignment (`textsearch-u078a-excerpt.txt:141-147`). Fresh `textsearch-comparison.json` reproduces mismatchCount=1: query `mdl` ranks oracle `[model,big-model,model-list,mxoxdxexl]` vs Rust `[model-list,model,big-model,mxoxdxexl]`.
7. **Icons exact-name and wrong permission artwork.** `12921-12929` maps only exact built-in names; permission is `shield-outline`. Oracle uses canonical full-access permission artwork and paperclip/data contribution glyphs.
8. **Guard/blocked state wrong.** `18734-18740` always passes `GuardTier::Plain`; `18942` hard-codes `blocked:false`; plus launcher detection also uses Plain (`13598-13604`). Oracle `facade.ts:96-108` maps adjudicating/submitting/sending to frozen.
9. **Plus launcher mutates drafts.** `13596-13621` appends whitespace plus `/` and calls `input.set_draft`. Oracle `apply.ts:546-558` opens a synthetic trigger hit over the existing selection without editing text.
10. **Aggregate loading.** `18994-18995` ORs command/skill loading; skills are premerged (`18997-19018`); skeletons render only when combined rows are empty (`12883-12895`), and closure is aggregate (`19021-19023`). Oracle input-trigger menu state is generation-gated per source.

## Defect classifications

See `defects.json` for reproduction steps and exact oracle/Rust references.

| id | classification | fleet45 evolution | surface |
|---|---|---|---|
| SLASH-CATALOG-001 | residual | changed/worsened since fleet45; still residual | client contributions `/file` `/model` |
| SLASH-CATALOG-002 | residual | unchanged | popupSelect unwired |
| SLASH-CATALOG-003 | residual | changed/worsened since fleet45; still residual | canonical identity |
| SLASH-CATALOG-004 | residual | unchanged | stale/failure cache semantics |
| SLASH-CATALOG-005 | residual | unchanged | skill grouping/duplicates/position |
| SLASH-CATALOG-006 | residual | unchanged | fuzzy ranking |
| SLASH-CATALOG-007 | residual | unchanged | icons |
| SLASH-CATALOG-008 | residual | unchanged | blocked/frozen state |
| SLASH-CATALOG-009 | residual | unchanged | plus launcher draft mutation |
| SLASH-CATALOG-010 | residual | unchanged | aggregate loading/empty state |
| SLASH-CATALOG-011 | fixed | remains fixed structurally but unreachable | popup filtering core |

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

- pass: slash trigger token detection shape; host-command inline-position filtering shape; aggregate no-match closure shape.
- partial: empty-query ordering, typed keys, skeleton presence.
- fail: catalog contents, canonical recognition, icons, blocked/frozen state, popupSelect integration, plus launcher, stale/failure cache.
- pass-unused: popupSelect filtering core shape in library.
- blocked-lock: runtime visual comparison.

## Exact commands represented

See `commands.txt`. No cargo builds, broad test suites, dependency installs, product-source edits, commits, pushes, branch switches, or lock stealing were performed.
