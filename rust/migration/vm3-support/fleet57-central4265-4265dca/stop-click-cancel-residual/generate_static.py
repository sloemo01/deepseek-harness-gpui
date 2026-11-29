#!/usr/bin/env python3
import datetime, hashlib, json, pathlib, subprocess

ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/stop-click-cancel-residual')
STATIC=ART/'static'; STATIC.mkdir(exist_ok=True)
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
ORACLE=pathlib.Path('/Users/devin/repos/deepseek-harness')
C='4265dcaee0524760e053106a80a1dab890e3831f'
F56='71192adb8480ad4c6102f808a241edc620829e61'
F45='94dca89161d346718661593dcac0d0b06be36273'

def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def run(repo,args,check=True):
    r=subprocess.run(['git','-C',str(repo),*args],text=True,capture_output=True)
    if check and r.returncode: raise RuntimeError((args,r.stderr))
    return r
def show(repo,commit,path): return run(repo,['show',f'{commit}:{path}']).stdout
def sha_text(s): return hashlib.sha256(s.encode()).hexdigest()
def numbered(text,start,end):
    lines=text.splitlines()
    return ''.join(f'{i:6d}\t{lines[i-1]}\n' for i in range(start,min(end,len(lines))+1))
def excerpt(name,repo,commit,path,ranges):
    text=show(repo,commit,path)
    body=''.join(f'\n--- {path}:{a}-{b} at {commit}\n'+numbered(text,a,b) for a,b in ranges)
    (STATIC/name).write_text(body.strip()+'\n')
    return body

def grep_output(name,args):
    r=run(RUST,args,check=False)
    content='command: git -C /Users/devin/repos/deepseek-harness-gpui '+' '.join(args)+'\nexit: '+str(r.returncode)+'\nstdout:\n'+r.stdout+'\nstderr:\n'+r.stderr
    (STATIC/name).write_text(content)
    return {'command':'git '+' '.join(args),'exit':r.returncode,'stdout':r.stdout,'stderr':r.stderr}

# Exact candidate Rust excerpts.
excerpt('rust-input-bar.txt',RUST,C,'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',[(160,210),(635,650),(1100,1125)])
excerpt('rust-prompt-error.txt',RUST,C,'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs',[(1,75)])
excerpt('rust-session-cancel-running.txt',RUST,C,'rust/crates/api/session-controller/src/units/u003/session.rs',[(125,142),(388,405),(608,633)])
excerpt('rust-manager-control-and-status.txt',RUST,C,'rust/crates/api/session-controller/src/units/u003/manager.rs',[(573,580),(742,762),(846,862),(879,906)])
excerpt('rust-session-control-wire.txt',RUST,C,'rust/crates/api/session-controller/src/units/u003/wire.rs',[(110,130),(963,980)])
excerpt('rust-native-session-control.txt',RUST,C,'rust/apps/dsh-gpui/src/remote.rs',[(1689,1800)])
excerpt('rust-gpui-stop-failure-routing.txt',RUST,C,'rust/apps/dsh-gpui/src/main.rs',[(3330,3460),(5065,5095),(7074,7154),(13530,13544),(18750,18835),(18885,18934),(19935,19941)])
excerpt('rust-commands-cancel.txt',RUST,C,'rust/crates/api/session-controller/src/units/u002/commands.rs',[(837,860)])
excerpt('rust-live-cancel.txt',RUST,C,'rust/crates/api/session-controller/src/units/u002/live.rs',[(268,272)])
excerpt('rust-agent-cancel.txt',RUST,C,'rust/crates/core/agent/src/live.rs',[(995,1023)])
# fleet45 forwarding comparator.
excerpt('fleet45-gpui-status-forwarding.txt',RUST,F45,'rust/apps/dsh-gpui/src/remote.rs',[(1815,1845)])

