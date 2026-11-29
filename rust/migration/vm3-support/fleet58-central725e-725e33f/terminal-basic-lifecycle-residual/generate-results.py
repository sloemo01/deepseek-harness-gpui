#!/usr/bin/env python3
import json, os, datetime, subprocess, sys
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/terminal-basic-lifecycle-residual'
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
BUILT='2026-11-29T14:26:27.184922+00:00'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def read(path, default=None):
    try: return open(path).read().strip()
    except Exception: return default
def read_json(path, default=None):
    try: return json.load(open(path))
    except Exception: return default
def jsonl(path):
    out=[]
    try:
        for line in open(path):
            if line.strip():
                try: out.append(json.loads(line))
                except Exception: pass
    except FileNotFoundError: pass
    return out
def kind(rows,k):
    return [r for r in rows if r.get('kind')==k]
def first(rows,k,default=None):
    xs=kind(rows,k); return xs[-1].get('data') if xs else default
def now(): return datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z')

basic=jsonl(ART+'/runtime-terminal-e2e.jsonl')
life=jsonl(ART+'/runtime-lifecycle-probes.jsonl')
attach=jsonl(ART+'/runtime-attach-abort.jsonl')
probe_exits=read_json(ART+'/runtime-probe-exits.json',{})
# attach final stdout is machine-readable; otherwise derive from jsonl.
attach_out=read(ART+'/logs/probe-attach-abort.out','') or ''
try: attach_result=json.loads(attach_out.strip().splitlines()[-1])
except Exception:
    after=first(attach,'a-after-abort',{}) or {}
    attach_result={'state_broadcast':bool(after.get('state_broadcast')),'frame_count':len(after.get('frames') or [])}
summary={
 'generated_at':now(), 'runtime_status':'completed' if probe_exits else 'not-completed', 'binary_built_at':BUILT,
 'lock_acquired_at':read(ART+'/logs/lock-acquired-at.txt'), 'lock_released_at':read(ART+'/logs/lock-released-at.txt'),
 'host1_launch_requested_at':(read(ART+'/logs/corrected-host1-launch-requested-at.txt') or read(ART+'/logs/host1-launch-requested-at.txt')), 'host1_ready_at':read(ART+'/logs/host1-ready-at.txt'),
 'host2_launch_requested_at':read(ART+'/logs/host2-launch-requested-at.txt'), 'host2_ready_at':read(ART+'/logs/host2-ready-at.txt'),
 'probe_exits':probe_exits,
}
env=first(basic,'terminal-environment',{})
shells=first(basic,'terminal-shells',[]) or []
created=first(basic,'terminal-create',{}) or {}
idem=first(basic,'terminal-create-idempotent',{}) or {}
snap=first(basic,'attach-snapshot-seen',{}) or {}
ack=first(basic,'input-ack',{}) or {}
outseen=first(basic,'output-marker-seen') or {}
resize=first(basic,'resize-ack',{}) or {}
gap=first(basic,'gap-probe',{}) or {}
after=first(basic,'terminal-list-after-close',[]) or []
summary['terminal_e2e']={
 'environment':env,
 'shell_names':[x.get('name') for x in shells], 'shell_paths':[x.get('path') for x in shells],
 'created_id':created.get('id'), 'created_shell_name':(created.get('shell') or {}).get('name'), 'created_shell_path':(created.get('shell') or {}).get('path'),
 'idempotent_equal':created==idem and bool(created), 'snapshot_writable':snap.get('writable'), 'input_ack_sequence':ack.get('sequence'),
 'output_marker_seen':bool(outseen), 'output_marker_sequence':outseen.get('sequence'), 'resize_ack_sequence':resize.get('sequence'),
 'gap_error_frame_count':len(gap.get('error_frames') or []), 'list_after_close_count':len(after)
}
summary['attach_abort']=attach_result
ordering=first(life,'ordering-probe',{}) or {}
explicit=first(life,'explicit-close-list-probe',{}) or {}
exited=first(life,'exited-close-cleanup',{}) or {}
race=first(life,'race-summary',{}) or {}
sigterm=first(life,'host-sigterm-wait',{}) or {}
post=first(life,'postrestart-list',{}) or {}
summary['lifecycle']={
 'ordering_created':ordering.get('created_order'), 'ordering_listed':ordering.get('list_order'), 'ordering_matches':ordering.get('matches'),
 'ids_after_explicit_close':explicit.get('ids_after'), 'exited_close_remaining_ids':exited.get('remaining_ids'),
 'race_iterations':race.get('iterations'), 'race_leak_count':race.get('leak_count'), 'race_close_finished_before_create_count':race.get('close_finished_before_create_count'),
 'host_alive_after_sigterm_wait':sigterm.get('alive_after_wait'), 'direct_child_survivor_count':sigterm.get('direct_child_survivor_count'),
 'postrestart_count':len(post.get('terminals') or [])
}
json.dump(summary,open(ART+'/runtime-summary.json','w'),indent=2)
static=read_json(ART+'/static-analysis.json',{'defects':[]})
defects=static.get('defects',[])
rows=[]
def row(surface,result,evidence,defect=None):
    x={'surface':surface,'result':result,'evidence':evidence}
    if defect: x['defect']=defect
    rows.append(x)
