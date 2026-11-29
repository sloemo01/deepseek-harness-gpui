#!/usr/bin/env python3
import json, pathlib, datetime
art=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/workspace-rows-icons-visual')
checks=json.loads((art/'static-auto-checks.json').read_text())['checks']
fleet45={
 'icon-artwork-folder-chevron-actions':'pass-unchanged',
 'folder-open-close-selection':'pass-unchanged',
 'row-height-leading-slot':'pass-unchanged',
 'workspace-hover-folder-chevron-action-reveal':'pass-still-passing',
 'session-resting-time-pending-pin':'pass-still-fixed-in-part',
 'folder-active-color-rule':'residual',
 'workspace-action-glyph-geometry':'residual',
 'expanded-chevron-size-color-rotation-motion':'residual',
 'tree-indentation-first-section-spacing':'residual',
 'session-row-base-paint-padding-geometry':'residual',
 'oracle-row-slot-composition':'residual',
 'session-hover-action-strip-display':'residual-critical',
 'search-result-row-geometry':'residual',
 'drag-insert-marker-chevrons':'residual',
}
notes={
 'folder-active-color-rule':'Rust ignores expanded state for direct current containment.',
 'workspace-action-glyph-geometry':'Ellipsis is rendered 16px versus oracle direct SVG 14px.',
 'expanded-chevron-size-color-rotation-motion':'Rust uses 16px/caption/raw 90 radians/no transition versus 14px/tertiary/90deg/150ms.',
 'tree-indentation-first-section-spacing':'First depth-0 section gets mt4 and own sessions are one indent level too deep.',
 'session-row-base-paint-padding-geometry':'No 3px paint inset border/clip; Rust subtracts 2px focus ring inset instead.',
 'oracle-row-slot-composition':'Extensible leading/trailing/action slots absent.',
 'session-hover-action-strip-display':'display:none base cannot be restored by visibility-only hover refinement in GPUI 0.2.2.',
 'search-result-row-geometry':'Search rows use radius-sm/center row/wrong metadata placement instead of oracle two-line radius-lg geometry.',
 'drag-insert-marker-chevrons':'Rust paints only a 2px bar; oracle requires chevron pair plus rule.',
 'session-resting-time-pending-pin':'Time/pending label and one resting pin indicator exist; slot composition remains separately defective.',
}
matrix=[]
for c in checks:
    x=dict(c)
    x['fleet45_overlap']=fleet45[c['id']]
    if c['id'] in notes: x['note']=notes[c['id']]
    matrix.append(x)
defects=[c['id'] for c in matrix if c['status']=='fail']
now=datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
result={
 'lane':'workspace-rows-icons-visual',
 'status':'fail',
 'summary':'Exact candidate a70f8725 static/mechanical revalidation found all 9 fleet45 row-parity defects residual and all 5 prior passes still passing. Candidate u165c/view.rs and generated/icons.rs are byte-identical to the fleet45 extracts (zero-byte diffs), so the centraleb visual parity merge did not fix this surface. Fresh fleet47 manifest binaries match sha256, but GUI runtime was not launched because /tmp/dsh47-runtime-lock was continuously owned by other lanes during validation; static failures are independent of runtime.',
 'artifact_dir':str(art),
 'defect_count':len(defects),
 'central_commit':'a70f8725f89a66a9ba425bb05e98adaf4003fe28',
 'central_integration_commit':'eb495ec3979117df7d370d80f43a2c73436b5b92',
 'oracle_commit':'4b399c39a6d1479cd84ca591b4d7c88e24d38a96',
 'binary_built_at':'2026-11-29T06:54:46.166035+00:00',
 'binary':{
   'manifest':'/Users/devin/dsh-fleet47-runtime/build-manifest.json',
   'manifest_candidate_commit_match':True,
   'dsh_sha256':'7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0',
   'dsh_gpui_sha256':'4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d',
   'hash_verified_at':'2026-11-29T06:56:14Z',
   'stale_binary_used_as_evidence':False,
 },
 'runtime':{
   'attempted':True,
   'launched':False,
   'blocked_reason':'/tmp/dsh47-runtime-lock owned by other fleet lanes on mkdir attempts; lock never stolen',
   'lock_observations':['2026-11-29T06:56:20Z lane=upload-gates-retry-residual pid=10295 acquired=2026-11-29T06:55:46Z','2026-11-29T06:57:33Z lane=memory-base-light pid=15727 acquired=2026-11-29T06:57:29Z','2026-11-29T06:58:19Z lane=memory-base-light pid=15727 acquired=2026-11-29T06:57:29Z'],
   'launch_timestamp':'',
   'screenshot_timestamps':[],
   'static_failure_independent_of_runtime':True,
 },
 'counts':{'pass':sum(c['status']=='pass' for c in matrix),'fail':len(defects),'partial':0},
 'pass_fail_matrix':matrix,
 'defects':defects,
 'source_identity':{
   'u165c_diff_from_fleet45_bytes':0,
   'generated_icons_diff_from_fleet45_bytes':0,
   'rust_u165c_sha256':'7bd83d866a4511477865c11da8d0a6b1540485f38a9c9dd6f2dc8051a2b6c976',
   'rust_generated_icons_sha256':'ccf31e4be17ed35a4104b6968865ba08796777dc9ed2e3c19db814b888c2f4f2',
 },
 'evidence_files':['evidence.md','result.json','static-auto-checks.json','static_compare_stdout.json','icon-artwork-comparison.json','icon-artwork-comparison.txt','binary-verification.txt','source-extract-verification.txt','integration-evidence.txt','commit-metadata.txt','gpui-api-semantics.txt','commands.log','runtime-lock-observations.log','rust-key-excerpts.txt','oracle-key-excerpts.txt','u165c-diff-from-fleet45.txt','icons-diff-from-fleet45.txt','rust-u165c-view.rs','rust-generated-icons.rs','oracle/','logs/'],
 'generated_at':now,
}
(art/'pass-fail-matrix.json').write_text(json.dumps(matrix,indent=2)+'\n')
(art/'result.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({'status':result['status'],'defect_count':len(defects),'generated_at':now}))
