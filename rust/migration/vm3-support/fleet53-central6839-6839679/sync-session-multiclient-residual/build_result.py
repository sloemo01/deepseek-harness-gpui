#!/usr/bin/env python3
import json,datetime,os
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/sync-session-multiclient-residual'
def utc(): return datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
static=json.load(open(ART+'/static-results.json'))
manifest=json.load(open(ART+'/build-manifest.json'))
binary_text=open(ART+'/binary-verification.txt').read()
res={
 'lane':'sync-session-multiclient-residual',
 'status':'fail',
 'summary':'fail: 4 residual/changed defects at exact candidate 6839679c. Exact-source mechanical comparison shows fleet45 SMC-001 duplicate follow publication, SMC-007 title projection registration, and the normalization portion of SMC-008 are fixed; SMC-005/006 remain fixed statically. Still residual: independent cold/live numeric projection token spaces alias after restart (SMC-002), native session/follow lacks supervised reconnect/failure notification and explicit restart is poisoned (SMC-003), native control reconnect can deadlock through clear -> mark_dirty -> project_list -> list_snapshot mutex reentry (SMC-004), and shipped session/rename still bypasses SessionTitleService ownership/supersession (SMC-008). Runtime was not launched: /tmp/dsh53-runtime-lock stayed continuously owned by other lanes for the measurement window and the queued probe was stopped before acquisition; conclusions are exact-candidate static evidence, not copied fleet45/fleet52 conclusions.',
 'central_commit':'6839679c8d6163bd9a392e397c242a1b385b661f',
 'candidate_commit':'6839679c8d6163bd9a392e397c242a1b385b661f',
 'oracle_commit':static['oracle_commit'],
 'created_at':utc(),
 'artifact_dir':ART,
 'binary_built_at':'',
 'defect_count':4,
 'runtime':{
   'status':'not-launched-static-decisive-lock-contended',
   'manifest_path':'/Users/devin/dsh-fleet53-runtime/build-manifest.json',
   'manifest_candidate_commit':manifest.get('candidate_commit'),
   'manifest_commit_exact':manifest.get('candidate_commit')=='6839679c8d6163bd9a392e397c242a1b385b661f',
   'manifest_built_at':manifest.get('built_at'),
   'binary_hashes_match_manifest':('b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0' in binary_text and 'c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed' in binary_text),
   'binary_verified_at':'2026-11-29T11:02:02Z',
   'launch_timestamp':'', 'screenshot_timestamp':'',
   'lock':'/tmp/dsh53-runtime-lock never acquired by this lane; observations in runtime-lock-observations.json. Probe process stopped before acquisition; no product process tree was launched and no temp runtime directory exists.',
   'ui':'No GUI/web runtime was driven; native desktop and Host synchronization defects are deterministic exact-source validations. Screenshot not applicable.'
 },
 'defects':[
  {
   'id':'SMC-002','fleet45_overlap':'residual-changed','severity':'critical','status':'confirmed-static','surface':'projection ownership across cold backend facades and live attachments',
   'title':'Cold backend projection tokens and live attachment tokens still share one numeric identity space',
   'oracle':'packages/api/session-controller/src/control.ts:22-29,55-79 publishes projection changes with the exact Session object/id; oracle projection cells are object-owned rather than keyed by reusable integers.',
   'candidate_evidence':[
    'rust/crates/session/session-projection/src/integration.rs:181 initializes the live attachment allocator at 1 and integration.rs:260 fetch_adds it.',
    'rust/apps/web/src/backend.rs:2668 initializes the independent backend cold-facade allocator at 1; backend.rs:2780-2791 fetch_adds stable tokens only inside that backend map.',
    'rust/crates/session/session-projection/src/units/u038a/mod.rs:1298-1304 converts token() to a decimal string and uses it as the registry session key.',
    'rust/apps/web/src/backend.rs:2794-2806 constructs BackendProjectionSession with that backend token; backend.rs:3244-3258 uses it for non-activating session/projections reads.',
    'rust/crates/session/session-persistence/src/runtime.rs:593-624 resumes a session and line 619 attach_projections allocates a live token.',
    'backend.rs:2476-2502 resolves control labels live-first, but that does not disjoint or partition the underlying registry cell keys.'
   ],
   'reproduction':'Create sessions A and B, restart the Host against the same persistence root, activate/rename A first, then read session/projections for non-activated B. A receives live token 1 and B receives cold backend token 1; both facades key every projection cell as decimal "1", so B can read/share A projection state.',
   'impact':'After relaunch, cold session projection baselines and live control/list/title state can be assigned to or contaminated by the wrong session.',
   'classification':'fleet45 residual-changed: ordinary same-process control labels appear repaired by live reverse lookup and live-facade baselines, but the underlying independent numeric token-space ownership defect remains.'
  },
  {
   'id':'SMC-003','fleet45_overlap':'residual-and-changed','severity':'major','status':'confirmed-static','surface':'native desktop session/follow reconnect',
   'title':'Native follow has no carrier-loss supervision/failure callback, and explicit restart is poisoned',
   'oracle':'packages/api/gateway/src/client/remote-stream.ts:34-69,98-115 reopens logical streams across physical carrier generations; journal-stream.ts:222-225 exposes restart; client/sessions/session.ts:755-763 wires the failure callback.',
   'candidate_evidence':[
    'rust/apps/dsh-gpui/src/remote.rs:870-888 open spawns exactly one follow task; remote.rs:857-864 makes carrier disconnect the terminal task result.',
    'remote.rs:687,698,705 stores StreamFailureListener, but exact static grep finds no (self.failed) invocation.',
    'remote.rs:900-927 restart sends true on the immutable shared stop channel, discards the fresh watch channel it creates, does not abort/take the old task, and passes self.stop.subscribe() to the replacement; the replacement inherits stop=true.'
   ],
   'reproduction':'Open a native desktop session follow, drop/restart the Host websocket for session/follow, then commit events from web. No supervisor reopens the logical stream or invokes the failure callback. Invoking journal restart starts a replacement whose stop token is already true.',
   'impact':'Native desktop silently stops receiving durable/session events while web clients continue; explicit recovery cannot consume a fresh opening snapshot.',
   'classification':'fleet45 residual; the restart-poisoning subbehavior is a post-fleet45 regression within the same defect surface.'
  },
  {
   'id':'SMC-004','fleet45_overlap':'residual','severity':'critical','status':'confirmed-static','surface':'native desktop session/control reconnect projection reset',
   'title':'Control reconnect still holds the non-reentrant manager mutex across synchronous projection-clear listeners',
   'oracle':'packages/api/session-controller/src/client/sessions/manager.ts:731-751 clears/reloads state without holding a non-reentrant lock across callbacks.',
   'candidate_evidence':[
    'rust/crates/api/session-controller/src/units/u003/manager.rs:880-900 handle_connected holds the state MutexGuard while calling store.clear at line 884.',
    'u003/projections.rs:222-243 clear synchronously invokes listeners after rows are removed.',
    'manager.rs:396-412 the projection-store listener calls manager.mark_dirty; manager.rs:150-162 mark_dirty synchronously invokes manager listeners.',
    'u003/service.rs:310-313 ClientSessions subscribes project_list; service.rs:768-770 project_list calls manager.list_snapshot.',
    'manager.rs:717-731 list_snapshot rebuilds through build_list_snapshot; manager.rs:909-910 reenters the same non-reentrant state mutex.'
   ],
   'reproduction':'Populate at least one projection key in native desktop, drop the control websocket, and let the reconnect loop call handle_connected. The first store.clear publishes synchronously; the shipped ClientSessions listener chain attempts manager-state reentry before the new baseline and deadlocks the control task.',
   'impact':'Desktop session control/projection synchronization can freeze permanently on reconnect.',
   'classification':'fleet45 residual; exact lock chain remains, now mechanically traced through the always-installed ClientSessions projection listener.'
  },
  {
   'id':'SMC-008','fleet45_overlap':'residual-but-partially-fixed','severity':'major','status':'confirmed-static','surface':'session/rename ownership and automatic-title supersession',
   'title':'session/rename is normalized now but still bypasses the composed session-title service owner',
   'oracle':'packages/api/session-controller/src/commands.ts:197-221 delegates rename to sessionTitle; packages/session/session-title/src/index.ts:410-429 verifies exact live-session ownership, normalizes, supersedes in-flight automatic generation, and appends through the owner; normalize.ts:21-31,53-61 defines normalization.',
   'candidate_evidence':[
    'rust/apps/web/src/backend.rs:5445-5454 binds the shipped Remote endpoint directly to backend.session_rename.',
    'backend.rs:4325-4356 normalizes and directly append_events; it never uses ServiceTitleFacade or SessionTitleService.',
    'The composed owner exists: rust/apps/web/src/title_plane.rs:559-595 implements ServiceTitleFacade using SessionTitleService.rename; rust/crates/api/session-controller/src/units/u002/commands.rs:397-415 delegates through titles.rename.',
    'SessionTitleService.rename at rust/crates/session/session-title/src/units/u037c/mod.rs:432-458 checks live ownership and calls supersede; supersede aborts active provider work at mod.rs:582-600. The direct Host path performs neither.'
   ],
   'reproduction':'Start automatic provider title generation for a first prompt, then rename the session while generation is in flight. Because the shipped endpoint appends directly instead of calling SessionTitleService.rename, the active provider revision is not aborted or made stale and may append its generated title after the user-pinned rename.',
   'impact':'A user-pinned title can be overwritten by stale automatic generation; rename ownership semantics differ between web/desktop Host and the oracle command plane.',
   'classification':'fleet45 residual; raw control/unicode normalization is fixed, owner/supersession bypass remains.'
  }
 ],
 'fixed_or_passing_scope':[
  {'id':'SMC-001','verdict':'fixed-static','evidence':'backend.rs:2921-2947 object-guarded live observer; 3156-3221 no manual echo of provisional inputs; 4549-4579 subscription before opening read; 4719-4722 lagged broadcast fails the stream.'},
  {'id':'SMC-005','verdict':'fixed-static','evidence':'remote.rs:1678-1704 reconnecting control generation; 1733-1737 handle_connected before baseline; unified mux carrier path.'},
  {'id':'SMC-006','verdict':'fixed-static','evidence':'backend.rs:5465-5474 registers unary session/events; remote.rs:725-746 native pager consumes it.'},
  {'id':'SMC-007','verdict':'fixed-static','evidence':'integration.rs:223-249 includes title in ready units; title_plane.rs:498-509 registers title and titleInput in Host composition.'},
  {'id':'SMC-008 normalization subcheck','verdict':'fixed-static','evidence':'backend.rs:4325-4356 calls normalize_session_title with the shipped 80-byte budget and rejects empty visible titles.'}
 ],
 'pass_fail_matrix':[
  {'probe':'binary freshness / exact candidate','result':'pass','evidence':'manifest candidate exact; sha256 and size match for dsh and dsh-gpui in binary-verification.txt/build-manifest.json'},
  {'probe':'serialized runtime lock','result':'blocked/not acquired','evidence':'runtime-lock-observations.json; probe stopped before acquisition, no product process launched'},
  {'probe':'runtime multi-client probes','result':'not run','evidence':'lock continuously owned by other lanes; no stale binary used'},
  {'probe':'follow exactly-once publication','result':'pass statically','evidence':'single authoritative observer publication and lag failure in exact candidate source'},
  {'probe':'ordinary same-process projection labels','result':'changed/likely fixed statically','evidence':'live reverse lookup and live-facade baselines added; not runtime-reconfirmed in this lane'},
  {'probe':'cold/live projection ownership after restart','result':'fail','evidence':'independent token allocators both start at 1; registry keys decimal token only'},
  {'probe':'title/titleInput registration','result':'pass statically','evidence':'install_title_plane registers both definitions'},
  {'probe':'rename normalization','result':'pass statically','evidence':'shipped Host calls normalize_session_title'},
  {'probe':'rename owner supersession','result':'fail','evidence':'shipped endpoint bypasses SessionTitleService.rename/supersede'},
  {'probe':'native follow reconnect supervision/restart','result':'fail','evidence':'single terminal task, no failure callback, poisoned restart stop channel'},
  {'probe':'native control reconnect projection clear','result':'fail','evidence':'non-reentrant mutex reentry chain through synchronous listeners'}
 ],
 'artifact_index':{
  'static-results.json':'machine-readable exact-candidate facts, blob comparisons, oracle anchors, verdicts',
  'candidate-static-excerpts.txt':'line-numbered git-show excerpts at exact candidate',
  'oracle-excerpts.txt':'line-numbered TypeScript oracle comparison excerpts',
  'fleet52-blob-comparison.json':'mechanical staleness check; every native/client/projection owner file except backend.rs is byte-identical to fleet52, and backend diff does not touch the implicated synchronization logic',
  'backend-fleet52-to-candidate.diff':'exact backend diff used to reject blind copying while showing changes are composition/profile tooling, not the implicated follow/token/rename logic',
  'binary-verification.txt':'hash/size/mtime verification of manifest binaries',
  'runtime-lock-observations.json':'serialization evidence and reason no runtime was launched',
  'runtime_validate.py':'prepared exact runtime probe, including restart cold/live collision probe; not executed because lock was never acquired',
  'commands.txt':'commands used'
 }
}
json.dump(res,open(ART+'/result.json','w'),indent=2)
print(json.dumps({'status':res['status'],'defect_count':res['defect_count'],'created_at':res['created_at']},indent=2))
