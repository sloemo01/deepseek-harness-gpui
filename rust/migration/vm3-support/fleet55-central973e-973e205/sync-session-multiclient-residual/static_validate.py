#!/usr/bin/env python3
"""Exact-candidate static validation for fleet55 sync-session-multiclient-residual.
Reads only git objects at the exact candidate commit; does not inspect mutable checkout content."""
import hashlib, json, os, subprocess
from datetime import datetime, timezone
COMMIT='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
PRIOR='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/sync-session-multiclient-residual'
def utc(): return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
def git(repo,*args): return subprocess.check_output(['git','-C',repo,*args],text=True)
def show(path,rev=COMMIT): return git(RUST,'show',rev+':'+path)
def lines(path,rev=COMMIT): return show(path,rev).splitlines()
def find(path,needle,rev=COMMIT): return [i+1 for i,x in enumerate(lines(path,rev)) if needle in x]
def exists(path,rev=COMMIT): return subprocess.run(['git','-C',RUST,'cat-file','-e',rev+':'+path],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def excerpt(path,ranges,rev=COMMIT):
    ls=lines(path,rev); out=[]
    for a,b in ranges:
        out.append(f'--- {path}:{a}-{b} at {rev}')
        out += [f'{i:5d}\t{ls[i-1]}' for i in range(a,min(b,len(ls))+1)]
    return '\n'.join(out)+'\n'
paths=[
'rust/apps/web/src/backend.rs','rust/apps/web/src/title_plane.rs','rust/apps/dsh-gpui/src/remote.rs','rust/apps/dsh-gpui/src/main.rs',
'rust/crates/api/session-controller/src/units/u003/manager.rs','rust/crates/api/session-controller/src/units/u003/projections.rs','rust/crates/api/session-controller/src/units/u003/service.rs',
'rust/crates/session/session-projection/src/integration.rs','rust/crates/session/session-projection/src/units/u038a/mod.rs',
'rust/crates/session/session-persistence/src/runtime.rs','rust/crates/session/session-title/src/units/u037c/mod.rs',
'rust/crates/api/session-controller/src/units/u002/commands.rs']
blobcmp={}
for p in paths:
    cur=show(p)
    old=show(p,PRIOR) if exists(p,PRIOR) else ''
    blobcmp[p]={'candidate_sha256':sha(cur),'fleet54_sha256':sha(old),'same_as_fleet54':cur==old,'candidate_lines':len(cur.splitlines()),'present_in_fleet54':exists(p,PRIOR)}
backend='rust/apps/web/src/backend.rs'; remote='rust/apps/dsh-gpui/src/remote.rs'; main='rust/apps/dsh-gpui/src/main.rs'; integration='rust/crates/session/session-projection/src/integration.rs'; registry='rust/crates/session/session-projection/src/units/u038a/mod.rs'; manager='rust/crates/api/session-controller/src/units/u003/manager.rs'; projections='rust/crates/api/session-controller/src/units/u003/projections.rs'; titleplane='rust/apps/web/src/title_plane.rs'; titlesvc='rust/crates/session/session-title/src/units/u037c/mod.rs'; commands='rust/crates/api/session-controller/src/units/u002/commands.rs'; service='rust/crates/api/session-controller/src/units/u003/service.rs'
facts={
 'follow_single_publication':{
  'forward_fn':find(backend,'fn forward_live_session_events'), 'observe_fn':find(backend,'fn observe_live_session'), 'object_guard':find(backend,'is_some_and(|(id, _)| *id == object_id)'), 'observer_send':find(backend,'sender.send((key.clone(), wire_event(event)))'),
  'no_manual_echo_comment':find(backend,"Do not echo the caller's provisional inputs"), 'subscription_before_read':find(backend,'let mut receiver = self.session_events.subscribe()'), 'lagged_error':find(backend,'session follow stream lagged')},
 'projection_tokens':{
  'shared_allocate_definition':find(integration,'pub fn allocate_facade_token'), 'shared_next_token_one':find(integration,'next_token: AtomicU64::new(1)'), 'live_attach_allocate':find(integration,'let token = self.allocate_facade_token();'),
  'backend_allocate_shared':find(backend,'let token = self.projections.allocate_facade_token();'), 'backend_independent_counter':find(backend,'next_projection_token: AtomicU64::new(1)'), 'reverse_lookup':find(integration,'pub fn session_id_for_token'),
  'control_reverse_lookup_prefers_live':find(backend,'.session_id_for_token(token)'), 'registry_key_token_string':find(registry,'key: session.token().to_string()'), 'regression_test':find(backend,'cold_catalog_projection_does_not_shadow_live_title_updates')},
 'title_projections':{
  'ready_units_title':find(integration,'title_definition(),'), 'title_plane_registers_title':find(titleplane,'register(title_projection_definition())'), 'title_plane_registers_title_input':find(titleplane,'register(title_input_projection_definition())'),
  'backend_composes_title_plane':find(backend,'install_title_plane'), 'backend_passes_titles_to_command_plane':find(backend,'Some(titles),')},
 'rename':{
  'host_direct_method':find(backend,'async fn session_rename'), 'host_uses_normalize_only':find(backend,'normalize_session_title(&request.title'), 'host_append_events':find(backend,'.append_events(request.session_id.as_str(), vec![item])'),
  'dispatcher_binds_direct_backend':find(backend,'backend.session_rename(request).await'), 'command_plane_delegates_service':find(commands,'titles.rename(&agent.id(), &request.title)'), 'service_supersede':find(titlesvc,'self.supersede(&session.id());'), 'service_liveness_check':find(titlesvc,'if !self.store.is_live(session)')},
 'native_follow':{
  'production_native_remotes':find(main,'remote::native_session_remotes(client.base_url(), client.cookie())'), 'production_client_sessions':find(main,'ClientSessions::new(remotes)'), 'production_control_start':find(main,'remote::NativeSessionControl::start('),
  'failed_field':find(remote,'failed: StreamFailureListener'), 'failed_invocations':find(remote,'(self.failed)'), 'single_follow_task':find(remote,'let task = tokio::spawn(Self::follow('), 'carrier_disconnect_terminal':find(remote,'session/follow carrier disconnected'),
  'restart_sets_stop_true':find(remote,'self.stop.send_replace(true)'), 'restart_reuses_same_stop':find(remote,'self.stop.subscribe(),'), 'restart_comment_shares_original_lifetime':find(remote,'shares the original lifetime')},
 'event_page_access':{
  'host_registers_session_events':find(backend,'register_unary(&mut dispatcher, "session", "events"'), 'native_namespace_calls_events':find(remote,'self.unary("session/events", "request", request).await'), 'native_follow_read_page':find(remote,'unary("session/events", "request", &request)')},
 'control_reconnect':{
  'reconnect_loop':find(remote,'session_control_generation(client.clone(), sessions.clone()).await'), 'handle_connected_before_baseline':find(remote,'sessions.handle_connected();'), 'manager_clear_under_state_guard':find(manager,'for store in state.projection_stores.values()'),
  'store_clear':find(projections,'pub fn clear(&self)'), 'store_clear_invokes_changed':find(projections,'self.changed(&key);'), 'mark_dirty_invokes_listeners':find(manager,'for listener in listeners'),
  'service_subscribes_project_list':find(service,'service.project_list();'), 'service_project_list_reads_snapshot':find(service,'let manager_snapshot = self.manager.list_snapshot()'), 'build_list_snapshot_reenters_state':find(manager,'fn build_list_snapshot')},
}
remote_text=show(remote); manager_text=show(manager); backend_text=show(backend); titleplane_text=show(titleplane)
start=backend_text.find('async fn session_rename'); end=backend_text.find('async fn session_select_model',start)
rename_body=backend_text[start:end]
derived={
 'failed_listener_never_invoked':'(self.failed)' not in remote_text,
 'follow_has_no_outer_reconnect_loop':'loop {' not in remote_text[remote_text.find('impl SessionEventStream for NativeSessionEventStream'):remote_text.find('pub struct NativeSessionEventStreamFactory')],
 'restart_reuses_poisoned_stop':remote_text.find('self.stop.send_replace(true)',remote_text.find('fn restart(&self)')) < remote_text.find('self.stop.subscribe(),',remote_text.find('fn restart(&self)')),
 'host_rename_never_calls_service':'titles.rename' not in rename_body and 'ServiceTitleFacade' not in rename_body and 'SessionTitleService' not in rename_body,
 'host_rename_direct_append':'append_events' in rename_body,
 'title_input_registered_in_host':'register(title_input_projection_definition())' in titleplane_text,
 'independent_token_allocators_both_start_one':bool(facts['projection_tokens']['shared_next_token_one'] and facts['projection_tokens']['backend_independent_counter']),
 'shared_token_allocator_for_live_and_cold':bool(facts['projection_tokens']['live_attach_allocate'] and facts['projection_tokens']['backend_allocate_shared']),
 'token_string_registry_key':bool(facts['projection_tokens']['registry_key_token_string']),
 'manager_mutex_reentry_chain_present':all(bool(facts['control_reconnect'][k]) for k in ['manager_clear_under_state_guard','store_clear_invokes_changed','mark_dirty_invokes_listeners','service_subscribes_project_list','service_project_list_reads_snapshot','build_list_snapshot_reenters_state']),
}
oracle={
 'commit':git(ORACLE,'rev-parse','HEAD').strip(),
 'remote_stream':'packages/api/gateway/src/client/remote-stream.ts:34-69 reopens logical streams across physical carrier generations; restart aborts current generation at lines 62-66',
 'client_sessions_failure_callback':'packages/api/session-controller/src/client/sessions/session.ts:755-763 wires stream failure callback',
 'client_manager':'packages/api/session-controller/src/client/sessions/manager.ts:731-751 clears/reloads state in JavaScript without a non-reentrant mutex held across callbacks',
 'commands_rename':'packages/api/session-controller/src/commands.ts:197-221 delegates rename to sessionTitle service',
 'session_title_rename':'packages/session/session-title/src/index.ts:410-429 verifies exact live-session ownership, normalizes, supersedes in-flight automatic generation, and appends through owner',
 'normalize':'packages/session/session-title/src/normalize.ts:21-31,53-61 defines control/unicode normalization and UTF-8 byte truncation',
 'web_controller':'packages/api/session-controller/src/web/controller.ts:47-76 opening subscription/read ordering'
}
verdicts={
 'SMC-001':{'verdict':'fixed-static','why':'single object-guarded live observer publishes authoritative committed envelopes; manual input echo is absent; opening subscription precedes opening read; lag fails stream'},
 'SMC-002':{'verdict':'fixed-static','why':'live attachments and cold backend facades allocate from the same monotonic SessionProjectionRuntime token owner; independent backend counter remains absent; regression test present'},
 'SMC-003':{'verdict':'residual-static','why':'native session/follow is one terminal carrier task with no failed-listener invocation and restart reuses the same stop channel after setting it true'},
 'SMC-004':{'verdict':'residual-static','why':'handle_connected holds the non-reentrant manager mutex across store.clear; synchronous projection listeners reach project_list/list_snapshot/build_list_snapshot, which reenters the same mutex'},
 'SMC-005':{'verdict':'fixed-static','why':'native session/control has an outer reconnecting generation and invokes handle_connected before consuming the opening baseline'},
 'SMC-006':{'verdict':'fixed-static','why':'shipped Host registers unary session/events and native pager consumes it for older pages'},
 'SMC-007':{'verdict':'fixed-static','why':'host composition registers title and titleInput projections and composes/passes the title owner'},
 'SMC-008':{'verdict':'residual-static','why':'normalization and invalid-title failure shape remain fixed, but shipped session/rename still directly appends and bypasses SessionTitleService ownership/liveness/supersede'}
}
out={'lane':'sync-session-multiclient-residual','created_at':utc(),'candidate_commit':COMMIT,'prior_fleet54_commit':PRIOR,'oracle_commit':oracle['commit'],'method':'git show exact candidate blobs; mutable parent checkout not used for source facts','blob_comparison_to_fleet54':blobcmp,'facts':facts,'derived':derived,'oracle':oracle,'verdicts':verdicts}
os.makedirs(ART,exist_ok=True)
with open(ART+'/static-results.json','w') as f: json.dump(out,f,indent=2,sort_keys=True)
text=''
text+=excerpt(backend,[(2535,2555),(2648,2708),(2938,2963),(3090,3125),(3378,3405),(4514,4548),(4738,4765),(4880,4915),(5728,5765),(8385,8442)])
text+=excerpt(integration,[(188,200),(244,270),(337,346)])
text+=excerpt(registry,[(1296,1306)])
text+=excerpt(remote,[(681,710),(849,930),(1678,1742),(1803,1818)])
text+=excerpt(main,[(21320,21342),(21445,21482)])
text+=excerpt(manager,[(148,163),(715,733),(879,912)])
text+=excerpt(projections,[(221,246)])
text+=excerpt(service,[(304,315),(766,771)])
text+=excerpt(titleplane,[(498,510),(559,596)])
text+=excerpt(titlesvc,[(429,459),(582,601)])
text+=excerpt(commands,[(397,416)])
with open(ART+'/candidate-static-excerpts.txt','w') as f: f.write(text)
print(json.dumps({'wrote':['static-results.json','candidate-static-excerpts.txt'],'derived':derived,'verdicts':verdicts},indent=2))
