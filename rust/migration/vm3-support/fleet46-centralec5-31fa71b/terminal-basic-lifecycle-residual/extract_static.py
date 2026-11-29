#!/usr/bin/env python3
"""Exact-candidate static extraction for fleet46 terminal-basic-lifecycle-residual.
Reads Rust source only through git show at the exact candidate commit; reads oracle
files read-only from the TS oracle checkout."""
import subprocess, json, os, re, hashlib, datetime
from pathlib import Path

COMMIT='31fa71b4669701467269b310d760e99e69779a77'
RUST_REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO='/Users/devin/repos/deepseek-harness'
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/terminal-basic-lifecycle-residual')

def git_show(commit,path):
    return subprocess.check_output(['git','-C',RUST_REPO,'show',f'{commit}:{path}'],text=True)

def lines(text): return text.splitlines()

def find(lines, needle, start=0):
    for i in range(start,len(lines)):
        if needle in lines[i]: return i+1
    return None

def extract(path, ranges, out):
    text=git_show(COMMIT,path); ls=lines(text)
    out.write(f'\n===== exact {COMMIT}:{path} =====\n')
    for a,b,label in ranges:
        out.write(f'--- {label} lines {a}-{b} ---\n')
        for n in range(a,min(b,len(ls))+1): out.write(f'{n}: {ls[n-1]}\n')
    return text,ls

def oracle_extract(path,ranges,out):
    p=Path(ORACLE_REPO)/path
    ls=p.read_text().splitlines()
    out.write(f'\n===== oracle {path} =====\n')
    for a,b,label in ranges:
        out.write(f'--- {label} lines {a}-{b} ---\n')
        for n in range(a,min(b,len(ls))+1): out.write(f'{n}: {ls[n-1]}\n')
    return '\n'.join(ls),ls

excerpt=open(ART/'static-source-extracts.txt','w')
oracle_out=open(ART/'oracle-source-extracts.txt','w')

controller_text,controller=extract('rust/crates/api/terminal-controller/src/units/u004b/controller.rs',[
 (172,190,'OwnedSession maps'),(403,502,'open_for_agent'),(852,889,'require_capacity and allocate start'),(894,990,'allocation retention'),(1270,1298,'list_from_owners')],excerpt)
terminal_text,terminal=extract('rust/crates/api/terminal-controller/src/units/u004b/terminal.rs',[(235,258,'attach baseline ordering'),(783,845,'explicit detach and Drop')],excerpt)
client_text,client=extract('rust/crates/api/terminal-controller/src/units/u004c/client.rs',[(113,157,'view factory starts refresh')],excerpt)
model_text,model=extract('rust/crates/api/terminal-controller/src/units/u004c/model.rs',[(130,186,'mount starts refresh/connect'),(188,265,'refresh inventory and create'),(267,370,'create/adopt/connect'),(692,762,'close dispose detach')],excerpt)
inventory_text,inventory=extract('rust/crates/api/terminal-controller/src/units/u004c/inventory.rs',[(1,100,'inventory cache/read behavior')],excerpt)
shells_text,shells=extract('rust/crates/api/terminal-controller/src/units/u004b/shells.rs',[(110,155,'preferred-first shell discovery ordering')],excerpt)
main_text,main=extract('rust/apps/dsh-gpui/src/main.rs',[(13790,13839,'open_terminal always creates fresh content'),(13980,14014,'explicit tab close unmount'),(14246,14302,'terminal keyboard/paste encoding'),(14350,14418,'agent roster removal/opening'),(16070,16216,'terminal presentation, ended action, rows, footer error')],excerpt)
view_text,view=extract('rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs',[(239,338,'unused oracle-like TerminalBodyView')],excerpt)
input_text,inputls=extract('rust/crates/client/ui-sidebar-terminal/src/units/u168c/input.rs',[(184,240,'xterm-like key evaluation implementation'),(340,370,'bracketed paste implementation')],excerpt)
selection_text,selection=extract('rust/crates/client/ui-sidebar-terminal/src/units/u168c/selection.rs',[(130,180,'selection extraction implementation'),(209,250,'cell selection implementation'),(442,490,'word selection implementation')],excerpt)
locales_text,locales=extract('rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs',[(70,115,'English terminal copy entries')],excerpt)
excerpt.close()

