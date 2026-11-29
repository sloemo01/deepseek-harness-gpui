#!/usr/bin/env python3
"""Collect exact-commit static evidence for fleet54 commands/compact/export/feedback validation."""
import subprocess, json, hashlib, os, re
from pathlib import Path
from datetime import datetime, timezone

COMMIT='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'
BASELINE='6839679c8d6163bd9a392e397c242a1b385b661f'
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/commands-compact-export-feedback-residual')
EX=ART/'excerpts'
EX.mkdir(parents=True,exist_ok=True)

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def git_show(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'])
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

# production grep facts; absence is significant only within these inspected production files
production_files=[
'rust/apps/web/src/backend.rs','rust/apps/dsh/src/desktop_remote.rs','rust/apps/dsh/src/desktop.rs','rust/apps/dsh/src/runtime_boot.rs',
'rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/remote.rs','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',
'rust/crates/interaction/commands/src/units/u007c/runtime.rs','rust/crates/cordis/src/js_bridge/node_worker.rs',
'rust/crates/session-query/session-log-export/src/units/u030b/archive.rs','rust/crates/host/src/rpc.rs','rust/crates/host/src/authentication.rs',
'rust/crates/host/webserver/src/units/u007c/server.rs','rust/crates/boot/app-boot/src/units/u093a/inventory.rs','rust/crates/boot/app-boot/src/units/u093a/factories.rs'
]
patterns=['commands/execute','commands/list','command/executed','session.export','feedback/record','compactNow','compact_now','DesktopAuthentication','DesktopAdmission','dsh-desktop-session','dsh-session-log.json','arrayBuffer','bodyBase64','write_zip','SESSION_LOG_FILENAME','unknown or malformed command','admit_outcome','execute_command_line','submit_composer_admission']
facts={}
for path in production_files:
    try: txt=text_at(COMMIT,path)
    except subprocess.CalledProcessError: continue
    lines=txt.splitlines()
    pf={}
    for pat in patterns:
        matches=[{'line':i,'text':l.strip()[:240]} for i,l in enumerate(lines,1) if pat in l]
        pf[pat]={'count':len(matches),'matches':matches[:20]}
    facts[path]=pf

# focused source excerpts
excerpts=[]
for args in [
('candidate-backend-commands-list.txt','rust/apps/web/src/backend.rs',5423,5437),
('candidate-desktop-route-inventory.txt','rust/apps/dsh/src/desktop_remote.rs',822,842),
('candidate-desktop-pinned-routes.txt','rust/apps/dsh/src/desktop_remote.rs',2539,2585),
('candidate-gpui-execute-command.txt','rust/apps/dsh-gpui/src/main.rs',12178,12199),
('candidate-gpui-unmatched-submit-fallthrough.txt','rust/apps/dsh-gpui/src/main.rs',5078,5131),
('candidate-gpui-session-menu-download.txt','rust/apps/dsh-gpui/src/main.rs',20354,20368),
('candidate-gpui-remote-commands-execute.txt','rust/apps/dsh-gpui/src/remote.rs',322,394),
('candidate-command-js-mirror.txt','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',57,119),
('candidate-command-runtime-execute.txt','rust/crates/interaction/commands/src/units/u007c/runtime.rs',731,823),
('candidate-worker-web-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',4644,4666),
('candidate-worker-response-buffering.txt','rust/crates/cordis/src/js_bridge/node_worker.rs',6489,6514),
('candidate-native-archive-header.txt','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs',1,20),
('candidate-native-archive-write.txt','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs',246,324),
('candidate-desktop-auth-composition.txt','rust/apps/dsh/src/desktop.rs',167,170),
('candidate-desktop-webserver-compose.txt','rust/apps/dsh/src/desktop.rs',260,270),
('candidate-rpc-webserver-precedence.txt','rust/crates/host/src/rpc.rs',182,212),
('candidate-legacy-admission-commands.txt','rust/crates/boot/app-boot/src/units/u093a/inventory.rs',342,369),
('candidate-legacy-admission-export.txt','rust/crates/boot/app-boot/src/units/u093a/inventory.rs',514,521),
('candidate-commands-factory.txt','rust/crates/boot/app-boot/src/units/u093a/factories.rs',1196,1230),
]: excerpts.append(write_excerpt(*args))

# oracle line index and tiny excerpts copied from oracle checkout (small text only)
def oracle_excerpt(name,path,start,end):
    lines=(Path(ORACLE)/path).read_text().splitlines()
    body='\n'.join(f'{i}: {lines[i-1]}' for i in range(start,min(end,len(lines))+1))+'\n'
    (EX/name).write_text(body)
    return {'file':name,'path':path,'start':start,'end':end,'sha256':sha(body.encode())}
oracle_excerpts=[]
for args in [
('oracle-commands-execute.txt','packages/interaction/commands/src/index.ts',333,430),
('oracle-client-commands-execute.txt','packages/client/ui-commands/src/client/service.ts',410,478),
('oracle-compact.txt','packages/compaction/command-compact/src/index.ts',60,108),
('oracle-feedback.txt','packages/feedback/command-feedback/src/index.ts',55,128),
('oracle-export-command.txt','packages/session-query/session-log-export/src/index.ts',70,101),
('oracle-export-route.txt','packages/session-query/session-log-export/src/index.ts',173,234),
('oracle-export-client-hook.txt','packages/session-query/session-log-export/src/client/index.ts',62,84),
('oracle-export-controller.txt','packages/session-query/session-log-export/src/client/controller.ts',32,49),
('oracle-export-controller-head.txt','packages/session-query/session-log-export/src/client/controller.ts',113,126),
('oracle-desktop-auth-compose.txt','apps/desktop-host/src/index.ts',150,170),
('oracle-desktop-auth-provider.txt','packages/host/authentication-desktop/src/index.ts',23,42),
]: oracle_excerpts.append(oracle_excerpt(*args))

# mechanical line oracle index
line_index={}
for path in oracle_files:
    fp=Path(ORACLE)/path
    if not fp.exists(): continue
    lines=fp.read_text().splitlines()
    needle_map={}
    for needle in ['async execute','compactNow','feedback/record','Session log download requested.','does not accept a path','command/executed','controller.download','sessionLogExportResponse','streamSessionLogZip','DesktopAuthentication','authenticate(request)','unknown or malformed command']:
        hits=[i for i,l in enumerate(lines,1) if needle in l]
        if hits: needle_map[needle]=hits
    line_index[path]=needle_map

# diff stats from immediate fleet53 candidate for relevant files
diff_stat=subprocess.check_output(['git','-C',REPO,'diff','--stat',BASELINE,COMMIT,'--','rust/apps/web/src/backend.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/remote.rs','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/crates/session-query/session-log-export','rust/apps/dsh/src/desktop.rs','rust/apps/dsh/src/desktop_remote.rs'],text=True)
relevant_diff=subprocess.check_output(['git','-C',REPO,'diff','--unified=3',BASELINE,COMMIT,'--','rust/apps/dsh-gpui/src/main.rs','rust/apps/web/src/backend.rs','rust/crates/cordis/src/js_bridge/node_worker.rs'],text=True)
# keep only a small artifact of first 64k; full diff remains reproducible by command
(EX/'fleet53-to-candidate-relevant.diff').write_text(relevant_diff[:65536])

out={
 'generated_at':utc(),
 'candidate_commit':COMMIT,
 'baseline_commit':BASELINE,
 'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),
 'oracle_file_comparisons':comparisons,
 'production_grep_facts':facts,
 'excerpts':excerpts,
 'oracle_excerpts':oracle_excerpts,
 'oracle_line_index':line_index,
 'fleet53_to_candidate_relevant_diff_stat':diff_stat,
 'exact_commands':[
  f'git -C {REPO} show {COMMIT}:<path>',
  f'git -C {REPO} diff --stat {BASELINE} {COMMIT} -- <relevant paths>',
  f'oracle checkout files under {ORACLE} at recorded HEAD',
 ],
}
(ART/'static-analysis.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
(ART/'candidate-typescript-oracle-file-comparison.json').write_text(json.dumps(comparisons,indent=2)+'\n')
print(json.dumps({'written':str(ART/'static-analysis.json'),'oracle_all_identical':all(x.get('byte_identical') for x in comparisons),'generated_at':out['generated_at']},indent=2))
