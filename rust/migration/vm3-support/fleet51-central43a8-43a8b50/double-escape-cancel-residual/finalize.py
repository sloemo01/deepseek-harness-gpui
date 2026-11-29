#!/usr/bin/env python3
import datetime, json, pathlib

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/double-escape-cancel-residual')
COMMIT='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
ORACLE_COMMIT=(ART/'oracle-revision.txt').read_text().strip()

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def load(path,default=None):
    try: return json.loads((ART/path).read_text())
    except Exception: return default

def actions():
    rows=[]
    p=ART/'runtime-actions.jsonl'
    if p.exists():
        for line in p.read_text(errors='replace').splitlines():
            try: rows.append(json.loads(line))
            except Exception: pass
    return rows

def last(action,key=None):
    rows=[r for r in actions() if r.get('action')==action]
    if not rows: return None
    return rows[-1].get(key) if key else rows[-1]

static=load('static-checks.json',{})
matrix=load('pass-fail-matrix.json',[])
verification=load('binary-verification.json',{})
verdict=load('runtime-verdict.json',{})
exitcode=None
try: exitcode=int((ART/'runtime-driver.exitcode').read_text().strip())
except Exception: pass

launch=last('launched','launched_at') or last('launch','launch_utc')
shot=last('screenshot','utc') or last('screenshot','screenshot_utc')
lock_acquired=last('lock_acquired') is not None
process_launched=launch is not None
if verdict:
    runtime_status='completed_oracle_mismatch_confirmed' if not verdict.get('escape_cancelled') else 'completed_escape_cancelled'
elif exitcode==4:
    runtime_status='blocked_lock_contention'
elif exitcode is None:
    runtime_status='runtime_driver_running_or_incomplete'
elif process_launched:
    runtime_status='runtime_driver_error_after_launch'
else:
    runtime_status='runtime_driver_error_before_launch'

built_at=verification.get('manifest_built_at','')
runtime={
    'manifest_path':'/Users/devin/dsh-fleet51-runtime/build-manifest.json',
    'manifest_candidate_commit':verification.get('manifest_candidate_commit'),
    'binary_built_at':built_at,
    'binary_verified':bool(verification.get('exact_commit_matches')),
    'binary_verified_at':verification.get('verified_at',''),
    'dsh_sha256':(verification.get('dsh') or {}).get('sha256',''),
    'dsh_gpui_sha256':(verification.get('dsh-gpui') or {}).get('sha256',''),
    'runtime_status':runtime_status,
    'lock_path':'/tmp/dsh51-runtime-lock',
    'lock_acquired':lock_acquired,
    'process_launched':process_launched,
    'launched_at':launch or '',
    'screenshot_at':shot or '',
    'driver_exitcode':exitcode,
    'verdict':verdict,
    'note':'Runtime used the exact fresh manifest binary under the shared lock. The lane-local mock OpenAI server was present, but this candidate backend composes its turn runtime through the NVIDIA NIM adapter, so the completed live probe used real configured NVIDIA NIM streaming. Exact static evidence remains decisive.',
}

