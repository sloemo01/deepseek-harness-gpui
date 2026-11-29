#!/usr/bin/env python3
"""Exact-candidate static extractor for fleet51 sync-session-multiclient-residual.
Reads blobs with git show only; never uses the mutable checkout working tree as candidate source."""
import subprocess, json, hashlib, datetime, re, os
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/sync-session-multiclient-residual'
C='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
PREV='2af33fae601a4cfcadca2582fa313f4737286564'
FILES=[
'rust/crates/session/session-projection/src/integration.rs',
'rust/apps/web/src/backend.rs',
'rust/crates/session/session-projection/src/units/u038a/mod.rs',
'rust/apps/dsh-gpui/src/remote.rs',
'rust/crates/api/session-controller/src/units/u003/manager.rs',
'rust/crates/api/session-controller/src/units/u003/projections.rs',
'rust/crates/api/session-controller/src/units/u003/service.rs',
'rust/crates/api/session-controller/src/units/u002/commands.rs',
'rust/crates/session/session-title/src/units/u037c/mod.rs',
]
def sh(cmd,cwd=REPO):
 return subprocess.check_output(cmd,cwd=cwd,text=True)
def blob(commit,path):
 return subprocess.check_output(['git','show',f'{commit}:{path}'],cwd=REPO)
def lines(text):
 return text.decode().splitlines()
def find(ls,needle):
 return [i+1 for i,x in enumerate(ls) if needle in x]
def excerpt(ls,n,r=3):
 return '\n'.join(f'{i+1}: {ls[i]}' for i in range(max(0,n-1-r),min(len(ls),n+r)))
def count_regex(text,pat):
 return len(re.findall(pat,text.decode()))
