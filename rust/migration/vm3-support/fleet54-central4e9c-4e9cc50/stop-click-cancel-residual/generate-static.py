#!/usr/bin/env python3
import datetime, hashlib, json, pathlib, subprocess
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/stop-click-cancel-residual')
STATIC=ART/'static'; STATIC.mkdir(exist_ok=True)
RUST='/Users/devin/repos/deepseek-harness-gpui'; TS='/Users/devin/repos/deepseek-harness'
C='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'; F45='94dca89161d346718661593dcac0d0b06be36273'
def run(cmd,cwd=None,check=True):
 r=subprocess.run(cmd,cwd=cwd,text=True,capture_output=True)
 if check and r.returncode: raise RuntimeError((cmd,r.stderr))
 return r.stdout
def gitshow(repo,commit,path): return run(['git','show',f'{commit}:{path}'],cwd=repo)
def numbered(txt,start,end):
 lines=txt.splitlines(); return ''.join(f'{i:6}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))
def write(name,content): (STATIC/name).write_text(content)
def excerpt(repo,commit,path,ranges,name):
 txt=gitshow(repo,commit,path)
 write(name,f'# exact source: {commit}:{path}\n'+'\n'.join(numbered(txt,a,b) for a,b in ranges))
 return txt
paths={
'input':'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
'prompt_error':'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs',
'session':'rust/crates/api/session-controller/src/units/u003/session.rs',
'commands':'rust/crates/api/session-controller/src/units/u002/commands.rs',
'live':'rust/crates/api/session-controller/src/units/u002/live.rs',
'agent_live':'rust/crates/core/agent/src/live.rs',
'main':'rust/apps/dsh-gpui/src/main.rs',
'remote':'rust/apps/dsh-gpui/src/remote.rs',
'manager':'rust/crates/api/session-controller/src/units/u003/manager.rs',
}
excerpt(RUST,C,paths['input'],[(70,90),(168,242),(635,648),(1105,1125)],'rust-input-bar.txt')
excerpt(RUST,C,paths['prompt_error'],[(1,8),(52,75),(102,114)],'rust-prompt-error.txt')
excerpt(RUST,C,paths['session'],[(608,633),(1007,1028),(1371,1381)],'rust-session-cancel-running.txt')
excerpt(RUST,C,paths['commands'],[(840,860)],'rust-commands-cancel.txt')
excerpt(RUST,C,paths['live'],[(260,276)],'rust-live-cancel.txt')
excerpt(RUST,C,paths['agent_live'],[(990,1030)],'rust-agent-cancel.txt')
excerpt(RUST,C,paths['main'],[(5128,5142),(7138,7205),(13574,13588),(18782,18860),(18925,18972),(19300,19325),(19948,19966)],'rust-gpui-stop-failure-routing.txt')
excerpt(RUST,C,paths['remote'],[(1678,1810)],'rust-native-session-control.txt')
excerpt(RUST,C,paths['manager'],[(742,780),(846,862)],'rust-manager-control-and-status.txt')
excerpt(RUST,C,'rust/crates/api/session-controller/src/units/u003/wire.rs',[(963,980)],'rust-session-control-wire.txt')
# fleet45 comparator: exact prior evidence that gpui remote consumed status.
excerpt(RUST,F45,'rust/apps/dsh-gpui/src/remote.rs',[(1728,1760),(1826,1845)],'fleet45-gpui-status-forwarding.txt')
oracle_head=run(['git','rev-parse','HEAD'],cwd=TS).strip()
excerpt(TS,oracle_head,'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',[(64,72),(123,141),(376,398),(439,447)],'oracle-inputbar.txt')
excerpt(TS,oracle_head,'packages/client/ui-conversation/src/client/apply.ts',[(262,266)],'oracle-apply.txt')
excerpt(TS,oracle_head,'packages/client/ui-conversation/src/client/service.ts',[(553,558)],'oracle-service-cancel.txt')
excerpt(TS,oracle_head,'packages/api/session-controller/src/client/sessions/session.ts',[(371,388)],'oracle-session-cancel.txt')
excerpt(TS,oracle_head,'packages/api/session-controller/src/client/index.ts',[(120,132)],'oracle-client-status-subscription.txt')
excerpt(TS,oracle_head,'packages/api/session-controller/src/index.ts',[(197,214)],'oracle-host-status-emission.txt')
excerpt(TS,oracle_head,'packages/api/session-controller/src/commands.ts',[(523,542)],'oracle-commands-cancel.txt')
neg=run(['git','grep','-n','-E','prompt_error|promptError|PromptErrorToastMachine|prompt_error_text',C,'--','rust/apps'],cwd=RUST,check=False)
write('negative-grep-prompt-error.txt',neg or '(no matches)\n')
statusgrep=run(['git','grep','-n','-E','api-session/status|handle_session_status',C,'--','rust/apps/dsh-gpui/src'],cwd=RUST,check=False)
write('negative-grep-status-consumer.txt',statusgrep or '(no matches)\n')
prod_session_events=run(['git','grep','-n','-E','handle_session_(added|removed|status|activity)',C,'--','rust/apps/dsh-gpui/src'],cwd=RUST,check=False)
write('grep-gpui-session-event-consumers.txt',prod_session_events or '(no matches)\n')
identity=[]
for f in paths.values():
 try: a=hashlib.sha256(gitshow(RUST,F45,f).encode()).hexdigest()
 except Exception: a=None
 b=hashlib.sha256(gitshow(RUST,C,f).encode()).hexdigest()
 identity.append({'path':f,'fleet45_sha256':a,'candidate_sha256':b,'unchanged':a==b})
checks=[
 {'check':'primary stop derivation parity','result':'pass-static','candidate':'input_bar.rs:175 uses facts.running && !facts.subagent && !sending && (empty || facts.blocked)','oracle':'InputBar.tsx:376 uses running && subagent === null && !sending && (empty || blocked !== undefined)'},
 {'check':'primary click dispatches Stop','result':'pass-static','candidate':'input_bar.rs:640-642 emits InputBarEvent::Stop; main.rs:5140 routes it to stop_composer','oracle':'InputBar.tsx:395-398 invokes stopAction when primaryStops'},
 {'check':'object cancellation stores promptError on failure','result':'pass-static','candidate':'session.rs:625-631','oracle':'session.ts:383-386'},
 {'check':'host cancellation preserves inbox','result':'pass-static','candidate':'commands.rs:852-859 -> live.rs:268-272 -> core agent live.rs with keep_inbox true','oracle':'commands.ts:523-542 uses keepInbox: true'},
 {'check':'Host api-session/status running updates reach ClientSessions in GPUI','result':'fail','candidate':'git grep over rust/apps/dsh-gpui/src has no api-session/status or handle_session_status production consumer; remote.rs:1678-1768 consumes only session/control projection frames; apply_host_event main.rs:7138-7204 handles model/goal/plugin/web/credentials events but no api-session/* branch; manager.rs:847-861 receiver is uninvoked','oracle':'client/index.ts:127-128 subscribes api-session/status and calls sessions.handleSessionStatus'},
 {'check':'session/control projection frames carry running bit','result':'fail-negative','candidate':'wire SessionControlFrame is only Baseline or Projection key/value changes (u003/wire.rs:970-980); manager.handle_control_frame only seeds/applies projection values (manager.rs:742-762) and never calls handle_running'},
 {'check':'GPUI consumes session prompt_error for composer toast','result':'fail','candidate':'git grep over rust/apps has no prompt_error/promptError consumer; main.rs:18965-18966 hardcodes InputBarFacts notice/toast to None despite prompt_error.rs:55-74 implementing oracle copy','oracle':'InputBar.tsx:71 reads promptError, 131-141 derives copy, 439-447 renders Toast'},
 {'check':'cancellation failure does not become shell transcript row','result':'fail','candidate':'main.rs:13580-13584 writes cancel failure into runtime.error; main.rs:19957-19961 appends it as transcript Row::Error','oracle':'apply.ts:262-266 swallows cancellation rejection because promptError is the surface; service.ts:553-558 documents promptError failure surfacing'}]
analysis={
 'candidate_commit':C,'fleet45_candidate':F45,'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),'oracle_head':oracle_head,
 'file_identity':identity,
 'mechanical_checks':checks,
 'static_conclusion':'At exact candidate 4e9cc501, SCC-1 remains residual: cancellation failure is routed to runtime.error/Row::Error and InputBarFacts.toast remains None. SCC-2 also remains structurally residual relative to fleet53/new relative to fleet45: GPUI has no api-session/status consumer or alternate running-bit relay, even though fleet45 remote.rs forwarded it.'
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
print(json.dumps({'oracle_head':oracle_head,'checks':len(checks)},indent=2))