defects=[
  {
    'id':'F51-D1','severity':'blocker','classification':'unchanged regression at 43a8b500 / fleet50 D1 residual; fleet44 D1 reopened relative to fleet45',
    'title':'Production double-Escape cancellation path is absent',
    'rust_evidence':[
      'git diff fleet45..candidate deletes rust/apps/dsh-gpui/src/stop_sequence.rs (202 lines) and removes mod stop_sequence; see fleet45-removal-evidence.txt and fleet45-file-comparison.json',
      'rust/apps/dsh-gpui/src/main.rs:5218-5250 handles InputBarEvent::Stop but has no Escape event path',
      'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:479-496 InputBarEvent has no Escape variant',
      'rust/apps/dsh-gpui/src/main.rs:9727-9737 Escape only calls close_drawer_surface and stops propagation',
      'exact-commit grep finds no production cancel_active_session or session/cancel-request route'
    ],
    'oracle_evidence':['packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:75-82','packages/client/ui-conversation/src/client/stop-shortcut.ts:31-64','packages/client/ui-conversation/README.md:159'],
    'reproduction':'Start a live streaming turn, focus the composer or chat region, press Escape twice independently within 500 ms. Oracle consumes the first press, then invokes the same scoped cancellation as the Stop button on the second. At this candidate there is no production sequence or cancellation route, so the stream continues.'
  },
  {
    'id':'F51-D2','severity':'major','classification':'unchanged regression at 43a8b500 / fleet50 D2 residual; changed latent port relative to fleet45',
    'title':'stopSequenceMs timing, reset invalidation, and generation identity semantics have no production implementation; the remaining port is orphaned and incomplete',
    'rust_evidence':[
      'rust/crates/client/shortcuts/src/units/u144a/mod.rs:22-35 defines stop_sequence_ms default 500, but exact-commit grep finds no use outside that definition',
      'rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5 exports only contracts; stop.rs and shortcut.rs are not compiled through the unit and have no production references',
      'orphan rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:80-85 captures a fixed interval once and uses an empty release closure',
      'orphan rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:116-122 hardcodes generation: 0 instead of the oracle binding identity',
      'no production watcher/reset path exists for non-Escape input, pointer/focus/blur/composition/modal changes, lifecycle, or pending interactions'
    ],
    'oracle_evidence':['packages/client/shortcuts/src/index.ts:9-12','packages/client/shortcuts/README.md:32','packages/client/ui-conversation/src/client/stop-sequence.ts:38-52','packages/client/ui-conversation/src/client/stop-shortcut.ts:58-62','packages/client/shortcuts/src/client/dom.ts:95-101'],
    'reproduction':'Configure shortcuts.stopSequenceMs to a non-default value and repeat the live double-Escape probe with presses inside/outside that interval; oracle timing changes on the next first press. In GPUI no press is armed at all. Likewise, a binding replacement or an ordinary key/pointer interaction cannot invalidate a sequence because none exists.'
  },
  {
    'id':'F51-D3','severity':'major','classification':'residual from fleet45 R4',
    'title':'Fixed response.stop registration and Esc Esc shortcut reference remain absent',
    'rust_evidence':[
      'rust/apps/dsh-gpui/src/shortcuts.rs:238-267 production registry registers only ui::fixed_commands(locale)',
      'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs:27-52 contains only fixed.move, fixed.select, and fixed.dismiss',
      'rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-406 fixed_stop_shortcut/response.stop exists only as a dead helper',
      'exact-commit grep finds response.stop only in that dead helper and row-sort metadata, never in production registration'
    ],
    'oracle_evidence':['packages/client/ui-conversation/src/client/apply.ts:286-296','packages/client/ui-conversation/README.md:159'],
    'reproduction':'Open the keyboard shortcut reference or inspect fixed-command metadata while streaming. Oracle publishes response.stop as an input fixed action with keys Esc Esc and reserves plain Escape; GPUI fixed registration omits it.'
  },
  {
    'id':'F51-D4','severity':'major','classification':'residual from fleet45 R5',
    'title':'Cancellation failure is recorded but not projected into the oracle composer toast slot',
    'rust_evidence':[
      'rust/crates/api/session-controller/src/units/u003/session.rs:625-630 lower layer records prompt_error with PromptOperation::Stop',
      'rust/apps/dsh-gpui/src/main.rs:13691-13704 writes cancellation failure to runtime.error',
      'rust/apps/dsh-gpui/src/main.rs:19082-19083 projects notice None and toast None into InputBarFacts',
      'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs:55-74 implements oracle toast copy but exact-commit grep shows no production caller in main.rs'
    ],
    'oracle_evidence':['packages/api/session-controller/src/client/sessions/session.ts:371-388','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141'],
    'reproduction':'Force session cancellation or subagent interruption failure while streaming, then use Stop (or double-Escape where implemented). Oracle composer toast shows the diagnostic message and wire code or localized writer-held copy; GPUI leaves the composer toast absent and diverts text to runtime error presentation.'
  }
]

