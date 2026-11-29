#!/usr/bin/env python3
"""Collect exact-commit static evidence; writes only small excerpts/JSON in this artifact directory."""
import subprocess, json, datetime, hashlib, os
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/sync-session-multiclient-residual'
REPO='/Users/devin/dsh-central-baea'
ORACLE='/Users/devin/repos/deepseek-harness'
CAND='c9ff5b7565c004d124b2c523119c712b01256938'
OLD='94dca89161d346718661593dcac0d0b06be36273'

def git(repo,*args):
 return subprocess.check_output(['git','-C',repo,*args],text=True)
def show(commit,path):
 return git(REPO,'show',f'{commit}:{path}')
def lines(commit,path): return show(commit,path).splitlines()
def blob(commit,path):
 exists=subprocess.run(['git','-C',REPO,'cat-file','-e',f'{commit}:{path}'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0
 if not exists: return None
 return git(REPO,'rev-parse',f'{commit}:{path}').strip()

def numbered(commit,path,start,end):
 ls=lines(commit,path)
 return ''.join(f'{i:5d}\t{ls[i-1]}\n' for i in range(start,min(end,len(ls))+1))

def oracle_numbered(path,start,end):
 with open(os.path.join(ORACLE,path)) as f: ls=f.read().splitlines()
 return ''.join(f'{i:5d}\t{ls[i-1]}\n' for i in range(start,min(end,len(ls))+1))

candidate_ranges=[
('rust/apps/web/src/backend.rs',2438,2479,'projection registration and reverse ownership publication'),
('rust/apps/web/src/backend.rs',2531,2546,'title plane composition'),
('rust/apps/web/src/backend.rs',2588,2602,'backend token allocator initialization'),
('rust/apps/web/src/backend.rs',2705,2755,'stable backend token and live-facade preference'),
('rust/apps/web/src/backend.rs',2850,2876,'single live observer per Session object'),
('rust/apps/web/src/backend.rs',3110,3152,'append path: no manual echo after committed observer publication'),
('rust/apps/web/src/backend.rs',3193,3223,'control stream baseline/live frames'),
('rust/apps/web/src/backend.rs',4253,4282,'rename direct normalize+append, bypassing command/title service'),
('rust/apps/web/src/backend.rs',4480,4660,'follow snapshot/cursor/live loop and lag handling'),
('rust/apps/web/src/backend.rs',5355,5366,'dispatcher binds rename directly to backend'),
('rust/crates/session/session-projection/src/integration.rs',55,90,'ready-unit title definition'),
('rust/crates/session/session-projection/src/integration.rs',230,247,'ready-unit registration list'),
('rust/crates/session/session-persistence/src/runtime.rs',588,622,'resume materializes session then attaches projections'),
('rust/crates/session/session-projection/src/integration.rs',168,188,'live token allocator initialization'),
('rust/crates/session/session-projection/src/integration.rs',255,348,'live token attachment, facade lookup, reverse token ownership'),
('rust/crates/session/session-projection/src/units/u038a/mod.rs',1278,1320,'registry compatibility keys cells by decimal token only'),
('rust/apps/web/src/title_plane.rs',100,160,'oracle-shaped title/titleInput projection definitions'),
('rust/apps/web/src/title_plane.rs',493,510,'title plane registers title and titleInput'),
('rust/apps/web/src/title_plane.rs',560,596,'service rename facade exists'),
('rust/apps/dsh-gpui/src/remote.rs',680,930,'native follow stream implementation'),
('rust/apps/dsh-gpui/src/remote.rs',1678,1805,'native reconnecting control stream'),
('rust/crates/api/session-controller/src/units/u003/manager.rs',145,163,'mark_dirty synchronous listener publication'),
('rust/crates/api/session-controller/src/units/u003/manager.rs',390,427,'projection-store any listener'),
('rust/crates/api/session-controller/src/units/u003/manager.rs',716,731,'list_snapshot enters manager state'),
('rust/crates/api/session-controller/src/units/u003/manager.rs',880,906,'handle_connected holds state lock while clearing stores'),
('rust/crates/api/session-controller/src/units/u003/manager.rs',907,925,'build_list_snapshot reenters the manager state mutex'),
('rust/crates/api/session-controller/src/units/u003/projections.rs',218,243,'clear synchronously invokes listeners'),
('rust/crates/api/session-controller/src/units/u003/service.rs',304,316,'ClientSessions manager subscription'),
('rust/crates/api/session-controller/src/units/u003/service.rs',767,770,'project_list reads manager list snapshot'),
('rust/crates/session/session-title/src/units/u037c/mod.rs',424,458,'service owner rename normalizes, supersedes, appends'),
('rust/crates/session/session-title/src/units/u037c/mod.rs',583,600,'supersede aborts active provider work'),
('rust/crates/session/session-title/src/units/u037c/mod.rs',612,690,'provider completion checks revision before append'),
('rust/crates/session/session-title/src/units/u037c/normalize.rs',175,190,'oracle normalization implementation'),
('rust/crates/core/session/src/units/u023a/mod.rs',743,766,'core append assigns seqs then publishes committed envelopes in order'),
]
oracle_ranges=[
('packages/api/session-controller/src/history/listener.ts',64,120,'oracle follow cursor advancement and skipped-seq failure'),
('packages/api/session-controller/src/control.ts',18,79,'oracle control publishes exact Session object identity'),
('packages/api/gateway/src/client/remote-stream.ts',37,125,'oracle reconnecting logical Remote stream'),
('packages/api/session-controller/src/client/sessions/manager.ts',731,751,'oracle handleConnected clears without a non-reentrant manager mutex'),
('packages/session/session-title/src/index.ts',266,279,'oracle title projection'),
('packages/session/session-title/src/index.ts',369,380,'oracle titleInput registration'),
('packages/session/session-title/src/index.ts',410,429,'oracle service rename exact live ownership, normalization, supersession'),
('packages/session/session-title/src/normalize.ts',21,61,'oracle normalize'),
('packages/api/session-controller/src/commands.ts',197,221,'oracle command plane delegates rename to sessionTitle'),
]
with open(ART+'/candidate-static-excerpts.txt','w') as f:
 f.write(f'candidate {CAND} extracted {datetime.datetime.now(datetime.timezone.utc).isoformat()}\n')
 for path,a,b,label in candidate_ranges:
  f.write(f'\n--- {label}: {path}:{a}-{b} ---\n')
  f.write(numbered(CAND,path,a,b))
with open(ART+'/oracle-excerpts.txt','w') as f:
 f.write('oracle checkout '+git(ORACLE,'rev-parse','HEAD').strip()+'\n')
 for path,a,b,label in oracle_ranges:
  f.write(f'\n--- {label}: {path}:{a}-{b} ---\n')
  f.write(oracle_numbered(path,a,b))
relevant=['rust/apps/web/src/backend.rs','rust/apps/dsh-gpui/src/remote.rs','rust/crates/api/session-controller/src/units/u003/manager.rs','rust/crates/api/session-controller/src/units/u003/projections.rs','rust/crates/api/session-controller/src/units/u003/service.rs','rust/crates/session/session-projection/src/integration.rs','rust/apps/web/src/title_plane.rs','rust/crates/session/session-title/src/units/u037c/mod.rs','rust/crates/session/session-title/src/units/u037c/normalize.rs']
diff={p:{'fleet45_blob':blob(OLD,p),'candidate_blob':blob(CAND,p),'unchanged_since_fleet45':blob(OLD,p)==blob(CAND,p)} for p in relevant}
# Mechanical exact-source facts; line anchors generated above.
facts={
 'follow_exactly_once':{
  'single_publication_path':'backend.rs:3146-3151 explicitly forbids caller-input echo; live observer is backend.rs:2861-2875; core append observers run committed envelopes in order at core/session u023a/mod.rs:753-763',
  'runtime_confirmation':'one rename produced one seq-0 event on each of two follow clients',
  'gap_policy':'broadcast overflow yields gateway/internal session follow stream lagged at backend.rs:4647-4650; committed observer publication is ordered and synchronous, so no silent skipped-seq producer path exists in this carrier design',
 },
 'projection_identity':{
  'stable_tokens':'backend.rs:2705-2722 stable per-session backend token, never reused across distinct sessions',
  'live_facade_preferred':'backend.rs:2739-2755 uses projections.facade_of before cold facade',
  'reverse_live_identity':'integration.rs:336-348 resolves live token back to SessionId; backend.rs:2459-2478 uses that before cold map',
  'runtime_confirmation':'prompt to A produced 6 correct-A and 0 wrong-B projection frames; rename produced correct-A title frames on both clients',
 },
 'native_follow_reconnect':{
  'single_task':'remote.rs:870-889 open spawns one task; restart at 900-928 only replaces it when explicitly invoked',
  'carrier_lost_terminal':'remote.rs:857-861 turns carrier disconnect into task error; no outer supervisor loop or failed-listener invocation exists',
  'failed_listener':'field stored remote.rs:687/698/705; exact grep has no invocation after construction',
 },
 'native_control_deadlock':{
  'lock_held_over_clear':'manager.rs:880-906 holds state guard while store.clear at 884',
  'clear_publishes_synchronously':'projections.rs:222-243 invokes listeners after rows clear',
  'listener_chain':'manager.rs:396-417 store any-listener calls manager.mark_dirty; manager.rs:150-162 synchronously invokes manager listeners; service.rs:310-315 ClientSubscriptions subscribe project_list; service.rs:768-770 calls manager.list_snapshot; manager.rs:717-731 build_list_snapshot reenters the same state mutex',
  'conclusion':'deadlock chain remains in shipped composition once any projection key exists',
 },
 'title_projection':{
  'registered':'backend.rs:2534-2538 installs title plane; title_plane.rs:503-508 registers title and titleInput',
  'runtime_confirmation':'rename emitted title projection frame on both control clients',
 },
 'rename_owner_bypass':{
  'normalization_fixed':'backend.rs:4253-4282 uses normalize_session_title and runtime returned oracle normalized evil title',
  'service_bypass_residual':'dispatcher backend.rs:5355-5366 still calls backend.session_rename; backend.rs:4253-4282 directly append_events instead of ServiceTitleFacade/SessionTitleService',
  'supersession_missing':'service rename at u037c/mod.rs:432-458 calls supersede; direct path does not, so active provider revision remains current and may append after user rename',
  'oracle':'commands.ts:197-221 delegates through sessionTitle; index.ts:410-429 checks exact live object, normalizes, supersedes, appends',
 },
}
out={'created_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'candidate_commit':CAND,'fleet45_commit':OLD,'oracle_commit':git(ORACLE,'rev-parse','HEAD').strip(),'mechanical_diff':diff,'facts':facts}
json.dump(out,open(ART+'/static-results.json','w'),indent=2)
print(json.dumps({'wrote':['candidate-static-excerpts.txt','oracle-excerpts.txt','static-results.json'],'oracle':out['oracle_commit']},indent=2))
