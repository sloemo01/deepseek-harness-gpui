#!/usr/bin/env python3
"""Compare decisive lane blocks byte-for-byte between fleet58 and exact fleet60 candidate using git show only."""
import subprocess,hashlib,json
from pathlib import Path
from datetime import datetime,timezone
R='/Users/devin/repos/deepseek-harness-gpui'
OLD='725e33f29b3c3e336fa9aade145c7de68d95701b'
NEW='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-goal-plan-permission-residual')
def blob(commit,path): return subprocess.check_output(['git','-C',R,'show',f'{commit}:{path}'])
def extract(data,anchor,nbytes):
    idx=data.index(anchor.encode())
    # include full line if anchor is not at column zero
    idx=data.rfind(b'\n',0,idx)+1
    return data[idx:idx+nbytes]
def extract_between(data,start,end):
    a=data.index(start.encode()); b=data.index(end.encode(),a)
    return data[a:b]
blocks={
 'js_mirror_shallow_agent_block':('rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','// `CommandAgent` deliberately exposes only scoped identity',1320),
 'node_worker_handleInvokeCommand_block':('rust/crates/cordis/src/js_bridge/node_worker.rs','async function handleInvokeCommand(params) {',1161),
 'backend_live_slash_command_agent_block':('rust/apps/web/src/backend.rs','struct LiveSlashCommandAgent {',457),
 'backend_execute_error_mapping_block':('rust/apps/web/src/backend.rs','encode(result.map_err(|error| {',215),
 'backend_commands_list_block':('rust/apps/web/src/backend.rs','register_unary(&mut dispatcher, "commands", "list"',761),
 'desktop_permission_registration_block':('rust/apps/dsh/src/desktop_remote.rs','backend.install_session_permissions(service.clone(), approval)',1137),
 'permission_handler_trim_block':('rust/crates/interaction/permission-presets/src/units/u006b/service.rs','pub fn handle_permission_command(',883),
 'permission_set_remote_impl_block':('rust/crates/interaction/permission-presets/src/units/u006b/service.rs','pub fn set_preset(',812),
}
out={'old_commit':OLD,'candidate_commit':NEW,'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'comparisons':{}}
for name,(path,anchor,nbytes) in blocks.items():
    entry={'file':path,'anchor':anchor,'bytes':nbytes}
    slices=[]
    for label,commit in [('fleet58',OLD),('candidate',NEW)]:
        data=blob(commit,path); x=extract(data,anchor,nbytes); line=data[:data.index(anchor.encode())].count(b'\n')+1
        entry[label]={'sha256':hashlib.sha256(x).hexdigest(),'actual_bytes':len(x),'anchor_line':line}
        slices.append(x)
    entry['byte_identical']=slices[0]==slices[1]
    out['comparisons'][name]=entry
# agents projection is delimiter-based because inserted code shifts absolute offsets.
path='rust/crates/cordis/src/js_bridge/node_worker.rs'; parts=[]
for commit in (OLD,NEW):
    data=blob(commit,path); x=extract_between(data,'function makeAgentsProjection() {','\nfunction makeSubagentsProjection()')
    parts.append(x)
out['comparisons']['node_worker_makeAgentsProjection_block']={
 'file':path,'delimiter_start':'function makeAgentsProjection() {','delimiter_end':'function makeSubagentsProjection()',
 'fleet58':{'sha256':hashlib.sha256(parts[0]).hexdigest(),'actual_bytes':len(parts[0]),'anchor_line':blob(OLD,path)[:blob(OLD,path).index(b'function makeAgentsProjection()')].count(b'\n')+1},
 'candidate':{'sha256':hashlib.sha256(parts[1]).hexdigest(),'actual_bytes':len(parts[1]),'anchor_line':blob(NEW,path)[:blob(NEW,path).index(b'function makeAgentsProjection()')].count(b'\n')+1},
 'byte_identical':parts[0]==parts[1],
 'oracle_required_method':'turnBoundaryOf','method_present_in_candidate_block':b'turnBoundaryOf' in parts[1],
}
(ART/'src/mechanical-equality.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps({k:v['byte_identical'] for k,v in out['comparisons'].items()},indent=2))
