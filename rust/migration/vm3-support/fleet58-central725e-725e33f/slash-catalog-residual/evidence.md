# fleet58 slash-catalog-residual evidence
Generated: 2026-11-29T14:31:41.088964Z
Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b` (exact immutable `git show` source only). Oracle repo HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
## Verdict

FAIL — 10 residual GPUI product defects. No new lane defects found. The post-fleet57 feature delta changed whole-file `main.rs` (+274 diff lines) and `backend.rs` (+312 diff lines), but exact function hashes prove every production slash-catalog/cache/picker/launcher function is byte-identical to fleet57 `4265dca` and fleet54. Therefore the post-fleet57 live-session, permission, streaming, workspace, Think, auth, ordering, and WebKit changes do not repair this lane.
## Exact static evidence
- `ensure_command_catalog` sha256 `a9c40ede4d73c4d304d1e909bef2c62ebc8a1f3c3d08866ee8800085eb079299` — byte-identical to fleet57: `True`, byte-identical to fleet54: `True`.
- `ensure_skill_catalog` sha256 `bfd3141d031ca74c70f57a85638e141061675a051598a92e81af2f87e6dcf423` — byte-identical to fleet57: `True`, byte-identical to fleet54: `True`.
- `pick_command_candidate` sha256 `2a4f8a530eecbb8ccc6e9fe5e0e4bf7c9a64c131a0700315a03526835d9ac210` — byte-identical to fleet57: `True`, byte-identical to fleet54: `True`.
- `command_menu_overlay` sha256 `a3e2e01eea8080b65b19b1ce8d18b2e1aa19252fb917ad754fd5e10a8c8a847e` — byte-identical to fleet57: `True`, byte-identical to fleet54: `True`.
- `toggle_composer_command_menu` sha256 `c5342f80bc847c000c942c2528c95880c86455df597f445bbd2445cb562fdc8b` — byte-identical to fleet57: `True`, byte-identical to fleet54: `True`.

Key exact-candidate anchors:
- NativeCommandDescriptor drops definitionId: `rust/apps/dsh-gpui/src/main.rs:1339`
- ensure_command_catalog fetch-once caches empty failure: `rust/apps/dsh-gpui/src/main.rs:12093`
- ensure_skill_catalog fetch-once unwrap_or_default: `rust/apps/dsh-gpui/src/main.rs:12133`
- pick_command_candidate hand-rolled insert-or-execute: `rust/apps/dsh-gpui/src/main.rs:12281`
- command_menu_overlay position/localization/filter/sort/icons/skeleton: `rust/apps/dsh-gpui/src/main.rs:12804`
- toggle_composer_command_menu mutates draft: `rust/apps/dsh-gpui/src/main.rs:13606`
- slash trigger always GuardTier Plain: `rust/apps/dsh-gpui/src/main.rs:18892`
- InputBarFacts blocked false: `rust/apps/dsh-gpui/src/main.rs:19100`
- aggregate skill merge and same-name drop: `rust/apps/dsh-gpui/src/main.rs:19152`
- commands/list live registry: `rust/apps/web/src/backend.rs:5812`
- backend wire descriptor carries definitionId: `rust/crates/interaction/commands/src/units/u007c/types.rs:179`

Negative integration greps in exact GPUI source: popup integration references `0`, definition identity references `0`, client file/model row synthesis `0`, commands/change or agent-preset/selected references `0`. Exact hard-coded built-in command-name branches: `4`.

Positive backend invariant: `rust/apps/web/src/backend.rs:5812-5824` reads commands live from the backend registry with preset scoping, and `rust/crates/interaction/commands/src/units/u007c/types.rs:179-190` carries `definition_id`; GPUI drops this metadata at `rust/apps/dsh-gpui/src/main.rs:1338-1343`.

## Oracle comparison anchors
- Contributions/filtering: `packages/client/ui-commands/src/client/service.ts:226-251`.
- `/file`: `packages/client/ui-conversation/src/client/apply.ts:302-310`; nonmutating launcher `apply.ts:546-558`.
- `/model`: `packages/client/ui-model-selection/src/client/index.ts:129-164`.
- `/permission` popup decoration: `packages/client/ui-permission-presets/src/client/index.ts:186-201`.
- Built-in icons: `packages/client/ui-commands/src/client/presentation.ts:40-48`.
- Popup pending/failed/retry/stale binding semantics: `packages/client/ui-commands/src/client/popup.ts:132-189`.
- Skill independent source/retry invalidation: `packages/client/ui-skill/src/client/index.ts:143-183,250-255`.
- Input frozen/blocked semantics: `packages/client/ui-conversation/src/client/input/facade.ts:97-106,187,388,403,421,430`.
- Per-source generation-gated menu semantics: `packages/client/ui-input-trigger/src/core/menu.ts:1-14,30-44,94-128`.
- fuzzysort: `packages/util/text-search/src/index.ts:179-230`.

## Runtime freshness/serialization
Manifest copied to `build-manifest-copy.json`; binary verification in `binary-verification.json` and `runtime-results.json`. Manifest commit matched exactly. `dsh` sha256 and size matched; `dsh-gpui` sha256 and size matched. Manifest built at `2026-11-29T14:26:27.184922+00:00`. The lane attempted serialized runtime probing from `2026-11-29T14:28:22Z` to `2026-11-29T14:30:22Z` but never acquired `/tmp/dsh58-runtime-lock` (owners recorded in `runtime-results.json`). No process was launched, no lock was stolen, and no screenshot exists. Because runtime was blocked, structured `binary_built_at` is empty even though the manifest build time is recorded here.

## Defect matrix
- **SLASH-CATALOG-001 (high)** Client contribution semantics remain absent in GPUI: /model and /file are missing — residual. Rust evidence: Exact candidate rust/apps/dsh-gpui/src/main.rs:19149-19182 builds rows only from command_catalog plus converted skills. exact-source-grep.txt has zero name:"file"/name:"model" synthesis and zero paperclip/data icon references. NativeCommandDescriptor at main.rs:1338-1343 carries only name/description/input. Dead sort keys file/model remain at main.rs:12863/12869. command_menu_overlay is byte-identical to fleet57 4265dca and fleet54 (static-checks.json).
- **SLASH-CATALOG-002 (high)** popupSelect commands remain unintegrated in the GPUI slash composer — residual. Rust evidence: gpui-popup-grep.txt has zero matches in rust/apps/dsh-gpui for u144b, popupSelect/popup_select, InputTriggerController, dsh_client_ui_commands, or dsh-client-ui-commands; Cargo.toml references ui-input-trigger and ui-model-selection but not ui-commands. main.rs keeps hand-rolled command_menu_overlay at 12804-12943 and pick_command_candidate at 12281-12301, which either inserts an input token or immediately executes a bare command. pick_command_candidate is byte-identical to fleet57 4265dca and fleet54. Separate PermissionPicker/ModelPicker seats are not invoked by the slash pick path.
- **SLASH-CATALOG-003 (medium)** Canonical built-in identity resolution remains absent: definitionId is dropped and behavior keys off exact command names — residual. Rust evidence: Backend CommandDescriptor serializes definition_id at rust/crates/interaction/commands/src/units/u007c/types.rs:179-190 and commands/list reads the live registry at rust/apps/web/src/backend.rs:5812-5824. GPUI NativeCommandDescriptor at main.rs:1338-1343 contains only name/description/input; exact-source-grep.txt has zero definition_id/definitionId matches in the GPUI app. Localization/order/icons use hard-coded exact names in command_menu_overlay at 12820-12876 and 12931-12938; pick/submission repeats exact-name tests at 5083 and 12290.
- **SLASH-CATALOG-004 (high)** Command and skill catalogs remain fetch-once-per-session caches; first failure permanently becomes an empty catalog — residual. Rust evidence: main.rs:12102-12103 returns whenever a command entry exists; 12119-12121 inserts Vec::new() on commands/list error. Skills use the same shape at 12142-12155 with unwrap_or_default. exact-source-grep.txt has zero commands/change and zero agent-preset/selected matches in GPUI. connection/reset appears at 3433 and 7164, but the handler does not invalidate catalog caches. ensure_command_catalog and ensure_skill_catalog are byte-identical to fleet57 4265dca and fleet54.
- **SLASH-CATALOG-005 (medium)** Skills remain merged into the command vector and same-name skills are dropped instead of forming an independent source group — residual. Rust evidence: main.rs:19154-19176 appends converted skills into the same commands vector; 19157-19159 explicitly skips a skill whose name matches any command. The conversion at 19169-19175 manufactures input:Some(empty hint), so position filtering at 12815-12818 wrongly treats skills like leading-input commands. The unwired u144b skill_menu.rs correctly models separate command/skill groups but is not product behavior.
- **SLASH-CATALOG-006 (high)** Typed-query fuzzy ranking still differs mechanically from oracle fuzzysort — residual. Rust evidence: main.rs:12850-12858 uses dsh_util_text_search u078a. u078a is byte-identical to fleet57 4265dca and fleet54. Fresh textsearch-comparison.json at exact candidate 725e33f2 reproduces mismatchCount=1.
- **SLASH-CATALOG-007 (medium)** Slash-row icons remain incomplete: exact-name-only branches, permission still shield-outline, and no file/model glyphs — residual. Rust evidence: main.rs:12931-12938 hard-codes exact-name string glyphs for goal/plan/feedback/compact/permission/export; permission is shield-outline rather than oracle full-access artwork. exact-source-grep.txt has zero paperclip-outline/data-outline references in GPUI slash code, and renamed built-ins fall to None because canonical identity is discarded.
- **SLASH-CATALOG-008 (high)** Slash-trigger tracking still always runs as Plain and composer blocked is hard-coded false — residual. Rust evidence: main.rs:18892-18898 always calls detect_trigger with GuardTier::Plain. InputBarFacts computes Sending/Claimed/Plain but hard-codes blocked:false at 19091-19100. toggle_composer_command_menu also uses Plain at 13608-13614. The relevant functions remain byte-identical to fleet57 4265dca and fleet54.
- **SLASH-CATALOG-009 (medium)** Plus/command-menu launcher still mutates the draft instead of opening a synthetic menu over current selection — residual. Rust evidence: main.rs:13606-13631 toggle_composer_command_menu reads the draft, appends whitespace if needed, appends `/`, and calls input.set_draft(Draft::new(&next)). This function is byte-identical to fleet57 4265dca and fleet54.
- **SLASH-CATALOG-010 (medium)** Loading/empty remain one aggregate state instead of independent source generations — residual. Rust evidence: main.rs:19152-19153 ORs command_catalog_loading and skill_catalog_loading into one bool; skills are premerged at 19154-19176; command_menu_overlay shows skeletons only when the combined row vector is empty at 12893-12904 and closes when the combined vector is empty at 19179-19182. command_menu_overlay is byte-identical to fleet57 4265dca and fleet54.

Machine-readable detail: `result.json`, `defects.json`, `pass-fail-matrix.json`, `static-checks.json`, `textsearch-comparison.json`, `runtime-results.json`.
