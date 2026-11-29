#!/usr/bin/env python3
"""Exact-candidate static extraction for fleet52 terminal-basic-lifecycle-residual.
Rust evidence is read only through `git show COMMIT:path`; oracle evidence is read-only."""
import subprocess, json, datetime
from pathlib import Path

COMMIT='c9ff5b7565c004d124b2c523119c712b01256938'
FLEET50='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
RUST_REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO=Path('/Users/devin/repos/deepseek-harness')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/terminal-basic-lifecycle-residual')

def git_show(commit,path):
    return subprocess.check_output(['git','-C',RUST_REPO,'show',f'{commit}:{path}'],text=True)

def write_ranges(out,title,text,ranges):
    ls=text.splitlines()
    out.write(f'\n===== {title} =====\n')
    for a,b,label in ranges:
        out.write(f'--- {label} lines {a}-{b} ---\n')
        for n in range(a,min(b,len(ls))+1):
            out.write(f'{n}: {ls[n-1]}\n')

candidate_paths={
'controller':'rust/crates/api/terminal-controller/src/units/u004b/controller.rs',
'terminal':'rust/crates/api/terminal-controller/src/units/u004b/terminal.rs',
'shells':'rust/crates/api/terminal-controller/src/units/u004b/shells.rs',
'client':'rust/crates/api/terminal-controller/src/units/u004c/client.rs',
'model':'rust/crates/api/terminal-controller/src/units/u004c/model.rs',
'inventory':'rust/crates/api/terminal-controller/src/units/u004c/inventory.rs',
'roster':'rust/crates/api/terminal-controller/src/units/u004c/roster.rs',
'gpui_main':'rust/apps/dsh-gpui/src/main.rs',
'gpui_terminal':'rust/apps/dsh-gpui/src/terminal.rs',
'backend':'rust/apps/web/src/backend.rs',
'stream_server':'rust/crates/api/gateway/src/units/u001/stream_server.rs',
'xterm_input_impl':'rust/crates/client/ui-sidebar-terminal/src/units/u168c/input.rs',
'selection_impl':'rust/crates/client/ui-sidebar-terminal/src/units/u168c/selection.rs',
'oracle_like_view':'rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs',
}
texts={k:git_show(COMMIT,p) for k,p in candidate_paths.items()}
ranges={
'controller':[(137,145,'OwnedSession uses HashMap'),(411,485,'open_for_agent capacity before pending and no allocation lock'),(648,690,'watch listener registration has no removal path'),(869,900,'require_capacity reads three maps'),(996,1006,'committed-close rollback'),(1330,1358,'list_from_owners collects HashMap values')],
'terminal':[(225,258,'attach baseline publication ordering'),(787,849,'explicit detach broadcasts but Drop does not')],
'shells':[(120,140,'BTreeMap shell discovery ordering')],
'client':[(145,160,'view factory spawns refresh'),(565,617,'client dispose drains some task classes but not inventories')],
'model':[(164,190,'mount independently spawns refresh'),(188,240,'refresh uses inventory.read(false)'),(693,766,'close joins operation lock but dispose aborts without quiescence')],
'inventory':[(68,100,'cached failure returned when refresh false'),(265,275,'dispose clears state without joining pending loads')],
'roster':[(257,277,'roster stop aborts task without joining')],
'gpui_main':[(13745,13799,'open_terminal always creates fresh UUID/content'),(13937,13973,'explicit close unmounts presentation'),(14205,14260,'manual keyboard and paste encoding'),(14292,14347,'agent roster removal removes presentation without unmount'),(15936,16173,'integrated terminal status, ended action, static rows, footer error')],
'gpui_terminal':[(251,267,'TerminalPresentation unmount owns detach')],
'backend':[(3388,3448,'terminal_attach stream detaches only after pump loop')],
'stream_server':[(455,465,'socket close cancels/fails active streams and aborts completion')],
'xterm_input_impl':[(184,240,'xterm-like key evaluation exists in unused package'),(340,370,'bracketed paste exists in unused package')],
'selection_impl':[(130,180,'selection extraction exists in unused package'),(442,490,'word selection exists in unused package')],
'oracle_like_view':[(239,338,'oracle-like terminal body exists in unused package')],
}
with open(ART/'static-source-extracts.txt','w') as out:
    for key,rs in ranges.items():
        write_ranges(out,f'exact {COMMIT}:{candidate_paths[key]}',texts[key],rs)