oracle_texts={}
for path,ranges in {
 'packages/api/terminal-controller/src/terminal.ts':[(100,121,'attach cleanup finally broadcasts')],
 'packages/api/terminal-controller/src/index.ts':[(178,209,'insertion-ordered list and user create'),(222,243,'openForAgent uses shared allocate/pending'),(409,432,'capacity counts pending and allocate publishes pending')],
 'packages/api/terminal-controller/src/client/model.ts':[(124,134,'refresh coalescing and retry'),(308,343,'close waits creation and dispose waits detaching')],
 'packages/client/ui-sidebar-terminal/src/client/terminal.tsx':[(31,68,'missing/ended terminal UI and replacement'),(100,121,'xterm construction and input forwarding')],
 'packages/client/ui-sidebar-terminal/src/client/index.ts':[(113,125,'agent terminal roster close routing')],
 'packages/client/ui-sidebar-terminal/src/client/index.ts':[(113,125,'agent terminal roster close routing')],
 'packages/client/ui-sidebar-right/src/client/service.ts':[(453,464,'sidebar close handler invocation')],
}.items():
    oracle_texts[path]=oracle_extract(path,ranges,oracle_out)
oracle_out.close()

# Mechanical checks. Narrow exact-source predicates; excerpts carry the auditable context.
def line_window(ls, center, before=0, after=0):
    return '\n'.join(ls[max(0,center-before-1):min(len(ls),center+after)])

def absent_all(text, needles):
    return {n: (n in text) for n in needles}

main_absences=absent_all(main_text,['missingTerminal','terminal-new-missing','TerminalBodyView','evaluate_terminal_key','terminal_paste_data','terminal_selection_text','terminal_cell_in_selection','terminal_word_selection'])
model_absences={'creation_member': bool(re.search(r'self\.creation|creation\s*:', model_text)), 'loading_member': bool(re.search(r'self\.loading|loading\s*:', model_text)), 'detaching_member': 'detaching' in model_text}

drop_line=find(terminal,'impl Drop for TerminalAttachment')
drop_block=line_window(terminal,drop_line,0,20) if drop_line else ''
require_line=find(controller,'fn require_capacity')
require_block=line_window(controller,require_line,0,25) if require_line else ''
open_agent_line=find(controller,'pub async fn open_for_agent')
allocate_line=find(controller,'async fn allocate')
list_line=find(controller,'fn list_from_owners')
refresh_line=find(model,'pub async fn refresh')
close_line=find(model,'pub async fn close')
dispose_line=find(model,'pub async fn dispose')
close_block=line_window(model,close_line,0,32) if close_line else ''
dispose_block=line_window(model,dispose_line,0,42) if dispose_line else ''
open_terminal_line=find(main,'fn open_terminal')
open_terminal_block=line_window(main,open_terminal_line,0,52) if open_terminal_line else ''
new_ended_line=find(main,'terminal-new-ended')
roster_line=find(main,'for key in closing')
roster_block=line_window(main,roster_line,0,18) if roster_line else ''
key_line=find(main,'fn terminal_key')
key_block=line_window(main,key_line,0,55) if key_line else ''
screen_line=find(main,'.id("terminal-screen")')
screen_block=line_window(main,screen_line,0,55) if screen_line else ''
client_spawn='refresh.refresh().await' in client_text

