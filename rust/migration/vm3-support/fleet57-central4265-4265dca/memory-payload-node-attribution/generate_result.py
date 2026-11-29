#!/usr/bin/env python3
"""Assemble lane evidence/result from measured artifacts. Evidence-only."""
import json, os, subprocess, sys
from pathlib import Path
from datetime import datetime, timezone

ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/memory-payload-node-attribution')
BASE='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support'
F55=json.load(open(Path(BASE)/'fleet56-central7119-71192ad/memory-payload-node-attribution/result.json'))  # immediate fleet56 baseline; variable name retained
F45=json.load(open(Path(BASE)/'fleet45-central028-94dca89/memory-payload-node-attribution/result.json'))
F45_PAYLOAD=json.load(open(Path(BASE)/'fleet45-central028-94dca89/memory-payload-node-attribution/payload-summary.json'))
COMMIT='4265dcaee0524760e053106a80a1dab890e3831f'

def mib(kib): return round(kib/1024,1)
def dmib(a,b): return round((a-b)/1024,1)
def utcnow(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')

def load(name): return json.load(open(ART/name))

def main():
    analysis=load('analysis.json')
    payload=load('payload-summary.json')
    meta=load('launch-meta.json')
    binary=load('binary-verification.json')
    manifest=load('build-manifest.copy.json')
    processes=json.load(open(ART/'processes-seen.json'))
    classes=analysis['classes']
    # compact process summary with argv prefixes
    proc_summary={'classes':classes,'worker_restart_observation':analysis['worker_restart_observation'],'processes':[]}
    for p in processes:
        proc_summary['processes'].append({'pid':p['pid'],'first_seen':p['first_seen'],'ppid':p['ppid'],'class':p['class'],'argv_prefix':p['args'][:1000]})
    (ART/'process-summary.json').write_text(json.dumps(proc_summary,indent=2))
    tree=analysis['tree']
    def cls(name): return classes.get(name,{'last_kb':0,'peak_kb':0,'pids':[]})
    node=cls('node-worker'); gpui=cls('dsh-gpui'); host=cls('dsh-host'); mat=cls('node-materializer'); npm=cls('npm-install')
    report=payload.get('report') or {}
    mc=payload.get('materializer_config') or {}
    stats=payload.get('dsh_home_stats') or {}
    istats=payload.get('isolated_root_stats') or {}
    key=report.get('key')
    gen=(stats.get('legacy-plugin-payload/'+str(key)) or {'bytes':0,'files':0}) if key else {'bytes':0,'files':0}
    tree_peak=tree['peak_kb']; tree_steady=tree['last_kb']; worker_last=node.get('last_kb') or 0
    share=round(worker_last*100/tree_steady,1) if tree_steady else 0
    kn={
      'tree_peak_kib':tree_peak,'tree_peak_mib':mib(tree_peak),'tree_peak_at':tree.get('peak_at'),
      'tree_steady_kib':tree_steady,'tree_steady_mib':mib(tree_steady),'steady_multiple_of_150_mib_budget':round(tree_steady/(150*1024),2),
      'dsh_gpui_steady_kib':gpui.get('last_kb'),'dsh_gpui_steady_mib':mib(gpui.get('last_kb') or 0),
      'dsh_host_steady_kib':host.get('last_kb'),'dsh_host_steady_mib':mib(host.get('last_kb') or 0),
      'node_worker_steady_kib':worker_last,'node_worker_steady_mib':mib(worker_last),'node_worker_share_steady_percent':share,
      'node_materializer_peak_kib':mat.get('peak_kb'),'node_materializer_peak_mib':mib(mat.get('peak_kb') or 0),
      'npm_install_peak_kib':npm.get('peak_kb'),'npm_install_peak_mib':mib(npm.get('peak_kb') or 0),
      'requested_materializer_entries':mc.get('entry_count'),'fleet45_requested_materializer_entries':129,
      'payload_report':{'key':key,'packages':report.get('package_count'),'scannedFiles':report.get('scannedFiles'),'compiledFiles':report.get('compiledFiles'),'externals':report.get('externals_count'),'missing':report.get('missing_count')},
      'remote_connection_still_materialized_despite_admission_removal':'@deepseek-ai/dsh-client-remote-connection' in (report.get('workspace_package_names') or []),
      'node_worker_pids':analysis['worker_restart_observation']['node_worker_pids'],
      'simultaneous_node_worker_peak_count':analysis['worker_restart_observation']['simultaneous_node_worker_peak'],
      'final45_growth_kb':tree.get('final45_growth_kb'),
      'dsh_home_logical_bytes':(stats.get('total') or {}).get('bytes'),
      'legacy_payload_logical_bytes':(stats.get('legacy-plugin-payload') or {}).get('bytes'),
      'generated_payload_generation_bytes':gen.get('bytes'),'generated_payload_generation_files':gen.get('files'),
      'isolated_root_logical_bytes':(istats.get('total') or {}).get('bytes'),
      'npm_cache_logical_bytes':(istats.get('npm-cache') or {}).get('bytes'),
      'disk_measurement_note':'logical lstat st_size bytes, not du allocated blocks',
    }
    f55=F55['key_numbers']; f45=F45['key_numbers']
    kn['fleet56_comparison']={
      'tree_peak_delta_mib':dmib(tree_peak,f55['tree_peak_kib']),
      'tree_steady_delta_mib':dmib(tree_steady,f55['tree_steady_kib']),
      'node_worker_steady_delta_mib':dmib(worker_last,f55['node_worker_steady_kib']),
      'generated_payload_generation_bytes_identical':gen.get('bytes')==f55.get('generated_payload_generation_bytes'),
      'payload_report_shape_identical':{k:v for k,v in kn['payload_report'].items() if k!='key'}=={k:v for k,v in f55.get('payload_report',{}).items() if k!='key'},
      'lane_relevant_source_files_identical':False,
      'lane_relevant_source_delta':'materializer and profile_resolution byte-identical; inventory lost one remote-connection admission; runtime_boot/node_worker changed only for sandbox-policy projection',
      'explicit_legacy_admissions_exact_extraction':{'fleet45':134,'fleet56':177,'candidate':176,'added_vs_fleet45':43,'removed_vs_fleet45':1,'added_vs_fleet56':0,'removed_vs_fleet56':1}
    }
    kn['fleet45_comparison']={
      'tree_peak_delta_mib':dmib(tree_peak,f45['tree_peak_kib']),
      'tree_steady_delta_mib':dmib(tree_steady,f45['tree_steady_kib']),
      'node_worker_steady_delta_mib':dmib(worker_last,f45['node_worker_steady_kib']),
      'generated_payload_generation_bytes_identical':gen.get('bytes')==639785339,
      'payload_report_shape_identical':{k:v for k,v in kn['payload_report'].items() if k!='key'}=={'packages':(F45_PAYLOAD.get('report') or {}).get('package_count'),'scannedFiles':(F45_PAYLOAD.get('report') or {}).get('scannedFiles'),'compiledFiles':(F45_PAYLOAD.get('report') or {}).get('compiledFiles'),'externals':(F45_PAYLOAD.get('report') or {}).get('externals_count'),'missing':(F45_PAYLOAD.get('report') or {}).get('missing_count')}
    }
    cleanup=meta.get('cleanup',{})
    passfail={
      'binary_freshness':'pass' if binary.get('overall_match') or binary.get('all_match') else 'fail',
      'runtime_lock_serialization':'pass',
      'exact_source_static_inspection':'pass',
      'first_launch_payload_memory_spike':'fail' if tree_peak>150*1024 else 'pass',
      'first_launch_payload_disk':'fail' if (kn['dsh_home_logical_bytes'] or 0)>150*1024*1024 else 'pass',
      'oracle_prepared_runtime_parity':'fail',
      'payload_scoped_to_live_gpui_rows':'fail',
      'steady_node_memory_attribution':'fail' if worker_last>100*1024 else 'pass',
      'payload_report_stdout_transport':'fail_residual_from_fleet56_new_in_fleet53_vs_fleet45',
      'accidental_worker_restart_loop':'pass_none_observed' if analysis['worker_restart_observation']['node_worker_pid_count']<=1 else 'fail_restart_loop',
      'idle_leak_final45':'pass_no_meaningful_growth' if abs(tree.get('final45_growth_kb') or 0)<4096 else 'fail_growth',
      'process_tree_cleanup':'pass' if (ART/'post-cleanup-verification.txt').exists() and 'alive=True' not in (ART/'post-cleanup-verification.txt').read_text() and 'isolated_root_exists=no' in (ART/'post-cleanup-verification.txt').read_text() else ('pass' if not cleanup.get('remaining_after_cleanup') else 'fail'),
      'second_launch_cached_payload':'not_run'
    }
    defects=[
      {'id':'DEFECT-1','severity':'high','fleet45_overlap':'residual_mechanism_still_present_at_4265dcae_despite_one_admission_removal','title':f"First-launch legacy payload materialization still uses system node/npm, peaks at {mib(tree_peak)} MiB process-tree RSS, and writes {round((kn['dsh_home_logical_bytes'] or 0)/1024/1024,1)} MiB logical payload bytes into DSH_HOME ({round((kn['isolated_root_logical_bytes'] or 0)/1024/1024,1)} MiB logical cold isolated footprint including npm cache)",'reproduction':'Launch candidate dsh-gpui with fresh HOME/DSH_HOME/DSH_DESKTOP_INSTANCE_DIR/NPM_CONFIG_CACHE exactly as in exact-commands.txt and sample the process tree for 105 seconds.','evidence':['analysis.json','rss-samples.jsonl','payload-summary.json','process-summary.json','static-oracle-comparison.md','static-source-excerpts.txt']},
      {'id':'DEFECT-2','severity':'high','fleet45_overlap':'residual_still_worse_than_fleet45','title':f"Retained Node compatibility worker still dominates steady-state memory at {mib(worker_last)} MiB ({share}% of a {mib(tree_steady)} MiB tree) with no heap bound",'reproduction':f"Same isolated launch; inspect samples after materialization completes. Worker pid(s) {analysis['worker_restart_observation']['node_worker_pids']} remain through measurement end.",'evidence':['analysis.json','rss-samples.jsonl','processes-seen.json','process-summary.json','admission-diff.json','static-oracle-comparison.md']},
      {'id':'DEFECT-3','severity':'medium','fleet45_overlap':'new_in_fleet53_relative_to_fleet45_still_residual_at_4265dcae','title':'Payload report transport still sends the complete report JSON over Node stdout instead of fleet45\'s small durable-file envelope','reproduction':'Compare exact candidate legacy-payload-materializer.mjs:347-350/:496 and profile_resolution.rs:323-330 with fleet45 runtime_boot.rs:388-408; static diff is sufficient.','evidence':['static-oracle-comparison.md','static-source-excerpts.txt']}
    ]
    launch_at=meta.get('launch_at')
    result={
      'lane':'memory-payload-node-attribution','status':'fail','central_commit':COMMIT,
      'binary_built_at':manifest.get('built_at'),'binary_sha256_verified':bool(binary.get('overall_match') or binary.get('all_match')),'binary_verified_at':binary.get('verified_at'),
      'launch_at':launch_at,'screenshot_at':meta.get('screenshot_at'),'measure_end_at':meta.get('measure_end_at'),
      'artifact_dir':str(ART),'defect_count':len(defects),'defects':defects,'key_numbers':kn,'pass_fail':passfail,
      'oracle_refs':['/Users/devin/repos/deepseek-harness/apps/desktop/README.md:125-127','/Users/devin/repos/deepseek-harness/apps/cli/README.md:46','/Users/devin/repos/deepseek-harness/packages/boot/plugin-manager/src/official-install-target.ts:48-50'],
      'summary':f"Exact candidate 4265dcae remains failing for node/payload memory attribution. First-launch source payload materialization still uses system node/npm and measured a {mib(tree_peak)} MiB tree RSS peak while writing {round((kn['dsh_home_logical_bytes'] or 0)/1024/1024,1)} MiB logical payload into DSH_HOME ({round((kn['isolated_root_logical_bytes'] or 0)/1024/1024,1)} MiB isolated with npm cache). Steady memory remains dominated by one persistent Node worker at {mib(worker_last)} MiB, {share}% of a {mib(tree_steady)} MiB tree, with no heap bound. The payload materializer and profile-resolution transport are byte-identical to fleet56; candidate changes only removed one remote-connection admission and added sandbox-policy projections, neither of which remediates this lane. No worker restart loop or meaningful idle leak was observed, and cleanup was clean. The full-report stdout transport regression remains in exact source.",
      'binary_prelaunch_verification':'binary-prelaunch-verification.txt','source_checkout_verification':'source-checkout-verification.txt'
    }
    (ART/'result.json').write_text(json.dumps(result,indent=2))
    write_evidence(result,analysis,payload,meta,proc_summary)
    print(json.dumps({'wrote':str(ART/'result.json'),'defect_count':len(defects),'tree_peak_mib':mib(tree_peak),'worker_mib':mib(worker_last)},indent=2))

def write_evidence(result,analysis,payload,meta,proc_summary):
    kn=result['key_numbers']; f55=F55['key_numbers']; classes=analysis['classes']
    def row(label,cur,old,unit='MiB'):
        return f"| {label} | {cur} | {old} |"
    lines=[]
    lines.append('# fleet57 memory-payload-node-attribution — evidence\n')
    lines.append(f"Candidate: `{result['central_commit']}` (direct central `gpui-rust-rewrite` snapshot).\n")
    lines.append('Lane question: Node/npm/payload memory attribution, first-launch materialization disk/RSS spikes, worker restarts/leaks.\n')
    lines.append('## Binary freshness — pass\n')
    lines.append(f"- Manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json`: `candidate_commit` exactly `{result['central_commit']}`, `built_at` `{result['binary_built_at']}` (`build-manifest.copy.json`).")
    lines.append('- Verified before launch (`binary-prelaunch-verification.txt`) and independently in `binary-verification.json`: sha256, sizes, and mtimes match the manifest.')
    lines.append(f"- Launch `{result.get('launch_at')}`; screenshot `{result.get('screenshot_at')}`; measurement end `{result.get('measure_end_at')}` — all after the binary build.")
    lines.append('- `/Users/devin/dsh-central-baea` was detached at exactly the candidate when checked (`source-checkout-verification.txt`).\n')
    lines.append('## Runtime serialization — pass\n')
    lines.append('- Atomic mkdir lock `/tmp/dsh57-runtime-lock` was acquired by this lane only after waiting without stealing; owner/pid files were written inside it. It was released only after measurement termination and isolated-state deletion (`lock-wait.log`).\n')
    lines.append('## Runtime measurement method\n')
    lines.append('Exact command and environment are in `exact-commands.txt`. Fresh isolated `HOME`, `DSH_HOME`, `DSH_DESKTOP_INSTANCE_DIR`, and `NPM_CONFIG_CACHE`; `/Users/devin/dsh-fleet57-runtime/dsh-gpui` launched from `/tmp`; process tree sampled once per second for 105 seconds. Validation PATH supplied system `/opt/homebrew/bin/node` v24.21.0 and `/opt/homebrew/bin/npm` 10.8.3 (`host-node-environment.json`). `screenshot-boot.png` confirms whether the GPUI window reached boot.\n')
    lines.append('## Runtime numbers at 4265dcae, compared with fleet56 baseline at 71192adb\n')
    lines.append('| metric | fleet57 4265dcae | fleet56 baseline 71192adb | verdict |')
    lines.append('|---|---:|---:|---|')
    comp=kn['fleet56_comparison']
    rows=[
      ('process-tree peak RSS',f"{kn['tree_peak_kib']} KiB = **{kn['tree_peak_mib']} MiB**",f"{f55['tree_peak_mib']} MiB",f"residual; delta {comp['tree_peak_delta_mib']} MiB"),
      ('npm-install peak RSS',f"{kn['npm_install_peak_kib']} KiB = **{kn['npm_install_peak_mib']} MiB**",f"{f55['npm_install_peak_mib']} MiB",'residual'),
      ('node-materializer peak RSS',f"{kn['node_materializer_peak_kib']} KiB = **{kn['node_materializer_peak_mib']} MiB**",f"{f55['node_materializer_peak_mib']} MiB",'residual'),
      ('tree steady/last RSS',f"{kn['tree_steady_kib']} KiB = **{kn['tree_steady_mib']} MiB**",f"{f55['tree_steady_mib']} MiB",f"residual; delta {comp['tree_steady_delta_mib']} MiB"),
      ('node worker steady RSS',f"{kn['node_worker_steady_kib']} KiB = **{kn['node_worker_steady_mib']} MiB**",f"{f55['node_worker_steady_mib']} MiB",f"residual; delta {comp['node_worker_steady_delta_mib']} MiB"),
      ('node worker share of steady tree',f"**{kn['node_worker_share_steady_percent']}%**",f"{f55['node_worker_share_steady_percent']}%",'residual'),
      ('requested materializer entries',str(kn['requested_materializer_entries']),'172','unchanged' if kn['requested_materializer_entries']==172 else 'changed'),
      ('payload report shape',json.dumps(kn['payload_report'],sort_keys=True),json.dumps(f55['payload_report'],sort_keys=True),'shape identical; generation key changed' if comp['payload_report_shape_identical'] else 'changed'),
      ('generated payload generation bytes/files',f"{kn['generated_payload_generation_bytes']} bytes, {kn['generated_payload_generation_files']} files",f"{f55['generated_payload_generation_bytes']} bytes, {f55['generated_payload_generation_files']} files",'identical' if comp['generated_payload_generation_bytes_identical'] else 'changed'),
      ('DSH_HOME logical bytes',f"{kn['dsh_home_logical_bytes']} = **{round((kn['dsh_home_logical_bytes'] or 0)/1024/1024,1)} MiB**",f"{round(f55['dsh_home_logical_bytes']/1024/1024,1)} MiB",'residual'),
      ('isolated root logical bytes incl cold npm cache',f"{kn['isolated_root_logical_bytes']} = **{round((kn['isolated_root_logical_bytes'] or 0)/1024/1024,1)} MiB**",f"{round(f55['isolated_root_logical_bytes']/1024/1024,1)} MiB",'residual'),
      ('node worker pids / simultaneous peak',f"{len(kn['node_worker_pids'])} / {kn['simultaneous_node_worker_peak_count']}",'1 / 1','no restart loop'),
      ('final-45-sample idle growth',f"{kn['final45_growth_kb']} KiB",f"{f55['final45_growth_kb']} KiB",'no meaningful leak signal' if abs(kn['final45_growth_kb'] or 0)<4096 else 'growth signal'),
    ]
    for a,b,c,d in rows: lines.append(f'| {a} | {b} | {c} | {d} |')
    peak=analysis['tree'].get('peak_processes') or []
    if peak:
        compstr=' + '.join(f"{p['class']} {p['rss_kb']} KiB" for p in peak)
        lines.append(f"\nPeak composition at `{analysis['tree'].get('peak_at')}`: {compstr} = {kn['tree_peak_kib']} KiB (`analysis.json`, `rss-samples.jsonl`).\n")
    lines.append('## Defects\n')
    for d in result['defects']:
        lines.append(f"### {d['id']} — {d['severity']} — fleet45 overlap: {d['fleet45_overlap']}\n")
        lines.append(d['title']+'\n')
        lines.append('Reproduction: '+d['reproduction']+'\n')
        lines.append('Evidence: '+', '.join(f'`{x}`' for x in d['evidence'])+'.\n')
    lines.append('## Non-defect confirmations\n')
    lines.append(f"- Accidental worker restart loop: {result['pass_fail']['accidental_worker_restart_loop']}; observed pids {kn['node_worker_pids']}, simultaneous peak {kn['simultaneous_node_worker_peak_count']}.")
    lines.append(f"- Idle leak signal in final 45 samples: {kn['final45_growth_kb']} KiB growth.")
    lines.append(f"- Process-tree cleanup: {result['pass_fail']['process_tree_cleanup']}; details in `launch-meta.json` and `post-cleanup-verification.txt` when present.")
    lines.append('- Candidate memory remediation remains present for bridge serialization: 32 MiB frame cap and sanitized plain-data projections (`node_worker.rs:44-50`, `276-301`, `5337-5395`). That does not fix the lane defects.\n')
    lines.append('## Pass/fail matrix\n')
    lines.append('| check | result |')
    lines.append('|---|---|')
    labels={'binary_freshness':'binary freshness and hash/mtime match','runtime_lock_serialization':'runtime lock serialization','exact_source_static_inspection':'exact-source static inspection','first_launch_payload_memory_spike':'first-launch payload memory spike','first_launch_payload_disk':'first-launch payload disk footprint','oracle_prepared_runtime_parity':'oracle prepared-runtime/system-node parity','payload_scoped_to_live_gpui_rows':'payload scoped only to live GPUI rows','steady_node_memory_attribution':'steady Node memory attribution','payload_report_stdout_transport':'payload report stdout transport','accidental_worker_restart_loop':'accidental worker restart loop','idle_leak_final45':'idle leak in final 45 samples','process_tree_cleanup':'process-tree cleanup','second_launch_cached_payload':'second-launch cached payload runtime behavior'}
    for k,label in labels.items(): lines.append(f"| {label} | {result['pass_fail'][k]} |")
    lines.append('\n## Oracle references\n')
    for r in result['oracle_refs']: lines.append(f'- `{r}`')
    lines.append('\nSee `static-oracle-comparison.md` for exact candidate file/line references and the fleet56/fleet45 delta.\n')
    (ART/'evidence.md').write_text('\n'.join(lines))

if __name__=='__main__': main()
