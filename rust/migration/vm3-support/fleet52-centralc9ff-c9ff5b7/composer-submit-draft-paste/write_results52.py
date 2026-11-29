import json,pathlib,datetime,hashlib,os
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/composer-submit-draft-paste')
COMMIT='c9ff5b7565c004d124b2c523119c712b01256938'
PREV='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
NOW=datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
runtime=json.loads((ART/'runtime-results.json').read_text())
static=json.loads((ART/'static-analysis.json').read_text())
# Runtime visual review: written from direct screenshot inspection in this lane.
visual={
 'reviewed_utc':NOW,
 'screenshots':{
  '02-paste-line-endings.png':'INCONCLUSIVE runtime paste probe: the composer is visibly empty after the synthetic paste gesture, so this screenshot neither corroborates nor refutes line-ending normalization; exact source evidence is used instead.',
  '03-unicode-before-submit.png':'INCONCLUSIVE runtime unicode paste probe: the composer is visibly empty after the synthetic paste gesture, so placeholder survival is not runtime-corroborated in this fleet52 run.',
  '04-unicode-after-submit.png':'INCONCLUSIVE runtime unicode submit probe: no unicode submission is visible because the preceding paste did not land in the composer.',
  '05-freeze-180ms.png':'Immediately after the Enter+drift burst, the sent user bubble is FLEET52 freeze probe while the composer still contains the original text plus drift.',
  '06-freeze-1580ms.png':'After settlement, the durable/sent row remains exactly FLEET52 freeze probe while the composer visibly contains FLEET52 freeze probedrift. This is inconsistent with immutable in-flight content and oracle committed-draft clearing.'
 },
 'timing':'freeze burst action logged at 2026-11-29T10:03:33.453783Z; durable inbox acceptance event timestamp is 2026-11-29T10:03:33.524Z (70.217 ms later). Even if individual key delivery inside that narrow window is not independently timestamped, static source proves no editable gate and the final accepted/original-plus-drift state is only explainable through the candidate exact-equality clear path. A native file-picker window is visible in screenshots 05/06 and is environmental contamination, but it does not obscure the composer or sent row.'
}
(ART/'runtime-visual-review.json').write_text(json.dumps(visual,indent=2,sort_keys=True)+'\n')

