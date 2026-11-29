#!/usr/bin/env python3
import hashlib,json,re,subprocess
from pathlib import Path
from datetime import datetime,timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/workspace-ownership-race')
R='/Users/devin/repos/deepseek-harness-gpui'
OLD='725e33f29b3c3e336fa9aade145c7de68d95701b'
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
def utc(): return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace('+00:00','Z')
def show(c,p): return subprocess.check_output(['git','-C',R,'show',f'{c}:{p}'],text=True)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def region(lines,a,b): return '\n'.join(lines[a-1:b])
# Parse zero-context backend diff hunks.
diff=subprocess.check_output(['git','-C',R,'diff','--unified=0',OLD,NEW,'--','rust/apps/web/src/backend.rs'],text=True)
hunks=[]
for line in diff.splitlines():
 if line.startswith('@@'):
  m=re.search(r'\+(\d+)(?:,(\d+))?',line)
  if m:
   st=int(m.group(1)); count=int(m.group(2) or '1')
   hunks.append({'header':line,'new_start':st,'new_count':count,'new_end':st+count-1,'empty_in_new':count==0})
newtext=show(NEW,'rust/apps/web/src/backend.rs'); oldtext=show(OLD,'rust/apps/web/src/backend.rs')
newlines=newtext.splitlines(); oldlines=oldtext.splitlines()
regions={
 'cold_projection_token_allocator':(3001,3012),
 'append_events_writer_error_mapping':(3384,3417),
 'resolve_session_create_and_direct_create':(4309,4568),
 'direct_session_rename':(4570,4601),
 'production_create_registration':(5852,5861),
 'production_rename_registration':(5878,5887),
}
out={'generated_at':utc(),'file':'rust/apps/web/src/backend.rs','old_commit':OLD,'new_commit':NEW,'overlap_rule':'only non-empty new-side zero-context diff ranges can overlap candidate line regions; deletion-only hunks have empty_in_new=true','zero_context_hunks':hunks,'ownership_regions':{}}
for name,(a,b) in regions.items():
 overlaps=[]
 for h in hunks:
  if h['empty_in_new']: continue
  if h['new_start']<=b and h['new_end']>=a: overlaps.append(h)
 # Production/test boundary: these regions are before all changed test hunks, so same-numbered content is directly comparable.
 same=region(newlines,a,b)==region(oldlines,a,b)
 out['ownership_regions'][name]={'new_lines':[a,b],'overlapping_zero_context_hunks':overlaps,'byte_content_changed':not same,'candidate_region_sha256':sha(region(newlines,a,b)),'baseline_same_line_region_sha256':sha(region(oldlines,a,b))}
(ART/'backend-ownership-region-overlap.json').write_text(json.dumps(out,indent=2,sort_keys=True))
# Core agent activation exact comparison and excerpt.
core_new=show(NEW,'rust/crates/core/agent/src/live.rs'); core_old=show(OLD,'rust/crates/core/agent/src/live.rs')
cl=core_new.splitlines()
ev={'generated_at':utc(),'path':'rust/crates/core/agent/src/live.rs','old_commit':OLD,'new_commit':NEW,'new_sha256':sha(core_new),'old_sha256':sha(core_old),'unchanged_from_fleet58_baseline':core_new==core_old,'relevant_lines':{'created_publication':[1239,1254],'registry_insertion_before_return':[1273,1282]}}
(ART/'core-agent-activation-evidence.json').write_text(json.dumps(ev,indent=2,sort_keys=True))
with open(ART/'core-agent-activation-excerpt.txt','w') as f:
 for a,b in [(1239,1254),(1273,1282)]:
  f.write(f'--- rust/crates/core/agent/src/live.rs:{a}-{b}\n')
  for n in range(a,b+1): f.write(f'{n}: {cl[n-1]}\n')
  f.write('\n')
print(json.dumps({'overlap':out['ownership_regions'],'core':ev},indent=2,sort_keys=True))
