#!/usr/bin/env python3
import datetime, hashlib, json, pathlib, subprocess
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/stop-click-cancel-residual')
STATIC=ART/'static'; STATIC.mkdir(exist_ok=True)
RUST='/Users/devin/repos/deepseek-harness-gpui'; TS='/Users/devin/repos/deepseek-harness'
C='95f4830e7a686e3877023d3e25579d64674e42f2'; PREV='94dca89161d346718661593dcac0d0b06be36273'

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
}
excerpt(RUST,C,rust_files['input'],[(170,205),(725,742),(1188,1215)],'rust-input-bar.txt')
excerpt(RUST,C,rust_files['prompt_error'],[(50,80),(118,128)],'rust-prompt-error.txt')
excerpt(RUST,C,rust_files['session'],[(600,635)],'rust-session-cancel.txt')
excerpt(RUST,C,rust_files['commands'],[(850,882)],'rust-commands-cancel.txt')
excerpt(RUST,C,rust_files['live'],[(292,304)],'rust-live-cancel.txt')
excerpt(RUST,C,rust_files['agent_live'],[(976,1010),(1545,1562)],'rust-agent-cancel.txt')
excerpt(RUST,C,rust_files['main'],[(5064,5072),(13773,13822),(19196,19210),(19396,19405),(20096,20108)],'rust-gpui-stop-failure-routing.txt')
# Oracle exact HEAD blobs, not mutable file bytes.
oracle_head=run(['git','rev-parse','HEAD'],cwd=TS).strip()
excerpt(TS,oracle_head,'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',[(64,75),(106,145),(376,398),(439,447),(548,582)],'oracle-inputbar.txt')
excerpt(TS,oracle_head,'packages/client/ui-conversation/src/client/apply.ts',[(258,268)],'oracle-apply.txt')
excerpt(TS,oracle_head,'packages/client/ui-conversation/src/client/service.ts',[(548,560)],'oracle-service-cancel.txt')
excerpt(TS,oracle_head,'packages/api/session-controller/src/client/sessions/session.ts',[(371,388)],'oracle-session-cancel.txt')
excerpt(TS,oracle_head,'packages/api/session-controller/src/commands.ts',[(523,542)],'oracle-commands-cancel.txt')
# Negative consumer grep under rust/apps.
neg=run(['git','grep','-n','-E','prompt_error|promptError|PromptErrorToastMachine|prompt_error_text',C,'--','rust/apps'],cwd=RUST,check=False)
write('negative-grep-prompt-error.txt',neg or '(no matches)\n')
# Exact relevant-file diff/stat and identity.
paths=list(rust_files.values())
diffstat=run(['git','diff','--stat',PREV,C,'--',*paths],cwd=RUST)
diff=run(['git','diff','--unified=4',PREV,C,'--','rust/crates/api/session-controller/src/units/u002/live.rs','rust/apps/dsh-gpui/src/main.rs'],cwd=RUST)
write('diff-fleet45-to-candidate-relevant.txt','# diff stat\n'+diffstat+'\n# focused diff (live.rs plus main.rs)\n'+diff)
identity=[]
for f in paths:
 a=hashlib.sha256(gitshow(RUST,PREV,f).encode()).hexdigest()
 b=hashlib.sha256(gitshow(RUST,C,f).encode()).hexdigest()
 identity.append({'path':f,'fleet45_sha256':a,'candidate_sha256':b,'unchanged':a==b})
checks=[
 {'check':'primary stop derivation parity','result':'pass','candidate':'input_bar.rs:179 uses facts.running && !facts.subagent && !sending && (empty || facts.blocked)','oracle':'InputBar.tsx:376 uses running && subagent === null && !sending && (empty || blocked !== undefined)','note':'same discriminant shape; Rust boolean blocked is the projected presence fact'},
 {'check':'primary click dispatches Stop','result':'pass','candidate':'input_bar.rs:725-742 emits InputBarEvent::Stop; main.rs:5069 routes it to stop_composer','oracle':'InputBar.tsx:396-398 invokes stopAction when primaryStops'},
 {'check':'object cancellation stores promptError on failure','result':'pass','candidate':'session.rs:609-633, especially 626-631','oracle':'session.ts:378-386'},
 {'check':'host cancellation preserves inbox','result':'pass','candidate':'commands.rs:859-880 -> live.rs:297-301 -> core agent live.rs:980-1008 with keep_inbox true; test live.rs:1550','oracle':'commands.ts:528-540 uses keepInbox: true'},
 {'check':'GPUI consumes session prompt_error for composer toast','result':'fail','candidate':'git grep over rust/apps has no prompt_error/promptError consumer; main.rs:19204-19205 hardcodes InputBarFacts notice/toast to None despite prompt_error.rs:57-75 implementing oracle copy','oracle':'InputBar.tsx:71 reads promptError, 132-141 derives copy, 440-445 renders Toast'},
 {'check':'cancellation failure does not become shell transcript row','result':'fail','candidate':'main.rs:13797-13806 writes cancel failure into runtime.error; main.rs:19401/20101-20105 appends runtime_error as transcript Row::Error','oracle':'apply.ts:263-265 swallows cancellation rejection because promptError is the surface; service.ts:553-558 documents promptError failure surfacing'}]
