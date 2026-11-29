#!/usr/bin/env python3
"""Assemble fleet55 slash/Enter evidence outputs from exact static and runtime artifacts."""
import datetime,json,pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/slash-enter-execution-residual')
COMMIT='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
LANE='slash-enter-execution-residual'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def read_json(path,default=None):
    try: return json.loads(pathlib.Path(path).read_text())
    except Exception: return default
static=read_json(ART/'static-analysis.json',{})
verification=read_json(ART/'logs/binary-verification.json',{})
runtime=read_json(ART/'runtime-results.json',{})
runtime_status=runtime.get('runtime_status','pending-or-not-run')
built_at=verification.get('binary_built_at') or ''
verified_at=verification.get('verified_at') or ''
runtime_interp='Runtime probe waited the full 600 seconds for /tmp/dsh55-runtime-lock but never acquired it; no candidate process launched and no old binary was used. Static exact-source evidence is decisive.'
rows=[
{
'id':'EXEC-01','area':'command dispatch backend composition','verdict':'pass-fixed-static','classification':'new relative to fleet45 in fleet54; fixed at 973e205 (route/composition); stale validation contract note remains',
'candidate_refs':['rust/apps/web/src/backend.rs:2896-2939','rust/apps/web/src/backend.rs:5682-5705','rust/apps/dsh/src/desktop.rs:197-220','rust/apps/dsh/src/desktop_remote.rs:758-810','rust/apps/web/src/backend.rs:2750-2753','rust/crates/boot/app-boot/src/units/u093a/factories.rs:1208-1240','rust/apps/dsh/src/desktop_remote.rs:1797-1807 (exact unit-test expectation, not executed by this lane)'],
'oracle_refs':['packages/client/ui-commands/src/client/service.ts:420-435','packages/client/ui-commands/src/client/service.ts:468-478'],
'evidence':['logs/backend-command-plane-excerpts.txt','logs/live-slash-command-agent-excerpt.txt','logs/desktop-command-runtime-injection-excerpt.txt','logs/desktop-remote-backend-options-excerpt.txt','logs/command-runtime-ownership-excerpt.txt','logs/js-command-mirror-excerpt.txt','logs/commands-execute-composition-scan.txt','logs/desktop-remote-command-route-test-excerpt.txt','logs/commands-execute-contract-excerpt.txt'],
'summary':'Fixed statically. The candidate now registers cancellable commands/execute, resolves the live agent, executes through the backend command_runtime with LiveSlashCommandAgent, injects the booted profile’s exact commands service into BrowserBackend, and mirrors captured JS command registrations into that same runtime. This removes the fleet54 missing-route/backend-registry ownership defect. The migration validation contract still says GPUI-BC-004 is not composed, contradicting the implementation; that stale documentation is noted but not counted as a behavioral defect. Runtime confirmation was blocked by the shared lock.'
},
{
'id':'D1','area':'cold/failed catalog literal leakage','verdict':'fail','classification':'fleet45 residual; UI control flow unchanged at 973e205; backend-registry ownership subcomponent fixed/narrowed',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:5018-5070','rust/apps/dsh-gpui/src/main.rs:12034-12071'],
'oracle_refs':['packages/client/ui-commands/src/client/service.ts:321-367','packages/client/ui-commands/src/client/directory.ts:136-147','packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-183'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/oracle-match-enter-excerpt.txt','logs/main-relevant-diff-scan.txt'],
'summary':'Typed slash Enter synchronously reads only command_catalog; a cache miss falls through to ordinary prompt admission. Catalog loading is asynchronous, an error is cached as Vec::new(), and contains_key blocks retry; there is no oracle directory.ensureReady strong wait and no adjudication failure notice. The fleet54 backend empty-registry ownership problem is fixed, but this cold/failed-cache literal-leakage defect is byte-identical after line shifting.'
},
{
'id':'D2','area':'claimed command argument trigger guard','verdict':'fail','classification':'fleet45 residual; unchanged at 973e205',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:18689-18695','rust/apps/dsh-gpui/src/main.rs:13547-13555','rust/apps/dsh-gpui/src/main.rs:18850-18895','rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515'],
'oracle_refs':['packages/client/ui-conversation/src/client/input/facade.ts:96-103,245-260'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/menu-state-and-trigger-excerpts.txt','logs/main-relevant-diff-scan.txt'],
'summary':'Trigger detection remains hardcoded GuardTier::Plain in both the render path and command-menu toggle path. The shell derives InputPhase::Claimed only later for facts; it never feeds that phase back into detect_trigger. Because slash detection is suppressed only for GuardTier::Claimed, slash tokens inside claimed command arguments can reopen completion and capture keyboard ownership.'
},
{
'id':'D3','area':'menu keyboard arbitration','verdict':'fail','classification':'fleet45 residual and worsened by the post-fleet45 CommandKey forwarding regression; unchanged at 973e205',
'candidate_refs':['rust/crates/ui-prelude/src/composer_view.rs:15-19','rust/crates/ui-prelude/src/composer_view.rs:86-116','rust/crates/ui-prelude/src/composer_view.rs:141-170,209-216,248-255','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:543-581,753-764','rust/apps/dsh-gpui/src/main.rs:18715-18736','rust/apps/dsh-gpui/src/main.rs:18909-18910','rust/apps/dsh-gpui/src/main.rs:18949-18980','rust/apps/dsh-gpui/src/main.rs:12791-12848','rust/apps/dsh-gpui/src/main.rs:12189-12220','rust/crates/client/ui-core/src/composer/draft_state.rs:333-349'],
'oracle_refs':['packages/client/ui-input-trigger/src/client/controller.ts:265-311','packages/client/ui-input-trigger/src/core/menu.ts:77-128','packages/client/ui-conversation/src/client/input/editor/keymap.ts:330-340'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/menu-key-forwarding-regression-excerpt.txt','logs/gpui-key-propagation-excerpt.txt','logs/menu-state-and-trigger-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/main-relevant-diff-scan.txt'],
'summary':'Menu keyboard ownership is broken at two layers. ComposerInput publishes only DraftChanged/Submit; overlay-claimed Enter resolves Consume and is then prevent_default/stop_propagation without a CommandKey event. Arrow/home/end handling likewise stops propagation in the focused child. InputBar’s parent on_key_down is bubble-phase in gpui 0.2.2 and therefore normally never receives those keys to emit CommandMenuKey. Independently, command_menu_open/enter_claimed are raw loading-or-nonempty catalog trigger state, not oracle ready-row/highlight state; loading or query-filtered empty menus can consume/drop Enter instead of passing/adjudicating.'
},
{
'id':'D4','area':'commands.execute admission-miss notice','verdict':'fail','classification':'fleet45 residual; no longer merely latent because EXEC-01 is fixed at 973e205',
'candidate_refs':['rust/crates/interaction/commands/src/units/u007c/runtime.rs:756-770','rust/crates/api/session-controller/src/units/u003/remote.rs:173-181','rust/apps/dsh-gpui/src/remote.rs:377-390','rust/crates/api/session-controller/src/units/u003/session.rs:652-669','rust/apps/dsh-gpui/src/main.rs:12129-12149'],
'oracle_refs':['packages/client/ui-commands/src/client/service.ts:420-435,460-478'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/command-runtime-execute-excerpt.txt','runtime-results.json','runtime-summary.json'],
'summary':'The command runtime defines Ok(None) for syntax/name admission misses, the remote layer maps null to None, and the session facade maps that to false; execute_command_line handles only Err(error) and discards Ok(false). Oracle runDetached converts the same no-lifecycle admission failure into an error notice. Since commands/execute is now composed, this silent path is no longer masked by a missing route.'
},
{
'id':'D5','area':'input-command dispatch transaction','verdict':'fail','classification':'new relative to fleet45; residual and unchanged at 973e205',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:5056-5067','rust/apps/dsh-gpui/src/main.rs:12129-12149','rust/apps/dsh-gpui/src/main.rs:13453 (ordinary prompt submitting flag only)','rust/crates/api/session-controller/src/units/u003/session.rs:652-669'],
'oracle_refs':['packages/client/ui-conversation/src/client/input/machine.ts:138-153,178-203','packages/client/ui-commands/src/client/service.ts:397-405,420-435'],
'evidence':['static-analysis.json','candidate-excerpts.txt','oracle-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/oracle-submit-settled-excerpt.txt','runtime-results.json','runtime-summary.json'],
'summary':'Bare and input commands both use detached execute_command_line. The draft clears before the RPC, there is no composer_submitting/frozen in-flight transaction or repeat protection for command execution, no failure retention/restoration path, and session.command always passes Vec::new() attachments. Oracle claimed commands occupy the frozen submitting transaction, restore/retain the claim and draft after failure, and either forward accepted serialized attachments or refuse unsupported attachments before submit.'
},
{
'id':'PASS-1','area':'warm typed command canonical string construction','verdict':'static-pass-shaped-only','classification':'not a defect; narrow construction only',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:5045-5067'],'oracle_refs':['packages/client/ui-commands/src/client/service.ts:344-367'],'evidence':['candidate-excerpts.txt','logs/focused-candidate-excerpts.txt','logs/oracle-match-enter-excerpt.txt'],
'summary':'When the cache is warm and contains a matching descriptor, typed commands are canonicalized to the catalog name with arguments before dispatch. This narrow construction is pass-shaped, but cold-cache admission, transaction, attachment, and admission-miss behavior remain defective.'
},
{
'id':'PASS-2','area':'fresh nonempty menu Enter pick','verdict':'fail-covered-by-D3','classification':'not fixed; prior fresh-nonempty fixed-subpart conclusion remains stale/incorrect at exact reread',
'candidate_refs':['rust/apps/dsh-gpui/src/main.rs:18909-18910','rust/crates/ui-prelude/src/composer_view.rs:99-115,215-216','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:753-764'],'oracle_refs':['packages/client/ui-input-trigger/src/client/controller.ts:287-295'],'evidence':['logs/menu-key-forwarding-regression-excerpt.txt','logs/gpui-key-propagation-excerpt.txt'],
'summary':'Even if enter_claimed is true for a fresh nonempty menu, Enter is consumed inside ComposerInput without emitting a menu command key; the InputBar bubble listener sits behind the focused child in GPUI dispatch, so the highlighted row is not picked.'
},
{
'id':'DOC-EXEC','area':'stale backend contract documentation','verdict':'stale-documentation-note-not-counted','classification':'new/stale documentation inconsistency at 973e205; not counted as a behavioral defect',
'candidate_refs':['rust/migration/validation/gpui-desktop-backend-contract.md:34-35','rust/migration/validation/gpui-desktop-backend-contract.md:65','rust/apps/web/src/backend.rs:5682-5705'],
'oracle_refs':[],'evidence':['logs/commands-execute-contract-excerpt.txt','logs/backend-command-plane-excerpts.txt'],
'summary':'The validation contract still states commands/execute is not composed and lists GPUI-BC-004 as residual even though the exact candidate registers and composes it. This is a documentation/validation-maintenance inconsistency, not a separately counted slash Enter behavior defect.'
}
]
notes=[
'EXEC-01 is fixed in production composition at the exact candidate; runtime confirmation could not be serialized because the shared lock stayed occupied for the full probe window.',
'D1-D5 are behavioral defects proved by exact candidate control flow. All relevant main.rs UI control blocks are byte-identical to fleet54 after line shifting; see logs/main-relevant-diff-scan.txt.',
'D1 is narrower than fleet54 because backend command-registry ownership is fixed; the remaining defect is the client-side cold/failed catalog strong-wait/adjudication mismatch.',
'D4 is changed in impact: it was masked by the missing route in fleet54 but is now an active silent admission-miss path because the route exists.',
'DOC-EXEC is a stale validation-contract note and is not included in defect_count.',
runtime_interp,
]
defect_count=5
matrix={'lane':LANE,'candidate_commit':COMMIT,'oracle_commit':ORACLE,'generated_at':utc(),'overall':'fail','defect_count':defect_count,'notes':notes,'rows':rows}
(ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
# evidence markdown
repro={
'EXEC-01':'1. Static exact-source inspection now finds the route and live composition, so the fleet54 missing-route reproduction no longer applies.\n2. Expected oracle-shaped path: GPUI posts `commands/execute`; backend resolves the live session agent and invokes the same command runtime that serves `commands/list`.\n3. Runtime endpoint confirmation was not possible in this lane because the shared runtime lock was never acquired.',
'D1':'1. Open or switch to a session and type a known command such as `/goal investigate regression` before `commands/list` resolves. If Enter reaches submit while the cache is cold, the candidate does not strong-wait; cache miss falls through to prompt admission.\n2. Deterministic failure variant: force one `commands/list` failure. Because empty is cached and never retried, later known commands continue to miss and can be sent as literal prompts.\n3. Oracle behavior instead enters adjudication, strong-waits `directory.ensureReady`, and surfaces warmup failure as an error notice rather than leaking the slash text as a prompt.',
'D2':'1. With a warm catalog containing input commands, enter `/goal ` and then an argument containing a slash token at a trigger boundary, for example `/goal use /comp`.\n2. Oracle behavior: phase `claimed` maps to guard tier `claimed`, so no slash completion opens inside the arguments.\n3. Candidate behavior: detection remains Plain. A slash token can open menu state and Enter/navigation can be captured or a bare inline candidate can replace/remove the token rather than submitting the intended `/goal` line.',
'D3':'1. Warm the menu, type `/`, and press Enter on a highlighted row. Oracle picks the row. Candidate sets `enter_claimed` but the editor consumes Enter without emitting a command-menu key; no pick occurs.\n2. Press arrows in the same menu. Oracle moves the menu highlight; candidate editor caret movement owns the key before the parent menu listener.\n3. Type `/` while rows are loading. Oracle pending/no-highlight Enter passes into slash adjudication (which strong-waits). Candidate treats raw loading state as overlay-claimed and drops or mishandles it.\n4. Warm the menu, then refine to a query with no rows such as `/z`. Oracle auto-closes all-ready-empty groups; Enter passes. Candidate keeps raw menu state open and the empty handler returns.',
'D4':'1. Type or pick a bare no-input command whose catalog snapshot is stale or whose backend admission returns no value.\n2. `commands.execute` resolves successfully but with no admission value (`null`/`None`, mapped to false).\n3. Oracle `runDetached` converts that outcome to an error notice because no command lifecycle was logged.\n4. Candidate does nothing: no lifecycle, no error, no composer feedback.',
'D5':'1. Warm catalog; type `/goal investigate` and press Enter. If transport/admission fails, the candidate has already erased the draft. Transport errors may surface as runtime error text, but the user’s command text is not restored; `Ok(false)` is silent.\n2. Attach a file/image and enter an input command. Oracle either refuses unsupported attachments or forwards accepted serialized attachments. Candidate silently sends no attachments at all.\n3. During the RPC there is no oracle-equivalent frozen read-only transaction because execution is detached.'
}
defsection=[]
for r in rows[:6]:
    defsection.append(f"### {r['id']} — {r['classification']}: {r['area']}\n\nSummary: {r['summary']}\n\nCandidate refs: "+'; '.join(f'`{x}`' for x in r['candidate_refs'])+"\n\nOracle refs: "+('; '.join(f'`{x}`' for x in r['oracle_refs']) if r['oracle_refs'] else 'none')+f"\n\nReproduction:\n{repro[r['id']]}\n\nEvidence: "+', '.join(f'`{x}`' for x in r['evidence'])+'\n')
cmd_table='\n'.join(f"| {r['area']} | {r['id']} | {r['verdict']} |" for r in rows)
checks=static.get('checks',{})
md=f"""# fleet55 slash Enter execution residual validation

Lane: `{LANE}`  
Candidate: `{COMMIT}`  
TypeScript oracle: `{ORACLE}`  
Generated: `{utc()}`

## Verdict

**FAIL — 5 behavioral defects remain.** The important fleet54 change is real: `commands/execute` is now statically composed through the live desktop command runtime, so EXEC-01 is fixed rather than residual. However, every relevant GPUI slash/Enter client control-flow block is byte-identical to fleet54 after line shifting (`logs/main-relevant-diff-scan.txt`): cold/failed catalogs can still leak literal slash prompts, claimed arguments still use the Plain trigger guard, menu keyboard arbitration is still broken, admission misses are silent, and input commands still execute as detached draft-clearing RPCs that drop transaction/attachment semantics.

The post-fleet54 live desktop permission presets, configured browser models, native-manager controls, browser shortcut dialog, live-profile questions, plugin eligibility, theme surfaces, live model settings, and native reply bubbles do not alter these slash Enter control-flow blocks.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet55-runtime/build-manifest.json`, candidate `{COMMIT}`, built at `{built_at}`.
- Verified `/Users/devin/dsh-fleet55-runtime/dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b` and size `60532864`; `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a` and size `60422256`. Both match the manifest. Details: `logs/binary-verification.json`; verification time `{verified_at}`.
- Runtime probe: `blocked-shared-runtime-lock-active`; started `{runtime.get('started_utc','')}`, finished `{runtime.get('finished_utc','')}` after 600 seconds waiting. Lock acquired: never. Launch time: none. Screenshot time: none (backend unary probe design; no GUI screenshot). Observed 14 other lane lock owners in `logs/runtime-actions.jsonl`.
- No stale binary was launched. Temporary `/tmp/dsh55-slash-enter-runtime` was removed. No process tree remains from this lane's probe.

No binary, `node_modules`, payload cache, target directory, or extraction tree was copied into artifacts.

## Exact commands / methods

See `logs/exact-commands.txt`. Key methods:

- `git -C /Users/devin/repos/deepseek-harness-gpui show {COMMIT}:<path>` for every candidate excerpt; no mutable parent checkout source was used.
- `git -C /Users/devin/repos/deepseek-harness show {ORACLE}:<path>` for oracle excerpts.
- Exact block sha256 comparison of fleet54 `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` to candidate `{COMMIT}` in `logs/main-relevant-diff-scan.txt`.
- `python3 collect_static.py` wrote `static-analysis.json`, `candidate-excerpts.txt`, and `oracle-excerpts.txt` using exact commits.
- `python3 runtime_backend_probe.py` verified the manifest binary and waited for `/tmp/dsh55-runtime-lock`; it did not launch because the lock never became available to this lane.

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

## Defects and fixed row

{chr(10).join(defsection)}
## Pass/fail matrix

Machine-readable matrix: `pass-fail-matrix.json`.

| Area | ID | Verdict |
|---|---|---|
{cmd_table}

## fleet45/fleet54 overlap classification

- Fixed at `{COMMIT}`: EXEC-01 command dispatch backend composition; the backend command-registry ownership subcomponent of D1.
- Residual from fleet45: D1, D2, D3, D4.
- New relative to fleet45 and still residual: D5.
- Changed/narrowed: D1 is now only the client-side cold/failed catalog strong-wait defect; D4 is no longer masked by a missing route because EXEC-01 is fixed.
- Worsened/changed relative to fleet45: D3 still includes removal of the explicit menu-key forwarding bridge; no part of that regression was repaired.
- Stale non-counted documentation inconsistency: `rust/migration/validation/gpui-desktop-backend-contract.md` still labels `commands/execute` as GPUI-BC-004/not composed despite the exact candidate implementation.
- fleet54-to-fleet55 candidate delta: all relevant `main.rs` slash/menu/execution/trigger blocks are byte-identical after line shifting; the non-main client files are byte-identical. The candidate delta repairs backend dispatch composition but does not repair the GPUI client behavior defects.

Static/runtime behavioral defect count: **{defect_count}**. Overall lane status: **fail**.
"""
(ART/'evidence.md').write_text(md)
# result json
files=sorted(str(x.relative_to(ART)) for x in ART.rglob('*') if x.is_file() and x.name!='result.json')
result={
 'lane':LANE,'status':'fail','summary':'EXEC-01 backend commands/execute composition is fixed statically at 973e205, but 5 behavioral slash Enter defects remain: cold/failed catalog literal leakage, claimed-argument Plain trigger guard, broken menu keyboard arbitration, silent admission misses, and detached input-command execution without transaction/attachment semantics. Runtime probe was blocked by the shared lock; exact static evidence is decisive.',
 'artifact_dir':str(ART),'defect_count':defect_count,'central_commit':COMMIT,'candidate_commit':COMMIT,'binary_built_at':'','oracle_commit':ORACLE,'generated_at':utc(),
 'binary_verification':verification,
 'timestamps':{'binary_built_at':built_at,'binary_verified_at':verified_at,'launch_utc':'','lock_acquired_utc':'','runtime_started_utc':runtime.get('started_utc',''),'runtime_finished_utc':runtime.get('finished_utc',''),'screenshot_utc':''},
 'runtime':read_json(ART/'runtime-summary.json',{}),
 'static_checks':checks,
 'fleet45_overlap':{'fixed':['EXEC-01 backend dispatch composition','backend command-registry ownership subcomponent of D1'],'residual':['D1','D2','D3','D4'],'new_relative_to_fleet45_and_residual':['D5'],'changed_or_narrowed':['D1 narrowed to client catalog strong-wait/retry defect','D4 now active rather than masked by missing route'],'stale_non_counted':['DOC-EXEC validation contract still claims commands/execute is not composed']},
 'pass_fail_matrix':rows,
 'notes':notes,
 'files':files,
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'wrote':['evidence.md','pass-fail-matrix.json','result.json'],'defect_count':defect_count},indent=2))
