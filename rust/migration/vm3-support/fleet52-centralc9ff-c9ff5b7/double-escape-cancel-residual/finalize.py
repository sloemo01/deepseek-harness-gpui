#!/usr/bin/env python3
import datetime, json, pathlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/double-escape-cancel-residual')
COMMIT='c9ff5b7565c004d124b2c523119c712b01256938'
LANE='double-escape-cancel-residual'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def load(name,default):
    try: return json.loads((ART/name).read_text())
    except Exception: return default
static=load('static-checks.json',{})
matrix=load('pass-fail-matrix.json',[])
runtime=load('runtime-results.json',{})
verdict=load('runtime-verdict.json',{})
binary=load('binary-verification.json',{})
summary=runtime.get('session_summary') or {}
turns=summary.get('turn_start_count',0)
live_chunks=verdict.get('live_stream_chunks_before_escape',0)
escape_cancelled=verdict.get('escape_cancelled')
control_cancelled=verdict.get('control_cancelled')
runtime_status=runtime.get('runtime_status','not-run')
if runtime_status=='completed' and turns and live_chunks:
    runtime_line=f"completed live-stream probe: {live_chunks} model chunks preceded Escape; escape_cancelled={escape_cancelled}; control_cancelled={control_cancelled}; interpretation={verdict.get('interpretation')}"
elif runtime_status=='completed':
    runtime_line=f"completed process probe but prompt/stream proof was insufficient (turn_start_count={turns}, live_chunks_before_escape={live_chunks}); static exact-source evidence remains decisive"
else:
    runtime_line=f"runtime not completed ({runtime_status}); static exact-source evidence remains decisive"