analysis={
 'candidate_commit':C,
 'fleet45_candidate':PREV,
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'oracle_head':oracle_head,
 'file_identity':identity,
 'fleet45_delta':'input_bar/prompt_error/session/commands/core-agent cancellation files are byte-identical; live.rs delta is title-backend wiring only; main.rs changed broadly for central5fb visual parity but the cancellation failure-routing and hardcoded toast=None lines remain.',
 'mechanical_checks':checks,
 'static_conclusion':'SCC-1 remains residual at exact candidate: stop/cancel failures bypass the oracle promptError composer toast and are routed to a shell transcript error row.'
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
commands='''# Exact validation commands/operations for fleet48 stop-click-cancel-residual
# Rust candidate evidence used git show/git grep at exact commit 95f4830e7a686e3877023d3e25579d64674e42f2 only.

mkdir -p /Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/stop-click-cancel-residual
cat /Users/devin/dsh-fleet48-runtime/build-manifest.json
shasum -a 256 /Users/devin/dsh-fleet48-runtime/dsh /Users/devin/dsh-fleet48-runtime/dsh-gpui
stat -f '%Sm %N' -t '%Y-%m-%dT%H:%M:%SZ' /Users/devin/dsh-fleet48-runtime/dsh /Users/devin/dsh-fleet48-runtime/dsh-gpui

cd /Users/devin/repos/deepseek-harness-gpui
git cat-file -e 95f4830e7a686e3877023d3e25579d64674e42f2^{commit}
git show 95f4830e7a686e3877023d3e25579d64674e42f2:rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs
git show 95f4830e7a686e3877023d3e25579d64674e42f2:rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs
git show 95f4830e7a686e3877023d3e25579d64674e42f2:rust/crates/api/session-controller/src/units/u003/session.rs
git show 95f4830e7a686e3877023d3e25579d64674e42f2:rust/crates/api/session-controller/src/units/u002/commands.rs
git show 95f4830e7a686e3877023d3e25579d64674e42f2:rust/crates/api/session-controller/src/units/u002/live.rs
git show 95f4830e7a686e3877023d3e25579d64674e42f2:rust/crates/core/agent/src/live.rs
git show 95f4830e7a686e3877023d3e25579d64674e42f2:rust/apps/dsh-gpui/src/main.rs
git grep -n -E 'prompt_error|promptError|PromptErrorToastMachine|prompt_error_text' 95f4830e7a686e3877023d3e25579d64674e42f2 -- rust/apps
git diff --stat 94dca89161d346718661593dcac0d0b06be36273 95f4830e7a686e3877023d3e25579d64674e42f2 -- <relevant cancellation files>

cd /Users/devin/repos/deepseek-harness
git rev-parse HEAD
# oracle excerpts were read with git show <oracle-head>:path, not mutable working-tree bytes

python3 -m py_compile .../run-runtime.py .../macgui.py
python3 .../run-runtime.py > .../runtime-driver.stdout.log 2> .../runtime-driver.stderr.log
# NVIDIA_NIM_API_KEY was injected by the execution-tool secret mechanism only; never written to artifacts.
# Runtime lock is exactly /tmp/dsh48-runtime-lock via atomic mkdir, held for the whole interaction, and removed after process-tree kill.
'''
(ART/'commands.txt').write_text(commands)
print(json.dumps({'oracle_head':oracle_head,'checks':len(checks),'negative':neg.strip() or 'no matches'}))
