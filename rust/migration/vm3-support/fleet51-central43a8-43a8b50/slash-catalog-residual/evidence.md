# fleet51 slash-catalog-residual — candidate 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0

## Method
Static exact-candidate inspection via `git show 43a8b500...:rust/apps/dsh-gpui/src/main.rs` (23,122 lines) and
crate units, mechanically compared with the TypeScript oracle at head 4b399c39a6d1479cd84ca591b4d7c88e24d38a96.
Every fleet45 (central028/94dca89) defect was revalidated against exact candidate source rather than copied.

## Headline structural change at 43a8b500
The `rust/crates/client/ui-commands` unit u144b grew substantially (+2,488 lines: new `catalog.rs`,
`skill_menu.rs`, expanded `surface.rs`, `directory.rs` with invalidate/retry, `popup.rs` state machine,
definition_id-based `builtin_command_name`). **None of it is wired into the production GPUI app**:
`grep dsh_client_ui_commands main.rs` at exact candidate yields zero hits. The app uses only
`u141b::{detect_trigger, GuardTier, TriggerGuard}` from ui-input-trigger and reimplements all slash
catalog/menu behavior inline in main.rs.

Worse, the app's own `NativeCommandDescriptor` (main.rs:1424-1428) **no longer carries `definitionId` at all** —
the fleet45 typed-resolution path (94dca89 main.rs:1324-1325,1333) was deleted. SLASH-CATALOG-003 regressed
from "typed resolution exists but presentation ignores it" to "no typed identity anywhere in the product path".

The hard-coded partial `/file` row inserted by 94dca89 main.rs:13048-13060 is also **gone** — no file row
synthesis exists at any point in 43a8b500 main.rs (only dead `matches!(..., "file")` arms remain in
section/ordering tables at 12945/12970). New regression SLASH-CATALOG-012.

## Per-defect verification (exact candidate line refs)

- SLASH-CATALOG-001 residual: no `name:"model"` synthesis anywhere; model exists only as a separate composer
  seat (`model_picker`, main.rs:19096-19098) and a dead ordering arm (12976). No client contribution merge point.
- SLASH-CATALOG-002 residual: `pick_command_candidate` (excerpt) still only claims input commands or immediately
  executes `execute_command_line("/name")`; PopupSelectController exists only inside the unused u144b crate.
- SLASH-CATALOG-003 changed(regressed): definitionId removed from descriptor; all localization/ordering/icons/claims
  key off exact `command.name` (main.rs:12928-12944, 12968-12985, glyph match in overlay excerpt, claim at 5178-5220).
- SLASH-CATALOG-004 residual: `ensure_command_catalog` (main.rs:12200-12238) returns whenever an entry exists or is
  loading, inserts `Vec::new()` permanently on commands/list error; `ensure_skill_catalog` (12240-12266) stores
  `unwrap_or_default()`. No commands/change, agent-preset/selected, or connection/reset invalidation touches these
  maps (the only connection/reset handling at 7294 is unrelated). plugin-manager/changed at 3338 is a literal only.
- SLASH-CATALOG-005 residual: skills still appended into the same command vector with `continue` on same-name
  (main.rs:19119-19144 excerpt); no independent skill source group.
- SLASH-CATALOG-006 residual: u078a/mod.rs byte-identical across 94dca89→43a8b50
  (sha256 26ff4699…d964). Re-ran mechanical comparison: query `mdl` oracle order
  [model,big-model,model-list,mxoxdxexl] vs rust [model-list,model,big-model,mxoxdxexl] — mismatchCount 1
  (textsearch-comparison.json).
- SLASH-CATALOG-007 residual: glyph match arms cover only exact goal/plan/feedback/compact/permission/export;
  permission still `shield-outline` (oracle: PermissionIconFullAccessRegular); no file/model branches.
- SLASH-CATALOG-008 residual: both detect_trigger call sites pass `GuardTier::Plain` (main.rs:13719, 18855);
  u141b supports Frozen (u141b/mod.rs:52,473) but it is never used. `blocked: false` hard-coded at main.rs:19059.
- SLASH-CATALOG-009 residual: `toggle_composer_command_menu` (main.rs:13713-13741) still pushes whitespace + `/`
  into the draft instead of oracle toggleSource over the existing selection (oracle apply.ts:546-558).
- SLASH-CATALOG-010 residual: loading = command_catalog_loading OR skill_catalog_loading aggregate
  (main.rs:19114-19116); skeletons only when combined rows empty; skills pre-merged.
- SLASH-CATALOG-011 fixed-but-unreachable: u144b popup core still ranks through shared TextSearchIndex
  (u144b/mod.rs:22,232; surface.rs:191,303); unreachable in product because of SLASH-CATALOG-002; shared u078a
  ranking still defective under 006.
- SLASH-CATALOG-012 new: even the fleet45 hard-coded partial `/file` row was removed; `/file` cannot appear in or
  be picked from the slash menu at all. Oracle apply.ts:302-310 registers it with IconPaperclipOutlineRegular and
  inputHub.canPickFiles availability.

## Runtime
Binary sha256 verified against /Users/devin/dsh-fleet51-runtime/build-manifest.json (built_at
2026-11-29T09:24:01Z, both hashes match). Runtime interaction NOT performed: /tmp/dsh51-runtime-lock was held by
lane=workspace-relaunch-autoselect pid=72361 (alive) at the acquisition attempt; never stolen. Static exact-source
and mechanical evidence is decisive for every matrix row.
