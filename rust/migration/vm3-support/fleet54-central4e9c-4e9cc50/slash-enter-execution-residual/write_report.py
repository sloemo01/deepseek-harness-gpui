#!/usr/bin/env python3
"""Assemble fleet54 slash/Enter evidence outputs from exact static and runtime artifacts."""
import datetime,json,pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/slash-enter-execution-residual')
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
LANE='slash-enter-execution-residual'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def read_json(path,default=None):
 try: return json.loads(pathlib.Path(path).read_text())
 except Exception: return default
static=read_json(ART/'static-analysis.json',{})
verification=read_json(ART/'logs/binary-verification.json',{})
runtime=read_json(ART/'runtime-results.json',None)
built_at=(verification.get('binary_built_at') or '')
obs={}
if runtime:
 cr=runtime.get('command_results') or {}
 for k,v in cr.items():
  if isinstance(v,dict):
   body=v.get('body')
   if isinstance(body,(dict,list)): body=json.dumps(body,sort_keys=True)[:500]
   obs[k]={'status':v.get('status'),'body':body,'exception':v.get('exception')}
 cl=runtime.get('commands_list') or {}
 cval=None
 try: cval=cl['body']['result']['value']
 except Exception: pass
 obs['commands_list']={'status':cl.get('status'),'value':cval}
 obs['session_create_status']=(runtime.get('session_create') or {}).get('status')
 obs['session_id']=runtime.get('session_id')
 try: obs['session_records_count']=len(runtime['session_events']['body']['result']['value'].get('records',[]))
 except Exception:
  try: obs['session_records_count']=len(runtime['session_events']['body']['result']['value'])
  except Exception: obs['session_records_count']=None
 runtime_status=runtime.get('runtime_status','unknown')
 launch_utc=(runtime.get('launch') or {}).get('launch_utc','')
 lock_acquired=''
 lock_released='finished '+str(runtime.get('finished_utc',''))
 # exact acquire/release times are in jsonl; parse them if present
 try:
  acts=[json.loads(x) for x in (ART/'logs/runtime-actions.jsonl').read_text().splitlines() if x.strip()]
  lock_acquired=next((a['utc'] for a in acts if a.get('action')=='runtime_lock_acquired'),'')
  lock_rel=next((a['utc'] for a in acts if a.get('action')=='runtime_lock_released'),'')
  if lock_rel: lock_released=lock_rel
 except Exception: pass
else:
 runtime_status='pending-or-not-run'
 launch_utc=lock_acquired=lock_released=''
if runtime_status.startswith('blocked'):
 obs={}
runtime_completed=runtime_status=='completed'
execute_statuses=[]
for key in ('goal_input','compact_bare','unknown'):
 if key in obs: execute_statuses.append(f"{key} HTTP {obs[key].get('status')} body={obs[key].get('body')!r}")
if runtime_completed and all((obs.get(k) or {}).get('status')==404 for k in ('goal_input','compact_bare','unknown')):
 runtime_interp='Runtime dynamically confirms EXEC-01: commands/execute returned HTTP 404/not found for input, bare, and unknown probes; no command lifecycle/admission outcome was logged.'
elif runtime_completed:
 runtime_interp='Runtime completed but commands/execute did not show the baseline uniform-404 shape; inspect runtime-results.json before relying on endpoint evidence.'
elif runtime_status.startswith('blocked'):
 runtime_interp='Runtime probe was blocked before launch; static exact-source evidence remains decisive. No old binary was used.'
elif runtime_status=='pending-or-not-run':
 runtime_interp='Runtime probe is still pending/serialized; report generated before launch.'
else:
 runtime_interp=f'Runtime probe status {runtime_status}; inspect runtime-results.json.'
