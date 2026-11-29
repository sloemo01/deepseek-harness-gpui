#!/usr/bin/env python3
"""Exact-candidate static validation for fleet54 sync-session-multiclient-residual."""
import hashlib,json,subprocess,os
from datetime import datetime,timezone
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
OLD='6839679c8d6163bd9a392e397c242a1b385b661f'
RUST='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/sync-session-multiclient-residual'
def utc(): return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
def git(repo,*args): return subprocess.check_output(['git','-C',repo,*args],text=True)
def show(path,rev=COMMIT): return git(RUST,'show',rev+':'+path)
def lines(path,rev=COMMIT): return show(path,rev).splitlines()
def find(path,needle,rev=COMMIT):
    return [i+1 for i,x in enumerate(lines(path,rev)) if needle in x]
def excerpt(path,ranges,rev=COMMIT):
    ls=lines(path,rev); out=[]
    for a,b in ranges:
        out.append(f'--- {path}:{a}-{b} at {rev}')
        out += [f'{i:5d}\t{ls[i-1]}' for i in range(a,min(b,len(ls))+1)]
    return '\n'.join(out)+'\n'
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def ocommit(): return git(ORACLE,'rev-parse','HEAD').strip()
paths=[
'rust/apps/web/src/backend.rs','rust/apps/web/src/title_plane.rs','rust/apps/dsh-gpui/src/remote.rs',
'rust/crates/api/session-controller/src/units/u003/manager.rs','rust/crates/api/session-controller/src/units/u003/projections.rs',
'rust/crates/session/session-projection/src/integration.rs','rust/crates/session/session-projection/src/units/u038a/mod.rs',
'rust/crates/session/session-persistence/src/runtime.rs','rust/crates/session/session-title/src/units/u037c/mod.rs',
'rust/crates/api/session-controller/src/units/u002/commands.rs']
blobcmp={}
def exists(path,rev=COMMIT):
    return subprocess.run(['git','-C',RUST,'cat-file','-e',rev+':'+path],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0
for p in paths:
    cur=show(p)
    old=show(p,OLD) if exists(p,OLD) else ''
    blobcmp[p]={'candidate_sha256':sha(cur),'fleet53_sha256':sha(old),'same_as_fleet53':cur==old,'candidate_lines':len(cur.splitlines()),'present_in_fleet53':exists(p,OLD)}
backend='rust/apps/web/src/backend.rs'; remote='rust/apps/dsh-gpui/src/remote.rs'; integration='rust/crates/session/session-projection/src/integration.rs'; registry='rust/crates/session/session-projection/src/units/u038a/mod.rs'; manager='rust/crates/api/session-controller/src/units/u003/manager.rs'; projections='rust/crates/api/session-controller/src/units/u003/projections.rs'; titleplane='rust/apps/web/src/title_plane.rs'; titlesvc='rust/crates/session/session-title/src/units/u037c/mod.rs'; commands='rust/crates/api/session-controller/src/units/u002/commands.rs'; service='rust/crates/api/session-controller/src/units/u003/service.rs'
facts={
 'follow_single_publication':{
  'observe_fn':find(backend,'fn forward_live_session_events'), 'object_guard':find(backend,'is_some_and(|(id, _)| *id == object_id)'),
  'observer_send':find(backend,'sender.send((key.clone(), wire_event(event)))'), 'no_manual_echo_comment':find(backend,'Do not echo the caller'),
  'lagged_error':find(backend,'session follow stream lagged'), 'subscription_before_read':find(backend,'let mut receiver = self.session_events.subscribe()'),
  'cursor_filter':find(backend,'event.seq <= cursor')},
 'projection_tokens':{
  'runtime_next_token_one':find(integration,'next_token: AtomicU64::new(1)'), 'backend_next_token_one':find(backend,'next_projection_token: AtomicU64::new(1)'),
  'registry_key_token_string':find(registry,'key: session.token().to_string()'), 'live_reverse_lookup':find(integration,'pub fn session_id_for_token'),
  'control_reverse_lookup_prefers_live':find(backend,'.session_id_for_token(token)'), 'backend_stable_token_allocate':find(backend,'fn projection_token'),
  'baseline_prefers_live_facade':find(backend,'if let Some(facade) = self.projections.facade_of(&id)')},
 'title_projections':{
  'ready_units_title':find(integration,'title_definition(),'), 'title_plane_registers_title':find(titleplane,'register(title_projection_definition())'),
  'title_plane_registers_title_input':find(titleplane,'register(title_input_projection_definition())'), 'title_key':find(titleplane,'key: "title".to_owned()'), 'title_input_key':find(titleplane,'key: "titleInput".to_owned()')},
 'rename':{
  'host_direct_method':find(backend,'async fn session_rename'), 'host_uses_normalize_only':find(backend,'normalize_session_title(&request.title'),
  'host_append_events':find(backend,'self.append_events(request.session_id.as_str(), vec![item])'), 'dispatcher_binds_direct_backend':find(backend,'backend.session_rename(request).await'),
  'command_plane_delegates_service':find(commands,'titles.rename(&agent.id(), &request.title)'), 'service_supersede':find(titlesvc,'self.supersede(&session.id());'),
  'service_liveness_check':find(titlesvc,'if !self.store.is_live(session)')},
 'native_follow':{
  'failed_field':find(remote,'failed: StreamFailureListener'), 'failed_invocations':find(remote,'(self.failed)'),
  'single_follow_task':find(remote,'let task = tokio::spawn(Self::follow('), 'carrier_disconnect_terminal':find(remote,'session/follow carrier disconnected'),
  'restart_sets_stop_true':find(remote,'self.stop.send_replace(true)'), 'restart_reuses_same_stop':find(remote,'self.stop.subscribe(),')},
 'control_reconnect':{
  'reconnect_loop':find(remote,'session_control_generation(client.clone(), sessions.clone()).await'), 'handle_connected_before_baseline':find(remote,'sessions.handle_connected();'),
  'manager_clear_under_state_guard':find(manager,'for store in state.projection_stores.values()'), 'store_clear_listeners_after_rows_removed':find(projections,'pub fn clear(&self)'),
  'mark_dirty_invokes_listeners':find(manager,'for listener in listeners'), 'service_project_list_reads_snapshot':find(service,'let manager_snapshot = self.manager.list_snapshot()'), 'service_subscribes_project_list':find(service,'service.project_list();'), 'list_snapshot_reenters_state':find(manager,'fn build_list_snapshot')},
}
# Additional machine-verifiable booleans.
remote_text=show(remote); manager_text=show(manager); backend_text=show(backend); titleplane_text=show(titleplane)
derived={
 'failed_listener_never_invoked':'(self.failed)' not in remote_text,
 'follow_has_no_outer_reconnect_loop':'loop {' not in remote_text[remote_text.find('impl SessionEventStream for NativeSessionEventStream'):remote_text.find('pub struct NativeSessionEventStreamFactory')],
 'restart_reuses_poisoned_stop':remote_text.find('self.stop.send_replace(true)') < remote_text.find('self.stop.subscribe(),',remote_text.find('fn restart(&self)')),
 'host_rename_never_calls_service':'titles.rename' not in backend_text[backend_text.find('async fn session_rename'):backend_text.find('async fn session_select_model')],
 'title_input_registered_in_host':'register(title_input_projection_definition())' in titleplane_text,
 'independent_token_allocators_both_start_one':bool(facts['projection_tokens']['runtime_next_token_one'] and facts['projection_tokens']['backend_next_token_one']),
 'token_string_registry_key':bool(facts['projection_tokens']['registry_key_token_string']),
}
# Oracle mechanical anchors (same oracle commit as fleet45).
oracle={
 'commit':ocommit(),
 'history_listener':'packages/api/session-controller/src/history/listener.ts:64-78,106-115',
 'web_controller':'packages/api/session-controller/src/web/controller.ts:47-76',
 'control':'packages/api/session-controller/src/control.ts:22-29,55-79',
 'remote_stream':'packages/api/gateway/src/client/remote-stream.ts:34-69',
 'client_manager':'packages/api/session-controller/src/client/sessions/manager.ts:731-766',
 'session_title':'packages/session/session-title/src/index.ts:266-279,369-380,410-429',
 'normalize':'packages/session/session-title/src/normalize.ts:21-31,53-61',
 'commands':'packages/api/session-controller/src/commands.ts:197-221'
}
verdicts={
 'SMC-001':{'verdict':'fixed-static','why':'single object-guarded live observer publishes authoritative committed envelopes; manual input echo removed; broadcast lag yields terminal error'},
 'SMC-002':{'verdict':'fixed-static-changed-at-4e9cc501','why':'the fleet53 independent BrowserBackend counter is removed; live attachments and cold backend facades allocate through the same SessionProjectionRuntime allocate_facade_token owner, so decimal registry keys cannot alias within the registry lifetime'},
 'SMC-003':{'verdict':'residual-static','why':'session/follow remains one task with terminal carrier disconnect and no failed-listener invocation; restart now reuses the same stop channel after setting it true'},
 'SMC-004':{'verdict':'residual-static','why':'handle_connected holds the non-reentrant manager state mutex across store.clear; clear synchronously reaches manager.mark_dirty, the shipped ClientSessions project_list listener, list_snapshot, and build_list_snapshot, which reenters the same mutex'},
 'SMC-007':{'verdict':'fixed-static','why':'host composition registers title and titleInput in install_title_plane; title is also included in ready units'},
 'SMC-008':{'verdict':'residual-static-changed','why':'normalization is now present, but shipped session/rename still bypasses SessionTitleService/SessionTitleFacade, so liveness ownership and supersede of automatic generation are not enforced'}
}
out={'lane':'sync-session-multiclient-residual','created_at':utc(),'candidate_commit':COMMIT,'oracle_commit':oracle['commit'],'method':'git show exact candidate blobs; no mutable parent source inspected','blob_comparison_to_fleet53':blobcmp,'facts':facts,'derived':derived,'oracle':oracle,'verdicts':verdicts}
os.makedirs(ART,exist_ok=True)
with open(ART+'/static-results.json','w') as f: json.dump(out,f,indent=2,sort_keys=True)
text=''
text+=excerpt(backend,[(2458,2503),(2776,2824),(2921,2947),(3156,3221),(3244,3258),(4325,4357),(4549,4579),(4655,4661),(4719,4722),(5444,5454)])
text+=excerpt(integration,[(166,181),(223,249),(259,276),(288,298),(323,345)])
text+=excerpt(registry,[(1278,1304),(1429,1459)])
text+=excerpt("rust/crates/session/session-persistence/src/runtime.rs",[(404,424),(593,624)])
text+=excerpt(remote,[(681,710),(749,765),(857,888),(900,927),(1678,1704),(1715,1737)])
text+=excerpt(manager,[(392,420),(879,907)])
text+=excerpt(projections,[(221,245)])
text+=excerpt(titleplane,[(498,509),(559,595)])
text+=excerpt(titlesvc,[(429,458)])
text+=excerpt(commands,[(397,415)])
text+=excerpt(service,[(309,320),(767,770)])
with open(ART+'/candidate-static-excerpts.txt','w') as f: f.write(text)
print(json.dumps({'wrote':['static-results.json','candidate-static-excerpts.txt'],'verdicts':verdicts},indent=2))

# Note: static-results.json was post-processed in this lane to add shared-token facts and correct the fleet53-template verdict text. candidate-static-excerpts.txt was regenerated with exact shifted line ranges; do not treat the initial static-validate.stdout template output as the final verdict.
