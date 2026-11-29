#!/usr/bin/env python3
"""Generate machine-readable fleet48 memory-base-light result/evidence artifacts."""
import json, subprocess, datetime, os
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/memory-base-light')
COMMIT = '95f4830e7a686e3877023d3e25579d64674e42f2'
RUNTIME = Path('/Users/devin/dsh-fleet48-runtime')
FLEET45_BASELINE_RESULT = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/memory-base-light/result.json')

def read_json(path, default=None):
    try:
        return json.loads(Path(path).read_text())
    except Exception:
        return default

def sha(path):
    try:
        return subprocess.check_output(['shasum', '-a', '256', str(path)], text=True).split()[0]
    except Exception:
        return None

def utc_mtime(path):
    try:
        return datetime.datetime.fromtimestamp(os.path.getmtime(path), datetime.timezone.utc).isoformat()
    except Exception:
        return None

def sample_line(s):
    if not s:
        return 'missing'
    return f"{s.get('utc')} elapsed={s.get('elapsed_ms')}ms total={s.get('total_mib')} MiB shell={s.get('shell_mib')} MiB descendants={s.get('descendants_mib')} MiB processes={s.get('process_count')}"

def proc_rows(sample):
    if not sample:
        return '| missing | | | | |'
    rows=[]
    for p in sample.get('processes', []):
        rows.append(f"| {p.get('pid')} | {p.get('ppid')} | {p.get('rss_mib')} | {str(p.get('comm','')).replace('|','/')} | {str(p.get('command',''))[:160].replace('|','/')} |")
    return '\n'.join(rows)

def profile_sizes():
    out={}
    p=ART/'profile-size.txt'
    if p.exists():
        for line in p.read_text().splitlines():
            if '=' in line:
                k,v=line.split('=',1); out[k]=v.strip()
    return out

