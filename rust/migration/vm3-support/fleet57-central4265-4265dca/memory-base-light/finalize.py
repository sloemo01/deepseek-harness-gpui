#!/usr/bin/env python3
"""Finalize fleet57 memory-base-light evidence into result.json/evidence.md."""
import json, subprocess, datetime, os, hashlib
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/memory-base-light')
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'
RUNTIME=Path('/Users/devin/dsh-fleet57-runtime')
F45=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/memory-base-light/result.json')
F56=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/memory-base-light/result.json')
F56A=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/memory-base-light/analysis.json')

def jread(path, default=None):
    try: return json.loads(Path(path).read_text())
    except Exception: return default

def sha(path):
    try: return subprocess.check_output(['shasum','-a','256',str(path)],text=True).split()[0]
    except Exception: return None

def mtime(path):
    try: return datetime.datetime.fromtimestamp(os.path.getmtime(path),datetime.timezone.utc).isoformat()
    except Exception: return None

def intish(v):
    try: return int(str(v).split('=')[-1]) if str(v).split('=')[-1].strip().isdigit() else 0
    except Exception: return 0

def profile_sizes():
    out={}
    try:
        for ln in (ART/'profile-size.txt').read_text().splitlines():
            if '=' in ln:
                k,v=ln.split('=',1); out[k]=int(v.strip() or 0)
    except Exception: pass
    return out

def sample_line(s):
    if not s: return 'missing'
    return f"{s.get('utc')} elapsed={s.get('elapsed_ms')}ms total={s.get('total_mib')} MiB shell={s.get('shell_mib')} MiB descendants={s.get('descendants_mib')} MiB processes={s.get('process_count')}"

def proc_rows(s):
    rows=[]
    for p in (s or {}).get('processes',[]):
        rows.append(f"| {p.get('pid')} | {p.get('ppid')} | {p.get('rss_mib')} | {p.get('comm')} | `{str(p.get('command','')).replace('|','/')[:170]}` |")
    return '\n'.join(rows) or '| - | - | - | - | no rows |'

def md_table_rows(s,title):
    return f"{title} process rows:\n\n| pid | ppid | RSS MiB | comm | command excerpt |\n|---|---:|---:|---|---|\n{proc_rows(s)}\n"