defects=[
 {'id':'F52-D1','severity':'blocker','title':'Production double-Escape cancellation path is absent','classification':'residual post-fleet45 regression / fleet44 D1 reopened; still present at c9ff5b75','reproduction':'Start a live streaming turn, focus the composer or chat region, press Escape twice independently within 500 ms. Oracle consumes the first press and uses the second to invoke the same scoped cancellation as Stop; in this candidate no production Escape sequence or cancellation route exists, so the stream continues.','rust_evidence':['rust/apps/dsh-gpui/src/main.rs:5163-5244 handles InputBarEvent::Stop but has no Escape event path','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:479-496 InputBarEvent has no Escape variant','rust/apps/dsh-gpui/src/main.rs:9727-9737 Escape only close_drawer_surface and stop_propagation','git diff fleet45..candidate deletes rust/apps/dsh-gpui/src/stop_sequence.rs; exact grep finds no cancel_active_session or session/cancel-request host route'],'oracle_evidence':['packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:75-82','packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64','packages/client/ui-conversation/README.md:159']},
 {'id':'F52-D2','severity':'major','title':'stopSequenceMs timing, reset invalidation, and generation identity semantics have no production implementation; the remaining port is orphaned and internally incomplete','classification':'residual/changed post-fleet45 regression; no central-c9ff repair','reproduction':'Configure shortcuts.stopSequenceMs to a non-default value and repeat double-Escape probes inside/outside the interval, or mutate focus/pointer/modal/pending-interaction/turn/binding state between presses. Oracle rereads the volatile interval at each first press, uses inclusive deadline and interval+1 expiry, and invalidates by binding/turn/session/region/input lifecycles; GPUI has no operational sequence at all.','rust_evidence':['rust/crates/client/shortcuts/src/units/u144a/mod.rs:25-33 defines stop_sequence_ms default 500 but exact grep finds no production use','rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5 exports only contracts; stop.rs and shortcut.rs are not compiled through the unit','orphan rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:81-85 captures one fixed interval and uses an empty release closure','orphan rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:116-121 hardcodes generation: 0 instead of binding identity','rust/apps/dsh-gpui/src/main.rs:20694-20701 has generic shortcut dispatch, shell Escape fallback, and pointer modality tracking but no sequence reset'],'oracle_evidence':['packages/client/shortcuts/src/index.ts:9-12','packages/client/shortcuts/README.md:32','packages/client/ui-conversation/src/client/stop-sequence.ts:38-52','packages/client/ui-conversation/src/client/stop-shortcut.ts:58-62','packages/client/shortcuts/src/client/dom.ts:95-101','packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:96-139']},
 {'id':'F52-D3','severity':'major','title':'Fixed response.stop registration and Esc Esc shortcut reference remain absent','classification':'residual from fleet45 R4','reproduction':'Open keyboard shortcut reference or inspect fixed-command metadata while streaming. Oracle publishes response.stop as an input fixed action with keys Esc Esc and reserves plain Escape; GPUI production fixed registration omits it.','rust_evidence':['rust/apps/dsh-gpui/src/shortcuts.rs:238-267 production registry registers only ui::fixed_commands(locale)','rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52 contains fixed.move, fixed.select, fixed.dismiss only','rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406 fixed_stop_shortcut/response.stop exists only as dead helper','exact-commit response.stop grep otherwise finds only row-sort metadata'],'oracle_evidence':['packages/client/ui-conversation/src/client/apply.ts:286-296','packages/client/ui-conversation/README.md:159']},
 {'id':'F52-D4','severity':'major','title':'Cancellation failure is recorded at the lower layer but not projected into the oracle composer toast slot','classification':'residual from fleet45 R5','reproduction':'Force session cancellation or subagent interruption failure while streaming, then use Stop. Oracle composer toast announces the diagnostic message/code or writer-held copy; GPUI leaves InputBarFacts.toast absent and diverts text to runtime error presentation.','rust_evidence':['rust/crates/api/session-controller/src/units/u003/session.rs:625-630 lower layer records prompt_error with PromptOperation::Stop','rust/apps/dsh-gpui/src/main.rs:13691-13705 stop_composer writes cancellation failure to runtime.error','rust/apps/dsh-gpui/src/main.rs:19082-19083 projects notice None and toast None into InputBarFacts','rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs implements oracle copy but exact grep shows no production caller in main.rs'],'oracle_evidence':['packages/api/session-controller/src/client/sessions/session.ts:371-388','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141']}
]
failed=[c['check'] for c in matrix if str(c.get('status','')).startswith('fail')]
passed=[c for c in matrix if not str(c.get('status','')).startswith('fail')]
artifacts=sorted(p.name for p in ART.iterdir() if p.name not in {'__pycache__'})
md=f"""# double-escape-cancel-residual validation evidence
Lane: `{LANE}`  
Candidate: `{COMMIT}`  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `{(ART/'oracle-revision.txt').read_text().strip()}`  
Generated: `{utc()}`

## Verdict

**Fail.** Exact candidate `{COMMIT}` still has no production double-Escape cancellation path. This is mechanically decisive independent of runtime flakiness: the shell Escape handler only closes drawer chrome and stops propagation, the composer event enum has no Escape variant, the fleet45 production `stop_sequence.rs` file is deleted, and the surviving `u121c` port is orphaned. Timing, reset, generation, fixed metadata, and failure-toast semantics therefore remain absent or incomplete.

## Freshness and exact-source method

- Manifest `/Users/devin/dsh-fleet52-runtime/build-manifest.json`: candidate `{binary.get('manifest_candidate_commit')}`, built at `{binary.get('manifest_built_at')}`.
- Verified `dsh` and `dsh-gpui` sha256/size against the manifest in `binary-verification.json`; `dsh-gpui` sha256 `{((binary.get('files') or {}).get('dsh-gpui') or {}).get('sha256')}`.
- Static inspection used only `git show {COMMIT}:<path>` / `git grep {COMMIT}`; no branch switch, product-source edit, cargo build, or stale binary inference.
- Exact numbered excerpts: `candidate-excerpts.txt` and `oracle-excerpts.txt`; mechanical checks: `static-checks.json`, `pass-fail-matrix.json`, `exact-commit-grep.txt`, `fleet45-file-comparison.json`, `fleet45-removal-evidence.txt`.

## Runtime

- Status: `{runtime_status}`; {runtime_line}.
- Launch: `{(runtime.get('launch') or {}).get('launch_utc')}`; final screenshot: `{((runtime.get('screenshots') or [{}])[-1]).get('utc')}`; lock actions are in `runtime-actions.jsonl` and `lock-observations.json`.
- Invalid driver attempts (`attempt1-unfocused-*`, `attempt2-paste-noop-*`, `attempt3-live-no-final-*`, `attempt4-no-turn-*`, `attempt5-provider-stall-*`, `attempt6-type-noop-*`) are retained only as negative-control/debug evidence; they are not used for the verdict.

## Oracle contract

The oracle requires two independent Escape presses in a focused Conversation region to invoke the same scoped cancellation as Stop; volatile `stopSequenceMs` defaults to 500 ms; inclusive deadline and interval+1 expiry; binding/turn/session/region identity invalidation; reset on other input, pointer/focus/blur/composition/modal/pending-interaction/lifecycle changes; local menu/defaultPrevented arbitration before fixed input; fixed `response.stop` metadata; and composer toast publication of cancellation failures. Exact references are in `oracle-excerpts.txt`.

## Defects

"""
for d in defects:
    md+=f"### {d['id']} — {d['severity']}, {d['classification']}: {d['title']}\n\n"
    md+=f"Reproduction: {d['reproduction']}\n\nRust/candidate evidence:\n"
    for x in d['rust_evidence']: md+=f"- {x}\n"
    md+='Oracle evidence:\n'
    for x in d['oracle_evidence']: md+=f"- {x}\n"
    md+='\n'