oracle_head=run(ORACLE,['rev-parse','HEAD']).stdout.strip()
# Exact oracle excerpts, resolved to immutable commit rather than mutable files.
excerpt('oracle-client-status-subscription.txt',ORACLE,oracle_head,'packages/api/session-controller/src/client/index.ts',[(121,140)])
excerpt('oracle-host-status-emission.txt',ORACLE,oracle_head,'packages/api/session-controller/src/index.ts',[(197,219)])
excerpt('oracle-inputbar.txt',ORACLE,oracle_head,'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',[(60,145),(365,405),(437,447)])
excerpt('oracle-apply.txt',ORACLE,oracle_head,'packages/client/ui-conversation/src/client/apply.ts',[(262,266)])
excerpt('oracle-service-cancel.txt',ORACLE,oracle_head,'packages/client/ui-conversation/src/client/service.ts',[(553,558)])
excerpt('oracle-commands-cancel.txt',ORACLE,oracle_head,'packages/api/session-controller/src/commands.ts',[(523,542)])
excerpt('oracle-session-cancel.txt',ORACLE,oracle_head,'packages/api/session-controller/src/client/sessions/session.ts',[(360,395)])

negative_status=grep_output('negative-grep-status-consumer.txt',['grep','-n','-E','api-session/status|handle_session_status',C,'--','rust/apps/dsh-gpui/src'])
negative_prompt=grep_output('negative-grep-prompt-error.txt',['grep','-n','-E','prompt_error|promptError|PromptErrorToastMachine|prompt_error_text',C,'--','rust/apps'])
grep_output('grep-gpui-session-event-consumers.txt',['grep','-n','-E','handle_session_(added|removed|status|activity)|API_SESSION_(STATUS|ADDED|REMOVED|ACTIVITY)',C,'--','rust/apps/dsh-gpui/src'])
grep_output('grep-session-event-constants.txt',['grep','-n','-E','API_SESSION_(STATUS|ADDED|REMOVED|ACTIVITY)|api-session/status',C,'--','rust/crates/api/session-controller/src','rust/crates/api/remotes/src'])

files=[
'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
'rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs',
'rust/crates/api/session-controller/src/units/u003/session.rs',
'rust/crates/api/session-controller/src/units/u002/commands.rs',
'rust/crates/api/session-controller/src/units/u002/live.rs',
'rust/crates/core/agent/src/live.rs',
'rust/apps/dsh-gpui/src/main.rs',
'rust/apps/dsh-gpui/src/remote.rs',
'rust/crates/api/session-controller/src/units/u003/manager.rs',
'rust/crates/api/session-controller/src/units/u003/wire.rs',
'rust/crates/api/session-controller/src/units/u002/composer.rs',
]
identity=[]
for path in files:
    def text_at(commit):
        r=run(RUST,['show',f'{commit}:{path}'],check=False)
        return r.stdout if r.returncode==0 else None
    cur=text_at(C); f56=text_at(F56); f45=text_at(F45)
    identity.append({
        'path':path,
        'candidate_sha256':sha_text(cur) if cur is not None else None,
        'fleet56_sha256':sha_text(f56) if f56 is not None else None,
        'fleet45_sha256':sha_text(f45) if f45 is not None else None,
        'unchanged_from_fleet56':cur==f56,
        'unchanged_from_fleet45':cur==f45,
    })

