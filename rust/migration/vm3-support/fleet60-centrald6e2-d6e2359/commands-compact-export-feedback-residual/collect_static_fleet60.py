#!/usr/bin/env python3
"""Exact-commit static evidence for fleet60 compact/export/feedback validation."""
import subprocess, json, hashlib
from pathlib import Path
from datetime import datetime, timezone

COMMIT='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
BASELINE='725e33f29b3c3e336fa9aade145c7de68d95701b'
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE=Path('/Users/devin/repos/deepseek-harness')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/commands-compact-export-feedback-residual')
EX=ART/'excerpts'
EX.mkdir(parents=True,exist_ok=True)

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit,path): return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'])
def text_at(commit,path): return git_show(commit,path).decode('utf-8')
def sha_bytes(b): return hashlib.sha256(b).hexdigest()
def sha_text(s): return sha_bytes(s.encode())

def write_numbered(name,path,start,end,commit=COMMIT):
    lines=text_at(commit,path).splitlines()
    end=min(end,len(lines))
    body='\n'.join(f'{i}: {lines[i-1]}' for i in range(start,end+1))+'\n'
    (EX/name).write_text(body)
    return {'file':name,'path':path,'start':start,'end':end,'sha256':sha_text(body)}

def write_oracle_numbered(name,path,start,end):
    lines=(ORACLE/path).read_text().splitlines()
    end=min(end,len(lines))
    body='\n'.join(f'{i}: {lines[i-1]}' for i in range(start,end+1))+'\n'
    (EX/name).write_text(body)
    return {'file':name,'path':path,'start':start,'end':end,'sha256':sha_text(body)}

def lines_at(commit,path): return text_at(commit,path).splitlines()
def find(lines, needle, start=0):
    for i in range(start,len(lines)):
        if needle in lines[i]: return i+1
    raise ValueError(f'missing {needle}')

def extract(lines, start_needle, end_needle=None, before=True, start_offset=0):
    s=find(lines,start_needle)
    if end_needle is None:
        e=len(lines)
    else:
        e=find(lines,end_needle,s)-1 if before else find(lines,end_needle,s)
    return s+start_offset,e,'\n'.join(lines[s+start_offset-1:e])+'\n'

def region_compare(name,path,start_needle,end_needle):
    row={'name':name,'path':path,'start_marker':start_needle,'end_marker':end_needle}
    vals={}
    for label,commit in [('baseline',BASELINE),('candidate',COMMIT)]:
        lines=lines_at(commit,path)
        s,e,body=extract(lines,start_needle,end_needle)
        vals[label]={'commit':commit,'start':s,'end':e,'sha256':sha_text(body),'body':body}
    row.update({k:{x:y for x,y in v.items() if x!='body'} for k,v in vals.items()})
    row['byte_identical_since_fleet58']=vals['baseline']['body']==vals['candidate']['body']
    (EX/f'candidate-region-{name}.txt').write_text('\n'.join(f'{i}: {line}' for i,line in enumerate(vals['candidate']['body'].splitlines(),vals['candidate']['start']))+'\n')
    return row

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
    cb=git_show(COMMIT,path)
    op=ORACLE/path; ob=op.read_bytes() if op.exists() else None
    comparisons.append({'path':path,'candidate_present':True,'oracle_present':ob is not None,'candidate_sha256':sha_bytes(cb),'oracle_sha256':sha_bytes(ob) if ob is not None else None,'byte_identical':ob==cb})

