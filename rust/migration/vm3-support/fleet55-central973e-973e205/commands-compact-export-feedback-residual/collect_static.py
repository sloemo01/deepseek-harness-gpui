#!/usr/bin/env python3
"""Collect exact-commit static evidence for fleet55 compact/export/feedback validation."""
import subprocess, json, hashlib
from pathlib import Path
from datetime import datetime, timezone

COMMIT='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
FLEET54='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-compact-export-feedback-residual')
EX=ART/'excerpts'
EX.mkdir(parents=True,exist_ok=True)

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit,path): return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'])
def text_at(commit,path): return git_show(commit,path).decode('utf-8')
def sha(b): return hashlib.sha256(b).hexdigest()
def write_excerpt(name,path,start,end,commit=COMMIT):
    lines=text_at(commit,path).splitlines()
    body='\n'.join(f'{i}: {lines[i-1]}' for i in range(start,min(end,len(lines))+1))+'\n'
    (EX/name).write_text(body)
    return {'file':name,'path':path,'start':start,'end':min(end,len(lines)),'sha256':sha(body.encode())}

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
    op=Path(ORACLE)/path
    ob=op.read_bytes() if op.exists() else None
    comparisons.append({'path':path,'candidate_present':True,'oracle_present':ob is not None,'candidate_sha256':sha(cb),'oracle_sha256':sha(ob) if ob is not None else None,'byte_identical':ob==cb})

excerpts=[]
for args in [
('candidate-backend-commands-execute-registration.txt','rust/apps/web/src/backend.rs',5663,5705),
('candidate-backend-execute-slash-command.txt','rust/apps/web/src/backend.rs',2896,2939),
('candidate-backend-live-command-agent.txt','rust/apps/web/src/backend.rs',1871,1916),
('candidate-desktop-route-inventory.txt','rust/apps/dsh/src/desktop_remote.rs',871,889),
('candidate-desktop-runtime-test-commands-execute.txt','rust/apps/dsh/src/desktop_remote.rs',1786,1809),
('candidate-migration-contract-stale-gap.txt','rust/migration/validation/gpui-desktop-backend-contract.md',30,68),
('candidate-command-runtime-execute.txt','rust/crates/interaction/commands/src/units/u007c/runtime.rs',746,823),
('candidate-command-js-mirror.txt','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',57,153),
('candidate-worker-command-invocation.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',6449,6474),
('candidate-worker-response-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',6489,6514),
('candidate-worker-fetch-route-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',4638,4667),
('candidate-gpui-command-execute-transport.txt','rust/apps/dsh-gpui/src/remote.rs',330,393),
('candidate-session-command-bool.txt','rust/crates/api/session-controller/src/units/u003/session.rs',650,670),
('candidate-gpui-execute-command-drop.txt','rust/apps/dsh-gpui/src/main.rs',12129,12150),
('candidate-gpui-session-menu-download.txt','rust/apps/dsh-gpui/src/main.rs',20297,20323),
('candidate-ui-commands-unmatched-mapper.txt','rust/crates/client/ui-commands/src/units/u144b/surface.rs',601,623),
('candidate-browser-unmatched-copy.txt','rust/crates/client/web/src/browser_app.rs',4098,4145),
('candidate-legacy-admission-commands.txt','rust/crates/boot/app-boot/src/units/u093a/inventory.rs',342,369),
('candidate-legacy-admission-export.txt','rust/crates/boot/app-boot/src/units/u093a/inventory.rs',514,521),
('candidate-commands-factory.txt','rust/crates/boot/app-boot/src/units/u093a/factories.rs',1208,1242),
('candidate-connection-webserver-admission.txt','rust/crates/boot/app-boot/src/units/u093a/factories.rs',629,645),
('candidate-webserver-authorize.txt','rust/crates/host/webserver/src/units/u007c/server.rs',1223,1268),
('candidate-rpc-webserver-precedence.txt','rust/crates/host/src/rpc.rs',181,224),
('candidate-desktop-auth-provider-helper.txt','rust/crates/host/authentication-desktop/src/units/u007a/plugin.rs',192,204),
('candidate-native-archive-header.txt','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs',1,24),
('candidate-native-archive-writezip.txt','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs',246,305),
('candidate-native-export-client-no-download.txt','rust/crates/session-query/session-log-export/src/units/u030b/client.rs',73,122),
]: excerpts.append(write_excerpt(*args))

def oracle_excerpt(name,path,start,end):
    lines=(Path(ORACLE)/path).read_text().splitlines()
    body='\n'.join(f'{i}: {lines[i-1]}' for i in range(start,min(end,len(lines))+1))+'\n'
    (EX/name).write_text(body)
    return {'file':name,'path':path,'start':start,'end':min(end,len(lines)),'sha256':sha(body.encode())}
oracle_excerpts=[]
for args in [
('oracle-commands-execute.txt','packages/interaction/commands/src/index.ts',333,430),
('oracle-client-commands-execute.txt','packages/client/ui-commands/src/client/service.ts',420,478),
('oracle-compact.txt','packages/compaction/command-compact/src/index.ts',60,108),
('oracle-feedback.txt','packages/feedback/command-feedback/src/index.ts',55,128),
('oracle-export-command.txt','packages/session-query/session-log-export/src/index.ts',70,101),
('oracle-export-client-hook.txt','packages/session-query/session-log-export/src/client/index.ts',62,84),
('oracle-export-controller.txt','packages/session-query/session-log-export/src/client/controller.ts',32,49),
('oracle-export-controller-head.txt','packages/session-query/session-log-export/src/client/controller.ts',113,126),
('oracle-archive-streaming.txt','packages/session-query/session-log-export/src/archive.ts',496,673),
('oracle-desktop-auth-compose.txt','apps/desktop-host/src/index.ts',150,170),
('oracle-desktop-auth-provider.txt','packages/host/authentication-desktop/src/index.ts',23,42),
]: oracle_excerpts.append(oracle_excerpt(*args))