checks={
 'T46-1_drop_missing_broadcast': 'broadcast_state' not in drop_block and 'broadcast_state' in terminal_text,
 'T46-2_hashmap_unordered_list': 'HashMap<WebTerminalId, Arc<BrowserTerminal>>' in controller_text and '.values()' in line_window(controller,list_line,0,35) and '.sort' not in line_window(controller,list_line,0,35),
 'T46-3_agent_pending_not_capacity_counted': 'agent_pending' in line_window(controller,open_agent_line,0,105) and 'agent_pending' not in require_block,
 'T46-4_retry_uses_cached_failure': 'inventory.read(false)' in model_text and 'retry' not in line_window(model,refresh_line,0,55).lower(),
 'T46-5_ended_new_not_replacement': 'terminal-new-ended' in main_text and 'this.open_terminal(None, window, cx)' in main_text and 'uuid::Uuid::new_v4().to_string()' in open_terminal_block and 'open_content' in open_terminal_block,
 'T46-6_missing_empty_state_unwired': not main_absences['missingTerminal'] and not main_absences['TerminalBodyView'] and 'missingTerminal' in view_text,
 'T46-7_roster_removal_bypasses_unmount': '.remove(&(session.clone(), key.clone()))' in roster_block and 'unmount' not in roster_block and 'service.close' not in roster_block,
 'T46-8_refresh_not_coalesced_like_oracle': client_spawn and not model_absences['creation_member'] and not model_absences['loading_member'],
 'T46-9_close_does_not_wait_creation': 'remote.close' in close_block and 'creation' not in close_block,
 'T46-10_dispose_not_quiescent': 'lifetime.abort' in dispose_block and 'detaching' not in model_text,
 'T46-11_xterm_input_unwired': not main_absences['evaluate_terminal_key'] and not main_absences['terminal_paste_data'] and '"up" => Some("\\x1b[A".into())' in key_block and 'read_from_clipboard' in key_block,
 'T46-12_selection_unwired': not main_absences['terminal_selection_text'] and not main_absences['terminal_cell_in_selection'] and not main_absences['terminal_word_selection'] and 'on_mouse_down' in screen_block and 'on_mouse_move' not in screen_block,
}
fixed_checks={
 'shell_discovery_preferred_first':'let mut shells = vec![preferred];' in shells_text,
 'host_close_waits_user_pending':'pending' in controller_text and 'closed_ids' in controller_text,
 'post_spawn_allocation_retention':'TerminalRetention' in controller_text and 'allocation_error' in controller_text,
 'attach_baseline_before_insert':'broadcast_state' in line_window(terminal,235,0,25),
 'single_scaled_cursor':'cursor_fill' in main_text,
}

