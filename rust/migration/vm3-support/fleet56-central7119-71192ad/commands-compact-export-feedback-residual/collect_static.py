#!/usr/bin/env python3
"""Exact-commit static evidence for fleet56 compact/export/feedback validation."""
import subprocess, json, hashlib, os
from pathlib import Path
from datetime import datetime, timezone

COMMIT='71192adb8480ad4c6102f808a241edc620829e61'
PREVIOUS='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE=Path('/Users/devin/repos/deepseek-harness')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/commands-compact-export-feedback-residual')
EX=ART/'excerpts'
EX.mkdir(parents=True,exist_ok=True)

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit,path): return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'])
def text_at(commit,path): return git_show(commit,path).decode('utf-8')
def sha(b): return hashlib.sha256(b).hexdigest()
def excerpt(name,path,start,end,commit=COMMIT):
    lines=text_at(commit,path).splitlines()
    end=min(end,len(lines))
    body='\n'.join(f'{i}: {lines[i-1]}' for i in range(start,end+1))+'\n'
    (EX/name).write_text(body)
    return {'file':name,'path':path,'start':start,'end':end,'sha256':sha(body.encode())}
def oracle_excerpt(name,path,start,end):
    lines=(ORACLE/path).read_text().splitlines()
    end=min(end,len(lines))
    body='\n'.join(f'{i}: {lines[i-1]}' for i in range(start,end+1))+'\n'
    (EX/name).write_text(body)
    return {'file':name,'path':path,'start':start,'end':end,'sha256':sha(body.encode())}

oracle_files=[
'packages/interaction/commands/src/index.ts',
'packages/api/session-controller/src/client/sessions/session.ts',
'packages/client/ui-commands/src/client/service.ts',
'packages/compaction/command-compact/src/index.ts',
'packages/feedback/command-feedback/src/index.ts',
'packages/session-query/session-log-export/src/index.ts',
'packages/session-query/session-log-export/src/client/index.ts',
'packages/session-query/session-log-export/src/client/controller.ts',
'packages/session-query/session-log-export/src/archive.ts',
'apps/desktop-host/src/index.ts',
'packages/host/authentication-desktop/src/index.ts',
]
comparisons=[]
for path in oracle_files:
    try: cb=git_show(COMMIT,path)
    except subprocess.CalledProcessError:
        comparisons.append({'path':path,'candidate_present':False}); continue
    op=ORACLE/path; ob=op.read_bytes() if op.exists() else None
    comparisons.append({'path':path,'candidate_present':True,'oracle_present':ob is not None,'candidate_sha256':sha(cb),'oracle_sha256':sha(ob) if ob is not None else None,'byte_identical':ob==cb})

candidate_regions=[
('candidate-backend-live-command-agent.txt','rust/apps/web/src/backend.rs',1873,1918),
('candidate-backend-execute-slash-command.txt','rust/apps/web/src/backend.rs',2898,2948),
('candidate-backend-commands-list-execute-registration.txt','rust/apps/web/src/backend.rs',5682,5724),
('candidate-command-runtime-execute.txt','rust/crates/interaction/commands/src/units/u007c/runtime.rs',746,823),
('candidate-command-js-mirror-hollow-agent.txt','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',71,98),
('candidate-worker-response-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',6489,6514),
('candidate-worker-fetch-route-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',4650,4668),
('candidate-desktop-route-inventory.txt','rust/apps/dsh/src/desktop_remote.rs',824,892),
('candidate-session-command-bool.txt','rust/crates/api/session-controller/src/units/u003/session.rs',650,670),
('candidate-gpui-execute-command-drop.txt','rust/apps/dsh-gpui/src/main.rs',12134,12155),
('candidate-gpui-session-menu-download.txt','rust/apps/dsh-gpui/src/main.rs',20343,20370),
('candidate-ui-commands-unmatched-mapper.txt','rust/crates/client/ui-commands/src/units/u144b/surface.rs',601,623),
('candidate-browser-unmatched-copy.txt','rust/crates/client/web/src/browser_app.rs',4114,4162),
('candidate-webserver-authorize.txt','rust/crates/host/webserver/src/units/u007c/server.rs',1216,1274),
('candidate-desktop-auth-provider.txt','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs',94,149),
('candidate-desktop-auth-apply.txt','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs',185,208),
('candidate-native-archive-header.txt','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs',1,24),
('candidate-native-archive-writezip.txt','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs',246,305),
('candidate-native-export-client-no-download.txt','rust/crates/session-query/session-log-export/src/units/u030b/client.rs',69,122),
]
excerpts=[excerpt(*row) for row in candidate_regions]
oracle_regions=[
('oracle-compact.txt','packages/compaction/command-compact/src/index.ts',24,108),
('oracle-compaction-basic-maintenance-busy.txt','packages/compaction/compaction-basic/src/index.ts',425,473),
('oracle-feedback.txt','packages/feedback/command-feedback/src/index.ts',55,128),
('oracle-client-commands-execute.txt','packages/client/ui-commands/src/client/service.ts',420,478),
('oracle-export-command.txt','packages/session-query/session-log-export/src/index.ts',62,101),
('oracle-export-route.txt','packages/session-query/session-log-export/src/index.ts',173,234),
('oracle-export-client-hook.txt','packages/session-query/session-log-export/src/client/index.ts',62,84),
('oracle-export-controller-download.txt','packages/session-query/session-log-export/src/client/controller.ts',32,49),
('oracle-export-controller-head.txt','packages/session-query/session-log-export/src/client/controller.ts',113,126),
('oracle-archive-streaming.txt','packages/session-query/session-log-export/src/archive.ts',496,673),
('oracle-desktop-auth-compose.txt','apps/desktop-host/src/index.ts',150,170),
('oracle-desktop-auth-provider.txt','packages/host/authentication-desktop/src/index.ts',23,42),
]
oracle_excerpts=[oracle_excerpt(*row) for row in oracle_regions]

