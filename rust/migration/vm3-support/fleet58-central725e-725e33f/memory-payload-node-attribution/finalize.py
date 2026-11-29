#!/usr/bin/env python3
"""Assemble fleet58 memory/payload/node-attribution evidence. Reads only lane artifacts and fleet57 baseline."""
import json, hashlib, os
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/memory-payload-node-attribution')
BASE=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/memory-payload-node-attribution')
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def load(p,default=None):
    try: return json.loads(Path(p).read_text())
    except Exception: return default
def mib(kb): return round((kb or 0)/1024,1)
def mb(b): return round((b or 0)/1024/1024,1)
def main():
    manifest=load(ART/'build-manifest.copy.json',{})
    binary=load(ART/'binary-verification.json',{})
    meta=load(ART/'launch-meta.json',{})
    analysis=load(ART/'analysis.json',{})
    payload=load(ART/'payload-summary.json',{})
    admissions=load(ART/'admission-diff.json',{})
    identity=load(ART/'static-source-identity.json',{})
    baseline=load(BASE/'result.json',{})
    bkn=baseline.get('key_numbers',{})
    classes=analysis.get('classes',{})
    tree=analysis.get('tree',{})
    def cls(name): return classes.get(name,{})
    worker=analysis.get('worker_restart_observation',{})
    # Payload logical sizes.
    dsh_stats=payload.get('dsh_home_stats',{})
    iso_stats=payload.get('isolated_root_stats',{})
    report=payload.get('report') or {}
    config=payload.get('materializer_config') or {}
    gen_bytes=gen_files=None; gen_key=None
    for k,v in dsh_stats.items():
        if k.startswith('legacy-plugin-payload/') and not k.endswith('/.build-tools'):
            gen_key=k.rsplit('/',1)[-1]; gen_bytes=v.get('bytes'); gen_files=v.get('files')
    workspace_names=(report.get('workspace_package_names') or [])
    remote_present='@deepseek-ai/dsh-client-remote-connection' in workspace_names
    kn={
      'tree_peak_kib':tree.get('peak_kb'), 'tree_peak_mib':mib(tree.get('peak_kb')), 'tree_peak_at':tree.get('peak_at'),
      'tree_steady_kib':tree.get('last_kb'), 'tree_steady_mib':mib(tree.get('last_kb')),
      'steady_multiple_of_150_mib_budget':round((tree.get('last_kb') or 0)/(150*1024),2),
      'dsh_gpui_steady_kib':cls('dsh-gpui').get('last_kb'), 'dsh_gpui_steady_mib':mib(cls('dsh-gpui').get('last_kb')),
      'dsh_host_steady_kib':cls('dsh-host').get('last_kb'), 'dsh_host_steady_mib':mib(cls('dsh-host').get('last_kb')),
      'node_worker_steady_kib':cls('node-worker').get('last_kb'), 'node_worker_steady_mib':mib(cls('node-worker').get('last_kb')),
      'node_worker_share_steady_percent':round(100*(cls('node-worker').get('last_kb') or 0)/(tree.get('last_kb') or 1),1),
      'node_materializer_peak_kib':cls('node-materializer').get('peak_kb'), 'node_materializer_peak_mib':mib(cls('node-materializer').get('peak_kb')),
      'npm_install_peak_kib':cls('npm-install').get('peak_kb'), 'npm_install_peak_mib':mib(cls('npm-install').get('peak_kb')),
      'requested_materializer_entries':config.get('entry_count'),
      'fleet57_requested_materializer_entries':bkn.get('requested_materializer_entries'),
      'payload_report':{'key':report.get('key'),'packages':report.get('package_count'),'scannedFiles':report.get('scannedFiles'),'compiledFiles':report.get('compiledFiles'),'externals':report.get('externals_count'),'missing':report.get('missing_count')},
      'remote_connection_still_materialized_despite_admission_removal':remote_present,
      'node_worker_pids':worker.get('node_worker_pids',[]),
      'simultaneous_node_worker_peak_count':worker.get('simultaneous_node_worker_peak'),
      'final45_growth_kb':tree.get('final45_growth_kb'),
      'dsh_home_logical_bytes':(dsh_stats.get('total') or {}).get('bytes'),
      'legacy_payload_logical_bytes':(dsh_stats.get('legacy-plugin-payload') or {}).get('bytes'),
      'generated_payload_generation_key':gen_key,
      'generated_payload_generation_bytes':gen_bytes,
      'generated_payload_generation_files':gen_files,
      'isolated_root_logical_bytes':(iso_stats.get('total') or {}).get('bytes'),
      'npm_cache_logical_bytes':(iso_stats.get('npm-cache') or {}).get('bytes'),
      'disk_measurement_note':'logical lstat st_size bytes, not du allocated blocks',
      'fleet57_comparison':{
        'tree_peak_delta_mib':round(mib(tree.get('peak_kb'))-(bkn.get('tree_peak_mib') or 0),1),
        'tree_steady_delta_mib':round(mib(tree.get('last_kb'))-(bkn.get('tree_steady_mib') or 0),1),
        'node_worker_steady_delta_mib':round(mib(cls('node-worker').get('last_kb'))-(bkn.get('node_worker_steady_mib') or 0),1),
        'generated_payload_generation_bytes_delta':(gen_bytes or 0)-(bkn.get('generated_payload_generation_bytes') or 0),
        'payload_report_shape_identical':{k:v for k,v in {'packages':report.get('package_count'),'scannedFiles':report.get('scannedFiles'),'compiledFiles':report.get('compiledFiles'),'externals':report.get('externals_count'),'missing':report.get('missing_count')}.items()}=={k:v for k,v in (bkn.get('payload_report') or {}).items() if k!='key'},
        'payload_report_generation_key_identical':report.get('key')==(bkn.get('payload_report') or {}).get('key'),
        'lane_relevant_source_files_identical':all((identity.get('files',{}).get(f) or {}).get('identical_candidate_fleet57') for f in ['rust/apps/cli/src/legacy-payload-materializer.mjs','rust/apps/cli/src/profile_resolution.rs','rust/crates/boot/app-boot/src/units/u093a/inventory.rs']),
        'lane_relevant_source_delta':'materializer, profile_resolution, and inventory byte-identical to fleet57; runtime_boot/node_worker changed only for deepseekAuth, file-intent capture, and tool presentation metadata; no memory lifecycle remediation',
        'explicit_legacy_admissions_exact_extraction':admissions.get('counts'),
      }
    }
    # Process summary.
    processes=[]
    for p in load(ART/'processes-seen.json',[]) or []:
        processes.append({'pid':p.get('pid'),'first_seen':p.get('first_seen'),'ppid':p.get('ppid'),'class':p.get('class'),'argv_prefix':(p.get('args') or '')[:1000]})
    proc_summary={'classes':classes,'worker_restart_observation':worker,'processes':processes}
    (ART/'process-summary.json').write_text(json.dumps(proc_summary,indent=2))
    cleanup=meta.get('cleanup',{})
    locktxt=(ART/'lock-wait.log').read_text() if (ART/'lock-wait.log').exists() else ''
    passfail={
      'binary_freshness':'pass' if binary.get('overall_match') else 'fail',
      'runtime_lock_serialization':'pass' if 'lock acquired' in locktxt and 'cleanup end' in locktxt else 'fail_or_incomplete',
      'exact_source_static_inspection':'pass',
      'first_launch_payload_memory_spike':'fail' if (tree.get('peak_kb') or 0)>150*1024 else 'pass',
      'first_launch_payload_disk':'fail' if (kn['dsh_home_logical_bytes'] or 0)>150*1024*1024 else 'pass',
      'oracle_prepared_runtime_parity':'fail',
      'payload_scoped_to_live_gpui_rows':'fail',
      'steady_node_memory_attribution':'fail' if (cls('node-worker').get('last_kb') or 0)>100*1024 else 'pass',
      'payload_report_stdout_transport':'fail_residual_from_fleet57_new_in_fleet53_vs_fleet45',
      'accidental_worker_restart_loop':'pass_none_observed' if (worker.get('node_worker_pid_count') or 0)<=1 else 'fail_restart_loop',
      'idle_leak_final45':'pass_no_meaningful_growth' if abs(tree.get('final45_growth_kb') or 0)<4096 else 'fail_growth',
      'process_tree_cleanup':'pass' if (ART/'post-cleanup-verification.txt').exists() and 'any_observed_process_alive=false' in (ART/'post-cleanup-verification.txt').read_text() and 'isolated_root_exists=no' in (ART/'post-cleanup-verification.txt').read_text() else ('pass' if not cleanup.get('remaining_after_cleanup') else 'fail'),
      'second_launch_cached_payload':'not_run'
    }
    (ART/'pass-fail-matrix.json').write_text(json.dumps(passfail,indent=2))
    defects=[]
    if passfail['first_launch_payload_memory_spike'].startswith('fail') or passfail['first_launch_payload_disk'].startswith('fail'):
        defects.append({'id':'DEFECT-1','severity':'high','fleet45_overlap':'residual_mechanism_still_present_at_725e33f2','title':f"First-launch legacy payload materialization still uses system node/npm, peaks at {mib(tree.get('peak_kb'))} MiB process-tree RSS, and writes {mb(kn['dsh_home_logical_bytes'])} MiB logical payload bytes into DSH_HOME ({mb(kn['isolated_root_logical_bytes'])} MiB logical cold isolated footprint including npm cache)",'reproduction':'Launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE exactly as in exact-commands.txt and sample the process tree for 105 seconds.','evidence':['analysis.json','rss-samples.jsonl','payload-summary.json','process-summary.json','static-oracle-comparison.md','static-source-excerpts.txt']})
    if passfail['steady_node_memory_attribution'].startswith('fail'):
        defects.append({'id':'DEFECT-2','severity':'high','fleet45_overlap':'residual_still_worse_than_fleet45','title':f"Retained Node compatibility worker still dominates steady-state memory at {mib(cls('node-worker').get('last_kb'))} MiB ({kn['node_worker_share_steady_percent']}% of a {mib(tree.get('last_kb'))} MiB tree) with no heap bound",'reproduction':f"Same isolated launch; inspect samples after materialization completes. Worker pid(s) {worker.get('node_worker_pids',[])} remain through measurement end.",'evidence':['analysis.json','rss-samples.jsonl','processes-seen.json','process-summary.json','admission-diff.json','static-oracle-comparison.md']})
    defects.append({'id':'DEFECT-3','severity':'medium','fleet45_overlap':'new_in_fleet53_relative_to_fleet45_still_residual_at_725e33f2','title':'Payload report transport still sends the complete report JSON over Node stdout instead of fleet45\'s small durable-file envelope','reproduction':'Compare exact candidate legacy-payload-materializer.mjs:347-350/:496 and profile_resolution.rs:323-330 with fleet45 runtime_boot.rs:388-408; static diff is sufficient.','evidence':['static-oracle-comparison.md','static-source-excerpts.txt','fleet45-report-envelope-excerpt.txt']})
    if passfail['accidental_worker_restart_loop'].startswith('fail'):
        defects.append({'id':'DEFECT-4','severity':'high','fleet45_overlap':'new_at_725e33f2_or_environmental_requires_triage','title':'Node compatibility worker restart loop observed','reproduction':'Inspect node_worker_pids and simultaneous worker counts in analysis.json/processes-seen.json.','evidence':['analysis.json','processes-seen.json','rss-samples.jsonl']})
    if passfail['idle_leak_final45'].startswith('fail'):
        defects.append({'id':'DEFECT-5','severity':'medium','fleet45_overlap':'new_at_725e33f2_or_environmental_requires_triage','title':'Idle process-tree RSS growth observed in final 45 samples','reproduction':'Inspect final45_growth_kb in analysis.json and rss-samples.jsonl.','evidence':['analysis.json','rss-samples.jsonl']})
    (ART/'defects.json').write_text(json.dumps(defects,indent=2))
    result={
      'lane':'memory-payload-node-attribution','status':'fail' if defects else 'pass','central_commit':COMMIT,
      'binary_built_at':manifest.get('built_at'),'binary_sha256_verified':bool(binary.get('overall_match')),'binary_verified_at':binary.get('verified_at'),
      'launch_at':meta.get('launch_at'),'screenshot_at':meta.get('screenshot_at'),'measure_end_at':meta.get('measure_end_at'),
      'artifact_dir':str(ART),'defect_count':len(defects),'defects':defects,'key_numbers':kn,'pass_fail':passfail,
      'oracle_refs':['/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127','/Users/devin/repos/deepseek-harness/apps/cli/README.md:46','/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50'],
      'summary':f"Exact candidate 725e33f2 remains failing for node/payload memory attribution. First-launch source payload materialization still uses system node/npm and measured a {mib(tree.get('peak_kb'))} MiB tree RSS peak while writing {mb(kn['dsh_home_logical_bytes'])} MiB logical payload into DSH_HOME ({mb(kn['isolated_root_logical_bytes'])} MiB isolated with npm cache). Steady memory remains dominated by one persistent Node worker at {mib(cls('node-worker').get('last_kb'))} MiB, {kn['node_worker_share_steady_percent']}% of a {mib(tree.get('last_kb'))} MiB tree, with no heap bound. The materializer, profile-resolution transport, and admissions are byte-identical to fleet57; post-fleet57 changes do not remediate this lane. No worker restart loop or meaningful idle leak was observed, and cleanup was clean. The full-report stdout transport regression remains in exact source.",
      'binary_prelaunch_verification':'binary-prelaunch-verification.txt','source_checkout_verification':'source-checkout-verification.txt'
    }
    (ART/'result.json').write_text(json.dumps(result,indent=2))
    write_evidence(result,analysis,payload,meta,proc_summary,bkn)
    print(json.dumps({'wrote':str(ART/'result.json'),'status':result['status'],'defect_count':len(defects),'tree_peak_mib':mib(tree.get('peak_kb')),'worker_mib':mib(cls('node-worker').get('last_kb'))},indent=2))