regions=[
 region_compare('backend-live-command-agent','rust/apps/web/src/backend.rs','struct LiveSlashCommandAgent','/// Oracle legacy-tooling composition'),
 region_compare('backend-execute-slash-command','rust/apps/web/src/backend.rs','async fn execute_slash_command','/// Stable runtime token'),
 region_compare('backend-commands-registration','rust/apps/web/src/backend.rs','// Oracle anchor: `packages/interaction/commands/src/index.ts` `list`','register_unary(&mut dispatcher, "session", "create"'),
 region_compare('gpui-execute-command-line','rust/apps/dsh-gpui/src/main.rs','fn execute_command_line','fn handle_command_menu_key'),
 region_compare('gpui-session-menu-download','rust/apps/dsh-gpui/src/main.rs','let log = serde_json::to_string_pretty(&snapshot)','rows = rows.child(div().h(px(1.0))'),
 region_compare('browser-execute-slash-command','rust/crates/client/web/src/browser_app.rs','async fn execute_slash_command','fn insert_composer_reference'),
 region_compare('ui-commands-admit-outcome','rust/crates/client/ui-commands/src/units/u144b/surface.rs','pub fn admit_outcome','#[cfg(test)]'),
 region_compare('worker-fetch-route-buffered-exchange','rust/crates/cordis/src/js_bridge/node_worker.rs','// Mirrors packages/client/connection/src/rpc-host.ts assertFetchRoute:','function makeWebServerProjection'),
 region_compare('worker-handle-invoke-command','rust/crates/cordis/src/js_bridge/node_worker.rs','async function handleInvokeCommand','// Web route invocation'),
 region_compare('worker-serialize-web-route-response','rust/crates/cordis/src/js_bridge/node_worker.rs','async function serializeWebRouteResponse','// The oracle default bind is loopback'),
 region_compare('worker-handle-invoke-web-route','rust/crates/cordis/src/js_bridge/node_worker.rs','async function handleInvokeWebRoute','async function handleInvokeLlmAdapter'),
]
# Whole-file identities for files not modified since fleet58 or directly defect-owning.
whole_files=['rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/interaction/commands/src/units/u007c/runtime.rs','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs','rust/crates/session-query/session-log-export/src/units/u030b/client.rs','rust/crates/session-query/session-log-export/src/units/u030b/routes.rs','rust/crates/api/session-controller/src/units/u003/session.rs','rust/apps/dsh/src/desktop.rs','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs','rust/crates/host/webserver/src/units/u007c/server.rs']
whole=[]
for path in whole_files:
    a=git_show(BASELINE,path); b=git_show(COMMIT,path)
    whole.append({'path':path,'baseline_sha256':sha_bytes(a),'candidate_sha256':sha_bytes(b),'byte_identical_since_fleet58':a==b,'candidate_lines':len(b.decode().splitlines())})

# Numbered key excerpts.
excerpts=[]
excerpts.append(write_numbered('candidate-worker-fetch-route-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',4718,4745))
excerpts.append(write_numbered('candidate-worker-command-route-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',6668,6698))
excerpts.append(write_numbered('candidate-worker-response-buffer-write.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',7138,7212))
excerpts.append(write_numbered('candidate-desktop-composition-auth.txt','rust/apps/dsh/src/desktop.rs',151,176))
excerpts.append(write_numbered('candidate-desktop-webserver-attach.txt','rust/apps/dsh/src/desktop.rs',281,341))
excerpts.append(write_numbered('candidate-webserver-authorize.txt','rust/crates/host/webserver/src/units/u007c/server.rs',1100,1265))
excerpts.append(write_numbered('candidate-desktop-auth-provider.txt','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs',94,149))
excerpts.append(write_numbered('candidate-session-command-bool.txt','rust/crates/api/session-controller/src/units/u003/session.rs',650,670))
oracle_excerpts=[
 write_oracle_numbered('oracle-compact.txt','packages/compaction/command-compact/src/index.ts',59,108),
 write_oracle_numbered('oracle-feedback.txt','packages/feedback/command-feedback/src/index.ts',52,128),
 write_oracle_numbered('oracle-client-commands-execute.txt','packages/client/ui-commands/src/client/service.ts',420,478),
 write_oracle_numbered('oracle-export-command-route.txt','packages/session-query/session-log-export/src/index.ts',70,103),
 write_oracle_numbered('oracle-export-client-hook.txt','packages/session-query/session-log-export/src/client/index.ts',62,84),
 write_oracle_numbered('oracle-export-controller-download.txt','packages/session-query/session-log-export/src/client/controller.ts',35,49),
 write_oracle_numbered('oracle-export-controller-head.txt','packages/session-query/session-log-export/src/client/controller.ts',113,130),
 write_oracle_numbered('oracle-archive-streaming.txt','packages/session-query/session-log-export/src/archive.ts',496,673),
 write_oracle_numbered('oracle-desktop-auth-compose.txt','apps/desktop-host/src/index.ts',153,168),
 write_oracle_numbered('oracle-desktop-auth-provider.txt','packages/host/authentication-desktop/src/index.ts',23,42),
]

