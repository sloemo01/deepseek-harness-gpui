#!/usr/bin/env python3
import datetime, hashlib, json, pathlib, subprocess
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/stop-click-cancel-residual')
STATIC=ART/'static'; STATIC.mkdir(exist_ok=True)
RUST='/Users/devin/repos/deepseek-harness-gpui'; TS='/Users/devin/repos/deepseek-harness'
C='6839679c8d6163bd9a392e397c242a1b385b661f'; PREV='94dca89161d346718661593dcac0d0b06be36273'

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
    out=f'# exact source: {commit}:{path}\n'+'\n'.join(numbered(txt,a,b) for a,b in ranges)
    write(name,out)
    return txt

rust_files={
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
excerpt(RUST,C,rust_files['input'],[(70,90),(160,242),(635,650),(1100,1117)],'rust-input-bar.txt')
excerpt(RUST,C,rust_files['prompt_error'],[(1,8),(52,75),(102,114)],'rust-prompt-error.txt')
excerpt(RUST,C,rust_files['session'],[(608,633)],'rust-session-cancel.txt')
excerpt(RUST,C,rust_files['commands'],[(837,860)],'rust-commands-cancel.txt')
excerpt(RUST,C,rust_files['live'],[(268,272)],'rust-live-cancel.txt')
excerpt(RUST,C,rust_files['agent_live'],[(995,1023),(1604,1612)],'rust-agent-cancel.txt')
excerpt(RUST,C,rust_files['main'],[(5225,5235),(13691,13705),(19073,19084),(19300,19304),(19956,19961)],'rust-gpui-stop-failure-routing.txt')
excerpt(RUST,C,rust_files['remote'],[(1678,1704),(1715,1769),(1802,1818)],'rust-native-session-control.txt')
excerpt(RUST,C,rust_files['manager'],[(846,862)],'rust-manager-status-receiver.txt')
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
paths=list(rust_files.values())
diffstat=run(['git','diff','--stat',PREV,C,'--',*paths],cwd=RUST)
diff=run(['git','diff','--unified=4',PREV,C,'--','rust/apps/dsh-gpui/src/main.rs'],cwd=RUST)
# Restrict the artifact diff to cancellation/error/toast context lines, not the huge central visual parity patch.
hunks=[]
for part in diff.split('\n@@'):
    if not part.strip():
        continue
    piece = part if part.startswith('diff --git') else '@@' + part
    low=piece.lower()
    tokens=['stop_composer','session.cancel()','runtime.error = some(error.to_string())','toast: none','notice: none','row::error','inputbarevent::stop','prompt_error']
    if any(k in low for k in tokens):
        hunks.append(piece)
interesting='\n'.join(hunks) or '(no diff hunks with cancellation/failure-toast tokens)'
write('diff-fleet45-to-candidate-relevant.txt','# diff stat\n'+diffstat+'\n# main.rs hunks containing cancellation/error/toast tokens\n'+interesting+'\n')
identity=[]
for f in paths:
    try: a=hashlib.sha256(gitshow(RUST,PREV,f).encode()).hexdigest()
    except Exception: a=None
    b=hashlib.sha256(gitshow(RUST,C,f).encode()).hexdigest()
    identity.append({'path':f,'fleet45_sha256':a,'candidate_sha256':b,'unchanged':a==b})
checks=[
 {'check':'primary stop derivation parity','result':'pass','candidate':'input_bar.rs:175 uses facts.running && !facts.subagent && !sending && (empty || facts.blocked)','oracle':'InputBar.tsx:376 uses running && subagent === null && !sending && (empty || blocked !== undefined)','note':'same discriminant shape; Rust boolean blocked is the projected presence fact'},
 {'check':'primary click dispatches Stop','result':'pass','candidate':'input_bar.rs:640-642 emits InputBarEvent::Stop; main.rs:5233 routes it to stop_composer','oracle':'InputBar.tsx:395-398 invokes stopAction when primaryStops'},
 {'check':'object cancellation stores promptError on failure','result':'pass','candidate':'session.rs:625-631','oracle':'session.ts:383-386'},
 {'check':'host cancellation preserves inbox','result':'pass','candidate':'commands.rs:837-859 -> live.rs:268-272 -> core agent live.rs:995-1023 with keep_inbox true; test live.rs:1604-1612','oracle':'commands.ts:523-542 uses keepInbox: true'},
 {'check':'Host api-session/status running updates reach ClientSessions','result':'fail','candidate':'git grep over rust/apps/dsh-gpui/src has no api-session/status or handle_session_status consumer; remote.rs:1678-1768 consumes only session/control projection frames, while manager.rs:847-861 has the uninvoked receiver','oracle':'client/index.ts:127-128 subscribes api-session/status and calls sessions.handleSessionStatus'},
 {'check':'GPUI consumes session prompt_error for composer toast','result':'fail','candidate':'git grep over rust/apps has no prompt_error/promptError consumer; main.rs:19082-19083 hardcodes InputBarFacts notice/toast to None despite prompt_error.rs:55-74 implementing oracle copy','oracle':'InputBar.tsx:71 reads promptError, 131-141 derives copy, 439-447 renders Toast'},
 {'check':'cancellation failure does not become shell transcript row','result':'fail','candidate':'main.rs:13697-13700 writes cancel failure into runtime.error; main.rs:19300-19304 clones runtime.error and 19956-19960 appends it as transcript Row::Error','oracle':'apply.ts:262-266 swallows cancellation rejection because promptError is the surface; service.ts:553-558 documents promptError failure surfacing'}]
analysis={
 'candidate_commit':C,
 'fleet45_candidate':PREV,
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'oracle_head':oracle_head,
 'file_identity':identity,
 'fleet45_delta':'Cancellation files changed broadly since fleet45, but the decisive stop/cancel semantics remain: primary Stop derivation/click routing and keep-inbox cancellation are still oracle-shaped, while rust/apps still has no prompt_error consumer, InputBarFacts.toast is hardcoded None, and cancellation failure is stored in runtime.error and rendered as Row::Error.',
 'mechanical_checks':checks,
 'static_conclusion':'SCC-1 remains residual at exact candidate 6839679c: stop/cancel failures bypass the oracle promptError composer toast and are routed to a shell transcript error row. Separately, the GPUI app no longer subscribes to api-session/status, so the live running bit never reaches ClientSessions and the composer cannot derive its Stop state.'
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
print(json.dumps({'oracle_head':oracle_head,'negative':neg.strip() or 'no matches','checks':checks},indent=2))