defects=[
 {
  'id':'composer-submit-draft-paste-D1','severity':'high','fleet45_overlap':'residual',
  'title':'In-flight composer remains mutable; busy state gates only Enter, not editing or paste',
  'oracle_refs':['packages/client/ui-conversation/src/client/input/machine.ts:6-9','packages/client/ui-conversation/src/client/input/machine.ts:131-153','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-171','packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:34-42','packages/client/ui-conversation/src/client/input/editor/view-binding.ts:165-168','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330'],
  'candidate_refs':['rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:152-167','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:542-551','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:614-621','rust/crates/ui-prelude/src/composer_view.rs:21-34','rust/crates/ui-prelude/src/composer_view.rs:171-207','rust/crates/ui-prelude/src/composer_view.rs:312-333','rust/apps/dsh-gpui/src/main.rs:19042-19056'],
  'evidence':'InputBar derives editable=false for Adjudicating/Submitting/Sending and publishes that only as the Enter can_submit gate. ComposerInput itself has no editable/read-only state: backspace/delete, undo/redo, cut, paste, newline insertion, platform text replacement, and IME marking mutate Draft directly. Paste also lacks the oracle machineBusy/locked refusal. Runtime corroboration: after submitting `FLEET52 freeze probe` and posting `drift` behind Enter, screenshots/05-freeze-180ms.png and 06-freeze-1580ms.png show the sent row as exactly `FLEET52 freeze probe` while the composer contains `FLEET52 freeze probedrift`; the durable session log contains only the original sent text.',
  'reproduction':['Submit an ordinary message and keep composer focus.','Before Host acceptance/UI settlement, type, paste, delete, cut, undo/redo, or use IME/platform replacement.','Oracle: contentEditable=false and paste is refused while machineBusy. Candidate: mutation methods run and republish DraftChanged.','For recognized commands there is no busy Submitting phase at all (D4).']
 },
 {
  'id':'composer-submit-draft-paste-D2','severity':'high','fleet45_overlap':'residual for ordinary messages; fleet45 command exact-equality mechanism is stale/changed into D4',
  'title':'Accepted ordinary submission still clears only when the mutable current draft exactly equals the original text',
  'oracle_refs':['packages/client/ui-conversation/src/client/input/machine.ts:205-216','packages/client/ui-conversation/src/client/input/facade.ts:801-814','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-170'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:13647-13684'],
  'evidence':'The candidate executes `if admitted && this.composer_draft_text(cx) == draft_text` before clearing. If D1 mutates even one byte while the admission is frozen, acceptance skips the clear and the already-sent text remains in the composer. Oracle acceptance emits commit-draft and clears committed content/history. Runtime final state (`FLEET52 freeze probedrift` left in the composer while `FLEET52 freeze probe` was durable/sent) corroborates the exact-equality failure path.',
  'reproduction':['Submit `hello`.','Append ` world` before admission settlement (possible through D1).','Observe Host acceptance. Oracle clears committed content; candidate compares current `hello world` with original `hello` and leaves the sent text in the composer.']
 },
 {
  'id':'composer-submit-draft-paste-D3','severity':'medium','fleet45_overlap':'residual',
  'title':'Integrated paste does not strip reference placeholder codepoints',
  'oracle_refs':['packages/client/ui-conversation/src/client/input/editor/runtime.ts:41-47','packages/client/ui-conversation/src/client/input/editor/runtime.ts:245-267'],
  'candidate_refs':['rust/crates/ui-prelude/src/composer_view.rs:203-206','rust/crates/client/ui-core/src/composer/draft_state.rs:173-178','rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:22-25','rust/crates/client/ui-conversation/src/units/u121b/runtime.rs:597-615','rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs:1159-1172'],
  'evidence':'Live paste reads only ClipboardItem.text() and calls Draft.insert; Draft.insert normalizes CRLF/CR to LF but does not strip U+FFFC or U+E100..U+E11D. The correct sanitizer exists in the unintegrated u121b rich-document runtime. Even the unintegrated u119b facade paste wrapper normalizes line endings but calls replace_text with unsanitized text. The fleet52 runtime unicode paste probe was inconclusive (screenshots/03 and 04 are empty), so this defect rests on exact integrated-source evidence rather than runtime corroboration.',
  'reproduction':['Paste `A<U+FFFC><U+E100>B` (UTF-8 hex 41 efbfbc ee8480 42).','Oracle inserts exactly `AB`; candidate leaves placeholder/private-use codepoints in the draft and submitted text.']
 },
 {
  'id':'composer-submit-draft-paste-D4','severity':'high','fleet45_overlap':'stale/changed replacement for the fleet45 command-side exact-equality defect; carried forward unchanged at this candidate',
  'title':'Claimed-command transaction clears before outcome and loses failure recovery',
  'oracle_refs':['packages/client/ui-conversation/src/client/input/machine.ts:138-145','packages/client/ui-conversation/src/client/input/machine.ts:185-203','packages/client/ui-conversation/src/client/input/facade.ts:911-950','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:332-355'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:5198-5224','rust/apps/dsh-gpui/src/main.rs:12295-12315','rust/crates/api/session-controller/src/units/u003/session.rs:652-670'],
  'evidence':'The composer submit handler canonicalizes a recognized bare/input command and calls execute_command_line(line, true, cx). execute_command_line immediately installs `Draft::new("")` before awaiting `session.command(line)`; its error arm only publishes runtime.error and cannot restore draft or claim. It handles only Err, so Ok(false) is silently treated as success after the draft is gone. It also uses command() rather than command_with_attachments(), so claim-accepted draft attachments are not serialized into commands/execute, and no InputPhase::Submitting transaction exists.',
  'reproduction':['Submit `/goal test` or another recognized input command.','The draft disappears before commands/execute settles.','Force a transport/handler failure or an unknown-command Ok(false): candidate leaves an empty composer and at most a runtime error; oracle preserves/restores draft+claim for correction and clears only after success.']
 },
 {
  'id':'composer-submit-draft-paste-D5','severity':'high','fleet45_overlap':'new relative to fleet45 evidence; regression carried forward unchanged from the immediately prior candidate',
  'title':'Clipboard image/file payload is silently dropped on paste',
  'oracle_refs':['packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358','packages/client/ui-conversation/src/client/input/file-intake.ts:21-33','packages/client/ui-conversation/tests/input-bar.client.spec.tsx:611-627'],
  'candidate_refs':['rust/crates/ui-prelude/src/composer_view.rs:15-19','rust/crates/ui-prelude/src/composer_view.rs:203-206','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:477-496'],
  'evidence':'ComposerInputEvent has only DraftChanged/Submit, InputBarEvent has no PasteFiles/PasteImages variant, and paste reads only `item.text()`. It never enumerates clipboard entries for files/images and never routes them to intake. A mixed image+text paste can preserve text but silently loses the image/file; image-only paste inserts nothing. The lane-relevant composer/input files are byte-identical to the prior candidate where this regression was identified.',
  'reproduction':['Copy a mixed image+text payload or an image-only payload.','Paste into the composer.','Oracle routes files/images to intake and still inserts text; candidate inserts at most text and drops the binary payload without notice.']
 },
 {
  'id':'composer-submit-draft-paste-D6','severity':'medium','fleet45_overlap':'newly classified after fleet45; residual at exact candidate',
  'title':'Per-session draft persistence/restoration is absent',
  'oracle_refs':['packages/client/ui-conversation/src/client/contract/views.ts:18-21','packages/client/ui-conversation/src/client/stores.ts:18-35','packages/client/ui-conversation/src/client/skeleton/DefaultConversationViews.tsx:7-30','packages/client/ui-conversation/src/client/input/facade.ts:336-348','packages/client/ui-conversation/src/client/input/facade.ts:721-731'],
  'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:1872-1925','rust/apps/dsh-gpui/src/main.rs:10919-11067','rust/apps/dsh-gpui/src/main.rs:18849-18850','rust/apps/dsh-gpui/src/main.rs:19042-19056','rust/crates/client/ui-conversation/src/units/u125a/stores.rs:18-120'],
  'evidence':'Oracle drafts are semantic per-Session documents persisted under the conversation store and survive session switches/reloads. Candidate installs session runtime without reading/writing any draft store, renders whatever text is in the single resident composer, hard-codes `draft_rev: 0`, and never uses the converted u125a store. Starting a new session can explicitly clear prior text; switching sessions carries the same text rather than restoring each session draft; reload has no restoration path.',
  'reproduction':['Type different unsent drafts in two Sessions and switch between them, or type a draft and reload the app.','Oracle restores the correct per-Session draft; candidate either carries the one resident editor text across Sessions, clears it for a new session, or loses it on reload.']
 }
]
matrix=[
 {'row':'in-flight draft immutable/read-only','status':'fail','defect':'D1','evidence':'static exact source + screenshots/05,06'},
 {'row':'in-flight paste refused','status':'fail','defect':'D1','evidence':'composer_view.rs paste lacks machineBusy/locked gate'},
 {'row':'accepted ordinary submission clears committed draft','status':'fail','defect':'D2','evidence':'exact-current-draft equality at main.rs:13676'},
 {'row':'accepted command clears only after success','status':'fail','defect':'D4','evidence':'main.rs:12299-12315 clears before await'},
 {'row':'failed/refused ordinary submission preserves draft','status':'pass-static-narrow','defect':None,'evidence':'clear is gated by admitted; does not excuse D1/D2'},
 {'row':'failed command preserves draft/claim','status':'fail','defect':'D4','evidence':'draft and claim discarded before settlement'},
 {'row':'command uses frozen submitting phase','status':'fail','defect':'D4','evidence':'execute_command_line never updates input phase'},
 {'row':'local echo before Host prompt','status':'pass-static','defect':None,'evidence':'begin_text_submission/pending submission path remains present'},
 {'row':'one ordinary in-flight Enter lock','status':'pass-static-narrow','defect':None,'evidence':'composer_submitting/InputPhase::Sending blocks repeated submit, but editing is not locked'},
 {'row':'successful exact-match clear cuts undo','status':'pass-static-narrow','defect':None,'evidence':'set_draft(Draft::new("")) replaces document object/history; contingent on exact equality'},
 {'row':'paste inserts over selection and normalizes line endings','status':'pass-static','defect':None,'evidence':'draft_state.rs:173-178 inserts over selection and normalizes CRLF/CR; fleet52 runtime paste screenshot was empty/inconclusive'},
 {'row':'paste is one undo boundary','status':'pass-static','defect':None,'evidence':'single Draft.insert replacement records one snapshot'},
 {'row':'mixed image/file+text paste preserves both','status':'fail','defect':'D5','evidence':'only item.text() is consumed; no PasteFiles/PasteImages event'},
 {'row':'paste strips reference placeholders','status':'fail','defect':'D3','evidence':'static no sanitizer; screenshots/03,04 inconclusive'},
 {'row':'per-session drafts survive switch/reload','status':'fail','defect':'D6','evidence':'single resident composer, draft_rev 0, no store integration'}
]
analysis={'generated_utc':NOW,'candidate_commit':COMMIT,'oracle_head':static['oracle_head'],'defect_count':len(defects),'defects':defects,'pass_fail_matrix':matrix,'runtime_status':runtime['runtime_status'],'binary_built_at':runtime['binary_verification']['binary_built_at'],'launch':runtime.get('launch'),'fleet45_overlap_summary':{'fixed':[],'residual':['D1','D2 ordinary-message aspect','D3'],'stale_or_changed':['fleet45 command exact-equality clear mechanism is gone; broader premature-clear transaction defect D4 remains'],'new_or_changed_since_fleet45':['D4 command transaction regression','D5 clipboard file/image paste regression','D6 per-session draft persistence absence (newly classified after fleet45)']}}
(ART/'analysis-matrix.json').write_text(json.dumps(analysis,indent=2,sort_keys=True)+'\n')
overlap={
 'generated_utc':NOW,
 'baseline':'fleet45-central028-94dca89 composer-submit-draft-paste D1-D3',
 'classification':{
  'D1_in_flight_mutable':'residual',
  'D2_accepted_clear_exact_equality':'residual for ordinary messages; command-side mechanism stale/changed into D4',
  'D3_paste_placeholder_sanitization':'residual',
  'D4_command_premature_clear':'stale/changed replacement of fleet45 command aspect; still present at exact candidate',
  'D5_clipboard_file_image_drop':'new relative to fleet45 evidence; still present at exact candidate',
  'D6_per_session_draft_persistence_absent':'newly classified after fleet45; still present at exact candidate'
 },
 'fixed_fleet45_defects':[],
 'mechanical_basis':'Every lane-critical live file is byte-identical between prior central candidate 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 and exact candidate c9ff5b7565c004d124b2c523119c712b01256938: main.rs, input_bar.rs, composer_view.rs, draft_state.rs, input_facade.rs, rich runtime, stores.rs, and session.rs all have unchanged sha256 values. Broader c9ff changes do not intersect these files. See static-analysis.json.'
}
(ART/'fleet45-overlap.json').write_text(json.dumps(overlap,indent=2,sort_keys=True)+'\n')
# commands log
commands='''# Exact commands/evidence operations for fleet52 composer-submit-draft-paste
# All candidate source inspection used git show c9ff5b7565c004d124b2c523119c712b01256938:<path>; no branch switch or product edit.

mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/composer-submit-draft-paste
cat /Users/devin/dsh-fleet52-runtime/build-manifest.json
python3 <binary verification snippet recorded in binary-verification.json>

cd /Users/devin/repos/deepseek-harness
git rev-parse HEAD
pnpm exec vitest run packages/client/ui-conversation/tests/input-matrix.client.spec.tsx --reporter=verbose
pnpm exec vitest run packages/client/ui-conversation/tests/input-bar.client.spec.tsx -t paste --reporter=verbose

cd /Users/devin/repos/deepseek-harness-gpui
git cat-file -e c9ff5b7565c004d124b2c523119c712b01256938^{commit}
git diff --stat 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0 c9ff5b7565c004d124b2c523119c712b01256938 -- rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs rust/crates/ui-prelude/src/composer_view.rs rust/crates/client/ui-core/src/composer/draft_state.rs rust/crates/client/ui-conversation/src/units/u121b/runtime.rs rust/crates/client/ui-conversation/src/units/u125a/stores.rs
python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/composer-submit-draft-paste/gen_static52.py

python3 /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/composer-submit-draft-paste/runtime_validate.py
# Runtime lock: /tmp/dsh52-runtime-lock acquired 2026-11-29T10:03:22.655671Z by lane composer-submit-draft-paste pid 21003; released 2026-11-29T10:03:36.449544Z.
# Binary verified sha256 a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746 at 2026-11-29T10:01:01.074627Z; built 2026-11-29T09:59:45.796335+00:00; launched 2026-11-29T10:03:22.656816Z.
# Temporary runtime profile /tmp/dsh52-composer-submit-draft-paste-runtime was deleted by the probe; process pid 52354 was terminated before lock release.
'''
(ART/'logs/commands.log').write_text(commands)
summary='Exact candidate c9ff5b75 remains failing for composer submission/draft/paste parity. Six defects are present: residual mutable in-flight composer and exact-equality clear; residual missing placeholder sanitization; command submission clears before outcome and cannot restore failure/claim/attachments; clipboard image/file paste payload is dropped; per-session draft persistence/restoration is absent. Runtime binary exactly matched the fresh fleet52 manifest and completed under the serialized lock; screenshots/session events corroborate mutable in-flight drift and exact-equality non-clearing, while paste screenshots were inconclusive. No fleet45 defect is fixed.'
result={
 'lane':'composer-submit-draft-paste','status':'fail','summary':summary,
 'artifact_dir':str(ART),'defect_count':len(defects),'central_commit':COMMIT,
 'binary_built_at':runtime['binary_verification']['binary_built_at'],'updated_utc':NOW,
 'runtime_status':runtime['runtime_status'],'oracle_head':static['oracle_head'],
 'binary_sha256':runtime['binary_verification']['sha256'],
 'launch_utc':runtime['launch']['launch_utc'],
 'screenshot_times':{x['file']:x['taken_utc'] for x in runtime['screenshots']},
 'defects':defects,
 'pass_fail_matrix':matrix,
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'written':True,'defect_count':len(defects),'now':NOW}))
