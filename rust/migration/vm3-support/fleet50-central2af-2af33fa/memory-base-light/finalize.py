#!/usr/bin/env python3
"""Generate fleet50 memory-base-light result/evidence artifacts."""
import json, subprocess, datetime, os, sys
from pathlib import Path

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/memory-base-light')
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'
RUNTIME=Path('/Users/devin/dsh-fleet50-runtime')
FLEET45_RESULT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/memory-base-light/result.json')
RUNTIME_SOURCE='/Users/devin/dsh-central-baea'
LOCK='/tmp/dsh50-runtime-lock'

def read_json(path, default=None):
    try: return json.loads(Path(path).read_text())
    except Exception: return default

def sha(path):
    try: return subprocess.check_output(['shasum','-a','256',str(path)],text=True).split()[0]
    except Exception: return None

def iso_mtime(path):
    try: return datetime.datetime.fromtimestamp(os.path.getmtime(path),datetime.timezone.utc).isoformat()
    except Exception: return None

def sample_line(s):
    if not s: return 'missing'
    return f"{s.get('utc')} elapsed={s.get('elapsed_ms')}ms total={s.get('total_mib')} MiB shell={s.get('shell_mib')} MiB descendants={s.get('descendants_mib')} MiB processes={s.get('process_count')}"

def proc_rows(sample):
    if not sample: return '| missing | | | | |'
    rows=[]
    for p in sample.get('processes',[]):
        rows.append(f"| {p.get('pid')} | {p.get('ppid')} | {p.get('rss_mib')} | {str(p.get('comm','')).replace('|','/')} | {str(p.get('command',''))[:170].replace('|','/')} |")
    return '\n'.join(rows)

def profile_sizes():
    out={}
    p=ART/'profile-size.txt'
    if p.exists():
        for line in p.read_text().splitlines():
            if '=' in line:
                k,v=line.split('=',1); out[k]=v.strip()
    return out

def as_int(value, default=0):
    try: return int(value)
    except Exception: return default