# Production facts by exact-commit grep. These are mechanical presence/absence facts within the inspected production files.
production_files=[
'rust/apps/web/src/backend.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/desktop.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/remote.rs',
'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/interaction/commands/src/units/u007c/runtime.rs','rust/crates/cordis/src/js_bridge/node_worker.rs',
'rust/crates/session-query/session-log-export/src/units/u030b/archive.rs','rust/crates/host/src/rpc.rs','rust/crates/host/webserver/src/units/u007c/server.rs',
'rust/crates/boot/app-boot/src/units/u093a/inventory.rs','rust/crates/boot/app-boot/src/units/u093a/factories.rs','rust/crates/client/connection/src/host.rs'
]
patterns=['commands/execute','commands/list','command/executed','session.export','feedback/record','compactNow','DesktopAuthentication','install_webserver_admission','dsh-desktop-session','dsh-session-log.json','arrayBuffer','bodyBase64','write_zip','unknown or malformed command','Unknown or unavailable slash command','admit_outcome','execute_command_line']
facts={}
for path in production_files:
    try: txt=text_at(COMMIT,path)
    except subprocess.CalledProcessError: continue
    lines=txt.splitlines(); pf={}
    for pat in patterns:
        matches=[{'line':i,'text':l.strip()[:240]} for i,l in enumerate(lines,1) if pat in l]
        pf[pat]={'count':len(matches),'matches':matches[:20]}
    facts[path]=pf

# Mechanical oracle line index.
line_index={}
for path in oracle_files:
    fp=Path(ORACLE)/path
    if not fp.exists(): continue
    lines=fp.read_text().splitlines(); needle_map={}
    for needle in ['async execute','compactNow','feedback/record','Session log download requested.','does not accept a path','command/executed','controller.download','sessionLogExportResponse','streamSessionLogZip','DesktopAuthentication','authenticate(request)','unknown or malformed command']:
        hits=[i for i,l in enumerate(lines,1) if needle in l]
        if hits: needle_map[needle]=hits
    line_index[path]=needle_map

diff_stat=subprocess.check_output(['git','-C',REPO,'diff','--stat',FLEET54,COMMIT,'--','rust/apps/web/src/backend.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/remote.rs','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/session-query/session-log-export','rust/apps/dsh/src/desktop.rs','rust/apps/dsh/src/desktop_remote.rs','rust/crates/host/src/rpc.rs','rust/crates/boot/app-boot/src/units/u093a/factories.rs'],text=True)
relevant_diff=subprocess.check_output(['git','-C',REPO,'diff','--unified=3',FLEET54,COMMIT,'--','rust/apps/web/src/backend.rs','rust/apps/dsh/src/desktop_remote.rs','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/host/src/rpc.rs','rust/crates/boot/app-boot/src/units/u093a/factories.rs'],text=True)
(EX/'fleet54-to-candidate-relevant.diff').write_text(relevant_diff[:65536])

out={
 'generated_at':utc(),
 'candidate_commit':COMMIT,
 'fleet54_commit':FLEET54,
 'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),
 'oracle_file_comparisons':comparisons,
 'oracle_all_identical':all(x.get('byte_identical') for x in comparisons),
 'production_grep_facts':facts,
 'excerpts':excerpts,
 'oracle_excerpts':oracle_excerpts,
 'oracle_line_index':line_index,
 'fleet54_to_candidate_relevant_diff_stat':diff_stat,
 'static_interpretation':{
   'commands_execute_transport':'composed in rust/apps/web/src/backend.rs and externally derived in rust/apps/dsh/src/desktop_remote.rs; fleet54 CEF54-01 fixed',
   'compact_feedback_handlers':'still legacy compatibility admission; command invocation passes a JSON object with only id/sessionId/session.id rather than a live mirrored Agent/session object',
   'unmatched_gpui':'GPUI Session.command reduces the result to bool and execute_command_line ignores it after clearing the draft; fleet54 CEF54-04 residual',
   'export_download_hook':'no command/executed download hook in GPUI/native browser command path; menu remains fixed overwritten JSON; fleet54 CEF54-05/06 residual',
   'archive_transfer':'compatibility route serializes complete response.arrayBuffer to base64 and native helper write_zip returns one in-memory uncompressed Vec; fleet54 CEF54-07 residual',
   'desktop_authentication':'webserver authorization hook is composed, but no production composition of authentication-desktop provider was found; private desktop cookie admission of plugin routes remains source-suspect pending runtime',
 },
 'exact_commands':[
  f'git -C {REPO} show {COMMIT}:<path>',
  f'git -C {REPO} diff --stat {FLEET54} {COMMIT} -- <relevant paths>',
  f'oracle checkout files under {ORACLE} at recorded HEAD',
 ],
}
(ART/'static-analysis.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
(ART/'candidate-typescript-oracle-file-comparison.json').write_text(json.dumps(comparisons,indent=2)+'\n')
print(json.dumps({'written':str(ART/'static-analysis.json'),'oracle_all_identical':out['oracle_all_identical'],'generated_at':out['generated_at']},indent=2))