def main():
    raw=jread(ART/'measure-raw.json',{}) or {}
    analysis=jread(ART/'analysis.json',{}) or {}
    manifest=jread(RUNTIME/'build-manifest.json',{}) or {}
    fleet45=jread(F45,{}) or {}
    fleet56=jread(F56,{}) or {}
    fleet56a=jread(F56A,{}) or {}
    if not raw or not analysis:
        result={'lane':'memory-base-light','status':'blocked','summary':'BLOCKED: serialized runtime measurement did not complete; measure-raw.json or analysis.json missing','artifact_dir':str(ART),'defect_count':0,'central_commit':COMMIT,'binary_built_at':manifest.get('built_at','')}
        (ART/'result.json').write_text(json.dumps(result,indent=1))
        (ART/'pass-fail-matrix.json').write_text('[]\n')
        (ART/'evidence.md').write_text('# fleet57 memory-base-light evidence\n\nBLOCKED: measurement artifacts missing. See lock-wait.log/runner.nohup.log/static-analysis.md.\n')
        print(json.dumps(result)); return

    bins={}
    for name in ('dsh','dsh-gpui'):
        p=RUNTIME/name; exp=(manifest.get('files') or {}).get(name,{})
        actual=sha(p)
        bins[name]={'path':str(p),'sha256':actual,'expected_sha256':exp.get('sha256'),'matches_manifest':actual==exp.get('sha256'),'mtime_utc':mtime(p),'manifest_mtime':exp.get('mtime'),'size':os.path.getsize(p) if p.exists() else None,'expected_size':exp.get('size')}

    sp=analysis.get('startup_peak') or {}; qf=analysis.get('quiescent_first') or {}; ql=analysis.get('quiescent_last') or {}; qp=analysis.get('quiescent_peak') or {}; lp=analysis.get('light_use_peak') or {}; lf=analysis.get('light_use_final') or {}
    steady=analysis.get('steady_breakdown_mib',{})
    npmrows=analysis.get('npm_or_payload_process_evidence',[])
    sizes=profile_sizes(); legacy=sizes.get('legacy_payload_kib',0)
    payload=jread(ART/'legacy-payload-complete.json',{}) or {}
    payload_stats={'key':payload.get('key'),'packages':len(payload.get('packages',[])) if isinstance(payload.get('packages'),list) else 0,'externals':len(payload.get('externals',{})) if isinstance(payload.get('externals'),dict) else 0,'scannedFiles':payload.get('scannedFiles'),'compiledFiles':payload.get('compiledFiles'),'missing':len(payload.get('missing',[])) if isinstance(payload.get('missing'),list) else None}

    checks=[]
    def add(check,passed,detail): checks.append({'check':check,'pass':bool(passed),'detail':detail})
    binary_ok=all(b['matches_manifest'] for b in bins.values()) and manifest.get('candidate_commit')==COMMIT
    add('binaries_exist_and_match_manifest',binary_ok,'sha256 exact match for both runtime binaries and manifest candidate commit exact' if binary_ok else 'binary hash or manifest candidate mismatch')
    add('backend_ready',raw.get('backend_ready'),'desktop backend log contained backend Ready' if raw.get('backend_ready') else 'desktop backend Ready not observed')
    add('boot_startup_peak_under_150mib',(sp.get('total_mib') or 9999)<150,f"startup peak {sp.get('total_mib',0)} MiB at {sp.get('utc')} ({sp.get('elapsed_ms')}ms) vs 150 MiB budget")
    add('whole_app_rss_base_under_150mib',(ql.get('total_mib') or 9999)<150,f"quiescent final {ql.get('total_mib',0)} MiB and quiescent peak {qp.get('total_mib',0)} MiB vs 150 MiB budget; breakdown {steady}")
    add('whole_app_rss_light_use_under_150mib',(lp.get('total_mib') or 9999)<150,f"light-use peak {lp.get('total_mib',0)} MiB vs 150 MiB budget; final {lf.get('total_mib',0)} MiB")
    add('quiescent_growth_under_16mib',(analysis.get('quiescent_growth_mib') if analysis.get('quiescent_growth_mib') is not None else 999)<16,f"{analysis.get('quiescent_growth_mib')} MiB growth from first to last quiescent sample")
    add('process_tree_cleanup',len(raw.get('cleanup_remaining',[]))==0,f"{len(raw.get('cleanup_remaining',[]))} remaining processes after SIGTERM teardown")
    add('no_legacy_npm_payload_boot_work',not npmrows and legacy==0,f"npm/materializer evidence rows={len(npmrows)}; legacy_payload_kib={legacy}")
    by={c['check']:c for c in checks}

    old45=(fleet45.get('measurement') or {})
    old56=(fleet56.get('measurement') or {})
    old56npm=len((fleet56a.get('npm_or_payload_process_evidence') or []))
    basebad=not by['whole_app_rss_base_under_150mib']['pass'] or not by['whole_app_rss_light_use_under_150mib']['pass'] or not by['boot_startup_peak_under_150mib']['pass']
    npmseen=bool(npmrows) or legacy>0
    defects=[]; f45cls=[]
    if basebad:
        defects.append({'id':'MEM-BASE-1','severity':'P1','classification':'residual','title':f"Fresh-boot base/light-use process-tree RSS remains above the 150 MiB budget (startup peak {sp.get('total_mib',0)} MiB, quiescent final {ql.get('total_mib',0)} MiB, light-use peak {lp.get('total_mib',0)} MiB)",'evidence':'analysis.json startup_peak/quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps','reproduction':'Run lock-runner.py. It serializes /tmp/dsh57-runtime-lock, launches /Users/devin/dsh-fleet57-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea, drives light use, then samples external process-tree RSS with memory_gate.py.','fleet45_overlap':'residual','fleet45_comparison':f"fleet45 startup peak {old45.get('startup_peak_total_mib')} MiB, quiescent final {old45.get('quiescent_last_total_mib')} MiB, light peak {old45.get('light_use_peak_total_mib')} MiB; 4265dcae startup peak {sp.get('total_mib',0)} MiB, quiescent final {ql.get('total_mib',0)} MiB, light peak {lp.get('total_mib',0)} MiB. 4265dcae steady breakdown {steady}.",'fleet56_comparison':f"fleet56 startup peak {old56.get('startup_peak_total_mib')} MiB, quiescent final {old56.get('quiescent_last_total_mib')} MiB, light peak {old56.get('light_use_peak_total_mib')} MiB; exact-candidate comparison shows {'residual failure' if basebad else 'fix'}."})
        f45cls.append({'fleet45_defect':'MEM-BASE-1','classification':'residual','reason':'same 150 MiB whole-process-tree failure is directly measured at exact 4265dcae candidate'})
    else:
        f45cls.append({'fleet45_defect':'MEM-BASE-1','classification':'fixed','reason':'startup, base, and light-use process-tree RSS are all below 150 MiB at exact candidate'})
    if npmseen:
        defects.append({'id':'MEM-BASE-2','severity':'P1','classification':'residual','title':f"Fresh-profile boot still performs legacy JavaScript payload/runtime Node/npm work (startup peak {sp.get('total_mib',0)} MiB at {sp.get('utc')} / {sp.get('elapsed_ms')}ms; legacy payload {legacy} KiB; npm/materializer evidence rows {len(npmrows)})",'evidence':'analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts','reproduction':'Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.','fleet45_overlap':'residual','fleet45_comparison':f"fleet45 startup peak {old45.get('startup_peak_total_mib')} MiB, npm evidence rows 11, legacy payload 737448 KiB; 4265dcae startup peak {sp.get('total_mib',0)} MiB, npm/materializer evidence rows {len(npmrows)}, legacy payload {legacy} KiB. Exact candidate source still materializes legacy payload through Node/PATH npm.",'fleet56_comparison':f"fleet56 npm/materializer rows {old56npm}, legacy payload 737448 KiB; exact candidate rows {len(npmrows)}, legacy payload {legacy} KiB. Memory-relevant implementation blobs are byte-identical per candidate-vs-fleet56-static-diff.txt."})
        f45cls.append({'fleet45_defect':'MEM-BASE-2','classification':'residual','reason':'runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists'})
    else:
        f45cls.append({'fleet45_defect':'MEM-BASE-2','classification':'fixed','reason':'no npm/materializer process or legacy payload evidence observed in fresh boot'})
    if not by['backend_ready']['pass']:
        defects.append({'id':'MEM-BASE-NEW-READY','severity':'P1','classification':'new','title':'Desktop backend Ready was not observed in startup window','evidence':'gpui-stderr.log and measure-raw.json','reproduction':'Run memory_gate.py with exact fleet57 binaries.','fleet45_overlap':'new'})
    if not by['process_tree_cleanup']['pass']:
        defects.append({'id':'MEM-BASE-NEW-CLEANUP','severity':'P2','classification':'new','title':'Owned process tree did not fully exit after SIGTERM teardown','evidence':'analysis.json cleanup_remaining','reproduction':'Run memory_gate.py and inspect cleanup_remaining.','fleet45_overlap':'new'})

    try:
        built=datetime.datetime.fromisoformat(manifest.get('built_at').replace('Z','+00:00'))
        launch=datetime.datetime.fromisoformat(raw.get('launch_time_utc').replace('Z','+00:00'))
        staleness=f"binary built {(launch-built).total_seconds():.1f}s ({(launch-built).total_seconds()/60:.1f}min) before launch; launch_time={raw.get('launch_time_utc')}"
    except Exception: staleness=f"launch_time={raw.get('launch_time_utc')}"

    timing={}
    if (ART/'timestamps.log').exists():
        for ln in (ART/'timestamps.log').read_text().splitlines():
            parts=ln.split(' ',1)
            if len(parts)<2: continue
            ts,msg=parts
            if 'lock acquired' in msg: timing['lock_acquired']=ts
            elif 'light-use driving start' in msg: timing['light_use_driving_start']=ts
            elif 'screenshot light-use-composer.png' in msg: timing['light_use_composer_screenshot']=ts
            elif 'light-use driving end' in msg: timing['light_use_end_screenshot']=ts
            elif 'gate finished' in msg: timing['gate_finished']=ts
            elif 'isolated profile removed' in msg: timing['isolated_profile_removed']=ts
            elif 'lock released' in msg: timing['lock_released_by_lane']=ts
    screenshot_hashes={'light-use-composer.png':sha(ART/'light-use-composer.png'),'light-use-end.png':sha(ART/'light-use-end.png')}
    interaction_note='Automated hover-grid, click, and typing events were delivered during the light-use window. The two light-use screenshots are byte-identical and show the Preview Notice modal still foregrounded; composer text insertion/deeper UI activation is not confirmed, so interaction depth is limited to focus/navigation/input-event delivery rather than an agent run. Base/startup/light-use process-tree RSS is measured independently of model/API availability.'
    oracle_comparison=('No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists (oracle-search.txt). Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 110,125,126-127 require independent/bundled runtimes, no system Node/pnpm dependency, complete production dependency tree, and exclusive executable package-state ownership. '
        'Exact candidate rust/apps/cli/src/profile_resolution.rs lines 24-41 collect admitted legacy entries and invoke materialize_legacy_payload during profile boot; lines 65-73 construct/register the Node bridge and RuntimeLegacyResolver; lines 275-316 default legacy payload materialization to PATH node; rust/apps/cli/src/legacy-payload-materializer.mjs lines 136-147 and 383-389 invoke PATH/default npm. '
        'candidate-vs-fleet56-static-diff.txt records that the profile-resolution/materializer/memory-harness blobs are byte-identical to immediate fleet56 candidate 71192adb. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 1-7 and 17-18 plus validation README lines 30-37: 150 MiB total RSS and 16 MiB quiescent growth using complete process-tree ps sampling.')
    interference_notes=('Runtime serialization used /tmp/dsh57-runtime-lock. The lane waited for existing owners without stealing their locks, acquired the mkdir lock before launch, wrote lane/pid owner files inside it, held it through measurement and teardown, and released it only after memory_gate.py terminated the owned process tree. Controller incident disclosure: the original waiter had already acquired the lane lock when a retry-controller cleanup was attempted; the duplicate waiter/spinner was killed, the already-running measurement continued under lane ownership, and the lane manually released its own lock after teardown. This is recorded in lock-wait.log and did not overlap another lane inside the lock. pre-existing-dsh-processes.txt records processes visible before launch. Measurement sums only descendants of this lane shell_pid; foreign fleet processes outside that tree are not counted. Lock acquire/release timestamps are in lock-wait.log and timestamps.log.')
    fleet56_classification=[
        {'fleet56_defect':'MEM-BASE-1','classification':'residual' if basebad else 'fixed','change':'changed magnitude' if basebad else 'fixed at exact candidate','reason':f"startup peak {old56.get('startup_peak_total_mib')}→{sp.get('total_mib',0)} MiB; quiescent final {old56.get('quiescent_last_total_mib')}→{ql.get('total_mib',0)} MiB; light-use peak {old56.get('light_use_peak_total_mib')}→{lp.get('total_mib',0)} MiB at exact 4265dcae"},
        {'fleet56_defect':'MEM-BASE-2','classification':'residual' if npmseen else 'fixed','change':'same materialization path; implementation blobs byte-identical' if npmseen else 'no npm/materializer runtime evidence at exact candidate','reason':f"npm/materializer rows {old56npm}→{len(npmrows)}; fleet56 legacy payload 737448 KiB→current {legacy} KiB; candidate-vs-fleet56-static-diff.txt records byte-identical memory-relevant implementation blobs"},
    ]
    status='pass' if all(c['pass'] for c in checks) else 'fail'
    result={
        'lane':'memory-base-light','status':status,'central_commit':COMMIT,'candidate_commit':COMMIT,'artifact_dir':str(ART),'binary_built_at':manifest.get('built_at',''),
        'binary_verification':{**bins,'build_profile':'release','manifest_written_at':manifest.get('built_at'),'measurement_launch_at':raw.get('launch_time_utc'),'staleness':staleness},
        'measurement':{'method':'ps-based external process-tree RSS replication of rust/migration/validation/memory-rss-harness; isolated HOME and instance dir; serialized with /tmp/dsh57-runtime-lock; exact-candidate runtime source pinned with DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh-central-baea','launch_time_utc':raw.get('launch_time_utc'),'backend_ready':raw.get('backend_ready'),'backend_ready_at_utc':raw.get('backend_ready_at_utc'),'shell_pid':raw.get('shell_pid'),'startup_peak_total_mib':sp.get('total_mib'),'startup_peak_at_ms':sp.get('elapsed_ms'),'startup_peak_utc':sp.get('utc'),'quiescent_first_total_mib':qf.get('total_mib'),'quiescent_first_utc':qf.get('utc'),'quiescent_last_total_mib':ql.get('total_mib'),'quiescent_last_utc':ql.get('utc'),'quiescent_peak_total_mib':qp.get('total_mib'),'quiescent_growth_mib_over_30s':analysis.get('quiescent_growth_mib'),'quiescent_steady_breakdown_mib':steady,'light_use_peak_total_mib':lp.get('total_mib'),'light_use_peak_utc':lp.get('utc'),'light_use_final_total_mib':lf.get('total_mib'),'light_use_final_utc':lf.get('utc'),'light_use_final_breakdown_mib':analysis.get('light_use_final_breakdown_mib'),'cleanup_remaining_processes':len(raw.get('cleanup_remaining',[])),'process_count_steady':ql.get('process_count'),'interaction_note':interaction_note,'screenshot_sha256':screenshot_hashes,'timing_events_utc':timing,'legacy_payload_report_stats':payload_stats,'sample_counts':analysis.get('sample_counts')},
        'pass_fail_matrix':checks,'defects':defects,'defect_count':len(defects),'fleet45_classification':f45cls,'fleet56_classification':fleet56_classification,'oracle_comparison':oracle_comparison,'interference_notes':interference_notes,
        'artifacts':{'raw_samples':'measure-raw.json','analysis':'analysis.json','gpui_stderr':'gpui-stderr.log','screenshots':['light-use-composer.png','light-use-end.png'],'timestamps':'timestamps.log','commands':'exact-commands.txt','source_refs':'source-refs.txt','source_excerpts':'source-excerpts.txt','profile_size':'profile-size.txt','static_analysis':'static-analysis.md','binary_verification':'binary-verification.txt','candidate_commit_verification':'candidate-commit.txt','oracle_search':'oracle-search.txt','static_command_transcript':'static-command-transcript.txt','lock_runner':'lock-runner.py','candidate_vs_fleet56_static_diff':'candidate-vs-fleet56-static-diff.txt','temp_cleanup':'temp-cleanup.txt','adjacent_lane_corroboration':'memory-payload-corroboration.json'},
        'summary':f"{status.upper()}: exact-candidate serialized fresh boot startup peak {sp.get('total_mib',0)} MiB; quiescent base {ql.get('total_mib',0)} MiB and light-use peak {lp.get('total_mib',0)} MiB versus the 150 MiB budget. fleet45 MEM-BASE-1 classification={f45cls[0]['classification']}; MEM-BASE-2 classification={f45cls[1]['classification']}. fleet56 comparison: {fleet56_classification[0]['classification']}/{fleet56_classification[1]['classification']}. Quiescent growth {analysis.get('quiescent_growth_mib')} MiB; cleanup remaining {len(raw.get('cleanup_remaining',[]))}."
    }
    (ART/'result.json').write_text(json.dumps(result,indent=1))
    (ART/'pass-fail-matrix.json').write_text(json.dumps(checks,indent=1))
    matrix='\n'.join(f"| {c['check']} | {'PASS' if c['pass'] else 'FAIL'} | {c['detail']} |" for c in checks)
    defect_lines='\n'.join(f"- **{d['id']}** ({d['severity']}, {d['classification']}): {d['title']}\n  - reproduction: {d['reproduction']}\n  - evidence: {d['evidence']}\n  - fleet45 overlap: {d.get('fleet45_overlap')}; comparison: {d.get('fleet45_comparison')}" for d in defects) or '- none'
    f45table='\n'.join(f"| {x['fleet45_defect']} | {x['classification']} | {x['reason']} |" for x in f45cls)
    f56table='\n'.join(f"| {x['fleet56_defect']} | {x['classification']} | {x['change']} | {x['reason']} |" for x in fleet56_classification)
    binrows='\n'.join(f"| {n} | {b['sha256']} | {b['mtime_utc']} | {b['matches_manifest']} |" for n,b in bins.items())
    md=f"""# fleet57 memory-base-light evidence
Candidate commit: `{COMMIT}`  
Runtime binary build time: `{manifest.get('built_at')}`  
Launch time: `{raw.get('launch_time_utc')}`  
Backend ready: `{raw.get('backend_ready')}` at `{raw.get('backend_ready_at_utc')}`  
Status: **{status.upper()}**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
{binrows}

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
| startup peak | {sample_line(sp)} |
| quiescent first | {sample_line(qf)} |
| quiescent last | {sample_line(ql)} |
| quiescent peak | {sample_line(qp)} |
| light-use peak | {sample_line(lp)} |
| light-use final | {sample_line(lf)} |

Timing events (UTC): `{json.dumps(timing,sort_keys=True)}`

{md_table_rows(sp,'Startup-peak')}
{md_table_rows(ql,'Quiescent-final')}
{md_table_rows(lf,'Light-use-final')}

## Pass/fail matrix

| check | result | detail |
|---|---|---|
{matrix}

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
{f45table}

fleet45 baseline: startup peak `{old45.get('startup_peak_total_mib')}` MiB, quiescent final `{old45.get('quiescent_last_total_mib')}` MiB, light-use peak `{old45.get('light_use_peak_total_mib')}` MiB. fleet45/fleet56 artifacts were comparative input only; verdicts here come from exact 4265dcae runtime/source evidence in this directory.

## fleet56 immediate-baseline comparison

| fleet56 defect | classification | change | exact comparison |
|---|---|---|---|
{f56table}

## Defects

{defect_lines}

## Static and oracle comparison

{oracle_comparison}

## Commands, screenshots, serialization, and interference

{interaction_note}

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. {interference_notes} Measured shell pid: `{raw.get('shell_pid')}`.
"""
    (ART/'evidence.md').write_text(md)
    print(json.dumps({'status':status,'defect_count':len(defects),'summary':result['summary']}))

if __name__=='__main__': main()