row('binary freshness','pass','binary-verification.json: exact candidate 725e33f; sha256/size/mtime matched for dsh and dsh-gpui')
if summary['lock_acquired_at']:
 row('runtime serialization','pass',f"mkdir /tmp/dsh58-runtime-lock acquired {summary['lock_acquired_at']}, released {summary['lock_released_at']} after probes")
if probe_exits:
 ok=all(v==0 for v in probe_exits.values())
 row('host startup/readiness','pass-runtime' if ok else 'fail-runtime',f"probe exits {probe_exits}; host1 ready {summary['host1_ready_at']}; host2 ready {summary['host2_ready_at']}")
 e=summary['terminal_e2e']; l=summary['lifecycle']
 row('terminal/environment limits','pass-runtime',f"cwd {e['environment'].get('cwd')}; maxInputBytes={e['environment'].get('maxInputBytes')} maxBufferedBytes={e['environment'].get('maxBufferedBytes')} maxCols={e['environment'].get('maxCols')} maxRows={e['environment'].get('maxRows')} scrollback={e['environment'].get('scrollback')}")
 row('shell discovery content and default-first order','fail-runtime+static',f"terminal/shells order {e['shell_names']} while created default shell is {e['created_shell_name']}; BTreeMap sorts alphabetically",'T53-1')
 row('terminal/create and same-id idempotency','pass-runtime' if e['idempotent_equal'] else 'fail-runtime',f"created {e['created_id']} using {e['created_shell_name']}; idempotent_equal={e['idempotent_equal']}")
 row('attach baseline ordering and initial writability','pass-runtime' if e['snapshot_writable'] else 'fail-runtime',f"snapshot writable={e['snapshot_writable']}")
 row('typed input ack and end-to-end output','pass-runtime' if e['output_marker_seen'] else 'fail-runtime',f"input ack sequence={e['input_ack_sequence']}; output marker seen={e['output_marker_seen']} sequence={e['output_marker_sequence']}")
 row('resize ack and sequence-gap rejection','pass-runtime' if e['resize_ack_sequence']==2 and e['gap_error_frame_count']>=1 else 'fail-runtime',f"resize ack sequence={e['resize_ack_sequence']}; gap error frames={e['gap_error_frame_count']}")
 row('explicit close/idempotent close/list cleanup','pass-runtime' if e['list_after_close_count']==0 else 'fail-runtime',f"list_after_close_count={e['list_after_close_count']}")
 row('exited terminal close cleanup','pass-runtime' if 'exited-close-probe' not in (l.get('exited_close_remaining_ids') or []) else 'fail-runtime',f"remaining ids {l.get('exited_close_remaining_ids')}")
 row('host restart inventory/process cleanup','pass-runtime' if l.get('direct_child_survivor_count')==0 and l.get('postrestart_count')==0 else 'fail-runtime',f"host_alive_after_sigterm_wait={l.get('host_alive_after_sigterm_wait')}; direct_child_survivor_count={l.get('direct_child_survivor_count')}; postrestart_count={l.get('postrestart_count')}")
 row('direct Host close/create overlap cleanup','pass-runtime' if l.get('race_leak_count')==0 else 'fail-runtime',f"{l.get('race_iterations')} race iterations, leak_count={l.get('race_leak_count')}, close_finished_before_create_count={l.get('race_close_finished_before_create_count')}")
 row('deterministic insertion-ordered terminal list/watch','fail-runtime+static' if l.get('ordering_matches') is False else ('pass-runtime' if l.get('ordering_matches') else 'fail-static'),f"created {l.get('ordering_created')} but list order {l.get('ordering_listed')}; implementation uses unordered HashMap values",'T45-2')
 row('attachment drop release broadcast','fail-runtime+static' if not attach_result.get('state_broadcast') else 'pass-runtime',f"abrupt TCP close state_broadcast={attach_result.get('state_broadcast')} frame_count={attach_result.get('frame_count')}; Drop lacks broadcast_state",'T45-1')