oracle_ranges={
'packages/api/terminal-controller/src/terminal.ts':[(93,121,'attach finally releases control, broadcasts, joins input')],
'packages/api/terminal-controller/src/index.ts':[(178,210,'insertion-ordered list/create'),(222,243,'openForAgent pending serialization'),(277,301,'watch finally removes listener'),(409,432,'capacity and allocate pending publication')],
'packages/api/terminal-controller/src/shells.ts':[(48,77,'insertion-ordered shell discovery')],
'packages/api/terminal-controller/src/client/model.ts':[(119,153,'failed inventory refresh forces reload'),(304,343,'close waits creation and dispose awaits detaching')],
'packages/api/terminal-controller/src/client/inventory.ts':[(101,119,'inventory dispose awaits pending')],
'packages/api/terminal-controller/src/client/roster.ts':[(121,132,'roster stop tracks disposal promise')],
'packages/client/ui-sidebar-terminal/src/client/terminal.tsx':[(24,68,'missing/ended terminal replacement and recovery UI'),(72,121,'xterm construction/input forwarding')],
'packages/client/ui-sidebar-terminal/src/client/index.ts':[(103,125,'agent roster close routes through sidebar close')],
'packages/client/ui-sidebar-right/src/client/service.ts':[(453,464,'close handler invoked before tab removal')],
}
with open(ART/'oracle-source-extracts.txt','w') as out:
    for path,rs in oracle_ranges.items():
        text=(ORACLE_REPO/path).read_text()
        write_ranges(out,f'oracle {path}',text,rs)

def block(text,start_marker,end_marker=None):
    i=text.index(start_marker)
    if end_marker is None: return text[i:]
    j=text.index(end_marker,i)
    return text[i:j]