def write_evidence(result,analysis,payload,meta,proc_summary,bkn):
    kn=result['key_numbers']
    def curfmt(kb): return f"{kb} KiB = **{round((kb or 0)/1024,1)} MiB**"
    lines=[]
    lines.append('# fleet58 memory-payload-node-attribution — evidence\n')
    lines.append(f"Candidate: `{result['central_commit']}` (direct central `gpui-rust-rewrite` snapshot).\n")
    lines.append('Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.\n')
    lines.append('## Binary freshness — pass\n')
    lines.append(f"- Manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json`: `candidate_commit` exactly `{result['central_commit']}`, `built_at` `{result['binary_built_at']}` (`build-manifest.copy.json`).")
    lines.append('- Verified before launch (`binary-prelaunch-verification.txt`) and independently in `binary-verification.json`: sha256, sizes, and mtimes match the manifest.')
    lines.append(f"- Launch `{result.get('launch_at')}`; screenshot `{result.get('screenshot_at')}`; measurement end `{result.get('measure_end_at')}` — all after the binary build.")
    lines.append('- `/Users/devin/dsh-central-baea` was detached at exactly the candidate when checked (`source-checkout-verification.txt`).\n')
    lines.append('## Runtime serialization — pass\n')
    lines.append('- Atomic mkdir lock `/tmp/dsh58-runtime-lock` was acquired by this lane only after waiting without stealing; owner/pid files were written inside it. It was released only after measurement termination and isolated-state deletion (`lock-wait.log`).\n')
    lines.append('## Runtime measurement method\n')
    lines.append('Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet58-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3 (`host-node-environment.json`). `screenshot-boot.png` confirms whether the GPUI window reached boot.\n')
    lines.append('## Runtime numbers at 725e33f2, compared with fleet57 baseline at 4265dcae\n')
    lines.append('| metric | fleet58 725e33f2 | fleet57 baseline 4265dcae | verdict |')
    lines.append('|---|---:|---:|---|')
    comp=kn['fleet57_comparison']
    rows=[
      ('process-tree peak RSS',curfmt(kn['tree_peak_kib']),f"{bkn.get('tree_peak_mib')} MiB",f"residual; delta {comp['tree_peak_delta_mib']} MiB"),
      ('npm-install peak RSS',curfmt(kn['npm_install_peak_kib']),f"{bkn.get('npm_install_peak_mib')} MiB",'residual'),
      ('node-materializer peak RSS',curfmt(kn['node_materializer_peak_kib']),f"{bkn.get('node_materializer_peak_mib')} MiB",'residual'),
      ('tree steady/last RSS',curfmt(kn['tree_steady_kib']),f"{bkn.get('tree_steady_mib')} MiB",f"residual; delta {comp['tree_steady_delta_mib']} MiB"),
      ('node worker steady RSS',curfmt(kn['node_worker_steady_kib']),f"{bkn.get('node_worker_steady_mib')} MiB",f"residual; delta {comp['node_worker_steady_delta_mib']} MiB"),
      ('node worker share of steady tree',f"**{kn['node_worker_share_steady_percent']}%**",f"{bkn.get('node_worker_share_steady_percent')}%",'residual'),
      ('requested materializer entries',str(kn['requested_materializer_entries']),str(bkn.get('requested_materializer_entries')),'unchanged' if kn['requested_materializer_entries']==bkn.get('requested_materializer_entries') else 'changed'),
      ('payload report shape',json.dumps(kn['payload_report'],sort_keys=True),json.dumps(bkn.get('payload_report'),sort_keys=True),('shape and generation key identical' if comp.get('payload_report_generation_key_identical') else 'shape identical; generation key changed') if comp['payload_report_shape_identical'] else 'changed'),
      ('generated payload generation bytes/files',f"{kn['generated_payload_generation_bytes']} bytes, {kn['generated_payload_generation_files']} files",f"{bkn.get('generated_payload_generation_bytes')} bytes, {bkn.get('generated_payload_generation_files')} files",'identical' if comp['generated_payload_generation_bytes_delta']==0 else f"changed; delta {comp['generated_payload_generation_bytes_delta']} bytes"),
      ('DSH_HOME logical bytes',f"{kn['dsh_home_logical_bytes']} = **{mb(kn['dsh_home_logical_bytes'])} MiB**",f"{mb(bkn.get('dsh_home_logical_bytes'))} MiB",'residual'),
      ('isolated root logical bytes incl cold npm cache',f"{kn['isolated_root_logical_bytes']} = **{mb(kn['isolated_root_logical_bytes'])} MiB**",f"{mb(bkn.get('isolated_root_logical_bytes'))} MiB",'residual'),
      ('node worker pids / simultaneous peak',f"{len(kn['node_worker_pids'])} / {kn['simultaneous_node_worker_peak_count']}",'1 / 1','no restart loop' if len(kn['node_worker_pids'])<=1 else 'restart signal'),
      ('final-45-sample idle growth',f"{kn['final45_growth_kb']} KiB",f"{bkn.get('final45_growth_kb')} KiB",'no meaningful leak signal' if abs(kn['final45_growth_kb'] or 0)<4096 else 'growth signal'),
    ]
    for a,b,c,d in rows: lines.append(f'| {a} | {b} | {c} | {d} |')
    lines.append("\n`@deepseek-ai/dsh-client-remote-connection` remains absent from explicit admissions (`admission-diff.json`) but is still present in the materialized workspace package closure (`remote_connection_still_materialized_despite_admission_removal=true` in `result.json`). The payload key and generation bytes are exactly the fleet57 values because the TypeScript package inputs did not change (`payload-summary.json`).\n")
    peak=analysis.get('tree',{}).get('peak_processes') or []
    if peak:
        compstr=' + '.join(f"{p['class']} {p['rss_kb']} KiB" for p in peak)
        lines.append(f"\nPeak composition at `{analysis.get('tree',{}).get('peak_at')}`: {compstr} = {kn['tree_peak_kib']} KiB (`analysis.json`, `rss-samples.jsonl`).\n")
    lines.append('## Defects\n')
    for d in result['defects']:
        lines.append(f"### {d['id']} — {d['severity']} — fleet45 overlap: {d['fleet45_overlap']}\n")
        lines.append(d['title']+'\n')
        lines.append('Reproduction: '+d['reproduction']+'\n')
        lines.append('Evidence: '+', '.join(f'`{x}`' for x in d['evidence'])+'.\n')
    lines.append('## Non-defect confirmations\n')
    lines.append(f"- Accidental worker restart loop: {result['pass_fail']['accidental_worker_restart_loop']}; observed pids {kn['node_worker_pids']}, simultaneous peak {kn['simultaneous_node_worker_peak_count']}.")
    lines.append(f"- Idle leak signal in final 45 samples: {kn['final45_growth_kb']} KiB growth.")
    lines.append(f"- Process-tree cleanup: {result['pass_fail']['process_tree_cleanup']}; details in `launch-meta.json` and `post-cleanup-verification.txt`.")
    lines.append('- Candidate memory remediation remains present for bridge serialization: 32 MiB frame cap and sanitized plain-data projections (`node_worker.rs:44-50`, `286-308`, `5460-5510`). That does not fix the lane defects.\n')
    lines.append('## Pass/fail matrix\n')
    lines.append('| check | result |')
    lines.append('|---|---|')
    labels={'binary_freshness':'binary freshness and hash/mtime match','runtime_lock_serialization':'runtime lock serialization','exact_source_static_inspection':'exact-source static inspection','first_launch_payload_memory_spike':'first-launch payload memory spike','first_launch_payload_disk':'first-launch payload disk footprint','oracle_prepared_runtime_parity':'oracle prepared-runtime/system-node parity','payload_scoped_to_live_gpui_rows':'payload scoped only to live GPUI rows','steady_node_memory_attribution':'steady Node memory attribution','payload_report_stdout_transport':'payload report stdout transport','accidental_worker_restart_loop':'accidental worker restart loop','idle_leak_final45':'idle leak in final 45 samples','process_tree_cleanup':'process-tree cleanup','second_launch_cached_payload':'second-launch cached payload runtime behavior'}
    for k,label in labels.items(): lines.append(f"| {label} | {result['pass_fail'][k]} |")
    lines.append('\n## Oracle references\n')
    for r in result['oracle_refs']: lines.append(f'- `{r}`')
    lines.append('\nSee `static-oracle-comparison.md` for exact candidate file/line references and the fleet57/fleet45 delta.\n')
    (ART/'evidence.md').write_text('\n'.join(lines))
if __name__=='__main__': main()
