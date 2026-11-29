# fleet52 slash-catalog-residual — evidence @ c9ff5b7565c004d124b2c523119c712b01256938

## Verdict
FAIL — all 10 fleet45 slash-catalog defects remain residual; two worsened. No new slash-catalog defects identified.

## What central c9ff5b75 actually changed for this surface
1. **Large oracle-ported library growth, zero GPUI wiring.** u144b gained catalog.rs (+594), surface.rs (+541), skill_menu.rs (+387); decision.rs removed; u141b gained replacement.rs/view.rs. None of it is reachable: `rust/apps/dsh-gpui/Cargo.toml` at c9ff5b75 has no `dsh-client-ui-commands` dependency at all, and exact-candidate `main.rs` grep finds no `u144b`, `InputTriggerController`, or popupSelect reference. The GPUI slash menu is still the hand-rolled `command_menu_overlay` (main.rs:12911) fed by `ensure_command_catalog`/`ensure_skill_catalog` plus skills merged into the same vector.
2. **Regression: /file row removed entirely.** central028 inserted a hard-coded partial file row (old main.rs:13051-13060). c9ff5b75 dropped that insertion; nothing synthesizes file or model rows, so both oracle client contributions are now completely absent from the slash catalog (the stale sort keys `"file" => 0` at 12970 and `"model" => 12` at 12977 can never fire).
3. **Regression: definitionId dropped.** central028 `NativeCommandDescriptor` carried `definition_id` plus `native_builtin_command_name` alias resolution. c9ff5b75 main.rs:1423-1428 has only `name/description/input`; every canonical behavior (localization 12929-12944, ordering 12969-12984, icons 13038-13046, claims 5178-5205, pick tokens 12394-12407) keys off exact-name matches only.
4. **Unchanged:** `ensure_command_catalog` byte-identical (fetch-once, error→permanent empty Vec, zero invalidation paths — connection/reset at 7294 only notifies goal bus); u078a fuzzy ranking byte-identical (sha256 26ff4699… both commits); GuardTier::Plain at 18855 + blocked:false at 19059; plus launcher inserts ` /` into drafts (13713-13738); aggregate loading OR at 19111-19113; skills deduped by name at 19116-19119.

## Key exact-candidate line references (main.rs @ c9ff5b75, 23122 lines)
- 1423-1428 NativeCommandDescriptor (no definitionId)
- 12200-12238 ensure_command_catalog (fetch-once; 12227 empty Vec on error)
- 12240-12266 ensure_skill_catalog (same shape)
- 12388-12408 pick_command_candidate (claim insert or immediate execute)
- 12911-13097 command_menu_overlay (hand-rolled rows/icons/skeletons)
- 12970-12977 ordering keys incl. unreachable file/model
- 13038-13046 exact-name glyph map, permission = shield-outline
- 13713-13738 toggle_composer_command_menu (draft mutation)
- 18851-18857 detect_trigger GuardTier::Plain; 19059 blocked:false
- 19108-19144 skills merged into command vector; 19116-19119 same-name drop; 19141-19142 aggregate empty close

## Oracle references (head 4b399c39, verified unchanged)
- service.ts:238-248 contributions rows; :249-251 leading filter + TextSearchIndex fuzzy [name,label]
- apply.ts:303-310 /file paperclip contribution; :546-558 toggleSource synthetic hit
- ui-model-selection index.ts:124-164 /model popupSelect IconDataOutlineRegular
- facade.ts:96-102 guardOf frozen mapping
- util/text-search index.ts:183-230 fuzzysort delegation

## Runtime record
Binary hashes verified against fleet52 manifest (match, built 09:59:45Z). Lock acquired, never stolen. dsh-gpui launched 10:04:20Z; backend ready. Preview Notice modal could not be dismissed (Escape/Enter/click) and a concurrent memory-lane instance population contaminated window state (workspace oscillation visible across screenshots). Interaction abandoned at 10:06:39Z; lock released; process tree killed. Static exact-source evidence is decisive for every classification since the defects are structural absences/wiring gaps. Screenshots: screenshots/01-launch.png, 02-preview-notice.png.
