#!/usr/bin/env python3
"""Exact-commit mechanical comparison for fleet46 usage-panel-dismiss-residual."""
import hashlib, json, pathlib, subprocess
REPO='/Users/devin/repos/deepseek-harness-gpui'
OLD='94dca89161d346718661593dcac0d0b06be36273'
NEW='31fa71b4669701467269b310d760e99e69779a77'
OUT=pathlib.Path(__file__).parent/'mechanical_compare.json'
def show(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'],text=True)
def sha(text): return hashlib.sha256(text.encode()).hexdigest()
def lines(text): return text.splitlines()
def extract_exact(text,start_marker,end_marker):
    i=text.index(start_marker); j=text.index(end_marker,i)
    return text[i:j]
usage_old=show(OLD,'rust/crates/client/ui-chat/src/units/u116b/usage.rs')
usage_new=show(NEW,'rust/crates/client/ui-chat/src/units/u116b/usage.rs')
main_old=show(OLD,'rust/apps/dsh-gpui/src/main.rs')
main_new=show(NEW,'rust/apps/dsh-gpui/src/main.rs')
regions={
 'close_stats_popover_on_escape': ('    fn close_stats_popover_on_escape', '\n    fn performance_usage_mode'),
 'escape_key_down': ('    fn escape_key_down', '\n    fn open_settings'),
 'usage_dispatch_wiring': ('                        let usage_dispatch = {', '\n                        let branch_action = {'),
 'root_capture_and_pointer_listeners': ('            .capture_key_down(cx.listener(Self::shortcut_key_down))', '\n            .on_mouse_down('),
}
region_results=[]
for name,(start,end) in regions.items():
    try:
        a=extract_exact(main_old,start,end); b=extract_exact(main_new,start,end)
        region_results.append({'region':name,'extracted':True,'exact_text_equal':a==b,'old_sha256':sha(a),'new_sha256':sha(b),'old_lines':len(lines(a)),'new_lines':len(lines(b))})
    except ValueError as e:
        region_results.append({'region':name,'extracted':False,'error':str(e)})
# Candidate behavior facts used by matrix, all direct exact-source predicates.
facts={
 'usage_rs_exactly_unchanged_since_fleet45_candidate': usage_old==usage_new,
 'usage_rs_sha256': sha(usage_new),
 'placement_fixed_bottom_left': '.bottom(px(36.0))' in usage_new and '.left(px(0.0))' in usage_new,
 'placement_lacks_max_height': '.max_h(' not in usage_new,
 'panel_lacks_scroll_container': '.overflow_y' not in usage_new and 'overflow_y_scroll' not in usage_new,
 'outside_handler_present': '.on_mouse_down_out(' in usage_new,
 'panel_deferred_priority_1': 'gpui::deferred(panel).with_priority(1)' in usage_new,
 'toggle_suppression_position_keyed': 'suppressions.get(&turn).copied() == Some(position)' in usage_new,
 'keyboard_toggle_has_no_pointer_position': 'keyboard activation carries none' in usage_new,
 'open_turns_is_btreeset_multiple': 'usage_open_turns: BTreeSet<u32>' in main_new,
 'close_stats_clears_usage': 'self.usage_open_turns.clear();' in extract_exact(main_new,'    fn close_stats_popover_on_escape','\n    fn performance_usage_mode'),
 'escape_terminal_early_return': 'if region == ShortcutRegion::Terminal' in extract_exact(main_new,'    fn escape_key_down','\n    fn open_settings'),
 'escape_modifier_filter_before_usage_close': 'let filtered = event.is_held' in extract_exact(main_new,'    fn escape_key_down','\n    fn open_settings'),
 'live_capture_key_down_registered': '.capture_key_down(cx.listener(Self::shortcut_key_down))' in main_new,
 'root_capture_pointer_clears_suppressions': '.capture_any_mouse_down(cx.listener' in main_new and 'this.usage_toggle_suppressions.clear();' in main_new,
 'session_switch_clears_usage': main_new.count('self.usage_open_turns.clear();') >= 3,
}
result={'old_candidate':OLD,'new_candidate':NEW,'usage_file_comparison':{'exact_text_equal':usage_old==usage_new,'old_sha256':sha(usage_old),'new_sha256':sha(usage_new),'line_count':len(lines(usage_new))},'main_regions':region_results,'candidate_facts':facts}
OUT.write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps(result,sort_keys=True))
