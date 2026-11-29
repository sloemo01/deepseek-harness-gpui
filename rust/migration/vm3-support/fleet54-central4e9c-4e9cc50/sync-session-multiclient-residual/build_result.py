#!/usr/bin/env python3
import json,datetime,os
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/sync-session-multiclient-residual'
COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
def utc(): return datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
static=json.load(open(ART+'/static-results.json'))
manifest=json.load(open(ART+'/build-manifest.json'))
binver=json.load(open(ART+'/binary-verification.json'))
runtime_result=None
runtime_interp=None
if os.path.exists(ART+'/runtime-result.json'):
    runtime_result=json.load(open(ART+'/runtime-result.json'))
if os.path.exists(ART+'/runtime-interpretation.json'):
    runtime_interp=json.load(open(ART+'/runtime-interpretation.json'))
runtime_ran=bool(runtime_result and runtime_result.get('launch'))
if runtime_ran:
    runtime_status='completed' if runtime_result.get('status')=='completed' else 'launched-error'
    lock_status=open(ART+'/runtime-lock-status.txt').read() if os.path.exists(ART+'/runtime-lock-status.txt') else ''
    runtime={
      'status':runtime_status,
      'manifest_path':'/Users/devin/dsh-fleet54-runtime/build-manifest.json',
      'manifest_candidate_commit':manifest.get('candidate_commit'),
      'manifest_commit_exact':manifest.get('candidate_commit')==COMMIT,
      'manifest_built_at':manifest.get('built_at'),
      'binary_hashes_match_manifest':binver.get('all_match'),
      'binary_verified_at':binver.get('verified_at'),
      'launch_timestamp':(runtime_result.get('launch') or {}).get('launched_at',''),
      'host_ready_timestamp':(runtime_result.get('launch') or {}).get('ready_at',''),
      'finished_at':runtime_result.get('finished_at',''),
      'screenshot_timestamp':'',
      'lock':'/tmp/dsh54-runtime-lock acquired by this lane before launch; '+lock_status.strip().replace('\n','; '),
      'ui':'Carrier-level desktop Host multi-client probes were driven through the exact dsh binary. No GUI screenshot was applicable to these protocol/ownership probes.',
      'interpretation':runtime_interp or {}
    }
    binary_built_at=manifest.get('built_at','')
    runtime_sentence='Runtime launched under the lane-owned serialization lock; see runtime-result.json/runtime-interpretation.json.'
else:
    runtime={
      'status':'not-launched-static-decisive-lock-contended',
      'manifest_path':'/Users/devin/dsh-fleet54-runtime/build-manifest.json',
      'manifest_candidate_commit':manifest.get('candidate_commit'),
      'manifest_commit_exact':manifest.get('candidate_commit')==COMMIT,
      'manifest_built_at':manifest.get('built_at'),
      'binary_hashes_match_manifest':binver.get('all_match'),
      'binary_verified_at':binver.get('verified_at'),
      'launch_timestamp':'',
      'screenshot_timestamp':'',
      'lock':'/tmp/dsh54-runtime-lock was continuously owned by other fleet54 lanes during the measurement window; this lane queued an atomic mkdir probe and stopped it before acquisition. No product process tree was launched and no temp runtime directory remains. See runtime-lock-observations.json.',
      'ui':'No GUI/web runtime was driven. The three counted defects and the SMC-002 fix are deterministic exact-source validations; screenshot not applicable.'
    }
    binary_built_at=''
    runtime_sentence='Runtime was not launched because /tmp/dsh54-runtime-lock remained contended by other lanes; conclusions are exact-candidate static evidence, not copied fleet53 conclusions.'