data={'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'candidate_commit':C,'previous_fleet50_commit':PREV,'oracle_commit':sh(['git','rev-parse','HEAD'],cwd=ORACLE).strip(),'candidate_subject':sh(['git','show','--no-patch','--format=%s',C]).strip(),'files':{},'facts':{}}
src={}
for f in FILES:
 b=blob(C,f); src[f]=b
 try: pb=blob(PREV,f); prev_sha=hashlib.sha256(pb).hexdigest(); same=pb==b
 except Exception: prev_sha=None; same=None
 data['files'][f]={'candidate_sha256':hashlib.sha256(b).hexdigest(),'fleet50_sha256':prev_sha,'byte_identical_to_fleet50':same,'line_count':len(b.splitlines())}
L={f:lines(b) for f,b in src.items()}
# Projection ownership/token facts.
f='rust/crates/session/session-projection/src/integration.rs'; ls=L[f]
data['facts']['projection_live_allocator']={
 'initializes_next_token_at_1_lines':find(ls,'next_token: AtomicU64::new(1)'),
 'fetch_add_lines':find(ls,'self.next_token.fetch_add(1'),
 'facade_of_lines':find(ls,'pub fn facade_of'),
 'session_id_for_token_lines':find(ls,'pub fn session_id_for_token'),
 'title_definition_registered_in_ready_units_lines':find(ls,'title_definition(),')}
f='rust/apps/web/src/backend.rs'; ls=L[f]
data['facts']['projection_backend_allocator']={
 'initializes_next_projection_token_at_1_lines':find(ls,'next_projection_token: AtomicU64::new(1)'),
 'stable_token_map_lines':find(ls,'if let Some(token) = tokens.get(session_id)'),
 'fetch_add_lines':find(ls,'self.next_projection_token.fetch_add(1'),
 'prefers_live_facade_lines':find(ls,'if let Some(facade) = self.projections.facade_of(&id)'),
 'cold_facade_fallback_lines':find(ls,'let facade = self.projection_facade(session_id, header, events);'),
 'session_rename_function_lines':find(ls,'async fn session_rename'),
 'direct_append_lines':find(ls,'.append_events(request.session_id.as_str(), vec![item])'),
 'endpoint_registration_lines':find(ls,'backend.session_rename(request).await')}
f='rust/crates/session/session-projection/src/units/u038a/mod.rs'; ls=L[f]
data['facts']['projection_registry_key']={
 'token_only_key_lines':find(ls,'key: session.token().to_string()'),
 'parse_integer_key_lines':find(ls,'.parse::<u64>()')}
# Native follow supervision facts.
f='rust/apps/dsh-gpui/src/remote.rs'; ls=L[f]; txt=src[f].decode()
data['facts']['native_follow']={
 'failed_field_lines':find(ls,'failed: StreamFailureListener'),
 'failed_constructor_lines':find(ls,'NativeSessionEventStream::new(self.client.clone(), address, publish, failed)'),
 'self_failed_invocation_count':len(re.findall(r'self\.failed\s*\(',txt)),
 'open_spawn_lines':find(ls,'let task = tokio::spawn(Self::follow('),
 'carrier_disconnect_lines':find(ls,'session/follow carrier disconnected'),
 'restart_lines':find(ls,'fn restart(&self)'),
 'restart_marks_existing_stop_true_lines':find(ls,'self.stop.send_replace(true);'),
 'restart_reuses_existing_stop_subscription_lines':find(ls,'self.stop.subscribe(),'),
 'control_generation_loop_lines':find(ls,'session_control_generation(client.clone(), sessions.clone()).await'),
 'control_handle_connected_before_baseline_lines':find(ls,'sessions.handle_connected();')}
# Native control reconnect/deadlock chain.
f='rust/crates/api/session-controller/src/units/u003/manager.rs'; ls=L[f]
data['facts']['native_control_reconnect']={
 'plain_mutex_lock_helper_lines':find(ls,'self.state.lock().expect("session manager lock poisoned")'),
 'projection_store_listener_lines':find(ls,'let subscription = store.subscribe_any'),
 'listener_manager_lock_lines':find(ls,'manager.lock().sessions.get(&watched)'),
 'listener_mark_dirty_lines':find(ls,'manager.mark_dirty();'),
 'mark_dirty_lines':find(ls,'fn mark_dirty(&self)'),
 'handle_connected_lines':find(ls,'pub fn handle_connected'),
 'handle_connected_store_clear_lines':find(ls,'store.clear();'),
 'list_snapshot_lines':find(ls,'pub fn list_snapshot'),
 'list_snapshot_build_lines':find(ls,'let snapshot = self.build_list_snapshot();'),
 'build_list_snapshot_lock_lines':find(ls,'let state = self.lock();')}
f='rust/crates/api/session-controller/src/units/u003/projections.rs'; ls=L[f]
data['facts']['projection_store_clear']={'clear_lines':find(ls,'pub fn clear(&self)'),'synchronous_listener_call_lines':find(ls,'listener();')}
f='rust/crates/api/session-controller/src/units/u003/service.rs'; ls=L[f]
data['facts']['client_service_invalidation']={'manager_subscribe_lines':find(ls,'this.manager.subscribe'),'project_list_lines':find(ls,'fn project_list'),'manager_list_snapshot_lines':find(ls,'self.manager.list_snapshot()')}
# Rename ownership.
f='rust/crates/api/session-controller/src/units/u002/commands.rs'; ls=L[f]
data['facts']['command_plane_rename']={'rename_lines':find(ls,'pub async fn rename'),'delegates_titles_rename_lines':find(ls,'titles.rename(&agent.id(), &request.title)')}
f='rust/crates/session/session-title/src/units/u037c/mod.rs'; ls=L[f]
data['facts']['session_title_owner']={'rename_lines':find(ls,'pub fn rename('),'supersede_lines':find(ls,'self.supersede(&session.id());'),'append_title_lines':find(ls,'session.append_title(SessionTitleEventData')}
# Derived booleans used in final verdict.
data['derived']={
 'independent_live_and_backend_numeric_token_spaces':bool(data['facts']['projection_live_allocator']['initializes_next_token_at_1_lines'] and data['facts']['projection_backend_allocator']['initializes_next_projection_token_at_1_lines']),
 'registry_keys_only_numeric_token':bool(data['facts']['projection_registry_key']['token_only_key_lines']),
 'native_failed_listener_never_invoked':data['facts']['native_follow']['self_failed_invocation_count']==0,
 'restart_uses_already_true_stop_channel':bool(data['facts']['native_follow']['restart_marks_existing_stop_true_lines'] and data['facts']['native_follow']['restart_reuses_existing_stop_subscription_lines']),
 'control_clear_invokes_synchronous_listeners_while_manager_lockHeld':bool(data['facts']['native_control_reconnect']['handle_connected_store_clear_lines'] and data['facts']['projection_store_clear']['synchronous_listener_call_lines']),
 'backend_rename_bypasses_title_service':bool(data['facts']['projection_backend_allocator']['direct_append_lines'] and data['facts']['command_plane_rename']['delegates_titles_rename_lines'] and data['facts']['session_title_owner']['supersede_lines']),
}
with open(ART+'/static-results.json','w') as out: json.dump(data,out,indent=2)
print(json.dumps({'oracle_commit':data['oracle_commit'],'derived':data['derived'],'files':{k:v['byte_identical_to_fleet50'] for k,v in data['files'].items()}},indent=2))