md+="""## fleet45 overlap classification

- **changed/regressed, not fixed** — fleet45 R1 non-Escape/pointer/focus/blur/composition/modal/lifecycle invalidation missing: no production armed sequence remains, so the prior wrong-state risk is superseded by total feature loss. The orphaned port still has an empty release closure and no production watchers.
- **changed/regressed, not fixed** — fleet45 R2 Conversation target/region containment missing: no production Escape target resolution remains; `EscapeTargetFacts` occurs only in the orphaned u121c file.
- **fixed narrowly / moot** — fleet45 R3 capture/menu/defaultPrevented ordering: shell Escape fallback is bubble-phase and the composer menu child can stop propagation first. This is not a functional fix because no fixed stop sequence runs after arbitration.
- **residual** — fleet45 R4 `response.stop` fixed registration missing.
- **residual** — fleet45 R5 cancellation failure composer toast missing.
- **changed/regressed, not fixed** — fleet45 R6 pending-interaction source mismatch: the wrong production predicate disappeared with the production path; the orphan trait is not wired.
- **residual post-fleet45 regression** — fleet44 D1/no-production-path is reopened: fleet45 had a defective production path, while c9ff5b75 still deletes it.
- **residual/changed** — fleet44 D2 timing/config/generation semantics absent or dead: a data field and orphaned sequence exist, but no operational consumer exists.

## Pass/fail matrix summary

"""
for c in matrix: md+=f"- `{c.get('status')}` — {c.get('check')}\n"
md+="\n## Runtime caveat\n\nThe runtime probe is corroboration only where it proves a live stream. The negative static result is exhaustive because no production input route exists; a runtime negative cannot be explained away as timing variance.\n"
(ART/'evidence.md').write_text(md)
result={
 'lane':LANE,'status':'fail','summary':'Fail: exact c9ff5b75 still lacks any production double-Escape cancellation route; timing/reset/generation semantics are absent, response.stop metadata is not registered, and cancellation failures do not reach the composer toast. Runtime corroboration: '+runtime_line,
 'artifact_dir':str(ART),'defect_count':len(defects),'central_commit':COMMIT,'candidate_commit':COMMIT,
 'binary_built_at':binary.get('manifest_built_at',''),'oracle_commit':(ART/'oracle-revision.txt').read_text().strip(),
 'generated_at':utc(),'runtime_status':runtime_status,'runtime_verdict':verdict,'defects':defects,
 'failed_static_checks':failed,'nonfailed_static_checks':[{'check':c.get('check'),'status':c.get('status')} for c in passed],
 'fleet45_overlap':{'R1_reset_invalidation':'changed/regressed (production path absent)','R2_region_containment':'changed/regressed (production path absent)','R3_capture_menu_order':'fixed narrowly/moot','R4_response_stop_metadata':'residual','R5_cancel_failure_toast':'residual','R6_pending_interaction_source':'changed/regressed (production path absent)','fleet44_D1_no_path':'residual post-fleet45 regression/reopened','fleet44_D2_timing_generation':'residual/changed'},
 'artifacts':artifacts,
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'status':'fail','defect_count':len(defects),'runtime_status':runtime_status,'artifacts':len(artifacts)},sort_keys=True))