main=texts['gpui_main']; controller=texts['controller']; terminal=texts['terminal']; shells=texts['shells']; model=texts['model']; inventory=texts['inventory']; client=texts['client']; roster=texts['roster']
drop_block=block(terminal,'impl Drop for TerminalAttachment','/// A live emulator marker')
roster_close=block(main,'if !ended.is_empty() {','for info in terminals {')
checks={
 'T52-1_drop_lacks_control_release_broadcast':'broadcast_state' not in drop_block,
 'T52-2_terminal_list_hashmap_unordered':'terminals: Mutex<HashMap<WebTerminalId, Arc<BrowserTerminal>>>' in controller and '.values()' in block(controller,'fn list_from_owners','#[cfg(test)]'),
 'T52-3_agent_capacity_check_not_atomic':'pub async fn open_for_agent' in controller and 'self.require_capacity(&owner)?;\n        let mut controlled' in controller and 'let _allocation = owner.allocation_lock.lock().await;' not in block(controller,'pub async fn open_for_agent','    /// Render a page of any terminal'),
 'T52-4_retry_after_list_failure_uses_cached_failure':'inventory.read(false)' in model and 'LoadKind::Failed if !refresh' in inventory,
 'T52-5_ended_new_terminal_opens_additional_tab':'terminal-new-ended' in main and 'this.open_terminal(None, window, cx)' in main and 'let content_id = uuid::Uuid::new_v4().to_string();' in block(main,'fn open_terminal(','fn ensure_terminal_service'),
 'T52-6_missing_terminal_recovery_absent':'missingTerminal' not in main and 'terminal-new-missing' not in main,
 'T52-7_agent_roster_removal_bypasses_unmount':'terminal_presentations' in roster_close and '.unmount()' not in roster_close and 'service.close' not in roster_close,
 'T52-8_refresh_starts_in_factory_and_mount_without_joined_operation':'let _ = refresh.refresh().await;' in client and 'let _ = view.refresh().await;' in model,
 'T52-9_dispose_lacks_cleanup_quiescence':'pub async fn dispose(&self) {\n        *self.mounted' in model and 'task.abort();' in roster and 'Promise.allSettled' not in inventory,
 'T52-10_keyboard_paste_not_xterm_parity':'evaluate_terminal_key' not in main and 'terminal_paste_data' not in main and '"pageup" => Some("\\x1b[5~".into())' in main,
 'T52-11_output_selection_copy_absent':'terminal_selection_text' not in main and 'terminal_cell_in_selection' not in main and 'terminal_row_styled_text' in main,
 'T52-12_shell_discovery_btreemap_alphabetic':'let mut shells = BTreeMap::new();' in shells and 'shells.into_values().collect()' in shells,
 'T52-13_host_watch_listener_not_removed_on_cancellation':'.push(Arc::clone(&listener));' in controller and 'retain(|' not in block(controller,'pub fn watch','    /// Retain an existing terminal') and 'remove' not in block(controller,'pub fn watch','    /// Retain an existing terminal'),
}
fixed_checks={
 'F52-1_client_close_waits_create_operation':'let _creation = self.operation_lock.lock().await;' in model,
 'F52-2_attach_baseline_broadcast_before_snapshot':'self.broadcast_state();\n            let mut state' in terminal,
 'F52-3_explicit_close_unmounts_presentation':'presentation.unmount();' in block(main,'fn close_terminal_tab','fn right_tab_closeable'),
}
meta=[
('T52-1','Abrupt attachment drop does not broadcast control release','major','residual (fleet45 T45-1 / fleet51 T51-1)','rust/crates/api/terminal-controller/src/units/u004b/terminal.rs:835-849; rust/apps/web/src/backend.rs:3390-3445; rust/crates/api/gateway/src/units/u001/stream_server.rs:455-465','packages/api/terminal-controller/src/terminal.ts:108-121','Attach follower A then B; abruptly close B TCP/WebSocket without logical detach. A must receive writable/control state; Drop clears controller without broadcast.'),
('T52-2','Terminal list/watch order is nondeterministic','major','residual (fleet45 T45-2 / fleet51 T51-2)','rust/crates/api/terminal-controller/src/units/u004b/controller.rs:137-145,1330-1358','packages/api/terminal-controller/src/index.ts:178-183','Create order-a/order-b/order-c and compare terminal/list order with creation order across processes/hash seeds.'),
('T52-3','Agent terminal capacity check remains non-atomic across concurrent opens','major','residual (fleet45 T45-3 / fleet51 T51-3)','rust/crates/api/terminal-controller/src/units/u004b/controller.rs:411-485,869-900','packages/api/terminal-controller/src/index.ts:222-243,409-432','With seven retained terminals at maxTerminals=8, start two concurrent Agent terminal opens before either commits; both can pass capacity before pending registration.'),
('T52-4','Retry after terminal-list failure returns cached failure','major','residual (fleet45 T45-4 / fleet51 T51-4)','rust/crates/api/terminal-controller/src/units/u004c/model.rs:221-239; rust/crates/api/terminal-controller/src/units/u004c/inventory.rs:69-80','packages/api/terminal-controller/src/client/model.ts:119-153','Open/restore existing terminal while discovery fails, restore connectivity, click Retry; cached failure is reused because refresh=false.'),
('T52-5','Ended-terminal New terminal opens an additional tab instead of replacement','major','residual (fleet45 T45-5 / fleet51 T51-5)','rust/apps/dsh-gpui/src/main.rs:13749-13799,16042-16059','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-40,53-65','Type exit, wait for Process exited, click New terminal; corpse remains and an additional tab is created.'),
('T52-6','Missing-terminal recovery empty state is absent','major','residual (fleet45 T45-6 / fleet51 T51-6)','rust/apps/dsh-gpui/src/main.rs:15936-16173','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45','Restore/bind a tab to a terminal no longer retained; integrated UI shows normal/static screen plus footer error instead of dedicated recovery empty state.'),
('T52-7','Agent roster removal bypasses close/unmount cleanup','major','residual (fleet45 T45-7 / fleet51 T51-7)','rust/apps/dsh-gpui/src/main.rs:14292-14347; rust/apps/dsh-gpui/src/terminal.rs:251-267','packages/client/ui-sidebar-terminal/src/client/index.ts:113-125; packages/client/ui-sidebar-right/src/client/service.ts:453-464','Let an Agent-controlled terminal leave roster while its tab exists; tab is removed without service close handling or TerminalPresentation::unmount detach cleanup.'),
('T52-8','Startup refresh is not coalesced; fresh terminal can remain read-only','major','residual (fleet45 T45-8 / fleet51 T51-8)','rust/crates/api/terminal-controller/src/units/u004c/client.rs:145-160; rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-190','packages/api/terminal-controller/src/client/model.ts:119-153','Open a fresh terminal; factory refresh and mount refresh serialize rather than joining one creation/loading operation, so stale completion can leave state wrong.'),
('T52-9','Dispose lacks cleanup quiescence','major','residual (fleet45 T45-10 / fleet51 T51-9)','rust/crates/api/terminal-controller/src/units/u004c/model.rs:727-766; inventory.rs:266-275; roster.rs:257-277; client.rs:565-617','packages/api/terminal-controller/src/client/model.ts:304-343; client/inventory.ts:101-119; client/roster.ts:121-132','Dispose during slow input/render/detach or roster load; Rust aborts/clears state without awaiting stream, pending inventory, roster, or attachment cleanup completion.'),
('T52-10','Keyboard/paste encoding is not xterm parity','major','residual (fleet45 T45-11 / fleet51 T51-10)','rust/apps/dsh-gpui/src/main.rs:14205-14260; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/input.rs:184-240,340-370','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:72-121','Focus terminal and press Shift+Tab/modified arrow or paste in bracketed-paste application; integrated GPUI sends simplified/raw data rather than xterm sequence/bracketed paste.'),
('T52-11','Terminal output is not selectable/copyable like xterm','major','residual (fleet45 T45-12 / fleet51 T51-11)','rust/apps/dsh-gpui/src/main.rs:16083-16157; unused implementation rust/crates/client/ui-sidebar-terminal/src/units/u168c/selection.rs:130-180,442-490','packages/client/ui-sidebar-terminal/src/client/terminal.tsx:100-121','Drag across terminal output and attempt to copy a range; no terminal selection lifecycle exists in integrated sidebar.'),
('T52-12','Shell discovery ordering is alphabetic rather than default-first/discovery order','major','new after fleet45; residual since fleet51 T51-12','rust/crates/api/terminal-controller/src/units/u004b/shells.rs:120-140','packages/api/terminal-controller/src/shells.ts:48-77','Run terminal/shells on a host whose default is zsh while bash exists; RPC/menu order is [bash,zsh] instead of preferred default first.'),
('T52-13','Host terminal/watch listeners are never removed after cancellation','minor','newly identified at fleet52; pre-existing but absent from fleet45 rows','rust/crates/api/terminal-controller/src/units/u004b/controller.rs:648-690','packages/api/terminal-controller/src/index.ts:277-301','Open and cancel terminal/watch repeatedly; the Host owner roster vector retains every cancelled listener and keeps notifying stale Arc<Notify> entries because the spawned task has no removal/finally path.'),
]