production_files=[
'rust/apps/web/src/backend.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/desktop.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/remote.rs',
'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/interaction/commands/src/units/u007c/runtime.rs','rust/crates/cordis/src/js_bridge/node_worker.rs',
'rust/crates/session-query/session-log-export/src/units/u030b/archive.rs','rust/crates/session-query/session-log-export/src/units/u030b/client.rs','rust/crates/host/src/rpc.rs','rust/crates/host/webserver/src/units/u007c/server.rs',
'rust/crates/boot/app-boot/src/units/u093a/inventory.rs','rust/crates/boot/app-boot/src/units/u093a/factories.rs','rust/crates/client/web/src/browser_app.rs','rust/crates/client/ui-commands/src/units/u144b/surface.rs','rust/crates/api/session-controller/src/units/u003/session.rs'
]
patterns=['commands/execute','commands/list','command/executed','session.export','feedback/record','compactNow','DesktopAuthentication','install_webserver_admission','dsh-desktop-session','dsh-session-log.json','arrayBuffer','bodyBase64','write_zip','unknown or malformed command','Unknown or unavailable slash command','admit_outcome','execute_command_line','session.append']
facts={}
for path in production_files:
    try: txt=text_at(COMMIT,path)
    except subprocess.CalledProcessError: continue
    lines=txt.splitlines(); pf={}
    for pat in patterns:
        matches=[{'line':i,'text':l.strip()[:240]} for i,l in enumerate(lines,1) if pat in l]
        pf[pat]={'count':len(matches),'matches':matches[:20]}
    facts[path]=pf

line_index={}
for path in oracle_files:
    fp=ORACLE/path
    if not fp.exists(): continue
    lines=fp.read_text().splitlines(); needle_map={}
    for needle in ['compactNow','No compactable history yet','feedback/record','Feedback recorded for session','Session log download requested.','does not accept a path','command/executed','controller.download','sessionLogExportResponse','streamSessionLogZip','DesktopAuthentication','authenticate(request)','unknown or malformed command']:
        hits=[i for i,l in enumerate(lines,1) if needle in l]
        if hits: needle_map[needle]=hits
    line_index[path]=needle_map

changed=subprocess.check_output(['git','-C',REPO,'diff','--name-status',PREVIOUS,COMMIT,'--','rust/apps/web/src/backend.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh/src/desktop_remote.rs','rust/crates/client/web/src/browser_app.rs','rust/crates/interaction/commands','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/session-query/session-log-export','rust/crates/host/authentication-desktop','rust/crates/host/webserver','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/client/ui-commands/src/units/u144b/surface.rs'],text=True)
diffstat=subprocess.check_output(['git','-C',REPO,'diff','--stat',PREVIOUS,COMMIT,'--','rust/apps/web/src/backend.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh/src/desktop_remote.rs','rust/crates/client/web/src/browser_app.rs','rust/crates/interaction/commands','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/session-query/session-log-export','rust/crates/host/authentication-desktop','rust/crates/host/webserver','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/client/ui-commands/src/units/u144b/surface.rs'],text=True)
(EX/'fleet55-to-candidate-relevant-name-status.txt').write_text(changed)
source_hash_rows=[]
for path in production_files:
    try: source_hash_rows.append({'path':path,'sha256':sha(git_show(COMMIT,path))})
    except subprocess.CalledProcessError: pass

out={
 'generated_at':utc(),
 'candidate_commit':COMMIT,
 'previous_complete_baseline_commit':PREVIOUS,
 'oracle_commit':subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip(),
 'oracle_file_comparisons':comparisons,
 'oracle_all_identical':all(x.get('byte_identical') for x in comparisons),
 'production_grep_facts':facts,
 'excerpts':excerpts,
 'oracle_excerpts':oracle_excerpts,
 'oracle_line_index':line_index,
 'source_hashes':source_hash_rows,
 'fleet55_to_candidate_relevant_diff_stat':diffstat,
 'fleet55_to_candidate_relevant_name_status':changed,
 'static_interpretation':{
   'commands_execute_transport':'composed in backend.rs and externally derived in desktop_remote.rs; runtime revalidation required',
   'compact_feedback_handlers':'legacy JS mirror still projects only id/sessionId/session.id and no callable session.append; compact service failure and feedback append durability must be runtime-tested',
   'unmatched_gpui':'Session.command still reduces the result to bool and GPUI execute_command_line ignores it after clearing the draft; browser copy remains non-oracle exact',
   'export_download_hook':'no command/executed download hook in GPUI/native browser command path; menu remains fixed overwritten JSON',
   'archive_transfer':'compatibility route still arrayBuffers the complete response and base64-crosses it; native write_zip remains one in-memory uncompressed Vec and hard-codes session.v2.jsonl',
   'desktop_authentication':'authentication-desktop provider exists but is absent from production desktop inventory/composition; runtime route probe required',
 },
 'exact_commands':[
  f'git -C {REPO} show {COMMIT}:<path>',
  f'git -C {REPO} diff --name-status {PREVIOUS} {COMMIT} -- <relevant paths>',
  f'oracle checkout files under {ORACLE} at recorded HEAD',
 ],
}
(ART/'static-analysis.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
(ART/'candidate-typescript-oracle-file-comparison.json').write_text(json.dumps(comparisons,indent=2)+'\n')
print(json.dumps({'written':str(ART/'static-analysis.json'),'oracle_all_identical':out['oracle_all_identical'],'generated_at':out['generated_at']},indent=2))