summary=('fail: 3 residual defects at exact candidate 4e9cc501. Exact mechanical comparison shows the post-fleet53 projection identity isolation change fixes SMC-002: cold backend facades and live attachments now allocate from the same monotonic SessionProjectionRuntime token owner. SMC-001 duplicate follow publication, SMC-005/006 event repair/page access, SMC-007 title projection registration, and the normalization portion of SMC-008 remain fixed. Still residual: native session/follow has no supervised reconnect/failure notification and explicit restart is poisoned (SMC-003); native control reconnect can deadlock through clear -> mark_dirty -> project_list -> list_snapshot mutex reentry (SMC-004); shipped session/rename still bypasses SessionTitleService ownership/supersession even though that owner is composed (SMC-008). '+runtime_sentence)
res={
 'lane':'sync-session-multiclient-residual',
 'status':'fail',
 'summary':summary,
 'central_commit':COMMIT,
 'candidate_commit':COMMIT,
 'oracle_commit':static['oracle_commit'],
 'created_at':utc(),
 'artifact_dir':ART,
 'binary_built_at':binary_built_at,
 'defect_count':3,
 'runtime':runtime,
 'defects':[
  {
   'id':'SMC-003','fleet45_overlap':'residual-and-changed','severity':'major','status':'confirmed-static','surface':'native desktop session/follow reconnect',
   'title':'Native follow has no carrier-loss supervision/failure callback, and explicit restart is poisoned',
   'oracle':'packages/api/gateway/src/client/remote-stream.ts:34-69,98-115 reopens logical streams across physical carrier generations; journal-stream.ts:222-225 exposes restart; client/sessions/session.ts:755-763 wires the failure callback.',
   'candidate_evidence':[
    'rust/apps/dsh-gpui/src/main.rs:21368-21482 production startup constructs ClientSessions from native_session_remotes and starts NativeSessionControl; remote.rs:1816 installs NativeSessionEventStreamFactory, so the path is reachable after native agent-plane sharing.',
    'rust/apps/dsh-gpui/src/remote.rs:870-888 open spawns exactly one follow task; remote.rs:857-864 makes carrier disconnect the terminal task result.',
    'remote.rs:687,698,705 stores StreamFailureListener, but exact git grep for (self.failed) at 4e9cc501 returns no invocation.',
    'remote.rs:900-927 restart sends true on the immutable shared stop channel, creates then discards a fresh watch channel, does not abort/take the old task, and passes self.stop.subscribe() to the replacement; the replacement inherits stop=true.'
   ],
   'reproduction':'Open a native desktop session follow, drop/restart the Host websocket for session/follow, then commit events from web. No supervisor reopens the logical stream or invokes the failure callback. Invoking journal restart starts a replacement whose first incoming snapshot is discarded because the inherited stop token is already true.',
   'impact':'Native desktop silently stops receiving durable/session events while web clients continue; explicit recovery cannot consume a fresh opening snapshot.',
   'classification':'fleet45 residual; the restart-poisoning subbehavior remains a post-fleet45 regression within the same defect surface. remote.rs is byte-identical to fleet53 but reachability was rechecked at exact candidate.'
  },
  {
   'id':'SMC-004','fleet45_overlap':'residual','severity':'critical','status':'confirmed-static','surface':'native desktop session/control reconnect projection reset',
   'title':'Control reconnect still holds the non-reentrant manager mutex across synchronous projection-clear listeners',
   'oracle':'packages/api/session-controller/src/client/sessions/manager.ts:731-751 clears/reloads state in JavaScript without a non-reentrant mutex held across callbacks.',
   'candidate_evidence':[
    'rust/crates/api/session-controller/src/units/u003/manager.rs:880-900 handle_connected holds the state MutexGuard while calling store.clear at line 884.',
    'u003/projections.rs:222-243 clear synchronously invokes listeners after rows are removed.',
    'manager.rs:396-412 the projection-store listener calls manager.mark_dirty; manager.rs:150-162 mark_dirty synchronously invokes manager listeners.',
    'u003/service.rs:310-313 shipped ClientSessions subscribes project_list; service.rs:768-770 project_list calls manager.list_snapshot.',
    'manager.rs:717-731 list_snapshot rebuilds through build_list_snapshot after mark_dirty clears the cache; manager.rs:909-910 reenters the same non-reentrant state mutex.',
    'rust/apps/dsh-gpui/src/main.rs:21374-21377 starts this NativeSessionControl in production startup and main.rs:21477 retains it.'
   ],
   'reproduction':'Populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop call handle_connected. The first store.clear publishes synchronously; the shipped ClientSessions listener chain attempts manager-state reentry before the new baseline and deadlocks the control task.',
   'impact':'Desktop session control/projection synchronization can freeze permanently on reconnect while web clients continue.',
   'classification':'fleet45 residual; exact lock chain remains byte-identical to fleet53 and reachability was rechecked at exact candidate.'
  },
  {
   'id':'SMC-008','fleet45_overlap':'residual-but-partially-fixed','severity':'major','status':'confirmed-static','surface':'session/rename ownership and automatic-title supersession',
   'title':'session/rename is normalized but still bypasses the composed session-title service owner',
   'oracle':'packages/api/session-controller/src/commands.ts:197-221 delegates rename to sessionTitle; packages/session/session-title/src/index.ts:410-429 verifies exact live-session ownership, normalizes, supersedes in-flight automatic generation, and appends through the owner; normalize.ts:21-31,53-61 defines normalization.',
   'candidate_evidence':[
    'rust/apps/web/src/backend.rs:5463-5470 binds the shipped Remote endpoint directly to backend.session_rename.',
    'backend.rs:4343-4374 normalizes and directly append_events; it never uses ServiceTitleFacade or SessionTitleService.',
    'The composed owner is active: backend.rs:2592-2600 constructs ServiceTitleFacade and backend.rs:2621-2635 passes Some(titles) into command_plane_services; title_plane.rs:510-557 registers the first-prompt provider and attaches title drivers to live agents.',
    'rust/crates/api/session-controller/src/units/u002/commands.rs:397-415 delegates through titles.rename; title_plane.rs:559-595 implements that facade using SessionTitleService.rename.',
    'SessionTitleService.rename at rust/crates/session/session-title/src/units/u037c/mod.rs:432-458 checks live ownership and calls supersede; supersede aborts active provider work at mod.rs:582-600. The direct Host path performs neither.'
   ],
   'reproduction':'Start automatic provider title generation for a first prompt, then rename the session while generation is in flight through session/rename. Because the shipped endpoint appends directly instead of calling SessionTitleService.rename, the active provider revision is not aborted or made stale and may append its generated title after the user-pinned rename.',
   'impact':'A user-pinned title can be overwritten by stale automatic generation; rename ownership semantics differ between web/desktop Host and the oracle command plane.',
   'classification':'fleet45 residual; raw control/unicode normalization is fixed, owner/supersession bypass remains.'
  }
 ],
 'fixed_or_passing_scope':[
  {'id':'SMC-001','verdict':'fixed-static','evidence':'backend.rs:2928-2988 object-guarded live observer; 3163-3228 no manual echo of provisional inputs; 4566-4598 subscription before opening read; 4670-4745 lagged broadcast fails the stream.'},
  {'id':'SMC-002','verdict':'fixed-static-changed-at-4e9cc501','evidence':'integration.rs:194-195 exposes one registry-wide allocate_facade_token; live attach uses it at integration.rs:265; BrowserBackend cold facades use it at backend.rs:2792. The fleet53 independent backend AtomicU64 counter is removed, and backend.rs:8102-8148 contains a regression test for cold catalog projections not shadowing live title updates.'},
  {'id':'SMC-005','verdict':'fixed-static','evidence':'remote.rs:1678-1740 reconnecting control generation; handle_connected before baseline; unified mux carrier path.'},
  {'id':'SMC-006','verdict':'fixed-static','evidence':'backend.rs:5483-5490 registers unary session/events; remote.rs:725-746 native pager consumes it.'},
  {'id':'SMC-007','verdict':'fixed-static','evidence':'integration.rs ready units include title; title_plane.rs:498-509 registers title and titleInput in Host composition.'},
  {'id':'SMC-008 normalization subcheck','verdict':'fixed-static','evidence':'backend.rs:4343-4374 calls normalize_session_title with the shipped 80-byte budget and rejects empty visible titles.'}
 ],
 'pass_fail_matrix':[
  {'probe':'binary freshness / exact candidate','result':'pass','evidence':'manifest candidate exact; sha256 and size match for dsh and dsh-gpui in binary-verification.json/build-manifest.json'},
  {'probe':'serialized runtime lock','result':'pass' if runtime_ran else 'blocked/not acquired','evidence':'runtime-lock-status.txt' if runtime_ran else 'runtime-lock-observations.json; probe stopped before acquisition, no product process launched'},
  {'probe':'runtime multi-client probes','result':'see runtime-interpretation.json' if runtime_ran else 'not run','evidence':'exact fresh binary used under lock' if runtime_ran else 'lock contention; no stale binary used'},
  {'probe':'follow exactly-once publication','result':'pass statically','evidence':'single authoritative observer publication and lag failure in exact candidate source'},
  {'probe':'ordinary same-process projection labels','result':'pass statically','evidence':'live reverse lookup plus shared token allocation; no independent numeric spaces'},
  {'probe':'cold/live projection ownership after restart','result':'pass statically' + ('/runtime confirmed' if runtime_ran and runtime_interp and runtime_interp.get('cold_projection_collision',{}).get('correct_b_workingDirectory') else ''),'evidence':'backend cold facades and live attachments allocate through one monotonic owner; independent fleet53 counter removed'},
  {'probe':'title/titleInput registration','result':'pass statically','evidence':'install_title_plane registers both definitions'},
  {'probe':'rename normalization','result':'pass statically','evidence':'shipped Host calls normalize_session_title'},
  {'probe':'rename owner supersession','result':'fail','evidence':'shipped endpoint bypasses SessionTitleService.rename/supersede despite composed owner'},
  {'probe':'native follow reconnect supervision/restart','result':'fail','evidence':'single terminal task, no failure callback, poisoned restart stop channel'},
  {'probe':'native control reconnect projection clear','result':'fail','evidence':'non-reentrant mutex reentry chain through synchronous listeners'}
 ],
 'artifact_index':{
  'static-results.json':'machine-readable exact-candidate facts, fleet53 blob comparison, oracle anchors, corrected verdicts',
  'candidate-static-excerpts.txt':'line-numbered git-show excerpts at exact candidate, including production reachability and the candidate regression test',
  'oracle-excerpts.txt':'line-numbered TypeScript oracle comparison excerpts at oracle commit 4b399c39',
  'fleet53-to-candidate-implicated.diff':'exact diff over implicated files used to avoid blind copying; shows shared token allocator and no remote/manager/title-owner repair',
  'binary-verification.json':'machine-readable sha256/size/mtime comparison against build-manifest.json',
  'binary-verification.txt':'human-readable binary freshness verification',
  'runtime-lock-observations.json':'serialization evidence if runtime was not acquired',
  'runtime_validate.py':'exact runtime probe prepared for fresh binary, including restart cold/live collision probe',
  'run_runtime_locked.py':'atomic mkdir lock owner script; never removes another owner',
  'commands.txt':'commands used',
  'candidate-commit.txt':'exact commit object id/date/subject used for all git show static reads'
 }
}
if runtime_ran:
    res['artifact_index']['runtime-result.json']='raw carrier-level runtime probe output'
    res['artifact_index']['runtime-interpretation.json']='machine interpretation of runtime probe'
    res['artifact_index']['runtime-lock-status.txt']='lock acquisition/release timestamps'
json.dump(res,open(ART+'/result.json','w'),indent=2)
print(json.dumps({'status':res['status'],'defect_count':res['defect_count'],'runtime_ran':runtime_ran,'created_at':res['created_at']},indent=2))
