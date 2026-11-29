#!/usr/bin/env python3
import json, datetime, os, hashlib
from pathlib import Path
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/slash-catalog-residual')
CAND='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
static=json.loads((OUT/'static-analysis.json').read_text())
ln=static['line_references']
built=json.loads((OUT/'build-manifest-copy.json').read_text()).get('built_at','')

def defect(id,severity,surface,title,oracle,rust,impact,reproduction):
    return {'id':id,'fleet45':id,'classification':'residual','severity':severity,'surface':surface,'title':title,'oracle':oracle,'rust':rust,'impact':impact,'reproduction':reproduction}

defects=[
 defect('SLASH-CATALOG-001','high','catalog contributions and coverage','Client contribution semantics remain absent in the product slash catalog: /model is missing and /file is only a hard-coded partial row',
  'packages/client/ui-commands/src/client/service.ts:238-248 appends available registered contributions with label/description/icon; packages/client/ui-conversation/src/client/apply.ts:302-310 registers /file with paperclip artwork and inputHub.canPickFiles availability; packages/client/ui-model-selection/src/client/index.ts:124-164 registers /model as popupSelect with data artwork.',
  f"rust/apps/dsh-gpui/src/main.rs:{ln['main_file_row']}-13335 inserts only file with definition_id None, empty description, input None and no availability check; exact grep finds no `name: \"model\"` synthesis in main, only ordering at main.rs:13393. Wave26 added u142b ModelPopupBehavior (rust/crates/client/ui-model-selection/src/units/u142b/mod.rs:{ln['u142_model_popup']}) and u144b contribution support, but exact-source-grep.txt shows no production app reference to either.",
  '/model cannot appear or be picked from slash. /file lacks oracle label/description/icon/availability semantics and remains hard-coded even when file intake is unavailable.',
  'Open a normal session composer and type `/` with an empty query. Oracle includes file plus model when available. Rust production has no path that synthesizes model; file is hard-coded.'),
 defect('SLASH-CATALOG-002','high','popupSelect integration','popupSelect commands remain unintegrated in the GPUI slash composer',
  'packages/client/ui-model-selection/src/client/index.ts:129-164 registers /model popupSelect; packages/client/ui-permission-presets/src/client/index.ts:186-201 decorates /permission with popupSelect; packages/client/ui-commands/src/client/popup.ts:149-180 implements open/pending/ready/failed/retry semantics.',
  f"PopupSelectController exists only in rust/crates/client/ui-commands/src/units/u144b/mod.rs:{ln['u144_popup_controller']} plus tests; exact grep finds zero u144b/PopupSelectController references under rust/apps. Production menu pick remains main.rs:{ln['main_menu_pick']}-12812: file action, input claim, or immediate execute. There is no permission popup implementation reference at all.",
  'Bare /permission cannot open its picker from slash; /model is absent. Loading, empty, no-results, error/retry, grouped options, submission failure, and confirmation states remain unreachable through the slash product path even though core support now exists.',
  'Type `/`, pick `permission` (or attempt absent `model`). Oracle opens a searchable popup; Rust inserts a textual claim or executes the command text with no popupSelect surface.'),
 defect('SLASH-CATALOG-003','medium','canonical built-in identity and presentation','definitionId typed resolution exists, but canonical menu presentation, ordering, claims, and icons still key off exact names',
  'packages/interaction/commands/src/types.ts:57-65 carries definitionId; packages/interaction/commands/src/builtin.ts:27-49 resolves canonical identity/aliases; packages/client/ui-commands/src/client/presentation.ts:57-63 derives canonical label/description/icon through builtinCommandName(descriptor).',
  f"main.rs:1322-1411 deserializes and resolves definitionId. However production rows localize exact command.name values at main.rs:{ln['main_exact_face_match']}-13359, order exact names at {ln['main_ordering']}-13400, pick exact-name claim tokens at {ln['main_menu_pick']}-12812, choose exact-name icons at {ln['main_icons']}-13463, and command chips repeat the same exact-name mapping at 19127-19153. u144b surface implements canonical faces at rust/crates/client/ui-commands/src/units/u144b/surface.rs:{ln['u144_surface_candidates']}, but production does not call it.",
  'A scoped/renamed first-party command resolves typed aliases but loses canonical localization, ordering, artwork, and menu-pick claim spelling.',
  'Serve a goal command with definitionId @deepseek-ai/dsh-command-goal and name renamed-goal. Oracle renders canonical goal face/icon. Rust resolves /目标 but displays/orders it as an unscoped custom row.'),
 defect('SLASH-CATALOG-004','high','catalog freshness and stale failure semantics','Command and skill catalogs remain fetch-once-per-session caches; failures permanently become empty catalogs',
  'packages/client/ui-commands/src/client/service.ts:127-132 invalidates on commands/change, agent-preset/selected, connection/reset; directory.ts:61-88 repulls after invalidation and 107-147 retries failed/cold entries; packages/client/ui-skill/src/client/index.ts:143-146 evicts failed fetches and 247-255 invalidates on preset/plugin/connection changes.',
  f"main.rs:{ln['main_cache_commands']}-12440 returns whenever a command entry exists and inserts Vec::new() on commands/list error at {ln['main_cache_commands_error_insert']}; main.rs:{ln['main_cache_skills']}-12469 does the same for skills and stores unwrap_or_default at {ln['main_cache_skills_default']}. exact-source-grep.txt finds no commands/change, agent-preset/selected, connection/reset invalidation and no cache remove/clear in production main. u144b directory invalidation exists at directory.rs:{ln['u144_directory_invalidate']} but is unused by the app.",
  'Newly installed/removed commands or skills never update within a session. One transient first RPC failure makes that catalog permanently empty after backend recovery.',
  'Open `/` once, install/remove a command or switch preset, then reopen `/`: the cached roster is reused. Or fail the first commands/list or skills/list RPC, restore the backend, and reopen `/`: the empty cached vector/catalog is still returned.'),
 defect('SLASH-CATALOG-005','medium','skill grouping and duplicate semantics','Skills remain merged into the command vector and same-name skills are dropped instead of forming an independent source group',
  'packages/client/ui-skill/src/client/index.ts:167-183 registers a separate slash source named skill with order 2; packages/client/ui-input-trigger/src/client/MenuView.tsx:137-154 renders independent source groups.',
  f"main.rs:{ln['main_skill_merge']}-19276 appends skills into the same command vector and explicitly continues when any command has the same name. The new u141b menu reducer/view supports source groups and generation fences, but exact grep finds no production use of project/render_trigger_menu.",
  'Commands/Skills grouping, group titles, keyboard highlight coordinates, and duplicate visibility diverge. A user-invocable skill sharing a command name is invisible.',
  'Define a user-invocable skill whose name equals a host command and type `/`. Oracle can render both rows in separate source groups; Rust keeps only the command.'),
 defect('SLASH-CATALOG-006','high','typed-query fuzzy filtering/ranking','Typed-query fuzzy ranking still differs mechanically from oracle fuzzysort',
  'packages/client/ui-commands/src/client/service.ts:250-251 uses TextSearchIndex over fuzzy [name,label]; packages/util/text-search/src/index.ts:183-230 delegates subsequence scoring to fuzzysort.',
  f"Production main.rs:{ln['main_textsearch']}-13382 uses rust/crates/util/text-search u078a; u078a/mod.rs:{ln['u078a_alignment']}-188 remains a dynamic-programming approximation and is byte-identical to fleet45 (unit-hashes.txt). The mechanical comparison at exact candidate has mismatchCount=1: query `mdl` oracle [model,big-model,model-list,mxoxdxexl] vs Rust [model-list,model,big-model,mxoxdxexl]. The new u144b surface also uses this same u078a index, so it does not close the algorithm gap.",
  'The first highlighted row and subsequent ordering can differ, so Enter/Tab may select a different command than the oracle for the same typed query.',
  'For names [model,big-model,model-list,mxoxdxexl], query `mdl`: oracle order is [model,big-model,model-list,mxoxdxexl], Rust order is [model-list,model,big-model,mxoxdxexl].'),
 defect('SLASH-CATALOG-007','medium','icons/artwork','Slash-row icons remain incomplete and permission still uses generic shield artwork; file/model have no production slash glyph branch',
  'packages/client/ui-commands/src/client/presentation.ts:41-47 maps goal/plan/feedback/compact/permission/export, with permission PermissionIconFullAccessRegular; ui-conversation apply.ts:304-309 gives file IconPaperclipOutlineRegular; ui-model-selection client/index.ts:129-134 gives model IconDataOutlineRegular.',
  f"Production main.rs:{ln['main_icons']}-13463 hard-codes only exact goal/plan/feedback/compact/permission/export names; permission is shield-outline; file/model have no branch and renamed built-ins receive none. u144b catalog now models PermissionFullAccess/PaperclipOutline/DataOutline at catalog.rs:{ln['u144_catalog_icons']}-149, but production does not use that catalog.",
  'Slash rows are visually distinguishable from oracle even when the row exists; permission communicates the wrong glyph and file lacks the paperclip.',
  'Open `/` and inspect permission/file rows. Compare Rust shield-only/no-file-icon presentation with oracle full-access permission artwork and paperclip file artwork.'),
 defect('SLASH-CATALOG-008','high','blocked/frozen composer state handling','Slash-trigger tracking still always runs as Plain and composer blocked is hard-coded false',
  'packages/client/ui-conversation/src/client/input/facade.ts:96-102 maps adjudicating/submitting/sending to frozen; 258-260 tracks with that tier; 498-500 force-tracks frozen on submit.',
  f"main.rs:{ln['main_trigger_plain']}-18972 always passes GuardTier::Plain; the plus toggle also uses Plain at main.rs:{ln['main_plus']}-13859. main.rs:{ln['main_blocked_false']} hard-codes blocked:false. u119c input_bar.rs:{ln['u119c_busy']}-166 treats machine_busy as separate from locked, and overlay rendering at input_bar.rs:{ln['u119c_overlay']} plus main.rs:{ln['main_render_slot']}-19308 is suppressed only for locked, not machine_busy. u141b supports Frozen at u141b/mod.rs:{ln['u141_detect']}-475 but production never selects it.",
  'A slash menu can remain or reopen during submission/sending states that freeze oracle trigger tracking. Owner-blocked composers are never represented as blocked.',
  'Type `/` to open the menu, then submit the draft or place the composer in adjudicating/submitting/sending. Oracle force-tracks frozen and dismisses trigger UI; Rust continues evaluating the same draft with GuardTier::Plain and does not mark blocked.'),
 defect('SLASH-CATALOG-009','medium','plus/command-menu launcher behavior','The plus/command-menu launcher still mutates the draft instead of opening a synthetic menu over the current selection',
  'packages/client/ui-conversation/src/client/apply.ts:546-558 calls inputTriggers.toggleSource with a synthetic hit whose span is the existing selection, without inserting text.',
  f"main.rs:{ln['main_plus']}-13859 toggles an existing trigger or appends whitespace plus `/` into the draft when none is active; function continuity shows this function byte-identical to fleet45.",
  'Clicking plus dirties user text, changes caret/draft content, and can affect later submission, unlike the oracle.',
  'With a nonempty draft not ending in whitespace, click the composer plus button. Oracle opens the command menu without editing. Rust inserts ` /` into the draft.'),
 defect('SLASH-CATALOG-010','medium','independent loading/empty generations','Loading and empty behavior remain collapsed into one aggregate state instead of independent source generations',
  'packages/client/ui-input-trigger/src/core/menu.ts:94-129 settles/fails source groups independently with generation fences; MenuView.tsx:137-154 hides empty ready groups and shows pending-group skeletons independently.',
  f"Production combines command/skill loading with OR at main.rs:19249-19250, pre-merges skills into commands at {ln['main_skill_merge']}-19276, and command_menu_overlay shows skeletons only when the combined row vector is empty at main.rs:13417-13429. The new u141b core implements generation fencing at u141b/mod.rs:{ln['u141_menu_reduce']} and independent skeleton projection, but production never uses it.",
  'When commands are ready but skills are pending (or vice versa), Rust exposes a partial roster with no independent pending-source affordance; users cannot tell more rows are loading.',
  'Delay only skills/list while commands/list has returned, then type `/`. Oracle shows ready command rows plus a pending Skills group skeleton. Rust renders the combined partial command roster with no separate skill pending group.'),
]
fixed=[{'id':'SLASH-CATALOG-011','fleet45':'SLASH-CATALOG-011','classification':'fixed','severity':'medium','surface':'popupSelect filtering core','title':'The popupSelect filtering core uses the shared text-search contract','evidence':f"u144b/mod.rs:{ln['u144_popup_filter']}-249 groups options then uses TextSearchIndex with fuzzy label and substring detail, matching oracle popup.ts:99-101 structurally. It remains unreachable in product because SLASH-CATALOG-002 is residual, and shared u078a ranking remains defective under SLASH-CATALOG-006."}]
(OUT/'defects.json').write_text(json.dumps(defects,indent=2)+'\n')
matrix=[
 {'surface':'binary freshness','status':'pass','evidence':'fleet47 manifest candidate/validation_head exactly a70f8725f89a66a9ba425bb05e98adaf4003fe28; dsh and dsh-gpui sha256/size match manifest; built_at '+built},
 {'surface':'exact-source static authority','status':'pass','evidence':'all candidate evidence read through git show/git grep at exact commit; mutable parent checkout not used'},
 {'surface':'fleet45 continuity','status':'pass','evidence':'five production slash functions are byte-identical to fleet45; see function-continuity.json'},
 {'surface':'trigger token detection core','status':'pass','evidence':'u141b detect_trigger mirrors slash boundary/URL/whitespace grammar and now explicitly implements Frozen at lines 471-515'},
 {'surface':'inline position hides input/claim commands','status':'pass','evidence':'main.rs:13339-13342 filters input-bearing rows outside leading position; oracle service.ts:250'},
 {'surface':'catalog contents host + skill + client contributions','status':'fail','evidence':'SLASH-CATALOG-001 and SLASH-CATALOG-005'},
 {'surface':'popupSelect product integration/states','status':'fail','evidence':'SLASH-CATALOG-002; controller/core exists but no rust/apps production wiring'},
 {'surface':'canonical built-in presentation','status':'fail','evidence':'SLASH-CATALOG-003'},
 {'surface':'stale/failure cache semantics','status':'fail','evidence':'SLASH-CATALOG-004'},
 {'surface':'typed query key selection','status':'pass-with-residual','evidence':'name/label keys match oracle structurally, but ranking fails SLASH-CATALOG-006'},
 {'surface':'fuzzy ranking','status':'fail','evidence':'SLASH-CATALOG-006'},
 {'surface':'icons','status':'fail','evidence':'SLASH-CATALOG-007'},
 {'surface':'blocked/frozen state handling','status':'fail','evidence':'SLASH-CATALOG-008'},
 {'surface':'plus launcher draft preservation','status':'fail','evidence':'SLASH-CATALOG-009'},
 {'surface':'independent source loading/empty generations','status':'fail','evidence':'SLASH-CATALOG-010'},
 {'surface':'popupSelect filtering core algorithm shape','status':'pass-unused','evidence':'SLASH-CATALOG-011 fixed structurally but unreachable in product; shared ranking mismatch remains'},
 {'surface':'runtime visual comparison','status':'not-run','evidence':'/tmp/dsh47-runtime-lock was held by another lane at acquisition attempts; no lock stolen, no process launched, no screenshot captured. Static exact-source evidence is decisive.'},
]
(OUT/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
result={
 'lane':'slash-catalog-residual','status':'fail','central_commit':CAND,'candidate_commit':CAND,
 'integrated_central_commit_from_manifest':json.loads((OUT/'build-manifest-copy.json').read_text()).get('central_commit'),
 'oracle_repo_head':static['oracle_repo_head'],'artifact_dir':str(OUT),'defect_count':len(defects),'binary_built_at':'',
 'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),
 'summary':'Fail: all 10 fleet45 slash-catalog defects remain residual at exact candidate a70f8725f89a66a9ba425bb05e98adaf4003fe28; no new slash-catalog defect identified. Wave26/centraleb added substantial unused support cores (u141b menu groups/frozen support, u144b canonical/contributions/popup controller/directory invalidation, u142b model popup behavior), but exact production GPUI wiring is unchanged: five relevant main.rs functions are byte-identical to fleet45; /model is absent, /file is hard-coded, popupSelect is unwired, catalogs permanently cache empty failures, skills merge/deduplicate into commands, u078a fuzzy ranking still mismatches fuzzysort, icons/canonical presentation remain exact-name based, blocked/frozen handling remains wrong, plus mutates drafts, and loading is aggregate. SLASH-CATALOG-011 remains fixed structurally but unreachable. Runtime visual interaction was not performed because the mandatory runtime lock was owned by other active lanes; fresh exact-candidate binary hashes were verified and no stale binary evidence was used.',
 'runtime':{'manifest_path':'/Users/devin/dsh-fleet47-runtime/build-manifest.json','manifest_candidate_commit':json.loads((OUT/'build-manifest-copy.json').read_text()).get('candidate_commit'),'manifest_built_at':built,'binary_sha256_verified':json.loads((OUT/'binary-verification.json').read_text()).get('all_binary_hashes_match'),'launch_timestamp':'','screenshot_timestamp':'','runtime_status':'not-run: /tmp/dsh47-runtime-lock was held by other active lanes at acquisition attempts; lock never stolen. See runtime-lock-check.txt. Static evidence decisive.'},
 'defects':defects,'fixed_or_closed':fixed,'new_defects':[],'pass_fail_matrix':matrix,
 'oracle_references':{
  'contributions_filtering':'packages/client/ui-commands/src/client/service.ts:238-251',
  'file_contribution':'packages/client/ui-conversation/src/client/apply.ts:302-310',
  'model_contribution':'packages/client/ui-model-selection/src/client/index.ts:124-164',
  'permission_popup':'packages/client/ui-permission-presets/src/client/index.ts:186-201',
  'popup_states':'packages/client/ui-commands/src/client/popup.ts:149-180',
  'invalidation':'packages/client/ui-commands/src/client/service.ts:127-132; directory.ts:61-88,107-147; ui-skill index.ts:143-146,247-255',
  'canonical':'packages/interaction/commands/src/types.ts:57-65; builtin.ts:27-49; presentation.ts:41-63',
  'skill_source':'packages/client/ui-skill/src/client/index.ts:167-183; ui-input-trigger MenuView.tsx:137-154',
  'textsearch':'packages/util/text-search/src/index.ts:183-230',
  'frozen':'packages/client/ui-conversation/src/client/input/facade.ts:96-102,258-260,498-500',
  'plus':'packages/client/ui-conversation/src/client/apply.ts:546-558',
  'menu_generations':'packages/client/ui-input-trigger/src/core/menu.ts:94-129'
 },
 'candidate_references':ln,
 'constraints_observed':{'product_source_edited':False,'commit_push_pr':False,'parent_branch_switched':False,'cargo_build_or_dependency_install':False,'runtime_lock_stolen':False,'large_runtime_state_copied':False},
}
(OUT/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print('wrote defects/result/matrix')
