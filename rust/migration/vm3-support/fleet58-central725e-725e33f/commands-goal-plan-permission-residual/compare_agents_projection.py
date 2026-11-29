#!/usr/bin/env python3
"""Byte-compare makeAgentsProjection at fleet57/candidate and check turnBoundaryOf."""
import subprocess,hashlib,json
R='/Users/devin/repos/deepseek-harness-gpui'; path='rust/crates/cordis/src/js_bridge/node_worker.rs'
def get(c): return subprocess.check_output(['git','-C',R,'show',f'{c}:{path}']).decode()
def block(s):
 a=s.index('function makeAgentsProjection() {')
 b=s.index('\nfunction makeSubagentsProjection()',a)
 return s[a:b]
old='4265dcaee0524760e053106a80a1dab890e3831f'; new='725e33f29b3c3e336fa9aade145c7de68d95701b'
bo,bn=block(get(old)),block(get(new))
out={'old_commit':old,'candidate_commit':new,'file':path,'block':'makeAgentsProjection','old_sha256':hashlib.sha256(bo.encode()).hexdigest(),'candidate_sha256':hashlib.sha256(bn.encode()).hexdigest(),'byte_identical':bo==bn,'old_line_start':2844,'candidate_line_start':2888,'oracle_required_method':'turnBoundaryOf','method_present_in_block':'turnBoundaryOf' in bn}
open('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-goal-plan-permission-residual/src/agents-projection-equality.json','w').write(json.dumps(out,indent=2)+'\n')
print(json.dumps(out,indent=2))
