#!/usr/bin/env python3
"""Mechanical immutable-source comparison for fleet50 usage-panel dismissal."""
import hashlib, json, subprocess
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/usage-panel-dismiss-residual')
RUST = '/Users/devin/repos/deepseek-harness-gpui'
CAND = '2af33fae601a4cfcadca2582fa313f4737286564'
F45 = '94dca89161d346718661593dcac0d0b06be36273'
paths = [
 'rust/crates/client/ui-chat/src/units/u116b/usage.rs',
 'rust/crates/client/ui-chat/src/units/u116b/controls.rs',
 'rust/apps/dsh-gpui/src/main.rs',
]
def show(commit, path):
    return subprocess.check_output(['git','-C',RUST,'show',f'{commit}:{path}'], text=True)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def numbered_line(text, needle):
    for i,line in enumerate(text.splitlines(),1):
        if needle in line: return i
    return None
cand = {p:show(CAND,p) for p in paths}
old = {p:show(F45,p) for p in paths}
usage = cand[paths[0]]; controls = cand[paths[1]]; main = cand[paths[2]]
oldusage = old[paths[0]]; oldmain = old[paths[2]]
checks = {
 'candidate': {
   'commit': CAND,
   'usage_rs_sha256': sha(usage), 'controls_rs_sha256': sha(controls), 'main_rs_sha256': sha(main),
   'usage_has_on_mouse_down_out': '.on_mouse_down_out' in usage,
   'usage_has_close_outside_gesture': 'CloseOutside' in usage,
   'usage_has_click_suppression_state': 'suppression' in usage.lower(),
   'panel_absolute_bottom_36_left_0': '.bottom(px(36.0))' in usage and '.left(px(0.0))' in usage,
   'panel_has_viewport_clamp': 'viewport' in usage.lower() and 'clamp' in usage.lower(),
   'panel_has_max_height_or_scroll': '.max_h(' in usage or '.overflow_y' in usage or '.scroll' in usage,
   'panel_radius_px_12': '.rounded(px(12.0))' in usage,
   'main_escape_clears_usage_open_turns': 'usage_open_turns.clear()' in main[main.find('fn escape_key_down'):main.find('fn begin_settings_open')],
   'main_close_stats_popover_clears_usage_open_turns': 'usage_open_turns.clear()' in main[main.find('fn close_stats_popover_on_escape'):main.find('fn performance_usage_mode')],
   'main_close_stats_popover_references': main.count('close_stats_popover_on_escape'),
   'usage_toggle_insert_remove_line': numbered_line(main,'if !this.usage_open_turns.insert(turn)'),
   'panel_deferred_line': numbered_line(usage,'gpui::deferred'),
   'panel_absolute_line': numbered_line(usage,'.absolute()'),
   'keyboard_action_line': numbered_line(controls,'matches!(event.keystroke.key.as_str(), "enter" | "space")'),
   'click_action_line': numbered_line(controls,'.on_click(move |_, window, cx| click(window, cx))'),
 },
 'fleet45_comparison': {
   'commit': F45,
   'usage_rs_sha256': sha(oldusage),
   'usage_rs_byte_identical_to_candidate': oldusage == usage,
   'fleet45_usage_has_on_mouse_down_out': '.on_mouse_down_out' in oldusage,
   'fleet45_escape_region_clears_usage_open_turns': 'usage_open_turns.clear()' in oldmain[oldmain.find('fn close_stats_popover_on_escape'):oldmain.find('fn performance_usage_mode')],
   'central_removed_outside_gesture_machine': ('CloseOutside' in oldusage) and ('CloseOutside' not in usage),
   'central_removed_usage_escape_clear': ('usage_open_turns.clear()' in oldmain[oldmain.find('fn close_stats_popover_on_escape'):oldmain.find('fn performance_usage_mode')]) and not ('usage_open_turns.clear()' in main[main.find('fn close_stats_popover_on_escape'):main.find('fn performance_usage_mode')]),
 },
 'oracle_files': {
   'TurnUsagePanel.tsx': {'trigger_onclick_line':47,'uses_useStatDialog_line':32},
   'stat-dialog.ts': {'outside_pointer_line':33,'escape_line':37,'capture_click_lines':'39-47'},
   'useDismissOnOutsidePointer.ts': {'pointerdown_close_lines':'24-31'},
   'stat-dialog.module.css': {'clamp_scroll_lines':'24-34','fallback_lines':'106-149','radius_line':15},
 },
}
(ART/'mechanical_compare.json').write_text(json.dumps(checks, indent=2, sort_keys=True)+'\n')
print(json.dumps(checks, indent=2, sort_keys=True))
