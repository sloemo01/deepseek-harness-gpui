# fleet53 slash-catalog-residual — evidence @ 6839679c8d6163bd9a392e397c242a1b385b661f

## Verdict

FAIL — all 10 fleet45 slash-catalog defects remain residual at the exact candidate. Two are changed/worsened relative to fleet45/central028 (`/file` is now entirely absent rather than a partial hard-coded row; `definitionId` resolution was removed from GPUI). No new slash-catalog defect was identified. `SLASH-CATALOG-011` remains fixed structurally in the ui-commands library but unreachable in the GPUI product.

Runtime GUI interaction was not launched because `/tmp/dsh53-runtime-lock` was owned by other active lanes at every acquisition attempt. The lock was never stolen. Fresh exact-candidate binary hashes were verified against the fleet53 manifest, but no screenshot evidence is used or required: the defects are structural absences/wiring gaps and the relevant exact-candidate source is byte-identical to the already inspected fleet52 surface.

## Freshness proof: central6839 did not change the GPUI slash surface after fleet52

`unit-hashes.txt` compares exact blob hashes between fleet52 `c9ff5b7565c004d124b2c523119c712b01256938` and candidate `6839679c8d6163bd9a392e397c242a1b385b661f`:

- `rust/apps/dsh-gpui/src/main.rs`: identical, sha256 `4b545e739bc3cf24a5788c5235c5997c3e61c9a3ad9ed107358d6da71fb35b31`, 23,122 lines.
- `rust/apps/dsh-gpui/Cargo.toml`: identical, sha256 `ae483e15e1d167d5e876d2f5d2d76fe82a15acd3d9a83008634a410561331f75`.
- `rust/crates/util/text-search/src/units/u078a/mod.rs`: identical, sha256 `26ff4699acc3e99e2075e8e9f7b3ecfb1129167f7202e160beeee07b6bcfd964`.
- `rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs`: identical, sha256 `77d25c5874d2db2bdf3e5f0e7b12b7a8e5ae779eb5fa972eba12f924fe690b09`.
- `rust/crates/client/ui-commands/src/units/u144b/{mod,catalog,surface,skill_menu}.rs`: identical.
- `git diff --name-status c9ff5b75..6839679c -- rust/apps/dsh-gpui/src/main.rs rust/apps/dsh-gpui/Cargo.toml rust/crates/client/ui-commands rust/crates/client/ui-input-trigger rust/crates/util/text-search` is empty.

The candidate commit itself (`candidate-commit-stat.txt`) touches prompt/session/boot/cordis/preset files only, but the important proof is the exact tree comparison above rather than the single-commit stat.

## Binary freshness and runtime serialization

`binary-verification.json` records verification at `2026-11-29T11:00:33Z`:

- manifest candidate: `6839679c8d6163bd9a392e397c242a1b385b661f` (match)
- manifest built at: `2026-11-29T10:56:56.692688+00:00`
- `/Users/devin/dsh-fleet53-runtime/dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0` (match)
- `/Users/devin/dsh-fleet53-runtime/dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed` (match)

Runtime lock observations are in `runtime-lock-observations.txt`. Owners observed included `commands-goal-plan-permission-residual`, `memory-payload-node-attribution`, `prompt-error-cancel-surface`, and `stop-click-cancel-residual`. This lane never acquired the lock, launched no app process, and removed nothing outside its artifact/temp scope.

## Key exact-candidate GPUI evidence

Line references are exact candidate `rust/apps/dsh-gpui/src/main.rs` unless stated otherwise; excerpts are in `candidate-main-excerpts.txt`.