checks=[
 {'check':'primary stop derivation parity','result':'pass-static','candidate':'input_bar.rs:175 exactly implements facts.running && !facts.subagent && !sending && (empty || facts.blocked); independent stop is additionally rendered only when interruptible at input_bar.rs:192-193,1101-1112','oracle':'InputBar.tsx:376 primaryStops and :383 interruptible are the same logical shape'},
 {'check':'primary click dispatches Stop','result':'pass-static','candidate':'input_bar.rs:640-642 emits InputBarEvent::Stop; main.rs:5082 routes it to stop_composer','oracle':'InputBar.tsx:395-398 invokes stopAction when primaryStops'},
 {'check':'object cancellation stores promptError on failure','result':'pass-static','candidate':'session.rs:625-631 stores PromptError op Stop and marks dirty; session.rs:137,401 expose it on SessionSnapshot','oracle':'session.ts stores promptError and marks dirty'},
 {'check':'host cancellation preserves inbox','result':'pass-static','candidate':'commands.rs:852-859 -> live.rs:268-272 -> core agent live.rs:995-1023 with keep_inbox true','oracle':'commands.ts:523-542 uses keepInbox true'},
 {'check':'Host api-session/status running updates reach ClientSessions in GPUI','result':'fail','candidate':'exact-commit git grep over rust/apps/dsh-gpui/src has no api-session/status or handle_session_status production consumer; remote.rs:1689-1800 consumes only session/control projection frames; manager.rs:847-862 receiver exists but is not invoked by the app','oracle':'client/index.ts:127-128 subscribes api-session/status and calls sessions.handleSessionStatus'},
 {'check':'session/control projection stream provides an alternate running-bit relay','result':'fail-negative','candidate':'wire SessionControlFrame is only Baseline or Projection key/value changes (wire.rs:970-980); manager.handle_control_frame only seeds/applies projection values (manager.rs:742-762) and never calls handle_running'},
 {'check':'refresh_list can seed running but is not a live status relay','result':'pass-static-insufficient','candidate':'manager.rs:573-580 applies summary.running only after a session.list refresh; handle_connected starts one refresh at manager.rs:901-902. It does not subscribe to later agent/status transitions.'},
 {'check':'GPUI consumes session prompt_error for composer toast','result':'fail','candidate':'exact-commit git grep over rust/apps has no prompt_error/promptError consumer; main.rs:18925-18926 hardcodes InputBarFacts notice/toast to None despite prompt_error.rs implementing oracle copy and SessionSnapshot exposing prompt_error','oracle':'InputBar.tsx:71 reads promptError, 131-141 derives copy, 439-447 renders Toast'},
 {'check':'cancellation failure does not become shell transcript row','result':'fail','candidate':'main.rs:13536-13540 writes cancel failure into runtime.error; main.rs:19935-19941 appends runtime_error as transcript Row::Error','oracle':'apply.ts:262-266 swallows cancellation rejection because promptError is the surface; service.ts:553-558 documents promptError failure surfacing'},
]
analysis={
 'generated_at':utc(), 'candidate_commit':C, 'fleet56_candidate':F56, 'fleet45_candidate':F45, 'oracle_head':oracle_head,
 'file_identity':identity, 'mechanical_checks':checks,
 'negative_grep_status_exit':negative_status['exit'], 'negative_grep_prompt_error_exit':negative_prompt['exit'],
 'static_conclusion':'At exact candidate 4265dcae, SCC-1 remains residual: cancellation failure is routed to runtime.error/Row::Error and InputBarFacts.toast remains None even though SessionSnapshot exposes prompt_error. SCC-2 remains structurally residual: GPUI has no api-session/status consumer or alternate live running-bit relay. All listed relevant controller/remote/session/UI files are byte-identical to immediate fleet56 candidate 71192adb8480ad4c6102f808a241edc620829e61; central4265 adds no api-session/status consumer, prompt_error consumer, or changed cancellation failure route on this surface.'
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
(ART/'static-generation.log').write_text(f'static excerpts generated {utc()} by generate_static.py using exact git show/git grep at {C}; oracle {oracle_head}; no mutable Rust working-tree bytes used\n')

# Exact relevant-file diff from immediate fleet56 candidate to fleet57 candidate.
r=run(RUST,['diff',F56,C,'--','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/api/session-controller/src/units/u002/commands.rs','rust/crates/api/session-controller/src/units/u002/live.rs','rust/crates/core/agent/src/live.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/remote.rs','rust/crates/api/session-controller/src/units/u003/manager.rs','rust/crates/api/session-controller/src/units/u003/wire.rs','rust/crates/api/session-controller/src/units/u002/composer.rs'],check=False)
(ART/'relevant-fleet56-to-candidate.diff').write_text(r.stdout if r.stdout else '(empty diff: all listed relevant files are identical)\n')

print(json.dumps({'ok':True,'oracle_head':oracle_head,'negative_status_exit':negative_status['exit'],'negative_prompt_exit':negative_prompt['exit']},sort_keys=True))