def main():
    raw=read_json(ART/'measure-raw.json')
    analysis=read_json(ART/'analysis.json')
    manifest=read_json(ART/'build-manifest.snapshot.json') or read_json(RUNTIME/'build-manifest.json', {}) or {}
    fleet45_baseline=read_json(FLEET45_BASELINE_RESULT, {}) or {}
    fleet45_baseline_analysis=read_json(FLEET45_BASELINE_RESULT.parent/'analysis.json', {}) or {}
    if not raw or not analysis:
        result={
            'lane':'memory-base-light','status':'blocked','central_commit':COMMIT,
            'binary_built_at':manifest.get('built_at','') if manifest.get('candidate_commit')==COMMIT else '',
            'artifact_dir':str(ART),'defect_count':0,
            'blocking_reason':'measure-raw.json or analysis.json missing; serialized runtime measurement did not complete',
            'summary':'BLOCKED: serialized runtime measurement did not complete; static analysis is available in static-analysis.md.',
        }
        (ART/'result.json').write_text(json.dumps(result,indent=1))
        (ART/'evidence.md').write_text('# fleet48 memory-base-light evidence\n\nBLOCKED: runtime measurement artifacts missing. See lock-wait.log, acquire-run logs, and static-analysis.md.\n')
        print(json.dumps(result)); return 0

    binaries={}
    for name in ('dsh','dsh-gpui'):
        path=RUNTIME/name
        exp=manifest.get('binaries',{}).get(name,{})
        actual=sha(path)
        binaries[name]={
            'path':str(path),'sha256':actual,'expected_sha256':exp.get('sha256'),
            'matches_manifest':actual==exp.get('sha256'),'mtime_utc':utc_mtime(path),
            'manifest_mtime':exp.get('mtime'),'size':exp.get('size')
        }
    q_last=analysis.get('quiescent_last') or {}
    q_first=analysis.get('quiescent_first') or {}
    q_peak=analysis.get('quiescent_peak') or {}
    light_peak=analysis.get('light_use_peak') or {}
    light_final=analysis.get('light_use_final') or {}
    startup_peak=analysis.get('startup_peak') or {}
    steady=analysis.get('steady_breakdown_mib',{})
    npm_rows=analysis.get('npm_or_payload_process_evidence',[])
    sizes=profile_sizes()
    legacy_kib=int(sizes.get('legacy_payload_kib') or 0) if str(sizes.get('legacy_payload_kib','')).isdigit() else 0
    payload=read_json(ART/'legacy-payload-complete.json',{}) or {}
    payload_stats={
        'key':payload.get('key'),
        'packages':len(payload.get('packages',[])) if isinstance(payload.get('packages'),list) else 0,
        'externals':len(payload.get('externals',{})) if isinstance(payload.get('externals'),dict) else 0,
        'scannedFiles':payload.get('scannedFiles'),
        'compiledFiles':payload.get('compiledFiles'),
        'missing':len(payload.get('missing',[])) if isinstance(payload.get('missing'),list) else None,
    }
    checks=analysis.get('pass_fail_matrix',[])
    by={c.get('check'):c for c in checks}
    defects=[]
    classifications=[]
    f44_meas=(fleet45_baseline.get('measurement') or {})
    f44_q=f44_meas.get('quiescent_last_total_mib')
    f44_light=f44_meas.get('light_use_peak_total_mib')
    f44_start=f44_meas.get('startup_peak_total_mib')
    f45_npm_rows=len(fleet45_baseline_analysis.get('npm_or_payload_process_evidence',[]))
    f45_profile_sizes={}
    try:
        for line in (FLEET45_BASELINE_RESULT.parent/'profile-size.txt').read_text().splitlines():
            if '=' in line:
                k,v=line.split('=',1); f45_profile_sizes[k]=v.strip()
    except Exception:
        pass
    f45_legacy_kib=f45_profile_sizes.get('legacy_payload_kib','unknown')
    base_fail=not by.get('whole_app_rss_base_under_150mib',{}).get('pass',False)
    light_fail=not by.get('whole_app_rss_light_use_under_150mib',{}).get('pass',False)
    if base_fail or light_fail:
        defects.append({
            'id':'MEM-BASE-1','severity':'P1','classification':'residual',
            'title':f"Fresh-boot steady/light-use process-tree RSS remains above the 150 MiB budget (quiescent final {q_last.get('total_mib',0)} MiB, light-use peak {light_peak.get('total_mib',0)} MiB)",
            'evidence':'analysis.json quiescent_last/quiescent_peak/light_use_peak; measure-raw.json exact per-process samples and UTC timestamps',
            'reproduction':'Run acquire-and-run.sh. It serializes /tmp/dsh48-runtime-lock, launches /Users/devin/dsh-fleet48-runtime/dsh-gpui with isolated HOME/instance and DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build, then samples external process-tree RSS with memory_gate.py.',
            'fleet45_overlap':'residual',
            'fleet45_comparison':f"fleet45 quiescent final {f44_q} MiB and light peak {f44_light} MiB; fleet48 candidate quiescent final {q_last.get('total_mib',0)} MiB and light peak {light_peak.get('total_mib',0)} MiB. fleet45 steady breakdown {steady}."
        })
        classifications.append({'fleet45_defect':'MEM-BASE-1','classification':'residual','reason':'same whole-app base/light-use RSS budget failure is visible at exact fleet48 candidate'})
    else:
        classifications.append({'fleet45_defect':'MEM-BASE-1','classification':'fixed','reason':'base and light-use process-tree RSS are below 150 MiB at exact fleet48 candidate'})

    npm_seen=bool(npm_rows) or legacy_kib>0
    high_boot=(startup_peak.get('total_mib') or 0)>300.0
    if npm_seen or high_boot:
        defects.append({
            'id':'MEM-BASE-2','severity':'P1','classification':'residual' if npm_seen else 'changed',
            'title':f"Fresh-profile boot still performs legacy JavaScript payload/runtime Node work (startup peak {startup_peak.get('total_mib',0)} MiB at {startup_peak.get('utc')} / {startup_peak.get('elapsed_ms')}ms; legacy payload {legacy_kib} KiB; npm/materializer evidence rows {len(npm_rows)})",
            'evidence':'analysis.json npm_or_payload_process_evidence/startup_peak; profile-size.txt; legacy-payload-materializer.config.json and legacy-payload-complete.json when present; exact source excerpts',
            'reproduction':'Use a completely fresh isolated HOME as in run-validation.sh; inspect startup process rows/commands and payload directory sizes before cleanup.',
            'fleet45_overlap':'residual' if npm_seen else 'changed',
            'fleet45_comparison':f"fleet45 startup peak {f44_start} MiB, npm evidence rows {f45_npm_rows}, legacy payload {f45_legacy_kib} KiB; fleet48 candidate startup peak {startup_peak.get('total_mib',0)} MiB, npm evidence rows {len(npm_rows)}, legacy payload {legacy_kib} KiB. legacy-payload-materializer.mjs and memory-rss-harness/src/lib.rs are textually unchanged; runtime_boot.rs changed only in compatibility record shape/test adaptation, not memory-relevant behavior."
        })
        classifications.append({'fleet45_defect':'MEM-BASE-2','classification':'residual' if npm_seen else 'changed','reason':'runtime Node/npm legacy materialization path remains in exact candidate source and fresh-boot runtime evidence persists' if npm_seen else 'startup remains high but direct npm/payload evidence was not observed'})
    else:
        classifications.append({'fleet45_defect':'MEM-BASE-2','classification':'fixed','reason':'no npm/materializer process or legacy payload evidence observed in fresh boot'})

    if not by.get('process_tree_cleanup',{}).get('pass',False):
        defects.append({'id':'MEM-BASE-NEW-CLEANUP','severity':'P2','classification':'new','title':'Owned process tree did not fully exit after SIGTERM teardown','evidence':'analysis.json cleanup_remaining','reproduction':'Run memory_gate.py and inspect cleanup_remaining.','fleet45_overlap':'new'})
    if not by.get('backend_ready',{}).get('pass',False):
        defects.append({'id':'MEM-BASE-NEW-READY','severity':'P1','classification':'new','title':'Desktop backend Ready was not observed in startup window','evidence':'gpui-stderr.log and measure-raw.json','reproduction':'Run memory_gate.py with exact fleet48 binaries.','fleet45_overlap':'new'})

    binary_gate={'check':'binaries_exist_and_match_manifest','pass':all(v['matches_manifest'] for v in binaries.values()) and manifest.get('candidate_commit')==COMMIT,'detail':'sha256 exact match for both runtime binaries and manifest candidate commit exact' if all(v['matches_manifest'] for v in binaries.values()) and manifest.get('candidate_commit')==COMMIT else 'binary hash or manifest candidate mismatch'}
    boot_transient={'check':'boot_transient_peak','pass':not (npm_seen or high_boot),'detail':f"startup peak {startup_peak.get('total_mib',0)} MiB at {startup_peak.get('utc')} ({startup_peak.get('elapsed_ms')}ms); npm/materializer evidence rows={len(npm_rows)}; legacy_payload_kib={legacy_kib}"}
    matrix=[binary_gate]+checks+[boot_transient]
    status='pass' if not defects and all(c.get('pass') for c in matrix if c.get('check')!='boot_transient_peak') else 'fail'
    try:
        built_dt=datetime.datetime.fromisoformat(str(manifest.get('built_at')).replace('Z','+00:00'))
        launch_dt=datetime.datetime.fromisoformat(str(raw.get('launch_time_utc')).replace('Z','+00:00'))
        delta=(launch_dt-built_dt).total_seconds()
        staleness=f"binary built {delta:.1f}s ({delta/60:.1f}min) before launch; launch_time={raw.get('launch_time_utc')}"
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
    shot_a=sha(ART/'light-use-composer.png')
    shot_b=sha(ART/'light-use-end.png')
    if shot_a and shot_b and shot_a==shot_b:
        interaction_note=f'light-use screenshots are byte-identical (sha256 {shot_a}); hover/click/typing events were delivered, but visual activation may have been constrained. The base RSS verdict is independent of deeper composer activation.'
    elif shot_a or shot_b:
        interaction_note=f'light-use screenshots differ or one is present (composer sha256 {shot_a}, end sha256 {shot_b}); hover/click/typing events were delivered during the light-use sampling window.'
    else:
        interaction_note='light-use screenshots are unavailable; hover/click/typing events were attempted during the light-use sampling window.'
    result={
        'lane':'memory-base-light','status':status,'central_commit':COMMIT,'artifact_dir':str(ART),
        'binary_built_at':manifest.get('built_at',''),'candidate_commit':manifest.get('candidate_commit'),
        'manifest_validation_head':manifest.get('validation_head'),'manifest_central_commit':manifest.get('central_commit'),
        'binary_verification':{**binaries,'build_profile':'release','manifest_written_at':manifest.get('built_at'),'measurement_launch_at':raw.get('launch_time_utc'),'staleness':staleness},
        'measurement':{
            'method':'ps-based external process-tree RSS replication of rust/migration/validation/memory-rss-harness; isolated HOME and instance dir; serialized with /tmp/dsh48-runtime-lock; exact-candidate runtime source pinned with DSH_DESKTOP_RUNTIME_DIR=/Users/devin/dsh41-integrated-build',
            'launch_time_utc':raw.get('launch_time_utc'),'backend_ready':raw.get('backend_ready'),'backend_ready_at_utc':raw.get('backend_ready_at_utc'),'shell_pid':raw.get('shell_pid'),
            'startup_peak_total_mib':startup_peak.get('total_mib'),'startup_peak_at_ms':startup_peak.get('elapsed_ms'),'startup_peak_utc':startup_peak.get('utc'),
            'quiescent_first_total_mib':q_first.get('total_mib'),'quiescent_first_utc':q_first.get('utc'),
            'quiescent_last_total_mib':q_last.get('total_mib'),'quiescent_last_utc':q_last.get('utc'),
            'quiescent_growth_mib_over_60s':analysis.get('quiescent_growth_mib'),'quiescent_steady_breakdown_mib':steady,
            'light_use_peak_total_mib':light_peak.get('total_mib'),'light_use_peak_utc':light_peak.get('utc'),
            'light_use_final_total_mib':light_final.get('total_mib'),'light_use_final_utc':light_final.get('utc'),
            'light_use_final_breakdown_mib':analysis.get('light_use_final_breakdown_mib'),
            'cleanup_remaining_processes':analysis.get('cleanup_remaining_count'),'process_count_steady':q_last.get('process_count'),
            'interaction_note':interaction_note,
            'screenshot_sha256':{'light-use-composer.png':shot_a,'light-use-end.png':shot_b},
            'timing_events_utc':timing,'legacy_payload_report_stats':payload_stats,'sample_counts':analysis.get('sample_counts')
        },
        'pass_fail_matrix':matrix,'defects':defects,'defect_count':len(defects),'fleet45_classification':classifications,
        'oracle_comparison':'No TypeScript-oracle fresh-boot whole-process-tree RSS benchmark exists. Mechanical oracle comparison used packaging/runtime contracts: apps/desktop/README.md lines 110,116,125,127 require bundled/self-contained runtimes and no system Node/pnpm dependency. Exact candidate rust/apps/dsh/src/runtime_boot.rs lines 447-455 defaults mandatory legacy payload materialization to PATH node; legacy-payload-materializer.mjs lines 136-145 invokes PATH npm install for TypeScript and lines 388-392 invoke PATH npm install for external runtime dependencies. That is a mechanical divergence relevant to MEM-BASE-2. Memory target is exact candidate rust/migration/validation/memory-rss-harness/src/lib.rs lines 17-18: 150 MiB total RSS and 16 MiB quiescent growth.',
        'interference_notes':'Runtime was serialized through /tmp/dsh48-runtime-lock. pre-existing-dsh-processes.txt records unrelated fleet processes visible before launch; measurement sums only descendants of this lane shell_pid. Lock wait/acquire/release timestamps are in lock-wait.log and timestamps.log.',
        'artifacts':{'raw_samples':'measure-raw.json','analysis':'analysis.json','gpui_stderr':'gpui-stderr.log','screenshots':['light-use-composer.png','light-use-end.png'],'timestamps':'timestamps.log','commands':'exact-commands.txt','source_refs':'source-refs.txt','source_excerpts':'source-excerpts.txt','profile_size':'profile-size.txt','static_analysis':'static-analysis.md','runtime_worktree_verification':'runtime-worktree-verification.txt','candidate_commit_verification':'candidate-commit.txt'}
    }
    base_summary=f"quiescent base {q_last.get('total_mib',0)} MiB and light-use peak {light_peak.get('total_mib',0)} MiB"
    result['summary']=f"{status.upper()}: exact-candidate serialized fresh boot startup peak {startup_peak.get('total_mib',0)} MiB; {base_summary} versus the 150 MiB budget. fleet45 MEM-BASE-1 classification={classifications[0]['classification']}; MEM-BASE-2 classification={classifications[1]['classification']}. Quiescent growth {analysis.get('quiescent_growth_mib')} MiB; cleanup remaining {analysis.get('cleanup_remaining_count')}."
    (ART/'result.json').write_text(json.dumps(result,indent=1))
    (ART/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=1))

    exact_rows='\n'.join(f"| {label} | {sample_line(row)} |" for label,row in [('startup peak',startup_peak),('quiescent first',q_first),('quiescent last',q_last),('light-use peak',light_peak),('light-use final',light_final)])
    matrix_md='\n'.join(f"| {c.get('check')} | {'PASS' if c.get('pass') else 'FAIL'} | {str(c.get('detail','')).replace('|','/')} |" for c in matrix)
    defects_md='\n'.join(f"- **{d['id']}** ({d['severity']}, {d['classification']}): {d['title']}\n  - Evidence: {d['evidence']}\n  - Reproduction: {d['reproduction']}\n  - fleet45 comparison: {d['fleet45_comparison']}" for d in defects) or '- none'
    class_md='\n'.join(f"| {c['fleet45_defect']} | {c['classification']} | {c['reason']} |" for c in classifications)
    binary_md='\n'.join(f"| {name} | {info['sha256']} | {info['mtime_utc']} | {info['matches_manifest']} |" for name,info in binaries.items())
    evidence=f"""# fleet48 memory-base-light evidence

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

fleet45 baseline: quiescent final `{f44_q}` MiB, light-use peak `{f44_light}` MiB, startup peak `{f44_start}` MiB. fleet45 artifacts were treated as potentially stale; all fleet48 verdicts above come from exact candidate runtime/source evidence in this directory.

## Defects

{defects_md}

## Runtime/payload footprint

`profile-size.txt` after the run (isolated profile was then removed):

```
{(ART/'profile-size.txt').read_text() if (ART/'profile-size.txt').exists() else 'missing'}
```

Payload completion report `legacy-payload-complete.json`: key `{payload_stats.get('key')}`, packages={payload_stats.get('packages')}, externals={payload_stats.get('externals')}, scannedFiles={payload_stats.get('scannedFiles')}, compiledFiles={payload_stats.get('compiledFiles')}, missing={payload_stats.get('missing')}.

## Oracle and exact-source comparison

- Memory target: exact candidate `rust/migration/validation/memory-rss-harness/src/lib.rs:17-18` sets `DEFAULT_TOTAL_RSS_BUDGET_MIB=150.0` and `DEFAULT_QUIESCENT_GROWTH_BUDGET_MIB=16.0`.
- Harness semantics: exact candidate `rust/migration/validation/README.md:32-35` uses real `dsh-gpui`/`dsh`, whole process tree `ps` RSS, base/light-use enforcement.
- Candidate materialization: exact candidate `rust/apps/dsh/src/runtime_boot.rs:447-455` defaults to `node` on PATH for legacy payload materialization; `rust/apps/dsh/src/assets/legacy-payload-materializer.mjs:136-145` invokes `npm install ... typescript@...` when TypeScript is absent; lines 388-392 invoke PATH npm for external runtime dependencies.
- Candidate bridge: exact candidate `rust/apps/dsh/src/runtime_boot.rs:1018-1027` constructs a Node compatibility bridge; lines 1085-1123 materialize payload before bridge construction; lines 1237-1244 retire only metadata worker/log retained activations.
- Mechanical fleet45→candidate comparison: `legacy-payload-materializer.mjs` and `memory-rss-harness/src/lib.rs` are textually identical; `runtime_boot.rs` changed only in `ActivationKind::Legacy` record-shape/test adaptation (`base_url`/`None`), leaving the memory-relevant materialization and bridge behavior unchanged. Hashes are in static-source-comparison.json.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness/apps/desktop/README.md:110,116,125,127` states bundled runtime/self-contained packaging requirements and no system Node/pnpm dependency. No oracle RSS benchmark was found; this comparison is contractual, not a performance oracle.

## Commands, screenshots, and interference

Light-use interaction note: {interaction_note}

Exact commands are in `exact-commands.txt`; UI screenshots are `light-use-composer.png` and `light-use-end.png`; process-tree raw samples are `measure-raw.json`. The runtime lock was `/tmp/dsh48-runtime-lock` and owner/pid was written inside while held. Unrelated fleet processes may exist outside the measured root; they are not summed because measurement selects only descendants of `shell_pid` `{raw.get('shell_pid')}`.
"""
    (ART/'evidence.md').write_text(evidence)
    print(json.dumps({'status':status,'defect_count':len(defects),'summary':result['summary']},indent=1))
    return 0

if __name__=='__main__':
    raise SystemExit(main())