1. **No client contribution rows.** Rows are built only from the host command cache plus converted skills at `19111-19143`. `contribution-grep.txt` shows only one `NativeCommandDescriptor` construction site after the struct declaration: the skill conversion at `19130`. There is no `name: "file"` or `name: "model"` synthesis. Stale sort keys `"file" => 0` (`12970`) and `"model" => 12` (`12976`) can never fire. Oracle references: `service.ts:238-248`, `apply.ts:302-310`, `ui-model-selection/index.ts:124-164` (`oracle-excerpts.txt`).
2. **No popupSelect integration.** `gpui-popup-grep.txt` shows zero matches in `rust/apps/dsh-gpui` for `u144b`, `InputTriggerController`, `popupSelect`, `popup_select`, `dsh_client_ui_commands`, or `dsh-client-ui-commands`; `Cargo.toml` has no ui-commands dependency. The production path remains hand-rolled `command_menu_overlay` (`12911`) and `pick_command_candidate` (`12388-12408`), which either inserts an input token or immediately executes a bare command.
3. **definitionId supplied by backend but dropped by GPUI.** Backend `CommandDescriptor` serializes `definition_id` as camelCase (`rust/crates/interaction/commands/src/units/u007c/types.rs:179-190`) and `backend.rs:5408-5416` serves the live runtime list. GPUI `NativeCommandDescriptor` at `1423-1428` contains only `name/description/input`; grep finds no `definition_id`, `definitionId`, or `native_builtin_command_name`. All presentation/claim behavior keys off the six exact English names (`5173-5208`, `12394-12407`, `12927-13046`).
4. **Fetch-once stale failure semantics.** `ensure_command_catalog` returns when a cache entry exists (`12209-12210`) and inserts `Vec::new()` on error (`12226-12227`); skills use the same shape (`12249-12261`). Grep finds no removal/clear, no `commands/change`, and no `agent-preset/selected` listener. `connection/reset` at `7294-7295` only notifies the goal activation bus.
5. **Skills merged and deduplicated.** `19115-19138` appends skills into the command vector; `19118-19119` drops a same-name skill. Oracle uses an independent `skill` slash source (`oracle-excerpts.txt`, ui-skill lines 167-177).
6. **Fuzzy ranking mismatch.** `12957-12965` uses Rust `u078a::TextSearchIndex`. `candidate-library-excerpts.txt` lines 141-147 state this is an approximation using dynamic-programming sequence alignment, not fuzzysort. Fresh `textsearch-comparison.json` mechanically reproduces a mismatch: query `mdl` ranks oracle `[model,big-model,model-list,mxoxdxexl]` vs Rust `[model-list,model,big-model,mxoxdxexl]`.
7. **Icons exact-name and wrong permission artwork.** `13038-13046` maps only exact built-in names; permission is `shield-outline`. Oracle presentation maps permission to `PermissionIconFullAccessRegular`; file/model use paperclip/data icons.
8. **Guard/blocked state wrong.** `18851-18857` always passes `GuardTier::Plain`; `19059` hard-codes `blocked:false`; plus launcher detection also uses Plain (`13715-13720`). Oracle `facade.ts:96-102` maps adjudicating/submitting/sending to frozen.
9. **Plus launcher mutates drafts.** `13727-13735` appends whitespace plus `/` and calls `input.set_draft`. Oracle `apply.ts:546-558` opens a synthetic trigger hit over the existing selection without editing text.
10. **Aggregate loading.** `19113-19114` ORs command/skill loading; skills are premerged, so there are no independent source generations. Skeletons render only when combined rows are empty (`13000-13010`), and closure is aggregate (`19140-19142`). Oracle `menu.ts` is generation-gated per source.

## Defect classifications

See `defects.json` for full reproduction steps and oracle/Rust references.

| id | classification | fleet45 evolution | surface |
|---|---|---|---|
| SLASH-CATALOG-001 | residual | changed/worsened: `/file` now entirely absent | client contributions `/file` `/model` |
| SLASH-CATALOG-002 | residual | unchanged | popupSelect unwired |
| SLASH-CATALOG-003 | residual | changed/worsened: definitionId resolution removed | canonical identity |
| SLASH-CATALOG-004 | residual | unchanged | stale/failure cache semantics |
| SLASH-CATALOG-005 | residual | unchanged | skill grouping/duplicates |
| SLASH-CATALOG-006 | residual | unchanged | fuzzy ranking |
| SLASH-CATALOG-007 | residual | unchanged | icons |
| SLASH-CATALOG-008 | residual | unchanged | blocked/frozen state |
| SLASH-CATALOG-009 | residual | unchanged | plus launcher draft mutation |
| SLASH-CATALOG-010 | residual | unchanged | aggregate loading/empty state |
| SLASH-CATALOG-011 | fixed | remains fixed structurally but unreachable | popup filtering core |

## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`. Summary:

- pass: slash trigger token detection shape; inline-position input-command hiding; no-match/empty closure only at aggregate level.
- partial: empty-query ordering, typed keys, skeleton presence.
- fail: catalog contents, canonical recognition, icons, blocked/frozen state, popupSelect integration, plus launcher, stale/failure cache.
- pass-unused: popupSelect filtering core shape in library.
- blocked-lock: runtime visual comparison.

## Exact commands represented

See `commands.txt`. No cargo builds, dependency installs, product-source edits, commits, pushes, branch switches, or lock stealing were performed.
