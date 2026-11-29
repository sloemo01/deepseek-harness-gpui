#!/usr/bin/env python3
"""Build compact machine-readable runtime analysis for lane evidence."""
import json, pathlib, datetime
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/workspace-relaunch-autoselect')
SUM=ART/'runtime-summary.json'
if not SUM.exists(): raise SystemExit('runtime-summary.json missing')
s=json.loads(SUM.read_text())
def parse(t):
    if not t: return None
    return datetime.datetime.fromisoformat(t.replace('Z','+00:00'))
shots=s.get('screenshots',[])
byfile={x.get('file'):x for x in shots}
ready2=parse(s.get('round2_backend_ready_at'))
offsets={}
for x in shots:
    t=parse(x.get('captured_at'))
    if ready2 and t and x.get('file','').startswith('screenshots/'):
        offsets[x['file']]=round((t-ready2).total_seconds(),3)
r1cat=s.get('round1_state',{}).get('session_catalog',[])
r2cat=s.get('round2_state',{}).get('session_catalog',[])
r1ids=[x.get('session_id') for x in r1cat if x.get('session_id')]
r2ids=[x.get('session_id') for x in r2cat if x.get('session_id')]
sel1=(s.get('round1_selection_before_quit') or {}).get('parsed') or {}
sel2=(s.get('round2_selection') or {}).get('parsed') or {}
round2_auto=[x for x in shots if x.get('file','').split('/')[-1] in {'03-round2-at-backend-ready.png','04-round2-hydrated-early.png','05-round2-hydrated-settled.png'}]
analysis={
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'binary_built_at':s.get('binary_built_at'),
 'round1_launched_at':s.get('round1_launched_at'),
 'round1_backend_ready_at':s.get('round1_backend_ready_at'),
 'round2_launched_at':s.get('round2_launched_at'),
 'round2_backend_ready_at':s.get('round2_backend_ready_at'),
 'screenshot_times':{x.get('file'):x.get('captured_at') for x in shots},
 'round2_offsets_after_backend_ready_seconds':offsets,
 'round1_selection_file_exists':bool((s.get('round1_selection_before_quit') or {}).get('exists')),
 'round2_selection_file_exists':bool((s.get('round2_selection') or {}).get('exists')),
 'persisted_round1_session':sel1.get('sessionId'),
 'seeded_round2_session':(s.get('round2_seeded_selection') or {}).get('sessionId'),
 'round2_selection_was_seeded_probe':bool(s.get('round2_seeded_selection')),
 'persisted_round2_session':sel2.get('sessionId'),
 'round1_session_ids':r1ids,
 'round2_session_ids':r2ids,
 'round1_ids_still_present_round2':sorted(set(r1ids)&set(r2ids)),
 'new_ids_in_round2':sorted(set(r2ids)-set(r1ids)),
 'round1_session_log_contains_prompt_text':any(x.get('prompt_present') for x in r1cat),
 'round1_session_log_event_types':next((x.get('event_types_first80') for x in r1cat if x.get('prompt_present')),[]),
 'round2_frame_hashes':[x.get('sha256') for x in round2_auto],
 'round2_frames_byte_identical':len({x.get('sha256') for x in round2_auto})==1 if round2_auto else None,
 'round1_after_submit_sha256':(byfile.get('screenshots/02-round1-after-submit.png') or {}).get('sha256'),
 'round2_settled_sha256':(byfile.get('screenshots/05-round2-hydrated-settled.png') or {}).get('sha256'),
 'round1_round2_byte_identical':(byfile.get('screenshots/02-round1-after-submit.png') or {}).get('sha256') == (byfile.get('screenshots/05-round2-hydrated-settled.png') or {}).get('sha256') if byfile.get('screenshots/02-round1-after-submit.png') and byfile.get('screenshots/05-round2-hydrated-settled.png') else None,
 'selection_file_round2_matches_seed':bool((s.get('round2_seeded_selection') or {}).get('sessionId') and (s.get('round2_seeded_selection') or {}).get('sessionId')==sel2.get('sessionId')),
 'auto_restore_inferred_no_new_session':bool((s.get('round2_seeded_selection') or {}).get('sessionId') and not (set(r2ids)-set(r1ids))),
 'provider_requests':s.get('provider_requests'),
 'runtime_state_removed':s.get('runtime_state_removed'),
 'visual_observation':'MANUAL_REVIEW_REQUIRED',
}
(ART/'runtime-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
print(json.dumps(analysis,sort_keys=True))