def main():
    raw=read_json(ART/'measure-raw.json')
    analysis=read_json(ART/'analysis.json')
    verification=read_json(ART/'binary-verification.json',{}) or {}
    manifest=read_json(ART/'build-manifest.snapshot.json') or verification.get('manifest') or read_json(RUNTIME/'build-manifest.json',{}) or {}
    fleet45=read_json(FLEET45_RESULT,{}) or {}
    if not raw or not analysis:
        result={
          'lane':'memory-base-light','status':'blocked','central_commit':COMMIT,
          'binary_built_at':manifest.get('built_at','') if manifest.get('candidate_commit')==COMMIT else '',
          'artifact_dir':str(ART),'defect_count':0,
          'blocking_reason':'measure-raw.json or analysis.json missing; serialized runtime measurement did not complete',
          'summary':'BLOCKED: serialized runtime measurement did not complete; static exact-source analysis is in static-analysis.md.',
        }
        (ART/'result.json').write_text(json.dumps(result,indent=1))
        (ART/'evidence.md').write_text('# fleet50 memory-base-light evidence\n\nBLOCKED: runtime measurement artifacts missing. See manifest-poll.jsonl, lock-wait.log, acquire-run logs, and static-analysis.md.\n')
        print(json.dumps(result)); return 0

    binaries={}
    ver_bins=verification.get('binaries') or {}
    for name in ('dsh','dsh-gpui'):
        path=RUNTIME/name
        exp=(manifest.get('binaries') or {}).get(name,{})
        vb=ver_bins.get(name,{})
        actual=vb.get('sha256') or sha(path)
        binaries[name]={
          'path':str(path),'sha256':actual,'expected_sha256':exp.get('sha256'),
          'matches_manifest':bool(vb.get('matches_manifest')) if vb else actual==exp.get('sha256'),
          'mtime_utc':vb.get('mtime_utc') or iso_mtime(path),'manifest_mtime':exp.get('mtime'),'size':exp.get('size')
        }
    q_last=analysis.get('quiescent_last') or {}
    q_first=analysis.get('quiescent_first') or {}
    light_peak=analysis.get('light_use_peak') or {}
    light_final=analysis.get('light_use_final') or {}
    startup_peak=analysis.get('startup_peak') or {}
    steady=analysis.get('steady_breakdown_mib',{})
    npm_rows=analysis.get('npm_or_payload_process_evidence',[])
    sizes=profile_sizes()
    legacy_kib=as_int(sizes.get('legacy_payload_kib'))
    payload=read_json(ART/'legacy-payload-complete.json',{}) or {}
    payload_stats={
      'key':payload.get('key'),
      'packages':len(payload.get('packages',[])) if isinstance(payload.get('packages'),list) else 0,
      'externals':len(payload.get('externals',{})) if isinstance(payload.get('externals'),dict) else 0,
      'scannedFiles':payload.get('scannedFiles'),'compiledFiles':payload.get('compiledFiles'),
      'missing':len(payload.get('missing',[])) if isinstance(payload.get('missing'),list) else None,
    }
    checks=analysis.get('pass_fail_matrix',[])
    by={c.get('check'):c for c in checks}
    f45_meas=(fleet45.get('measurement') or {})
    f45_q=f45_meas.get('quiescent_last_total_mib')
    f45_light=f45_meas.get('light_use_peak_total_mib')
    f45_start=f45_meas.get('startup_peak_total_mib')
    base_pass=bool(by.get('whole_app_rss_base_under_150mib',{}).get('pass',False))
    light_pass=bool(by.get('whole_app_rss_light_use_under_150mib',{}).get('pass',False))
    defects=[]; classifications=[]
    if not (base_pass and light_pass):
        defects.append({
          'id':'MEM-BASE-1','severity':'P1','classification':'residual',
          'title':f"Fresh-boot steady/light-use process-tree RSS remains above the 150 MiB budget (quiescent final {q_last.get('total_mib',0)} MiB, light-use peak {light_peak.get('total_mib',0)} MiB)",
          'evidence':'analysis.json quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps',
          'reproduction':f"Run acquire_and_run.py. It verifies the fleet50 manifest, serializes {LOCK}, launches /Users/devin/dsh-fleet50-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR={RUNTIME_SOURCE}, then samples external process-tree RSS with memory_gate.py.",
          'fleet45_overlap':'residual',
          'fleet45_comparison':f"fleet45 quiescent final {f45_q} MiB and light peak {f45_light} MiB; candidate quiescent final {q_last.get('total_mib',0)} MiB and light peak {light_peak.get('total_mib',0)} MiB. Candidate steady breakdown {steady}."
        })
        classifications.append({'fleet45_defect':'MEM-BASE-1','classification':'residual','reason':'same whole-app base/light-use RSS budget failure is visible at exact candidate; fleet45 artifacts themselves are stale/parallel-baseline evidence'})
    else:
        classifications.append({'fleet45_defect':'MEM-BASE-1','classification':'fixed','reason':'base and light-use process-tree RSS are below 150 MiB at exact candidate'})

    npm_seen=bool(npm_rows) or legacy_kib>0
    high_boot=(startup_peak.get('total_mib') or 0)>300.0
    if npm_seen or high_boot:
        cls='residual' if npm_seen else 'changed'
        defects.append({
          'id':'MEM-BASE-2','severity':'P1','classification':cls,
          'title':f"Fresh-profile boot still performs legacy JavaScript payload/runtime Node work (startup peak {startup_peak.get('total_mib',0)} MiB at {startup_peak.get('utc')} / {startup_peak.get('elapsed_ms')}ms; legacy payload {legacy_kib} KiB; npm/materializer evidence rows {len(npm_rows)})",
          'evidence':'analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts',
          'reproduction':'Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.',
          'fleet45_overlap':cls,
          'fleet45_comparison':f"fleet45 startup peak {f45_start} MiB, npm evidence rows 11, legacy payload 737448 KiB; candidate startup peak {startup_peak.get('total_mib',0)} MiB, npm evidence rows {len(npm_rows)}, legacy payload {legacy_kib} KiB. Candidate source still defaults materialization/bridge execution to PATH node/npm and lacks the fleet45 metadata-worker retirement block."
        })
        classifications.append({'fleet45_defect':'MEM-BASE-2','classification':cls,'reason':'runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists' if npm_seen else 'startup remains high but direct npm/payload evidence was not observed'})
    else:
        classifications.append({'fleet45_defect':'MEM-BASE-2','classification':'fixed','reason':'no npm/materializer process or legacy payload evidence observed in fresh boot'})

    if not by.get('process_tree_cleanup',{}).get('pass',False):
        defects.append({'id':'MEM-BASE-NEW-CLEANUP','severity':'P2','classification':'new','title':'Owned process tree did not fully exit after SIGTERM teardown','evidence':'analysis.json cleanup_remaining','reproduction':'Run memory_gate.py and inspect cleanup_remaining.','fleet45_overlap':'new'})
    if not by.get('backend_ready',{}).get('pass',False):
        defects.append({'id':'MEM-BASE-NEW-READY','severity':'P1','classification':'new','title':'Desktop backend Ready was not observed in startup window','evidence':'gpui-stderr.log and measure-raw.json','reproduction':'Run memory_gate.py with exact fleet50 binaries.','fleet45_overlap':'new'})

    binary_ok=all(v['matches_manifest'] for v in binaries.values()) and manifest.get('candidate_commit')==COMMIT
    binary_gate={'check':'binaries_exist_and_match_manifest','pass':binary_ok,'detail':'sha256 exact match for both runtime binaries and manifest candidate commit exact' if binary_ok else 'binary hash or manifest candidate mismatch'}
    boot_transient={'check':'boot_transient_peak','pass':not (npm_seen or high_boot),'detail':f"startup peak {startup_peak.get('total_mib',0)} MiB at {startup_peak.get('utc')} ({startup_peak.get('elapsed_ms')}ms); npm/materializer evidence rows={len(npm_rows)}; legacy_payload_kib={legacy_kib}"}
    matrix=[binary_gate]+checks+[boot_transient]
    status='pass' if not defects and all(c.get('pass') for c in matrix if c.get('check')!='boot_transient_peak') else 'fail'
    try:
        built_dt=datetime.datetime.fromisoformat(str(manifest.get('built_at')).replace('Z','+00:00'))
        launch_dt=datetime.datetime.fromisoformat(str(raw.get('launch_time_utc')).replace('Z','+00:00'))
        delta=(launch_dt-built_dt).total_seconds(); staleness=f"binary built {delta:.1f}s ({delta/60:.1f}min) before launch; launch_time={raw.get('launch_time_utc')}"
    except Exception:
        staleness=f"binary built before launch; launch_time={raw.get('launch_time_utc')}"
    timing={}
    try:
        for line in (ART/'timestamps.log').read_text().splitlines():
            ts,msg=line.split(' ',1)
            if 'lock acquired' in msg: timing['lock_acquired']=ts
            elif 'light-use driving start' in msg: timing['light_use_driving_start']=ts
            elif 'screenshot light-use-composer.png' in msg: timing['light_use_composer_screenshot']=ts
            elif 'light-use driving end' in msg: timing['light_use_end_screenshot']=ts
            elif 'lock released' in msg: timing['lock_released']=ts
    except Exception: pass
    shot1=sha(ART/'light-use-composer.png'); shot2=sha(ART/'light-use-end.png')
    interaction='CoreGraphics hover/click/key/typing events were injected during the light-use window; screenshots and hashes are recorded. Both screenshots visibly show the Preview Notice modal still open and the macOS menu bar still shows System Settings rather than the app, so composer activation/focused keyboard delivery is not proven. The memory verdict does not depend on deeper composer activation because base and modal-era light-use peaks already exceed 150 MiB.'
    if shot1 and shot1==shot2:
        interaction+=' The two screenshots are byte-identical.'
    result={
      'lane':'memory-base-light','status':status,'central_commit':COMMIT,'artifact_dir':str(ART),
      'binary_built_at':manifest.get('built_at',''),'candidate_commit':manifest.get('candidate_commit'),
      'manifest_validation_head':manifest.get('validation_head'),'manifest_central_commit':manifest.get('central_commit'),
      'binary_verification':{**binaries,'build_profile':'release','manifest_written_at':manifest.get('built_at'),'measurement_launch_at':raw.get('launch_time_utc'),'staleness':staleness},
      'measurement':{
        'method':f"ps-based external process-tree RSS replication of rust/migration/validation/memory-rss-harness; isolated HOME and instance dir; serialized with {LOCK}; exact-candidate runtime source pinned with DSH_DESKTOP_RUNTIME_DIR={RUNTIME_SOURCE}",
        'launch_time_utc':raw.get('launch_time_utc'),'backend_ready':raw.get('backend_ready'),'backend_ready_at_utc':raw.get('backend_ready_at_utc'),'shell_pid':raw.get('shell_pid'),
        'startup_peak_total_mib':startup_peak.get('total_mib'),'startup_peak_at_ms':startup_peak.get('elapsed_ms'),'startup_peak_utc':startup_peak.get('utc'),
        'quiescent_first_total_mib':q_first.get('total_mib'),'quiescent_first_utc':q_first.get('utc'),
        'quiescent_last_total_mib':q_last.get('total_mib'),'quiescent_last_utc':q_last.get('utc'),
        'quiescent_growth_mib_over_60s':analysis.get('quiescent_growth_mib'),'quiescent_steady_breakdown_mib':steady,
        'light_use_peak_total_mib':light_peak.get('total_mib'),'light_use_peak_utc':light_peak.get('utc'),
        'light_use_final_total_mib':light_final.get('total_mib'),'light_use_final_utc':light_final.get('utc'),
        'light_use_final_breakdown_mib':analysis.get('light_use_final_breakdown_mib'),
        'cleanup_remaining_processes':analysis.get('cleanup_remaining_count'),'process_count_steady':q_last.get('process_count'),
        'interaction_note':interaction,'screenshot_sha256':{'light-use-composer.png':shot1,'light-use-end.png':shot2},
        'timing_events_utc':timing,'legacy_payload_report_stats':payload_stats,'sample_counts':analysis.get('sample_counts')
      },
      'pass_fail_matrix':matrix,'defects':defects,'defect_count':len(defects),'fleet45_classification':classifications,
      'fleet45_evidence_status':'stale parallel baseline: fleet45 commit 94dca89161d346718661593dcac0d0b06be36273 is not an ancestor of candidate 2af33fae601a4cfcadca2582fa313f4737286564; merge-base is 028c2cb85b1ba5c96cf2d330b1a6189f4fbe397d. Classifications above are based only on fresh exact-candidate runtime behavior.',
      'oracle_comparison':'No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists. Mechanical oracle comparison used packaging/runtime contracts: /Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,118,125,126,127 require bundled/self-contained runtime distributions, no system Node/pnpm dependency, complete production dependencies, and exclusive desktop package ownership. Exact candidate rust/apps/dsh/src/runtime_boot.rs:423-431 defaults mandatory legacy payload materialization to PATH node; legacy-payload-materializer.mjs:136-147 invokes PATH npm install for TypeScript and lines 383-389 invoke PATH npm install for external runtime dependencies. The candidate post-boot region runtime_boot.rs:1198-1234 has no metadata-worker retirement call. Memory target is exact candidate README.md:20 and rust/migration/validation/memory-rss-harness/src/lib.rs:17-18: 150 MiB total RSS and 16 MiB quiescent growth; README.md:57 says optimized release builds still must be measured. memory-composition-audit.md:31-41,101-110 documents the structural Node ps-RSS attribution without waiving the ps-RSS budget.',
      'interference_notes':f"Runtime was serialized through {LOCK}. pre-existing-dsh-processes.txt records unrelated fleet processes visible before launch; measurement sums only descendants of this lane shell_pid. Lock wait/acquire/release timestamps are in lock-wait.log and timestamps.log.",
      'artifacts':{'raw_samples':'measure-raw.json','analysis':'analysis.json','gpui_stderr':'gpui-stderr.log','screenshots':['light-use-composer.png','light-use-end.png'],'timestamps':'timestamps.log','commands':'exact-commands.txt','source_refs':'source-refs.txt','source_excerpts':'source-excerpts.txt','profile_size':'profile-size.txt','static_analysis':'static-analysis.md','runtime_worktree_verification':'runtime-worktree-verification.txt','binary_verification':'binary-verification.json','manifest_poll':'manifest-poll.jsonl','diff_fleet45_to_candidate':'diff-fleet45-to-candidate-memory-files.txt'}
    }
    result['summary']=f"{status.upper()}: exact-candidate serialized fresh boot startup peak {startup_peak.get('total_mib',0)} MiB; quiescent base {q_last.get('total_mib',0)} MiB and light-use peak {light_peak.get('total_mib',0)} MiB versus the 150 MiB budget. fleet45 MEM-BASE-1 classification={classifications[0]['classification']}; MEM-BASE-2 classification={classifications[1]['classification']}. Quiescent growth {analysis.get('quiescent_growth_mib')} MiB; cleanup remaining {analysis.get('cleanup_remaining_count')}."
    (ART/'result.json').write_text(json.dumps(result,indent=1))
    (ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=1))

    exact_rows='\n'.join(f"| {label} | {sample_line(row)} |" for label,row in [('startup peak',startup_peak),('quiescent first',q_first),('quiescent last',q_last),('light-use peak',light_peak),('light-use final',light_final)])
    matrix_md='\n'.join(f"| {c.get('check')} | {'PASS' if c.get('pass') else 'FAIL'} | {str(c.get('detail','')).replace('|','/')} |" for c in matrix)
    defects_md='\n'.join(f"- **{d['id']}** ({d['severity']}, {d['classification']}): {d['title']}\n  - Evidence: {d['evidence']}\n  - Reproduction: {d['reproduction']}\n  - fleet45 comparison: {d['fleet45_comparison']}" for d in defects) or '- none'
    class_md='\n'.join(f"| {c['fleet45_defect']} | {c['classification']} | {c['reason']} |" for c in classifications)
    binary_md='\n'.join(f"| {name} | {info['sha256']} | {info['mtime_utc']} | {info['matches_manifest']} |" for name,info in binaries.items())
    evidence=f"""# fleet50 memory-base-light evidence

Candidate commit: `{COMMIT}`  
Runtime binary build time: `{manifest.get('built_at')}`  
Launch time: `{raw.get('launch_time_utc')}`  
Backend ready: `{raw.get('backend_ready')}` at `{raw.get('backend_ready_at_utc')}`  
Status: **{status.upper()}**

## Binary verification

| binary | sha256 | mtime UTC | matches manifest |
|---|---|---|---|
{binary_md}

## Exact RSS samples and timestamps

Full per-process samples are in `measure-raw.json`; grouped analysis is in `analysis.json`.

| point | exact sample |
|---|---|
{exact_rows}

Timing events (UTC): `{json.dumps(timing, sort_keys=True)}`

Startup-peak process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
{proc_rows(startup_peak)}

Quiescent-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
{proc_rows(q_last)}

Light-use-final process rows:

| pid | ppid | RSS MiB | comm | command excerpt |
|---|---:|---:|---|---|
{proc_rows(light_final)}

## Pass/fail matrix

| check | result | detail |
|---|---|---|
{matrix_md}

## fleet45 defect classification

| fleet45 defect | classification | reason |
|---|---|---|
{class_md}

fleet45 baseline: quiescent final `{f45_q}` MiB, light-use peak `{f45_light}` MiB, startup peak `{f45_start}` MiB. fleet45 artifacts are a stale/parallel baseline because fleet45 commit `94dca89161d346718661593dcac0d0b06be36273` is not an ancestor of the exact candidate; all verdicts above come from exact candidate runtime/source evidence in this directory.

## Defects

{defects_md}

## Runtime/payload footprint

`profile-size.txt` after the run (isolated profile was then removed):

```
{(ART/'profile-size.txt').read_text() if (ART/'profile-size.txt').exists() else 'missing'}
```

Payload completion report `legacy-payload-complete.json`: key `{payload_stats.get('key')}`, packages={payload_stats.get('packages')}, externals={payload_stats.get('externals')}, scannedFiles={payload_stats.get('scannedFiles')}, compiledFiles={payload_stats.get('compiledFiles')}, missing={payload_stats.get('missing')}.

## Oracle and exact-source comparison

- Product target: exact candidate `README.md:20` sets base/light-use below 150 MiB RSS; `README.md:57` says release compliance still must be measured. Memory target: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` sets `DEFAULT_TOTAL_RSS_BUDGET_MIB=150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB=16.0`.
- Harness semantics: exact candidate `rust/migration/validation/README.md:32-37` uses real `dsh-gpui`/`dsh`, whole process tree `ps` RSS, base/light-use enforcement, and release binaries.
- Candidate materialization: exact candidate `rust/apps/dsh/src/runtime_boot.rs:423-431` defaults to `node` on PATH for legacy payload materialization; `runtime_boot.rs:1057-1066` invokes materialization during boot; `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-147` invokes `npm install ... typescript@...` when TypeScript is absent and lines `383-389` invoke PATH npm for external runtime dependencies.
- Candidate bridge: exact candidate `rust/apps/dsh/src/runtime_boot.rs:1000-1010` constructs the Node compatibility bridge and `1099-1103` uses it for profile composition/boot. The post-boot region `1198-1234` contains no metadata-worker retirement call.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,118,125,126,127` states bundled runtime/self-contained packaging requirements, no system Node/pnpm dependency, complete production dependency payload, and exclusive desktop package ownership. No oracle RSS benchmark was found; this comparison is contractual, not a performance oracle.
- Exact candidate `rust/migration/validation/memory-composition-audit.md:31-41` documents one reused Node worker with an idle floor around 40 MiB ps RSS on macOS arm64, and lines `101-110` identify structural migration/budget decisions rather than claiming a fix; this does not waive the harness ps-RSS budget.
- fleet45-to-candidate memory-file diff: `diff-fleet45-to-candidate-memory-files.txt`. fleet45 is not an ancestor of the candidate; see `source-refs.txt`.

## Commands, screenshots, and interference

{interaction}

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. The runtime lock was `{LOCK}` and owner/pid was written inside while held. Unrelated fleet processes may exist outside the measured root; they are not summed because measurement selects only descendants of `shell_pid` `{raw.get('shell_pid')}`.
"""
    (ART/'evidence.md').write_text(evidence)
    print(json.dumps({'status':status,'defect_count':len(defects),'summary':result['summary']},indent=1))
    return 0

if __name__=='__main__': sys.exit(main())
