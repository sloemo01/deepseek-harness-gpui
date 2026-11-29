#!/usr/bin/env python3
import json
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/bash-jobs-lifecycle-residual')
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'
def load(name,default):
 p=ART/name
 return json.loads(p.read_text()) if p.exists() else default
def utc(): return datetime.now(timezone.utc).isoformat()
def main():
 defects=load('defects.json',[])
 matrix=load('matrix.json',{})
 binary=load('binary-verification.json',{})
 runtime=load('runtime-result.json',None)
 runtime_status='not-run'
 binary_built_at=''
 if runtime:
  runtime_status=runtime.get('status','unknown')
  if runtime.get('launch_time'):
   binary_built_at=(runtime.get('binary') or {}).get('built_at','')
 else:
  runtime_status='blocked-or-pending: serialized lock contention; no product process launched by this lane'
 manifest_built_at=(binary.get('manifest') or {}).get('built_at','')
 result={
  'lane':'bash-jobs-lifecycle-residual',
  'central_commit':COMMIT,
  'oracle_repo':'/Users/devin/repos/deepseek-harness',
  'oracle_head':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
  'generated_at':utc(),
  'status':'fail',
  'summary':'Exact-candidate static comparison is decisive: the production GPUI BrowserBackend command plane uses a fresh registry containing only a primitive foreground bash fallback, with no run_in_background and no job_output/job_list/job_kill. The central native shell/jobs implementation contains real fleet45 remediations, but it is not composed into production and still has direct residual defects in schema/ack text, job_output concurrency, waiter cleanup, error identity, spill projection, cwd projection, and managed environment facts. Production also lacks timeout promotion, process-group/graceful-tree termination, oracle spill behavior, cwd projection, and managed env collection.',
  'defect_count':len(defects),
  'defects':defects,
  'pass_fail_matrix':matrix,
  'runtime':{
   'status':runtime_status,
   'result_file':'runtime-result.json' if runtime else None,
   'manifest_path':'/Users/devin/dsh-fleet50-runtime/build-manifest.json',
   'manifest_present':bool(binary.get('manifest')),
   'binary_built_at':binary_built_at,
   'manifest_built_at':manifest_built_at,
   'binary_sha256_verified':all((binary.get('binaries') or {}).get(n,{}).get('sha256_matches') for n in ('dsh','dsh-gpui')) if binary.get('binaries') else False,
   'launch_time':(runtime or {}).get('launch_time'),
   'model_request_analysis':(runtime or {}).get('model_request_analysis'),
   'lock':(runtime or {}).get('runtime_lock'),
   'note':'No lock was stolen. If runtime-result.json is absent or blocked, static exact-commit production composition evidence remains independently decisive.'
  },
  'commands':'commands.log plus generate_static_evidence.py and runtime_probe.py',
  'artifacts':{
   'static_mechanical_checks':'static-mechanical-checks.json',
   'source_index':'source-index.json',
   'excerpts':'excerpts/',
   'binary_verification':'binary-verification.json',
   'runtime_polls':'runtime-polls.jsonl',
   'runtime_probe_script':'runtime_probe.py'
  }
 }
 (ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
 print(json.dumps({'status':result['status'],'defect_count':len(defects),'runtime_status':runtime_status,'binary_built_at':binary_built_at}))
if __name__=='__main__': main()
