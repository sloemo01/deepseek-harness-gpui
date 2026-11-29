#!/usr/bin/env python3
"""Small exact line excerpts for fleet58 compact/export/feedback validation."""
import subprocess, hashlib, json
from pathlib import Path
from datetime import datetime, timezone
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE=Path('/Users/devin/repos/deepseek-harness')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/commands-compact-export-feedback-residual')
EX=ART/'excerpts'
EX.mkdir(exist_ok=True)
def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def candidate_lines(path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{COMMIT}:{path}'],text=True).splitlines()
def oracle_lines(path): return (ORACLE/path).read_text().splitlines()
def write(name,path,start,end,oracle=False):
    lines=(oracle_lines(path) if oracle else candidate_lines(path))
    end=min(end,len(lines))
    body='\n'.join(f'{i}: {lines[i-1]}' for i in range(start,end+1))+'\n'
    (EX/name).write_text(body)
    return {'file':name,'path':path,'start':start,'end':end,'sha256':sha(body),'oracle':oracle}
regions=[
('candidate-backend-live-command-agent.txt','rust/apps/web/src/backend.rs',1876,1921,False),
('candidate-backend-execute-slash-command.txt','rust/apps/web/src/backend.rs',2952,2998,False),
('candidate-backend-commands-registration.txt','rust/apps/web/src/backend.rs',5812,5858,False),
('candidate-command-js-mirror-agent-projection.txt','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',64,113,False),
('candidate-worker-handle-invoke-command.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',6611,6643,False),
('candidate-worker-route-response-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',6651,6679,False),
('candidate-worker-buffered-body-write.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',7118,7148,False),
('candidate-gpui-command-drop.txt','rust/apps/dsh-gpui/src/main.rs',12188,12213,False),
('candidate-gpui-menu-fixed-json.txt','rust/apps/dsh-gpui/src/main.rs',20545,20578,False),
('candidate-session-command-bool.txt','rust/crates/api/session-controller/src/units/u003/session.rs',648,671,False),
('candidate-ui-commands-unmatched-mapper.txt','rust/crates/client/ui-commands/src/units/u144b/surface.rs',607,624,False),
('candidate-browser-unmatched-copy.txt','rust/crates/client/web/src/browser_app.rs',4147,4194,False),
('candidate-native-archive-header.txt','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs',1,12,False),
('candidate-native-archive-writezip.txt','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs',246,307,False),
('candidate-native-export-client-no-download.txt','rust/crates/session-query/session-log-export/src/units/u030b/client.rs',65,122,False),
('candidate-desktop-admission-webserver-composition.txt','rust/apps/dsh/src/desktop.rs',160,176,False),
('candidate-desktop-webserver-attach.txt','rust/apps/dsh/src/desktop.rs',282,301,False),
('candidate-webserver-authorize.txt','rust/crates/host/webserver/src/units/u007c/server.rs',1108,1168,False),
('candidate-desktop-auth-provider.txt','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs',96,149,False),
('candidate-desktop-auth-apply.txt','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs',189,209,False),
('oracle-compact.txt','packages/compaction/command-compact/src/index.ts',60,108,True),
('oracle-compaction-basic-maintenance-busy.txt','packages/compaction/compaction-basic/src/index.ts',425,473,True),
('oracle-feedback.txt','packages/feedback/command-feedback/src/index.ts',55,128,True),
('oracle-client-commands-execute.txt','packages/client/ui-commands/src/client/service.ts',420,478,True),
('oracle-export-command.txt','packages/session-query/session-log-export/src/index.ts',62,101,True),
('oracle-export-route.txt','packages/session-query/session-log-export/src/index.ts',173,234,True),
('oracle-export-client-hook.txt','packages/session-query/session-log-export/src/client/index.ts',62,84,True),
('oracle-export-controller-download.txt','packages/session-query/session-log-export/src/client/controller.ts',32,49,True),
('oracle-export-controller-head.txt','packages/session-query/session-log-export/src/client/controller.ts',113,126,True),
('oracle-archive-streaming.txt','packages/session-query/session-log-export/src/archive.ts',496,673,True),
('oracle-desktop-auth-compose.txt','apps/desktop-host/src/index.ts',150,170,True),
('oracle-desktop-auth-provider.txt','packages/host/authentication-desktop/src/index.ts',23,42,True),
]
rows=[write(*r) for r in regions]
out={'generated_at':utc(),'candidate_commit':COMMIT,'rows':rows}
(ART/'exact-excerpt-index.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps({'written':len(rows),'index':str(ART/'exact-excerpt-index.json')}))
