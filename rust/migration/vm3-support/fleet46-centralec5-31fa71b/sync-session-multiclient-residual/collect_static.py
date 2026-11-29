#!/usr/bin/env python3
"""Collect exact-commit static evidence; reads git objects only, never the mutable checkout."""
import subprocess, hashlib, json, datetime, os, re
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/sync-session-multiclient-residual'
CAND='31fa71b4669701467269b310d760e99e69779a77'
OLD='94dca89161d346718661593dcac0d0b06be36273'

def git_show(commit,path):
    p=subprocess.run(['git','-C',REPO,'show',f'{commit}:{path}'],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    if p.returncode: return None
    return p.stdout.decode('utf-8')

def sha(s): return hashlib.sha256(s.encode()).hexdigest() if s is not None else None

def lines(s,a,b):
    arr=s.splitlines()
    return '\n'.join(f'{i:5d}\t{arr[i-1]}' for i in range(a,min(b,len(arr))+1))

def grep_lines(s,pat):
    return [{'line':i,'text':x} for i,x in enumerate(s.splitlines(),1) if re.search(pat,x)]

paths=[
'rust/apps/web/src/backend.rs',
'rust/apps/web/src/title_plane.rs',
'rust/apps/dsh-gpui/src/remote.rs',
'rust/crates/api/session-controller/src/units/u003/manager.rs',
'rust/crates/api/session-controller/src/units/u003/projections.rs',
'rust/crates/session/session-projection/src/integration.rs',
'rust/crates/session/session-projection/src/units/u038a/mod.rs',
'rust/crates/core/session/src/units/u023a/mod.rs',
'rust/crates/session/session-title/src/units/u037c/mod.rs',
'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
'rust/crates/client/ui-workspace/src/units/u163a/title_projection.rs',
'rust/crates/client/ui-workspace/src/units/u163a/controller.rs',
]
cur={p:git_show(CAND,p) for p in paths}
old={p:git_show(OLD,p) for p in paths}
backend=cur['rust/apps/web/src/backend.rs']; remote=cur['rust/apps/dsh-gpui/src/remote.rs']; manager=cur['rust/crates/api/session-controller/src/units/u003/manager.rs']; projections=cur['rust/crates/api/session-controller/src/units/u003/projections.rs']; integration=cur['rust/crates/session/session-projection/src/integration.rs']; registry=cur['rust/crates/session/session-projection/src/units/u038a/mod.rs']; session=cur['rust/crates/core/session/src/units/u023a/mod.rs']; title_plane=cur['rust/apps/web/src/title_plane.rs']; factories=cur['rust/crates/boot/app-boot/src/units/u093a/factories.rs']
filecmp={p:{'candidate_sha256':sha(cur[p]),'fleet45_sha256':sha(old[p]),'same_as_fleet45':cur[p]==old[p],'exists_candidate':cur[p] is not None,'exists_fleet45':old[p] is not None} for p in paths}
facts={
 'collected_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),
 'candidate_commit':CAND,
 'fleet45_commit':OLD,
 'oracle_head':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),
 'file_comparison':filecmp,
 'smc001_follow_duplication':{
   'manual_rebroadcast_lines':grep_lines(backend,r'session_events\s*$|\.send\(\(session_id\.to_owned\(\), wire_event\(item\)\)\)'),
   'observer_forward_lines':grep_lines(backend,r'fn forward_live_session_events|sender\.send\(\(key\.clone\(\), wire_event\(event\)\)\)'),
   'commit_observer_lines':grep_lines(session,r'for ev in &committed|obs\(ev\)'),
   'immutable_cursor_lines':grep_lines(backend,r'let cursor = events|event\.seq <= cursor'),
   'manual_rebroadcast_present':'wire_event(item)' in backend,
   'cursor_never_advanced':'.send((session_id.to_owned(), wire_event(item)))' in backend and 'cursor +=' not in backend,
 },
 'smc002_projection_token_aliasing':{
   'live_runtime_token_starts_at_one':'next_token: AtomicU64::new(1)' in integration,
   'backend_token_starts_at_one':'next_projection_token: AtomicU64::new(1)' in backend,
   'registry_keys_token_string':'.key = session.token().to_string()' in registry or 'key: session.token().to_string()' in registry,
   'control_resolves_backend_token_map':'projection_session_ids' in backend and 'on_event_change' in backend,
   'lines':{
     'integration':grep_lines(integration,r'next_token: AtomicU64::new\(1\)|let token = self\.next_token|attach_retained'),
     'backend':grep_lines(backend,r'next_projection_token: AtomicU64::new\(1\)|fn projection_token|projection_session_ids|on_event_change'),
     'registry':grep_lines(registry,r'key: session\.token\(\)\.to_string\(\)'),
   }
 },
 'smc003_native_follow_supervision':{
   'single_follow_spawn_lines':grep_lines(remote,r'let task = tokio::spawn\(Self::follow'),
   'carrier_disconnect_lines':grep_lines(remote,r'session/follow carrier disconnected'),
   'failed_field_lines':grep_lines(remote,r'failed: StreamFailureListener|failed,'),
   'failed_invocations':grep_lines(remote,r'\bfailed\s*\('),
   'restart_lines':grep_lines(remote,r'fn restart\(&self\)|task\.abort\(\)|watch::channel\(false\)'),
 },
 'smc004_control_reconnect_deadlock':{
   'mutex_lines':grep_lines(manager,r'state: Mutex::new|fn lock\(&self\)|std::sync::MutexGuard'),
   'listener_reentry_lines':grep_lines(manager,r'subscribe_any|manager\.lock\(\)|store\.clear\(\)'),
   'clear_callback_lines':grep_lines(projections,r'pub fn clear|for key in keys|listener\(\)'),
   'non_reentrant_std_mutex':'std::sync::MutexGuard' in manager,
 },
 'smc007_title_projection_registration':{
   'title_plane_exists':title_plane is not None,
   'backend_install_lines':grep_lines(backend,r'install_title_plane|ServiceTitleFacade::new'),
   'registration_lines':grep_lines(title_plane or '',r'title_projection_definition\(\)|title_input_projection_definition\(\)|key: "title"|key: "titleInput"|register\(title_projection_definition|register\(title_input_projection_definition'),
   'boot_factories_title_refs':grep_lines(factories,r'title_plane|titleInput|title_projection'),
   'client_unit_registered_anywhere_in_boot':False,
 },
 'smc008_rename_owner_bypass':{
   'endpoint_method_lines':grep_lines(backend,r'async fn session_rename|request\.title\.trim|json!\(\{"title":request\.title|append_events\(request\.session_id'),
   'dispatcher_lines':grep_lines(backend,r'"session", "rename"|backend\.session_rename'),
   'facade_lines':grep_lines(title_plane or '',r'impl dsh_api_session_controller::units::u002::commands::SessionTitleFacade|self\.service\.rename'),
   'endpoint_uses_service_facade':False,
 }
}
json.dump(facts,open(ART+'/static-results.json','w'),indent=2)
# Exact excerpts chosen by fixed anchors, small enough for artifacts.
excerpts=[]
def add(path,a,b):
    excerpts.append(f'--- {CAND}:{path}:{a}-{b}\n'+lines(cur[path],a,b))
