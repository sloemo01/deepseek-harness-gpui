#!/usr/bin/env python3
import subprocess,hashlib,json,re,os
from pathlib import Path
from datetime import datetime,timezone
R='/Users/devin/repos/deepseek-harness-gpui'
O='/Users/devin/repos/deepseek-harness'
C='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
F45='94dca89161d346718661593dcac0d0b06be36273'
F50='2af33fae601a4cfcadca2582fa313f4737286564'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/commands-compact-export-feedback-residual')
EX=ART/'excerpts'; EX.mkdir(exist_ok=True)
commands=[]
def run(args,check=True):
    commands.append({'at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'cmd':' '.join(args)})
    return subprocess.run(args,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE,check=check)
def show(c,p):
    r=run(['git','-C',R,'show',f'{c}:{p}'],check=False)
    if r.returncode: return None
    return r.stdout
def sha(s): return hashlib.sha256(s.encode()).hexdigest() if s is not None else None
def line_of(text, needle):
    if text is None: return None
    i=text.find(needle)
    return None if i<0 else text[:i].count('\n')+1
def excerpt(path,start,end,name,commit=C):
    text=show(commit,path)
    if text is None: return None
    lines=text.splitlines()
    selected='\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(start,min(end,len(lines))+1))+'\n'
    out=EX/name
    out.write_text(f'# exact commit {commit} {path}:{start}-{end}\n'+selected)
    return {'file':str(out.relative_to(ART)),'path':path,'start':start,'end':end,'sha256':sha(selected)}
# Excerpts, exact candidate.
excerpts=[]
for args in [
 ('rust/migration/validation/gpui-desktop-backend-contract.md',30,72,'contract-commands-gap.txt'),
 ('rust/apps/web/src/backend.rs',2217,2225,'backend-command-registry-field.txt'),
 ('rust/apps/web/src/backend.rs',2540,2565,'backend-command-registry-construction.txt'),
 ('rust/apps/web/src/backend.rs',5078,5093,'backend-commands-list.txt'),
 ('rust/apps/dsh/src/desktop_remote.rs',806,823,'desktop-remote-inventory-registration.txt'),
 ('rust/crates/boot/app-boot/src/units/u093a/factories.rs',982,1015,'boot-separate-command-runtime.txt'),
 ('rust/crates/interaction/commands/src/units/u007c/js_mirror.rs',74,112,'command-mirror-hollow-agent.txt'),
 ('rust/crates/interaction/commands/src/units/u007c/runtime.rs',730,790,'command-runtime-execute-oracle-shape.txt'),
 ('rust/crates/cordis/src/js_bridge/node_worker.rs',4708,4786,'node-worker-projections.txt'),
 ('rust/crates/cordis/src/js_bridge/node_worker.rs',4790,4810,'node-worker-methodless-fallback.txt'),
 ('rust/crates/cordis/src/js_bridge/node_worker.rs',5942,5967,'node-worker-command-invocation.txt'),
 ('rust/crates/cordis/src/js_bridge/node_worker.rs',5981,6005,'node-worker-response-buffering.txt'),
 ('rust/crates/cordis/src/js_bridge/node_worker.rs',4170,4257,'connection-fetch-route-buffering.txt'),
 ('rust/apps/dsh-gpui/src/main.rs',12295,12316,'gpui-execute-command-line.txt'),
 ('rust/crates/api/session-controller/src/units/u003/session.rs',650,670,'session-command-remote-bool.txt'),
 ('rust/crates/client/ui-commands/src/units/u144b/surface.rs',601,623,'ui-command-correct-unmatched-mapping.txt'),
 ('rust/apps/dsh-gpui/src/main.rs',20353,20368,'gpui-session-download-fixed-json.txt'),
 ('rust/apps/dsh/src/desktop.rs',166,168,'desktop-private-admission.txt'),
 ('rust/apps/dsh/src/desktop.rs',245,254,'desktop-webserver-attach.txt'),
 ('rust/crates/boot/app-boot/src/units/u093a/inventory.rs',514,522,'session-log-export-legacy-admission.txt'),
 ('rust/crates/bundle/web-app/oracle/cordis.patch.yml',66,69,'webapp-session-log-export-entry.txt'),
]:
    r=excerpt(*args)
    if r: excerpts.append(r)
# Oracle excerpts (read-only oracle checkout, exact head recorded).
def oracle_excerpt(path,start,end,name):
    p=Path(O)/path
    lines=p.read_text().splitlines()
    selected='\n'.join(f'{i:6d}\t{lines[i-1]}' for i in range(start,min(end,len(lines))+1))+'\n'
    out=EX/name
    out.write_text(f'# oracle checkout {path}:{start}-{end}\n'+selected)
    return {'file':str(out.relative_to(ART)),'path':path,'start':start,'end':end,'sha256':sha(selected),'oracle':True}
for args in [
 ('packages/interaction/commands/src/index.ts',314,320,'oracle-commands-list.txt'),
 ('packages/interaction/commands/src/index.ts',360,430,'oracle-commands-execute.txt'),
 ('packages/compaction/command-compact/src/index.ts',59,80,'oracle-compact-execute.txt'),
 ('packages/compaction/command-compact/src/index.ts',86,108,'oracle-compact-registration.txt'),
 ('packages/feedback/command-feedback/src/index.ts',59,82,'oracle-feedback-record.txt'),
 ('packages/feedback/command-feedback/src/index.ts',118,127,'oracle-feedback-registration.txt'),
 ('packages/session-query/session-log-export/src/client/index.ts',62,84,'oracle-export-menu-and-command-listener.txt'),
 ('packages/session-query/session-log-export/src/client/controller.ts',113,126,'oracle-export-download-controller.txt'),
 ('packages/session-query/session-log-export/src/index.ts',80,103,'oracle-export-command-route-registration.txt'),
 ('packages/session-query/session-log-export/src/index.ts',187,225,'oracle-export-service-requirements.txt'),
 ('packages/session-query/session-log-export/src/archive.ts',620,690,'oracle-archive-streaming.txt'),
 ('apps/desktop-host/src/index.ts',159,164,'oracle-desktop-authentication.txt'),
]:
    excerpts.append(oracle_excerpt(*args))
# Whole-file and targeted comparisons.
paths=['rust/apps/dsh/src/desktop_remote.rs','rust/apps/web/src/backend.rs','rust/crates/boot/app-boot/src/units/u093a/factories.rs','rust/crates/interaction/commands/src/units/u007c/js_mirror.rs','rust/crates/interaction/commands/src/units/u007c/runtime.rs','rust/crates/cordis/src/js_bridge/node_worker.rs','rust/apps/dsh-gpui/src/main.rs','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/client/ui-commands/src/units/u144b/surface.rs','rust/apps/dsh/src/desktop.rs','rust/crates/session-query/session-log-export/src/units/u030b/archive.rs','rust/migration/validation/gpui-desktop-backend-contract.md']
rows=[]
for p in paths:
    row={'path':p}
    for label,commit in [('fleet45',F45),('fleet50',F50),('candidate',C)]:
        text=show(commit,p)
        row[label+'_sha256']=sha(text)
        row[label+'_exists']=text is not None
    row['identical_to_fleet50']=row['fleet50_sha256']==row['candidate_sha256'] and row['candidate_exists']
    row['identical_to_fleet45']=row['fleet45_sha256']==row['candidate_sha256'] and row['candidate_exists']
    rows.append(row)
# Grep facts, exact commit.
def grep(pattern,paths):
    args=['git','-C',R,'grep','-n','-E',pattern,C,'--']+paths
    r=run(args,check=False)
    return {'pattern':pattern,'paths':paths,'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr,'hits':[x for x in r.stdout.splitlines() if x]}
greps={
 'production_commands_execute_registration':grep(r'register_unary\([^\n]*"commands"[^\n]*"execute"|register\([^\n]*commands/execute', ['rust/apps/web/src','rust/apps/dsh/src','rust/crates/boot']),
 'desktop_authentication_composition':grep(r'DesktopAuthenticationProvider|authentication-desktop|dsh-host-authentication-desktop', ['rust/apps/dsh/src','rust/crates/boot','rust/crates/bundle']),
 'gpui_command_executed_listener':grep(r'command/executed', ['rust/apps/dsh-gpui/src']),
 'gpui_export_route_use':grep(r'session\.export|includeDescendants', ['rust/apps/dsh-gpui/src']),
 'compaction_projection':grep(r'makeCompactionProjection|compaction = make|serviceRegistry\.compaction', ['rust/crates/cordis/src/js_bridge/node_worker.rs']),
 'export_service_projection':grep(r'makeSessionQueryProjection|makeSessionPersistenceProjection|makeAttachmentsProjection|serviceRegistry\.sessionQuery|serviceRegistry\.sessionPersistence|serviceRegistry\.attachments', ['rust/crates/cordis/src/js_bridge/node_worker.rs']),
}
# Direct source facts.
backend=show(C,'rust/apps/web/src/backend.rs')
boot=show(C,'rust/crates/boot/app-boot/src/units/u093a/factories.rs')
mirror=show(C,'rust/crates/interaction/commands/src/units/u007c/js_mirror.rs')
worker=show(C,'rust/crates/cordis/src/js_bridge/node_worker.rs')
main=show(C,'rust/apps/dsh-gpui/src/main.rs')
desktop=show(C,'rust/apps/dsh/src/desktop.rs')
contract=show(C,'rust/migration/validation/gpui-desktop-backend-contract.md')
facts={
 'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':C,
 'fleet45_commit':F45,
 'fleet50_commit':F50,
 'oracle_commit':run(['git','-C',O,'rev-parse','HEAD']).stdout.strip(),
 'file_comparisons':rows,
 'greps':greps,
 'line_facts':{
   'contract_commands_execute_not_composed':line_of(contract,'`commands/execute` `{agentId,line,submittedAttachments}` is consumed by the shell but is **not composed**'),
   'contract_gpui_bc004':line_of(contract,'GPUI-BC-004'),
   'backend_command_runtime_field':line_of(backend,'command_runtime: Arc<CommandRuntime>'),
   'backend_command_runtime_new':line_of(backend,'command_runtime: Arc::new(CommandRuntime::new())'),
   'backend_commands_list_registration':line_of(backend,'register_unary(&mut dispatcher, "commands", "list"'),
   'boot_command_runtime_new':line_of(boot,'runtime: Arc::new(CommandRuntime::new()),'),
   'mirror_hollow_agent_projection':line_of(mirror,'let agent = Value::Object'),
   'worker_methodless_named_service_fallback':line_of(worker,'if (serviceNames.has(name)) return {};'),
   'worker_response_arraybuffer':line_of(worker,'await response.arrayBuffer()'),
   'worker_route_response_arraybuffer':line_of(worker,'const bytes = Buffer.from(await response.arrayBuffer());'),
   'gpui_execute_command_line':line_of(main,'fn execute_command_line'),
   'gpui_execute_error_only_branch':line_of(main,'if let Err(error) = session.command(line).await'),
   'gpui_fixed_json_download':line_of(main,'dsh-session-log.json'),
   'gpui_fixed_json_write':line_of(main,'std::fs::write(path, log.clone())'),
   'desktop_private_admission':line_of(desktop,'DesktopAdmission::new'),
   'desktop_webserver_attach':line_of(desktop,'.with_webserver(webserver)'),
 },
 'excerpts':excerpts,
}
(ART/'static-analysis.json').write_text(json.dumps(facts,indent=2)+'\n')
(ART/'commands.log').write_text('\n'.join(x['at']+' $ '+x['cmd'] for x in commands)+'\n')
# Hashes for small excerpts.
lines=[]
for x in excerpts:
    data=(ART/x['file']).read_bytes()
    lines.append(hashlib.sha256(data).hexdigest()+'  '+x['file'])
(ART/'excerpts-sha256.txt').write_text('\n'.join(lines)+'\n')
print(json.dumps({'facts':facts['line_facts'],'grep_exit':{k:v['exit'] for k,v in greps.items()}},indent=2))