production_files=['rust/apps/web/src/backend.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/desktop.rs','rust/apps/dsh-gpui/src/main.rs','rust/crates/client/web/src/browser_app.rs','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/interaction/commands/src/units/u007c/runtime.rs','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs','rust/crates/session-query/session-log-export/src/units/u030b/client.rs','rust/crates/session-query/session-log-export/src/units/u030b/routes.rs','rust/crates/host/webserver/src/units/u007c/server.rs','rust/crates/boot/app-boot/src/units/u093a/inventory.rs','rust/crates/boot/app-boot/src/units/u093a/factories.rs','rust/crates/client/ui-commands/src/units/u144b/surface.rs','rust/crates/api/session-controller/src/units/u003/session.rs']
patterns=['commands/execute','commands/list','command/executed','session.export','feedback/record','compactNow','DesktopAuthentication','install_webserver_admission','dsh-desktop-session','dsh-session-log.json','arrayBuffer','bodyBase64','write_zip','unknown or malformed command','Unknown or unavailable slash command','admit_outcome','execute_command_line','session.append','runMaintenance','download(sessionId']
facts={}
for path in production_files:
    txt=text_at(COMMIT,path); lines=txt.splitlines(); pf={}
    for pat in patterns:
        matches=[{'line':i,'text':l.strip()[:240]} for i,l in enumerate(lines,1) if pat in l]
        pf[pat]={'count':len(matches),'matches':matches[:20]}
    facts[path]=pf

changed=subprocess.check_output(['git','-C',REPO,'diff','--name-status',BASELINE,COMMIT,'--','rust/apps/web/src/backend.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh/src/desktop_remote.rs','rust/crates/client/web/src/browser_app.rs','rust/crates/interaction/commands','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/session-query/session-log-export','rust/crates/host/authentication-desktop','rust/crates/host/webserver','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/client/ui-commands/src/units/u144b/surface.rs'],text=True)
(ART/'fleet58-to-candidate-relevant-name-status.txt').write_text(changed)
out={
 'generated_at':utc(),
 'candidate_commit':COMMIT,
 'previous_complete_baseline_commit':BASELINE,
 'oracle_commit':subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip(),
 'oracle_file_comparisons':comparisons,
 'oracle_all_identical':all(x.get('byte_identical') for x in comparisons),
 'region_comparisons':regions,
 'whole_file_comparisons':whole,
 'all_defect_owning_regions_byte_identical_since_fleet58':all(r['byte_identical_since_fleet58'] for r in regions) and all(r['byte_identical_since_fleet58'] for r in whole),
 'production_grep_facts':facts,
 'key_excerpts':excerpts,
 'oracle_excerpts':oracle_excerpts,
 'fleet58_to_candidate_relevant_name_status':changed,
 'static_interpretation':{
   'compact_feedback_handlers':'The JS mirror still projects only id/sessionId/session.id for invocation.agent. It has no callable session.append or agent maintenance surface; oracle compactNow and feedback record require those object behaviors.',
   'unmatched_admission':'Host admission correctly returns None for an unmatched line, but Session.command reduces the Remote value to bool and GPUI ignores the false outcome after clearing the draft; browser fallback copy is `Unknown or unavailable slash command`, not oracle `unknown or malformed command: <line>`.',
   'export_download_hook':'No command/executed publication or listener exists in the GPUI/native browser production command path, and the native export controller has copy but no download method; oracle downloads on successful export.',
   'gpui_menu_download':'GPUI writes one pretty JSON snapshot to a fixed overwriting dsh-session-log.json path rather than HEAD+ZIP download with session-specific filename.',
   'archive_transfer':'Compatibility route responses are fully arrayBuffered/base64-crossed before writing; native write_zip builds one complete uncompressed Vec and hard-codes session.v2.jsonl. Oracle streams bounded DEFLATE chunks with generation-derived names and attachments.',
   'desktop_authentication':'DesktopAuthentication exists as a unit but production desktop composition installs only the RPC DesktopAdmission; no ctx.plugin(DesktopAuthentication)/connection.authentication composition exists, so plugin web routes cannot authorize the private desktop cookie.'
 },
 'exact_commands':[f'git -C {REPO} show {COMMIT}:<path>',f'git -C {REPO} diff --name-status {BASELINE} {COMMIT} -- <relevant paths>',f'oracle checkout files under {ORACLE} at recorded HEAD'],
}
(ART/'static-analysis.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
(ART/'candidate-typescript-oracle-file-comparison.json').write_text(json.dumps(comparisons,indent=2)+'\n')
print(json.dumps({'written':str(ART/'static-analysis.json'),'oracle_all_identical':out['oracle_all_identical'],'all_defect_owning_regions_byte_identical_since_fleet58':out['all_defect_owning_regions_byte_identical_since_fleet58'],'generated_at':out['generated_at']},indent=2))
