#!/usr/bin/env python3
"""Exact-commit mechanical comparison for fleet48 usage-panel-dismiss-residual."""
import hashlib, json, pathlib, subprocess
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
BASE='94dca89161d346718661593dcac0d0b06be36273'
CANDIDATE='95f4830e7a686e3877023d3e25579d64674e42f2'
OUT=pathlib.Path(__file__).parent/'mechanical_compare.json'
def show(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'],text=True)
def read(path):
    return pathlib.Path(ORACLE,path).read_text()
def sha(text): return hashlib.sha256(text.encode()).hexdigest()
def lines(text): return text.splitlines()
def extract_exact(text,start_marker,end_marker):
    i=text.index(start_marker); j=text.index(end_marker,i)
    return text[i:j]
usage_base=show(BASE,'rust/crates/client/ui-chat/src/units/u116b/usage.rs')
usage_new=show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u116b/usage.rs')
controls_base=show(BASE,'rust/crates/client/ui-chat/src/units/u116b/controls.rs')
controls_new=show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u116b/controls.rs')
turn_tail_base=show(BASE,'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs')
turn_tail_new=show(CANDIDATE,'rust/crates/client/ui-chat/src/units/u116b/turn_tail.rs')
format_base=show(BASE,'rust/crates/client/ui-core/src/chat/format.rs')
format_new=show(CANDIDATE,'rust/crates/client/ui-core/src/chat/format.rs')
main_base=show(BASE,'rust/apps/dsh-gpui/src/main.rs')
main_new=show(CANDIDATE,'rust/apps/dsh-gpui/src/main.rs')
regions={
 'close_stats_popover_on_escape': ('    fn close_stats_popover_on_escape', '\n    fn performance_usage_mode'),
 'escape_key_down': ('    fn escape_key_down', '\n    fn open_settings'),
 'usage_dispatch_wiring': ('                        let usage_dispatch = {', '\n                        let branch_action = {'),
 'root_capture_and_pointer_listeners': ('            .capture_key_down(cx.listener(Self::shortcut_key_down))', '\n            .on_mouse_down('),
}
region_results=[]
for name,(start,end) in regions.items():
    try:
        a=extract_exact(main_base,start,end); b=extract_exact(main_new,start,end)
        region_results.append({'region':name,'extracted':True,'exact_text_equal':a==b,'fleet45_sha256':sha(a),'candidate_sha256':sha(b),'fleet45_lines':len(lines(a)),'candidate_lines':len(lines(b))})
    except ValueError as e:
        region_results.append({'region':name,'extracted':False,'error':str(e)})
# Exact-source behavior facts. String predicates are deliberate mechanical checks, not visual similarity judgements.
escape_region=extract_exact(main_new,'    fn escape_key_down','\n    fn open_settings')
facts={
 'usage_rs_exactly_unchanged_since_fleet45_candidate': usage_base==usage_new,
 'usage_rs_sha256': sha(usage_new),
 'controls_rs_exactly_unchanged_since_fleet45_candidate': controls_base==controls_new,
 'controls_rs_sha256': sha(controls_new),
 'turn_tail_rs_exactly_unchanged_since_fleet45_candidate': turn_tail_base==turn_tail_new,
 'turn_tail_rs_sha256': sha(turn_tail_new),
 'format_rs_exactly_unchanged_since_fleet45_candidate': format_base==format_new,
 'format_rs_sha256': sha(format_new),
 'placement_fixed_bottom_left': '.bottom(px(36.0))' in usage_new and '.left(px(0.0))' in usage_new,
 'placement_lacks_max_height': '.max_h(' not in usage_new,
 'panel_lacks_scroll_container': '.overflow_y' not in usage_new and 'overflow_y_scroll' not in usage_new,
 'outside_handler_present': '.on_mouse_down_out(' in usage_new,
 'panel_deferred_priority_1': 'gpui::deferred(panel).with_priority(1)' in usage_new,
 'trigger_not_within_panel': usage_new.index('.child(trigger)') < usage_new.index('if open {') < usage_new.index('let panel = div()'),
 'toggle_suppression_position_keyed': 'suppressions.get(&turn).copied() == Some(position)' in usage_new,
 'keyboard_toggle_has_no_pointer_position': 'keyboard activation carries none' in usage_new,
 'apply_gesture_never_evicts_siblings': 'open_turns.insert(turn)' in usage_new and 'retain(' not in usage_new and 'clear()' not in extract_exact(usage_new,'pub fn apply_turn_usage_gesture','\nfn usage_dialog'),
 'open_turns_is_btreeset_multiple': 'usage_open_turns: BTreeSet<u32>' in main_new,
 'close_stats_clears_usage': 'self.usage_open_turns.clear();' in extract_exact(main_new,'    fn close_stats_popover_on_escape','\n    fn performance_usage_mode'),
 'escape_terminal_early_return': 'if region == ShortcutRegion::Terminal' in escape_region,
 'escape_modifier_filter_before_usage_close': escape_region.index('let filtered = event.is_held') < escape_region.index('!self.usage_open_turns.is_empty()'),
 'escape_shift_filter_before_usage_close': 'modifiers.shift' in escape_region,
 'live_capture_key_down_registered': '.capture_key_down(cx.listener(Self::shortcut_key_down))' in main_new,
 'root_capture_pointer_clears_suppressions': '.capture_any_mouse_down(cx.listener' in main_new and 'this.usage_toggle_suppressions.clear();' in main_new,
 'session_switch_clears_usage_count': main_new.count('self.usage_open_turns.clear();'),
}
oracle_paths={
 'TurnUsagePanel.tsx':'packages/client/ui-chat/src/client/chat/TurnUsagePanel.tsx',
 'TurnTailNodeView.tsx':'packages/client/ui-chat/src/client/chat/TurnTailNodeView.tsx',
 'stat-dialog.ts':'packages/client/ui-chat/src/client/chat/stat-dialog.ts',
 'stat-dialog.module.css':'packages/client/ui-chat/src/client/chat/stat-dialog.module.css',
 'useDismissOnOutsidePointer.ts':'packages/client/ui-primitives/src/useDismissOnOutsidePointer.ts',
 'token-format.ts':'packages/client/ui-chat/src/client/chat/token-format.ts',
}
oracle={}
for name,path in oracle_paths.items():
    text=read(path)
    oracle[name]={'path':path,'sha256':sha(text),'line_count':len(lines(text))}
oracle_facts={
 'trigger_inside_root_ref':'<span ref={rootRef}' in read(oracle_paths['TurnUsagePanel.tsx']) and '<button' in read(oracle_paths['TurnUsagePanel.tsx']),
 'toggles_on_click_not_pointerdown':'onClick={() => { setOpen(!open) }}' in read(oracle_paths['TurnUsagePanel.tsx']),
 'oracle_document_escape_has_no_filters':"if (e.key === 'Escape') setOpen(false)" in read(oracle_paths['stat-dialog.ts']),
 'oracle_capture_click_closes_siblings':"document.addEventListener('click', onClick, true)" in read(oracle_paths['stat-dialog.ts']),
 'oracle_panel_max_height':'max-height: calc(100dvh' in read(oracle_paths['stat-dialog.module.css']),
 'oracle_panel_overflow_y_auto':'overflow-y: auto;' in read(oracle_paths['stat-dialog.module.css']),
 'oracle_panel_position_try_fallbacks':'position-try-fallbacks:' in read(oracle_paths['stat-dialog.module.css']),
}
result={
 'baseline_candidate':BASE,
 'candidate':CANDIDATE,
 'usage_file_comparison':{'exact_text_equal':usage_base==usage_new,'fleet45_sha256':sha(usage_base),'candidate_sha256':sha(usage_new),'line_count':len(lines(usage_new))},
 'controls_file_comparison':{'exact_text_equal':controls_base==controls_new,'candidate_sha256':sha(controls_new),'line_count':len(lines(controls_new))},
 'turn_tail_file_comparison':{'exact_text_equal':turn_tail_base==turn_tail_new,'candidate_sha256':sha(turn_tail_new),'line_count':len(lines(turn_tail_new))},
 'format_file_comparison':{'exact_text_equal':format_base==format_new,'candidate_sha256':sha(format_new),'line_count':len(lines(format_new))},
 'main_file_comparison':{'exact_text_equal':main_base==main_new,'fleet45_sha256':sha(main_base),'candidate_sha256':sha(main_new),'fleet45_line_count':len(lines(main_base)),'candidate_line_count':len(lines(main_new))},
 'main_regions':region_results,
 'candidate_facts':facts,
 'oracle_files':oracle,
 'oracle_facts':oracle_facts,
}
OUT.write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps(result,sort_keys=True))