defect_meta={
 'T46-1':('Abrupt attachment drop clears controller without broadcasting control release','minor','residual (fleet45 T45-1)','rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:831-844','packages/api/terminal-controller/src/terminal.ts:111-121'),
 'T46-2':('Host terminal list/watch order remains nondeterministic HashMap iteration','minor','residual (fleet45 T45-2)','rust/crates/api/terminal-controller/src/units/u004b/controller.rs:175-177,1270-1298','packages/api/terminal-controller/src/index.ts:178-183'),
 'T46-3':('In-flight Agent terminal creations are omitted from total Session terminal capacity','major','residual (fleet45 T45-3)','rust/crates/api/terminal-controller/src/units/u004b/controller.rs:403-465,852-889','packages/api/terminal-controller/src/index.ts:222-243,409-432'),
 'T46-4':('Retry after terminal-list failure reuses the cached failure','major','residual (fleet45 T45-4)','rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239; inventory.rs:69-80','packages/api/terminal-controller/src/client/model.ts:124-134'),
 'T46-5':('New terminal after exit/closure opens an additional tab instead of replacing the ended tab','major','residual (fleet45 T45-5)','rust/apps/dsh-gpui/src/main.rs:13790-13839,16085-16101','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-34,53-64'),
 'T46-6':('Missing-terminal empty state and in-place replacement action are absent from integrated GPUI body','major','residual (fleet45 T45-6)','rust/apps/dsh-gpui/src/main.rs:16202-16216; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:295-338','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45'),
 'T46-7':('Agent-terminal roster removal bypasses close-handler cleanup and leaves client attachments mounted','major','residual (fleet45 T45-7)','rust/apps/dsh-gpui/src/main.rs:14379-14387','packages/client/ui-sidebar-terminal/src/client/index.ts:116-125; packages/client/ui-sidebar-right/src/client/service.ts:453-464'),
 'T46-8':('Fresh terminal startup work is not coalesced like the oracle, causing redundant creation/adoption/connect generations','major','residual (fleet45 T45-8)','rust/crates/api/terminal-controller/src/units/u004c/client.rs:139-156; model.rs:164-190,267-370','packages/api/terminal-controller/src/client/model.ts:124-134'),
 'T46-9':('Client close does not await in-flight creation before remote.close','major','residual (fleet45 T45-9)','rust/crates/api/terminal-controller/src/units/u004c/model.rs:692-721','packages/api/terminal-controller/src/client/model.ts:308-320'),
 'T46-10':('Client dispose returns without attachment/stream/input cleanup quiescence','major','residual (fleet45 T45-10)','rust/crates/api/terminal-controller/src/units/u004c/model.rs:723-762','packages/api/terminal-controller/src/client/model.ts:327-343'),
 'T46-11':('Integrated terminal keyboard/paste encoding remains simplified and does not use xterm parity implementation','major','residual (fleet45 T45-11)','rust/apps/dsh-gpui/src/main.rs:14254-14302; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/input.rs:184-240,340-370','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121'),
 'T46-12':('Terminal output remains non-selectable/non-copyable in integrated sidebar despite selection implementation','major','residual (fleet45 T45-12)','rust/apps/dsh-gpui/src/main.rs:16126-16200; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/selection.rs:130-250,442-490','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121'),
}
repros={
 'T46-1':'Attach follower A, then follower B so B owns input; abruptly close B websocket/TCP carrier without logical cancel. A must receive a state frame showing writable/control released; Drop publishes none.',
 'T46-2':'Create terminals order-a/order-b/order-c in one Session and compare terminal/list or watch ordering across processes/hash seeds.',
 'T46-3':'With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either commits; both pass total capacity and can retain nine.',
 'T46-4':'Open/restore an existing-terminal tab while discovery fails, restore connectivity, click Retry; cached failure is returned because refresh=false.',
 'T46-5':'Type exit in a terminal, wait for Process exited, click New terminal; corpse remains and an additional tab accumulates.',
 'T46-6':'Restore/bind a sidebar tab to a terminal no longer retained by Host; integrated body shows normal/blank screen plus footer error rather than dedicated recovery empty state.',
 'T46-7':'Let an Agent-controlled terminal leave roster while its tab exists; tab disappears without TerminalPresentation::unmount/service close ownership.',
 'T46-8':'Open a fresh terminal; factory starts refresh and mount can start another refresh before the first publishes non-idle state. Serialized refresh then re-adopts/reconnects rather than joining one creation/loading operation.',
 'T46-9':'Start terminal creation on slow Host/shell and close tab before creation settles; remote.close can run before commit and orphan the later terminal.',
 'T46-10':'Mount terminal with slow input/render or detach during output then dispose; dispose returns after cancellation signals rather than stream cleanup completion.',
 'T46-11':'Focus terminal and press Shift+Tab or modified arrow in an application reading key input; integrated GPUI sends unmodified key/raw paste rather than xterm sequence/bracketed paste.',
 'T46-12':'Drag across terminal output and attempt to copy a range; no terminal selection lifecycle exists in integrated sidebar.',
}
keymap={k.replace('_drop_missing_broadcast',''):v for k,v in checks.items()}
defects=[]
for n in range(1,13):
    prefix=f'T46-{n}'
    key=next(k for k in checks if k.startswith(prefix+'_'))
    title,severity,overlap,rust,oracle=defect_meta[prefix]
    defects.append({'id':prefix,'title':title,'severity':severity,'fleet45_overlap':overlap,'status':'residual-static-exact' if checks[key] else 'not-confirmed','mechanical_check':key,'mechanical_check_result':checks[key],'rust_evidence':rust,'oracle_evidence':oracle,'reproduction':repros[prefix]})

analysis={
 'candidate_commit':COMMIT,
 'oracle_repo_commit':subprocess.check_output(['git','-C',ORACLE_REPO,'rev-parse','HEAD'],text=True).strip(),
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'exact_source_method':'git show COMMIT:path in /Users/devin/repos/deepseek-harness-gpui; no mutable checkout source used',
 'diff_from_fleet45_candidate':'git diff --stat 94dca89161d346718661593dcac0d0b06be36273 31fa71b4669701467269b310d760e99e69779a77 -- terminal-relevant paths shows only rust/apps/dsh-gpui/src/main.rs changed, and the diff hunks are outside terminal lifecycle/presentation code except line-number movement',
 'main_integration_absences':main_absences,
 'model_coalescing_absences':model_absences,
 'checks':checks,
 'fixed_checks':fixed_checks,
 'defects':defects,
 'residual_defect_count':sum(1 for d in defects if d['status']=='residual-static-exact'),
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2)+'\n')
print(json.dumps({'defects':analysis['residual_defect_count'],'checks':checks},indent=2))
