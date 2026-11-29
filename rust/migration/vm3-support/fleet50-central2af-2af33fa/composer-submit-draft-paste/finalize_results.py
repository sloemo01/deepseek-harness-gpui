#!/usr/bin/env python3
"""Assemble lane result.json/runtime summary from already collected artifacts."""
import datetime, json, pathlib, re
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/composer-submit-draft-paste')
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'
now=datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
matrix=json.loads((ART/'analysis-matrix.json').read_text())
verify=json.loads((ART/'binary-verification.json').read_text()) if (ART/'binary-verification.json').exists() else {}
rr={}
if (ART/'runtime-results.json').exists():
    rr=json.loads((ART/'runtime-results.json').read_text())
actions=[]
if (ART/'logs/runtime-actions.jsonl').exists():
    actions=[json.loads(x) for x in (ART/'logs/runtime-actions.jsonl').read_text().splitlines() if x.strip()]
lock_acquired=any(x.get('action')=='runtime_lock_acquired' for x in actions)
launch=(rr.get('launch') or {}).get('launch_utc','')
shot_times=[x.get('taken_utc') for x in rr.get('screenshots',[]) if x.get('taken_utc')]
runtime_status=rr.get('runtime_status') or 'blocked-shared-runtime-lock-active'
runtime_performed=runtime_status=='completed'
# Evidence extraction from the runtime probe, when present.
session_summary=rr.get('session_summary') or {}
user_text='\n'.join(session_summary.get('user_texts') or [])
unicode_probe='A\ufffc\U0000e100B'
# Python spelling above is awkward because U+E100 is a BMP private-use char, not astral.
unicode_probe='A\ufffc\ue100B'
unicode_raw_present=unicode_probe in user_text or ('\ufffc' in user_text and '\ue100' in user_text)
unicode_sanitized_present='AB' in user_text and not unicode_raw_present
freeze_sent_exact=any(t=='FLEET50 freeze probe' for t in (session_summary.get('user_texts') or []))
runtime_observations={
  'unicode_probe_clipboard_utf8_hex':'41 efbfbc ee8480 42',
  'unicode_probe_submitted_raw_placeholders':unicode_raw_present,
  'unicode_probe_submitted_sanitized_AB':unicode_sanitized_present,
  'freeze_probe_sent_text_exactly_without_drift':freeze_sent_exact,
  'freeze_probe_visual_drift_requires_screenshot_review':'screenshots/05-freeze-180ms.png and screenshots/06-freeze-1580ms.png' if runtime_performed else '',
  'session_user_texts':session_summary.get('user_texts') or [],
}
runtime={
  'performed':runtime_performed,
  'status':runtime_status,
  'binary_built_at':verify.get('binary_built_at',''),
  'binary_sha256_verified':bool((verify.get('binaries') or {}).get('dsh-gpui',{}).get('sha256_matches')),
  'binary_mtime_verified':bool((verify.get('binaries') or {}).get('dsh-gpui',{}).get('mtime_matches_manifest')),
  'lock':'/tmp/dsh50-runtime-lock',
  'lock_acquired':lock_acquired,
  'launch_timestamp':launch,
  'first_screenshot_timestamp':shot_times[0] if shot_times else '',
  'last_screenshot_timestamp':shot_times[-1] if shot_times else '',
  'screenshot_count':len(shot_times),
  'observations':runtime_observations,
}
if not runtime_performed:
    runtime['reason']='shared runtime lock remained owned by other fleet50 lanes for the probe wait window; no process was launched and no stale binary was used' if runtime_status=='blocked-shared-runtime-lock-active' else runtime_status
# Update matrix runtime field.
matrix['runtime']=runtime
matrix['generated_utc']=now
(ART/'analysis-matrix.json').write_text(json.dumps(matrix,indent=2,sort_keys=True)+'\n')
result={
 'lane':'composer-submit-draft-paste',
 'status':'fail',
 'central_commit':COMMIT,
 'artifact_dir':str(ART),
 'generated_at':now,
 'binary_built_at':verify.get('binary_built_at','') if runtime_performed else '',
 'runtime':runtime,
 'checkouts':{
   'rust_repo':'/Users/devin/repos/deepseek-harness-gpui',
   'rust_evidence_method':'git show exact candidate only; no branch switch/worktree/edit',
   'typescript_oracle':'/Users/devin/repos/deepseek-harness',
   'oracle_head':matrix.get('oracle_head'),
 },
 'defect_count':matrix.get('defect_count'),
 'defects':matrix.get('defects'),
 'fleet45_classification':matrix.get('fleet45_classification'),
 'matrix':matrix.get('matrix'),
 'oracle_tests':{
   'input-matrix':'16/16 passed; see oracle-input-matrix.log',
   'input-bar-paste-filter':'8 passed, 142 skipped by filter, file passed; see oracle-input-bar-paste.log'
 },
 'summary':'fail: fleet45 D1/D2/D3 remain residual; command transaction regressed (D4); clipboard image/file paste regressed (D5); per-session draft persistence is absent (D6).',
}
(ART/'result.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'runtime_status':runtime_status,'runtime_performed':runtime_performed,'result':str(ART/'result.json')},indent=2))
