#!/usr/bin/env python3
"""Post-process fleet55 workspace-ownership runtime probe into a small pass/fail assessment."""
import json, os
from datetime import datetime, timezone
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/workspace-ownership-race'
path=os.path.join(ART,'runtime-result.json')
raw=json.load(open(path))
checks=raw.get('checks',{})
def is_err(v): return isinstance(v,dict) and ('__remote_error__' in v or '__http_error__' in v or '__exception__' in v)
def status(ok): return 'pass' if ok else 'fail'
items=[]
if isinstance(checks.get('session_list_after_relaunch'),dict):
    items=checks['session_list_after_relaunch'].get('items',[]) or []
held=(checks.get('initial_create') or {}).get('sessionId')
replacement=(checks.get('cross_process_create_while_writer_held') or {}).get('sessionId')
held_rows=[x for x in items if isinstance(x,dict) and x.get('sessionId')==held]
replacement_rows=[x for x in items if isinstance(x,dict) and x.get('sessionId')==replacement]
rep=replacement_rows[0] if replacement_rows else {}
values=((rep.get('projections') or {}).get('values') or {}) if isinstance(rep,dict) else {}
title_present='title' in values
title=values.get('title')
rename=checks.get('cross_process_rename_while_writer_held')
code=None
if isinstance(rename,dict):
    err=rename.get('__remote_error__')
    if isinstance(err,dict):
        code=err.get('code')
        rename_message=err.get('message')
        rename_details=err.get('details')
    else:
        rename_message=None; rename_details=None
else:
    rename_message=None; rename_details=None
events=checks.get('events_assessment') or {}
same=checks.get('same_process_concurrent_create') or {}
create_a=checks.get('cross_process_create_assessment') or {}
relaunch=checks.get('relaunch_reclaim_assessment') or {}
out={
 'generated_at':datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z'),
 'runtime_status':raw.get('status'),
 'binary_built_at':(raw.get('binary_verification') or {}).get('built_at'),
 'binary_verified_at':(raw.get('binary_verification') or {}).get('verified_at'),
 'launch_times':{k:checks.get(k) for k in ('launch_a','launch_b','launch_c')},
 'runtime_lock':raw.get('runtime_lock'),
 'checks':{
  'binary_freshness':status(bool((raw.get('binary_verification') or {}).get('commit_matches') and (raw.get('binary_verification') or {}).get('sha256_matches') and (raw.get('binary_verification') or {}).get('size_matches'))),
  'same_process_concurrent_duplicate_prevention':status(same.get('response_count')==8 and same.get('all_initial_id') is True and not same.get('errors')),
  'cross_process_create_mints_replacement_while_writer_held':status(create_a.get('minted_replacement_expected') is True and create_a.get('reused_held_session') is False and create_a.get('is_error') is False),
  'cross_process_rename_error_shape':status(code=='session/writer-held'),
  'owner_rename_commits':status(not is_err(checks.get('owner_rename'))),
  'recovery_after_abrupt_relaunch_reuses_prior_blank':status(relaunch.get('reused_prior_blank') is True and relaunch.get('is_error') is False),
  'foreign_rename_not_committed_owner_rename_committed_once':status(events.get('owner_rename_occurrences')==1 and events.get('cross_process_rename_occurrences')==0),
  'relaunch_list_has_single_held_row':status(len(held_rows)==1),
  'replacement_title_is_oracle_null':status(bool(replacement_rows) and ((not title_present) or title is None)),
  'replacement_title_not_contaminated':status(bool(replacement_rows) and title!='owner rename'),
 },
 'observed':{
  'held_session_id':held,
  'replacement_session_id':replacement,
  'cross_process_rename_error_code':code,
  'cross_process_rename_error_message':rename_message,
  'cross_process_rename_error_details':rename_details,
  'oracle_expected_rename_error_code':'session/writer-held',
  'replacement_as_of_seq':(rep.get('projections') or {}).get('asOfSeq'),
  'replacement_title_present':title_present,
  'replacement_title':title,
  'replacement_title_absent_is_acceptable_for_list_hints':True,
  'held_row_count':len(held_rows),
  'same_process_create':same,
  'events_assessment':events,
 }
}
out['failed_checks']=[k for k,v in out['checks'].items() if v=='fail']
out['passed_checks']=[k for k,v in out['checks'].items() if v=='pass']
with open(os.path.join(ART,'runtime-assessment.json'),'w') as f: json.dump(out,f,indent=2,sort_keys=True)
print(json.dumps(out,indent=2,sort_keys=True))