overlap=[
 {'item':'fleet45 R1 non-Escape/pointer/focus/blur/composition/modal/lifecycle invalidation missing','classification':'changed/regressed','note':'No production armed sequence remains, so the prior stale-cancel false positive is superseded by total feature loss. The orphaned port still has an empty release closure and no production watchers; not fixed.'},
 {'item':'fleet45 R2 Conversation target/region containment missing','classification':'changed/regressed','note':'No production Escape target resolution remains. EscapeTargetFacts exists only in the orphaned u121c file.'},
 {'item':'fleet45 R3 capture/menu/defaultPrevented ordering','classification':'fixed narrowly / moot','note':'The shell Escape fallback is now bubble-phase and the composer menu child can stop propagation first, so the specific capture preemption is removed. This is not a functional fix because no fixed stop sequence runs after arbitration.'},
 {'item':'fleet45 R6 pending-interaction source mismatch','classification':'changed/regressed','note':'The wrong inbox predicate is gone with the production path. The orphan trait names has_pending_interaction but has no production adapter or watcher.'},
 {'item':'fleet45 R4 response.stop fixed registration missing','classification':'residual','note':'Production fixed registry still omits response.stop.'},
 {'item':'fleet45 R5 cancellation failure composer toast missing','classification':'residual','note':'InputBarFacts.toast remains hardcoded None.'},
 {'item':'fleet44 D1 no production double-Escape cancellation path','classification':'new regression/reopened','note':'Fleet45 had a production path, however defective; 43a8b500 still deletes it.'},
 {'item':'fleet44 D2 timing/config/generation semantics absent or dead','classification':'changed/regressed','note':'A stop_sequence_ms data field remains, but there is no operational consumer; orphan generation is hardcoded zero.'},
]

pass_count=sum(1 for c in matrix if str(c.get('status','')).startswith('pass'))
fail_count=sum(1 for c in matrix if str(c.get('status','')).startswith('fail'))
summary=('Exact-candidate validation fails: 43a8b500 still deletes the production double-Escape StopSequence path, leaving Escape as only a drawer-close fallback. '
         'stopSequenceMs/reset/generation machinery is absent or orphaned and internally incomplete; response.stop metadata and composer cancellation-failure surfacing remain residual. '
         + (('Live runtime confirmed double Escape did not cancel while the Stop control did.' if verdict and not verdict.get('escape_cancelled') and verdict.get('control_stop_cancelled') else 'Runtime status: '+runtime_status+'.')))