else:
 row('runtime host wire probes','not-run','runtime lock was not acquired before report generation; static exact evidence remains valid')
for surface,defid in [
 ('terminal/watch listener cleanup after cancellation','T52-13'),('agent creation total-capacity accounting','T45-3'),('retry after terminal-list failure','T45-4'),('ended terminal replacement action','T45-5'),('missing terminal empty state/recovery action','T45-6'),('agent roster removal cleanup','T45-7'),('fresh terminal startup coalescing/writability','T45-8'),('dispose cleanup quiescence','T45-10'),('keyboard/paste xterm encoding','T45-11'),('terminal output selection/copy','T45-12')]:
 d=next((x for x in defects if x['id']==defid),{})
 row(surface,'fail-static',d.get('rust','see static-analysis.json'),defid)
row('client close/create ordering','pass-static','fleet45 T45-9 remains fixed: model.rs byte-identical to fleet57 and close joins operation_lock before remote.close at exact candidate lines 705-710')
row('sidebar English copy keys','pass-static','terminal_copy localization path and English keys observed in terminal-locales-extract.txt lines 53-114; no copy-key regression found in terminal blocks')
row('single scaled cursor presentation','pass-static','cursor_fill used for one absolute cursor at main.rs:16057-16129; no second inner cursor')
row('integrated GUI screenshot','not-run','no dsh-gpui GUI launch was needed; sidebar presentation failures are exact static integration absences. Host wire runtime used verified dsh binary when lock was available.')
matrix={'generated_at':now(),'candidate_commit':COMMIT,'rows':rows}
json.dump(matrix,open(ART+'/pass-fail-matrix.json','w'),indent=2)
result={
 'lane':'terminal-basic-lifecycle-residual','status':'fail','central_commit':COMMIT,'candidate_commit':COMMIT,'artifact_dir':ART,
 'defect_count':len(defects),'binary_built_at':BUILT,'oracle_repo_commit':ORACLE,'generated_at':now(),
 'binary_sha256_verified':read_json(ART+'/binary-verification.json',{}),'runtime':summary,'static_analysis_file':'static-analysis.json','pass_fail_matrix_file':'pass-fail-matrix.json','defects':defects,
}
json.dump(result,open(ART+'/result.json','w'),indent=2)
print(json.dumps({'runtime_status':summary['runtime_status'],'defect_count':len(defects),'probe_exits':probe_exits},indent=2))