defects=[]
for id,title,severity,overlap,rust,oracle,repro in meta:
    key=next(k for k in checks if k.startswith(id+'_'))
    defects.append({'id':id,'title':title,'severity':severity,'fleet45_overlap':overlap,'status':'residual-static-exact' if checks[key] else 'not-confirmed','mechanical_check':key,'mechanical_check_result':checks[key],'rust_evidence':rust,'oracle_evidence':oracle,'reproduction':repro})
analysis={
 'candidate_commit':COMMIT,
 'fleet51_comparison_commit':FLEET50,
 'oracle_repo_commit':subprocess.check_output(['git','-C',str(ORACLE_REPO),'rev-parse','HEAD'],text=True).strip(),
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'exact_source_method':'git show c9ff5b7565c004d124b2c523119c712b01256938:path in /Users/devin/repos/deepseek-harness-gpui; mutable checkout not used',
 'fleet51_to_candidate_terminal_changed_line_count':0,
 'controller_file_stability':'see terminal-file-stability.json and backend-terminal-block-stability.json; terminal-controller, client terminal implementation, GPUI terminal files, gateway stream server, and backend terminal blocks are byte-identical to fleet51 candidate',
 'checks':checks,
 'fixed_checks':fixed_checks,
 'defects':defects,
 'residual_defect_count':sum(1 for d in defects if d['status']=='residual-static-exact'),
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2)+'\n')
print(json.dumps({'defects':analysis['residual_defect_count'],'checks':checks,'fixed_checks':fixed_checks},indent=2))