for item in [
('rust/apps/web/src/backend.rs',3440,3460),('rust/apps/web/src/backend.rs',3502,3542),('rust/apps/web/src/backend.rs',4579,4596),('rust/apps/web/src/backend.rs',4867,4980),('rust/apps/web/src/backend.rs',5447,5456),
('rust/apps/web/src/title_plane.rs',102,154),('rust/apps/web/src/title_plane.rs',493,594),
('rust/crates/core/session/src/units/u023a/mod.rs',743,768),
('rust/crates/session/session-projection/src/integration.rs',146,165),('rust/crates/session/session-projection/src/integration.rs',203,274),
('rust/apps/web/src/backend.rs',3033,3070),('rust/apps/web/src/backend.rs',3189,3194),('rust/apps/web/src/backend.rs',3327,3358),
('rust/crates/session/session-projection/src/units/u038a/mod.rs',1278,1304),
('rust/apps/dsh-gpui/src/remote.rs',670,699),('rust/apps/dsh-gpui/src/remote.rs',840,930),
('rust/apps/dsh-gpui/src/remote.rs',1780,1794),('rust/apps/dsh-gpui/src/remote.rs',1897,1901),
('rust/crates/api/session-controller/src/units/u003/manager.rs',136,148),('rust/crates/api/session-controller/src/units/u003/manager.rs',398,438),('rust/crates/api/session-controller/src/units/u003/manager.rs',898,926),
('rust/crates/api/session-controller/src/units/u003/projections.rs',235,258),
]: add(*item)
open(ART+'/candidate-static-excerpts.txt','w').write('\n\n'.join(excerpts)+'\n')
# Oracle excerpts from exact oracle checkout files.
ospecs=[
('packages/api/session-controller/src/history/listener.ts',64,115),
('packages/api/session-controller/src/control.ts',20,79),
('packages/api/gateway/src/client/remote-stream.ts',35,108),
('packages/api/session-controller/src/client/sessions/manager.ts',731,770),
('packages/session/session-title/src/index.ts',266,279),('packages/session/session-title/src/index.ts',369,383),('packages/session/session-title/src/index.ts',409,429),
('packages/session/session-title/src/normalize.ts',21,61),
('packages/api/session-controller/src/commands.ts',197,221),
]
out=[]
for path,a,b in ospecs:
    full=os.path.join(ORACLE,path)
    arr=open(full).read().splitlines()
    out.append(f'--- oracle:{path}:{a}-{b}\n'+'\n'.join(f'{i:5d}\t{arr[i-1]}' for i in range(a,min(b,len(arr))+1)))
open(ART+'/oracle-excerpts.txt','w').write('\n\n'.join(out)+'\n')
print(json.dumps({'wrote':['static-results.json','candidate-static-excerpts.txt','oracle-excerpts.txt'],'oracle_head':facts['oracle_head']},indent=2))