rows=[
{
'id':'EXEC-01','area':'command dispatch backend composition','verdict':'fail','classification':'new regression relative to fleet45; residual at 4e9cc501; cross-owned backend command-plane defect',
'candidate_refs':['rust/migration/validation/gpui-desktop-backend-contract.md:34-35','rust/migration/validation/gpui-desktop-backend-contract.md:65','rust/apps/dsh-gpui/src/remote.rs:350-390','rust/apps/web/src/backend.rs:5426-5434 (only commands/list registration found)','rust/apps/web/src/backend.rs:2678,2779-2780,5433'],
'oracle_refs':['packages/client/ui-commands/src/client/service.ts:420-435','packages/client/ui-commands/src/client/service.ts:468-478'],
'evidence':['logs/commands-execute-composition-scan.txt','logs/commands-execute-contract-excerpt.txt','runtime-results.json','runtime-summary.json','logs/runtime-actions.jsonl'],
'summary':'commands/execute is consumed by the GPUI shell but is not composed. The exact candidate contract still labels it GPUI-BC-004, exact scans find no production execute registration while commands/list is registered at backend.rs:5426, and the desktop route coverage pins commands/list but not commands/execute. '+runtime_interp
},
{
'id':'D1','area':'cold/failed catalog literal leakage','verdict':'fail','classification':'fleet45 residual; unchanged at 4e9cc501',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:5078-5130','rust/apps/dsh-gpui/src/main.rs:12083-12120','rust/apps/web/src/backend.rs:2678,2779-2780,5433','rust/crates/boot/app-boot/src/units/u093a/factories.rs:1196-1228'],
'oracle_refs':['packages/client/ui-commands/src/client/service.ts:321-367','packages/client/ui-commands/src/client/directory.ts:136-147','packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-183'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/command-runtime-ownership-excerpt.txt','logs/main-relevant-diff-scan.txt'],
'summary':'Typed slash Enter synchronously reads only command_catalog and a cache miss falls through to ordinary prompt admission. Catalog loading is asynchronous, an error is cached as Vec::new(), and contains_key blocks retry; there is no oracle directory.ensureReady strong wait. Independently, the backend commands/list registry is a fresh CommandRuntime with no production registration path while CommandsPlugin constructs a separate runtime, so even a successful catalog response is not evidence of the real command registry.'
},
{
'id':'D2','area':'claimed command argument trigger guard','verdict':'fail','classification':'fleet45 residual; unchanged at 4e9cc501',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:18734-18740','rust/apps/dsh-gpui/src/main.rs:18896-18940','rust/apps/dsh-gpui/src/main.rs:13596-13608','rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515'],
'oracle_refs':['packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/main-relevant-diff-scan.txt'],
'summary':'Trigger detection remains hardcoded GuardTier::Plain in both the render path and command-menu toggle path. The shell derives InputPhase::Claimed only later for facts; it never feeds that phase back into detect_trigger. Because slash detection is suppressed only for GuardTier::Claimed, slash tokens inside claimed command arguments can reopen completion and capture keyboard ownership.'
},
{
'id':'D3','area':'menu keyboard arbitration','verdict':'fail','classification':'fleet45 residual and worsened by the post-fleet45 CommandKey forwarding regression; unchanged at 4e9cc501',
'candidate_refs':['rust/crates/ui-prelude/src/composer_view.rs:15-19','rust/crates/ui-prelude/src/composer_view.rs:86-116','rust/crates/ui-prelude/src/composer_view.rs:141-170,209-216,248-255','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:543-581,753-764','rust/apps/dsh-gpui/src/main.rs:18760-18781','rust/apps/dsh-gpui/src/main.rs:18954-18955','rust/apps/dsh-gpui/src/main.rs:12238-12240','rust/apps/dsh-gpui/src/main.rs:12840-12849','rust/crates/client/ui-core/src/composer/draft_state.rs:333-349'],
'oracle_refs':['packages/client/ui-input-trigger/src/client/controller.ts:265-311','packages/client/ui-input-trigger/src/core/menu.ts:77-128','packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/menu-key-forwarding-regression-excerpt.txt','logs/gpui-key-propagation-excerpt.txt','logs/focused-candidate-excerpts.txt','logs/main-relevant-diff-scan.txt'],
'summary':'Menu keyboard ownership is broken at two layers. ComposerInput publishes only DraftChanged/Submit; overlay-claimed Enter resolves Consume and is then prevent_default/stop_propagation without a CommandKey event. Arrow/home/end handling likewise stops propagation in the focused child. InputBar’s parent on_key_down is bubble-phase in gpui 0.2.2 and therefore normally never receives those keys to emit CommandMenuKey. Independently, command_menu_open/enter_claimed are raw loading-or-nonempty catalog trigger state, not oracle ready-row/highlight state; loading or query-filtered empty menus can consume/drop Enter instead of passing/adjudicating.'
},
{
'id':'D4','area':'commands.execute admission-miss notice','verdict':'fail','classification':'fleet45 residual; latent/masked by EXEC-01 at 4e9cc501',
'candidate_refs':['rust/crates/api/session-controller/src/units/u003/remote.rs:170-181','rust/apps/dsh-gpui/src/remote.rs:376-382','rust/crates/api/session-controller/src/units/u003/session.rs:652-669','rust/apps/dsh-gpui/src/main.rs:12178-12199'],
'oracle_refs':['packages/client/ui-commands/src/client/service.ts:420-435,460-478'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/focused-candidate-excerpts.txt','runtime-results.json','runtime-summary.json'],
'summary':'The remote contract defines Ok(None) as no match/admission miss, the session facade maps it to false, but execute_command_line handles only Err(error) and discards Ok(false). Oracle runDetached converts that outcome into an error notice because no command lifecycle was logged. EXEC-01 prevents dynamic isolation, but the client control-flow defect is exact.'
},
{
'id':'D5','area':'input-command dispatch transaction','verdict':'fail','classification':'new relative to fleet45; residual at 4e9cc501',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:5116-5127','rust/apps/dsh-gpui/src/main.rs:12178-12199','rust/apps/dsh-gpui/src/main.rs:13502','rust/crates/api/session-controller/src/units/u003/session.rs:652-669'],
'oracle_refs':['packages/client/ui-conversation/src/client/input/machine.ts:138-153,162-170,185-203','packages/client/ui-commands/src/client/service.ts:397-405,420-435'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/input-command-transaction-regression-excerpt.txt','runtime-results.json','runtime-summary.json'],
'summary':'Bare and input commands both use detached execute_command_line. The draft clears before the RPC, there is no composer_submitting/frozen in-flight transaction or repeat protection for command execution, no failure retention/restoration path, and session.command always passes Vec::new() attachments. Oracle claimed commands occupy the frozen submitting transaction, restore/retain the claim and draft after failure, and either forward accepted serialized attachments or refuse unsupported attachments before submit.'
},
{
'id':'PASS-1','area':'warm typed command canonical string construction','verdict':'static-pass-shaped-only','classification':'not a defect; does not imply end-to-end dispatch',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:5105-5127'],'oracle_refs':['packages/client/ui-commands/src/client/service.ts:344-367'],'evidence':['candidate-excerpts.txt','logs/focused-candidate-excerpts.txt'],
'summary':'When the cache is warm and contains a matching descriptor, typed commands are canonicalized to the catalog name with arguments before dispatch. This narrow construction is pass-shaped but unreachable end-to-end because catalog ownership and commands/execute composition are defective.'
},
{
'id':'PASS-2','area':'fresh nonempty menu Enter pick','verdict':'fail-covered-by-D3','classification':'not fixed; any prior fresh-nonempty fixed-subpart conclusion remains stale/incorrect at exact reread',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:18954-18955','rust/crates/ui-prelude/src/composer_view.rs:99-115,215-216','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:753-764'],'oracle_refs':['packages/client/ui-input-trigger/src/client/controller.ts:287-295'],'evidence':['logs/menu-key-forwarding-regression-excerpt.txt','logs/gpui-key-propagation-excerpt.txt'],
'summary':'Even if enter_claimed is true for a fresh nonempty menu, Enter is consumed inside ComposerInput without emitting a menu command key; the InputBar bubble listener sits behind the focused child in GPUI dispatch, so the highlighted row is not picked.'
}
]
notes=[
'EXEC-01 is cross-owned by command backend lanes but is included here because this lane explicitly covers dispatch/admission behavior.',
'D4 and D5 remain real client defects even when EXEC-01 masks dynamic execution; exact control flow proves them independently.',
'Exact fleet53-to-candidate revalidation: every relevant main.rs block is byte-identical after line shifting, and remote.rs/session controller/input-trigger/input-bar/composer/draft-state files are byte-identical. backend.rs changed for other planes but still has no commands/execute composition.',
'The backend commands/list registry remains a fresh CommandRuntime with no production registration path; CommandsPlugin separately constructs its own runtime. This is used as static catalog-ownership context, not as an extra counted defect in this lane.',
runtime_interp,
]
matrix={'lane':LANE,'candidate_commit':COMMIT,'oracle_commit':ORACLE,'generated_at':utc(),'overall':'fail','defect_count':6,'notes':notes,'rows':rows}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
# runtime summary
summary={
 'generated_at':utc(),'binary_built_at':built_at,'binary_verified_at':verification.get('verified_at',''),
 'runtime_status':runtime_status,'lock_acquired_utc':lock_acquired,'launch_utc':launch_utc,'lock_released_or_finished_utc':lock_released,
 'screenshot_utc':'','probe':'serialized desktop-host unary command-plane probe; no GUI interaction or screenshot',
 'observations':obs,'interpretation':[runtime_interp],
 'exact_files':[x for x in ['runtime-results.json','logs/runtime-actions.jsonl','logs/dsh-desktop-host.stderr.log','logs/build-manifest.json','logs/binary-verification.json','logs/runtime-backend-probe.stdout.json','logs/runtime-backend-probe.stderr.txt'] if (ART/x).exists()],
}
if runtime:
 summary['started_utc']=runtime.get('started_utc'); summary['finished_utc']=runtime.get('finished_utc'); summary['host_url_present']=runtime.get('host_url_present')
 summary['lock_observation_count']=len(runtime.get('lock_observations') or [])
 if runtime.get('error'): summary['error']=runtime.get('error')
(ART/'runtime-summary.json').write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
# evidence markdown
cmd_table='\n'.join(f"| {r['area']} | {r['id']} | {r['verdict']} |" for r in rows)
defect_sections=[]
repro={
'EXEC-01':'1. Create a desktop session.\n2. Submit any slash command that reaches dispatch, for example `/goal runtime probe` or `/compact`.\n3. The GPUI client posts `commands/execute`; the production backend has no such unary route, so the oracle command lifecycle cannot start. Missing-route responses are transport/internal failures rather than oracle admission outcomes.',
'D1':'1. Open or switch to a session and type a known command such as `/goal investigate regression` before `commands/list` resolves. If Enter reaches submit while the cache is cold, the candidate does not strong-wait; cache miss falls through to prompt admission.\n2. Deterministic failure variant: force one `commands/list` failure. Because empty is cached and never retried, later known commands continue to miss and can be sent as literal prompts.\n3. Even without a transport failure, backend registry ownership means the composed `commands/list` registry has no production command registrations, so a warm empty catalog can produce the same fallthrough.',
'D2':'1. With a warm catalog containing input commands, enter `/goal ` and then an argument containing a slash token at a trigger boundary, for example `/goal use /comp`.\n2. Oracle behavior: phase `claimed` maps to guard tier `claimed`, so no slash completion opens inside the arguments.\n3. Candidate behavior: detection remains Plain. A slash token can open menu state and Enter/navigation can be captured or a bare inline candidate can replace/remove the token rather than submitting the intended `/goal` line.',
'D3':'1. Warm the menu, type `/`, and press Enter on a highlighted row. Oracle picks the row. Candidate sets `enter_claimed` but the editor consumes Enter without emitting a command-menu key; no pick occurs.\n2. Press arrows in the same menu. Oracle moves the menu highlight; candidate editor caret movement owns the key before the parent menu listener.\n3. Type `/` while rows are loading. Oracle pending/no-highlight Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed and drops or mishandles it.\n4. Warm the menu, then refine to a query with no rows such as `/z`. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open and the empty handler returns.',
'D4':'1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value.\n2. `commands.execute` resolves successfully but with no admission value.\n3. Oracle `runDetached` converts that outcome to an error notice because no command lifecycle was logged.\n4. Candidate does nothing: no lifecycle, no error, no composer feedback.',
'D5':'1. Warm catalog; type `/goal investigate` and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user’s command text is not restored; `Ok(false)` is silent.\n2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.\n3. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.'
}
for r in rows[:6]:
 defect_sections.append(f"### {r['id']} — {r['classification']}: {r['area']}\n\nSummary: {r['summary']}\n\nCandidate refs: " + '; '.join(f'`{x}`' for x in r['candidate_refs']) + "\n\nOracle refs: " + '; '.join(f'`{x}`' for x in r['oracle_refs']) + f"\n\nReproduction:\n{repro[r['id']]}\n\nEvidence: " + ', '.join(f'`{x}`' for x in r['evidence']) + '\n')
md=f"""# fleet54 slash Enter execution residual validation

Lane: `{LANE}`  
Candidate: `{COMMIT}`  
TypeScript oracle: `{ORACLE}`  
Generated: `{utc()}`

## Verdict

**FAIL — 6 defects remain.** Exact candidate revalidation does not show any fleet53/fleet45 defect fixed. The post-fleet53 changes in `main.rs` do not touch the relevant slash/command blocks: the typed-submit, catalog-loading, detached-execution, menu-key, trigger-fact, and menu-claim blocks are byte-identical after line shifting (`logs/main-relevant-diff-scan.txt`). The other key client files are byte-identical to fleet53. `backend.rs` changed substantially for other planes, but exact scans still show no production `commands/execute` composition and the candidate contract still labels that gap GPUI-BC-004.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet54-runtime/build-manifest.json`, candidate `{COMMIT}`, built at `{built_at}`.
- Verified `/Users/devin/dsh-fleet54-runtime/dsh` sha256 `{((verification.get('files') or {}).get('dsh') or {}).get('sha256','')}` and size `{((verification.get('files') or {}).get('dsh') or {}).get('size','')}` against the manifest at `{verification.get('verified_at','')}`; `dsh-gpui` was also hash/size verified. Details: `logs/binary-verification.json`.
- Runtime probe status: `{runtime_status}`. Lock acquired: `{lock_acquired or 'not acquired'}`. Launch: `{launch_utc or 'not launched'}`. Probe finished: `{lock_released or 'not finished'}`. Screenshot time: none (backend unary probe; no GUI screenshot).
- Runtime lock required by fleet54 rules: `/tmp/dsh54-runtime-lock`; serialized observations are in `logs/runtime-actions.jsonl`.
- {runtime_interp}
- Runtime observations: `{json.dumps(obs, sort_keys=True)}`

No binary, `node_modules`, payload cache, target directory, or extraction tree was copied into artifacts. Temporary runtime state is removed by the probe.

## Exact commands / methods

- `git -C /Users/devin/repos/deepseek-harness-gpui show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:<path>` for every candidate excerpt; no mutable parent checkout source was used.
- `git diff -U3 6839679c8d6163bd9a392e397c242a1b385b661f 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057 -- rust/apps/dsh-gpui/src/main.rs` plus exact block sha256 comparison (`logs/main-relevant-diff-scan.txt`).
- `git grep` exact-candidate scans in `logs/commands-execute-composition-scan.txt` and `logs/command-runtime-ownership-excerpt.txt`.
- `python3 collect_static.py` wrote `static-analysis.json`, `candidate-excerpts.txt`, and `oracle-excerpts.txt` using exact candidate and oracle commits.
- `python3 runtime_backend_probe.py` verifies the manifest binary, waits for `/tmp/dsh54-runtime-lock`, launches `dsh desktop-host` only after lock acquisition, probes `session/create`, `commands/list`, `commands/execute`, and `session/events`, then kills its process tree and removes `/tmp/dsh54-slash-enter-runtime`.
- `shasum` equivalent Python sha256/size verification of both runtime binaries (`logs/binary-verification.json`).

## Mechanical oracle references

- `packages/client/ui-commands/src/client/service.ts:321-367`: `matchEnter` strong-waits `directory.ensureReady` at line 344 before resolving typed slash text; input commands return claims and bare no-input commands detach only after catalog resolution.
- `packages/client/ui-commands/src/client/directory.ts:136-147`: cold/failed directories retry through `ensureReady`; failed warmup rejects.
- `packages/client/ui-conversation/src/client/input/machine.ts:138-153`: busy adjudicating/submitting/sending Enter is ignored; unclaimed slash Enter enters adjudication; a claim outcome begins a submitting transaction.
- `packages/client/ui-conversation/src/client/input/machine.ts:178-203`: adjudication failure surfaces an error notice; failed claimed submission retains/restores claim state.
- `packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260`: machine phase `claimed` maps to trigger guard tier `claimed` and feeds trigger tracking.
- `packages/client/ui-input-trigger/src/client/controller.ts:265-311`: closed/no-highlight Enter passes; pending/non-ready rows consume; ready highlighted rows pick.
- `packages/client/ui-input-trigger/src/core/menu.ts:77-128`: all-ready-empty groups auto-close.
- `packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340`: menu arbitration runs before submit; only `pass` reaches ordinary submit.
- `packages/client/ui-commands/src/client/service.ts:397-405,420-435,460-478`: claim submit forwards serialized attachments; undefined admission is an error outcome; detached execution surfaces admission errors because no lifecycle was logged.

## Defects

{chr(10).join(defect_sections)}
## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Area | ID | Verdict |
|---|---|---|
{cmd_table}

## fleet45/fleet53 overlap classification

- Fixed at `{COMMIT}`: none verified.
- Residual from fleet45: D1, D2, D3, D4.
- New relative to fleet45 and still residual: EXEC-01, D5.
- Worsened/changed relative to fleet45: D3 still includes removal of the explicit menu-key forwarding bridge; no part of that regression was repaired.
- fleet53-to-fleet54 candidate delta: no relevant repair. `main.rs` changed outside this lane's blocks; `backend.rs` still lacks `commands/execute`; all other key files are unchanged. The native agent-plane sharing/preset/catalog/browser changes listed for this candidate do not alter the slash Enter claim/dispatch/menu/admission control flow.

Static/runtime defect count: **6**. Overall lane status: **fail**.
"""
(ART/'evidence.md').write_text(md)
result={
 'lane':LANE,'status':'fail','summary':'6 slash Enter defects remain at exact candidate: commands/execute is still not composed; cold/failed or empty catalogs can fall through to ordinary prompt admission; claimed arguments use Plain trigger guard; menu keyboard forwarding/arbitration remains broken; admission misses are silent; input commands are detached, clear before admission, and drop transaction/attachment semantics.',
 'artifact_dir':str(ART),'defect_count':6,'central_commit':COMMIT,'candidate_commit':COMMIT,'binary_built_at':built_at if runtime_completed else '',
 'oracle_commit':ORACLE,'generated_at':utc(),'method':'exact git-show static oracle comparison plus serialized fresh-binary desktop-host unary probe when the shared runtime lock is acquired',
 'binary_verification':verification,'static_checks':static.get('checks'),'runtime':summary,'pass_fail_matrix':rows,
 'fleet45_overlap':{'fixed':[],'residual':['D1','D2','D3','D4'],'new_relative_to_fleet45_and_residual':['EXEC-01','D5'],'worsened_or_changed':['D3 includes the post-fleet45 CommandKey forwarding regression']},
 'files':sorted(str(p.relative_to(ART)) for p in ART.rglob('*') if p.is_file()),
 'timestamps':{'binary_built_at':built_at,'binary_verified_at':verification.get('verified_at',''),'lock_acquired_utc':lock_acquired,'launch_utc':launch_utc,'runtime_finished_utc':(runtime or {}).get('finished_utc',''),'screenshot_utc':''}
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'status':'fail','runtime_status':runtime_status,'defect_count':6,'result':str(ART/'result.json')},indent=2))