artifacts=sorted(p.name for p in ART.iterdir() if p.is_file() and p.name not in {'result.json','evidence.md'})
result={
 'lane':'double-escape-cancel-residual',
 'status':'fail',
 'summary':summary,
 'artifact_dir':str(ART),
 'defect_count':len(defects),
 'central_commit':COMMIT,
 'candidate_commit':COMMIT,
 'binary_built_at':built_at,
 'generated_at':utc(),
 'oracle':{'repository':'/Users/devin/repos/deepseek-harness','commit':ORACLE_COMMIT,'references':[
   'packages/client/ui-conversation/src/client/stop-sequence.ts:14-52',
   'packages/client/ui-conversation/src/client/stop-shortcut.ts:18-64',
   'packages/client/ui-conversation/src/client/apply.ts:262-296',
   'packages/client/shortcuts/src/index.ts:9-12',
   'packages/client/shortcuts/src/client/dom.ts:31-101',
   'packages/client/shortcuts/src/client/native.ts:15-31',
   'packages/api/session-controller/src/client/sessions/session.ts:371-388',
   'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141',
   'packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts:74-223',
   'packages/client/ui-conversation/README.md:159'
 ]},
 'runtime':runtime,
 'static':{'pass_count':pass_count,'fail_check_count':fail_count,'matrix':'pass-fail-matrix.json','method':'git show exact candidate source; mechanical greps and block comparisons'},
 'defects':defects,
 'fleet45_overlap':overlap,
 'artifacts':artifacts,
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')

md=[]
md.append('# double-escape-cancel-residual validation evidence\n')
md.append(f'Lane: `double-escape-cancel-residual`  \nCandidate: `{COMMIT}`  \nTypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `{ORACLE_COMMIT}`  \nGenerated: `{result["generated_at"]}`\n')
md.append('## Verdict\n\n**Fail.** The exact candidate regresses the lane: production double-Escape cancellation is absent, not merely semantically imperfect. Static exact-source evidence is decisive; runtime details are below.\n')
md.append('## Freshness and exact-source method\n')
if verification:
    md.append(f'- Manifest `/Users/devin/dsh-fleet51-runtime/build-manifest.json`: candidate `{verification.get("manifest_candidate_commit")}`, built at `{built_at}`.\n')
    md.append(f'- `dsh` sha256 `{runtime["dsh_sha256"]}` and `dsh-gpui` sha256 `{runtime["dsh_gpui_sha256"]}` exactly matched manifest size/hash at `{verification.get("verified_at")}`.\n')
else:
    md.append('- No fresh manifest/binary verification was available.\n')
md.append('- Static inspection used only `git show 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0:<path>`; no branch switch, product-source edit, cargo build, or stale binary inference.\n')
md.append('- Exact numbered source excerpts: `candidate-excerpts.txt` and `oracle-excerpts.txt`; mechanical checks: `static-checks.json`, `pass-fail-matrix.json`, `exact-commit-grep.txt`.\n')
md.append('\n## Runtime\n')
md.append(f'- Status: `{runtime_status}`; lock acquired: `{lock_acquired}`; process launched: `{process_launched}`.\n')
md.append(f'- Launch time: `{launch or ""}`; final screenshot time: `{shot or ""}`.\n')
if verdict:
    md.append(f'- Double-Escape cancellation observed: `{verdict.get("escape_cancelled")}`; Stop-button control cancellation observed: `{verdict.get("control_stop_cancelled")}`; interpretation: {verdict.get("interpretation")}.\n')
    md.append('- Caveat: `02-live-stream-before-escape.png` visibly shows streamed integers before the Escape probe, but no later positive cancellation artifact (`assistant_interrupted`, user-aborted `turn/end`, or mock close) appeared. Static source evidence establishes why: no production double-Escape cancellation route exists. The completed attempt used real NVIDIA NIM streaming; the lane-local mock server is evidence only for route reachability and is not expected to receive requests because the candidate web backend composes the NVIDIA NIM turn adapter directly.\n')
else:
    md.append('- No runtime verdict file exists; see `runtime-actions.jsonl`, driver logs, and `lock-observations.json`.\n')
md.append('\n## Oracle contract\n')
md.append('The oracle requires two independent Escape presses in a focused Conversation region to invoke the same scoped cancellation as Stop; 500 ms default configurable volatile `stopSequenceMs`; inclusive deadline and interval+1 expiry; binding/turn/session/region identity invalidation; reset on other input, pointer/focus/blur/composition/modal/pending-interaction/lifecycle changes; local menu/defaultPrevented arbitration before fixed input; fixed `response.stop` metadata; and composer toast publication of cancellation failures. Exact references are in `oracle-excerpts.txt`.\n')
md.append('\n## Defects\n')
for d in defects:
    md.append(f'### {d["id"]} — {d["severity"]}, {d["classification"]}: {d["title"]}\n\n')
    md.append('Rust/candidate evidence:\n')
    for x in d['rust_evidence']: md.append(f'- {x}\n')
    md.append('Oracle evidence:\n')
    for x in d['oracle_evidence']: md.append(f'- {x}\n')
    md.append(f'Reproduction: {d["reproduction"]}\n\n')
md.append('## fleet45 overlap classification\n\n')
for row in overlap: md.append(f'- **{row["classification"]}** — {row["item"]}: {row["note"]}\n')
md.append('\n## Pass/fail matrix summary\n\n')
for c in matrix: md.append(f'- `{c["status"]}` — {c["check"]}\n')
(ART/'evidence.md').write_text(''.join(md))
print(json.dumps({'status':result['status'],'runtime_status':runtime_status,'defect_count':len(defects),'binary_built_at':built_at},sort_keys=True))
