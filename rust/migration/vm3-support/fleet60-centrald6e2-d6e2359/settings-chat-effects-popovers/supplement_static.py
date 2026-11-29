#!/usr/bin/env python3
import json, subprocess, pathlib, datetime, hashlib, re
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/settings-chat-effects-popovers')
RUST='/Users/devin/repos/deepseek-harness-gpui'; ORACLE='/Users/devin/repos/deepseek-harness'
CAND='d6e23593aa48c69ef4e823a842eaddb61d2ad200'; PREV='725e33f29b3c3e336fa9aade145c7de68d95701b'; OC='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def show(repo,commit,path): return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)
def lines(path,commit=CAND,oracle=False): return show(ORACLE if oracle else RUST,commit,path).splitlines()
def hits(ls,needle): return [i+1 for i,l in enumerate(ls) if needle in l]
def excerpt(name,path,ranges,commit=CAND,oracle=False):
 ls=lines(path,commit,oracle); chunks=[]
 for a,b in ranges:
  chunks.append(f'-- {path}:{a}-{b} at {commit}\n'+'\n'.join(f'{i:6d}\t{ls[i-1]}' for i in range(a,min(b,len(ls))+1)))
 (ART/'excerpts'/name).write_text('\n\n'.join(chunks)+'\n')
main=lines('rust/apps/dsh-gpui/src/main.rs')
u138b=lines('rust/crates/client/ui-theme/src/units/u138b/rows.rs')
u138b_prev=lines('rust/crates/client/ui-theme/src/units/u138b/rows.rs',PREV)
u138a=lines('rust/crates/client/ui-theme/src/units/u138a/rows.rs')
transcript=lines('rust/crates/client/ui-chat/src/units/u115a/transcript.rs')
mdview=lines('rust/crates/client/ui-chat/src/units/u115a/markdown_view.rs')
pmd=lines('rust/crates/client/ui-primitives/src/units/u130c/markdown.rs')
tvr=lines('rust/crates/client/ui-chat/src/units/u116d/transcript_view_row.rs')
enter=lines('rust/crates/client/ui-conversation/src/units/u125b/enter_behavior.rs')
perm=lines('rust/crates/client/ui-permission-presets/src/units/u147b/view.rs')
# Correct production-row order, derived from composition statements in main.rs:18110-18499.
order={
 'generated_at':utc(),
 'method':'exact composition read from git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:rust/apps/dsh-gpui/src/main.rs lines 18110-18499',
 'candidate_groups':{
  'general.group.general':['language','appearance','font'],
  'general.group.display':['permission','transcript','developerTools','performanceUsage','actionCards'],
  'general.group.interaction':['enterBehavior','linkOpening','shortcut'],
  'general.group.data':['sessionLog'],
  'general.group.updates':['desktopChannel','currentVersion'],
 },
 'candidate_flat_order':['language','appearance','font','permission','transcript','developerTools','performanceUsage','actionCards','enterBehavior','linkOpening','shortcut','sessionLog','desktopChannel','currentVersion'],
 'oracle_slot_order':[{'row':'permission','order':-20},{'row':'language','order':0},{'row':'appearance','order':10},{'row':'font','order':11},{'row':'transcript','order':12},{'row':'developerTools','order':15},{'row':'shortcut','order':16},{'row':'linkOpening','order':17},{'row':'enterBehavior','order':20},{'row':'performanceUsage','order':30},{'row':'actionCards','order':40},{'row':'sessionLog','order':90},{'row':'desktopChannel','order':95},{'row':'currentVersion','order':100}],
 'composition_refs':{
  'permission':'rust/apps/dsh-gpui/src/main.rs:18110-18148',
  'preferences':'rust/apps/dsh-gpui/src/main.rs:18246-18258',
  'transcript':'rust/apps/dsh-gpui/src/main.rs:18259',
  'interaction-enter-first':'rust/apps/dsh-gpui/src/main.rs:18302-18305',
  'link-then-shortcut':'rust/apps/dsh-gpui/src/main.rs:18332-18362',
  'performance':'rust/apps/dsh-gpui/src/main.rs:18370-18400',
  'actionCards':'rust/apps/dsh-gpui/src/main.rs:18405-18437',
  'groups':'rust/apps/dsh-gpui/src/main.rs:18439-18469',
  'updates':'rust/apps/dsh-gpui/src/main.rs:18471-18499'
 },
 'status':'fail'
}
(ART/'row-order.json').write_text(json.dumps(order,indent=1))
# key probes corrected for production u138b (not dead u138a)
probes={
 'generated_at':utc(),'candidate':CAND,
 'production_theme_rows_unit':'u138b',
 'production_import_line':hits(main,'AppearanceRow as ThemeAppearanceRow'),
 'dead_u138a_not_production':{'u138a_family_row_lines':hits(u138a,'fn family_row'),'main_imports_u138a_rows':False},
 'u138b_family_inputs':{'FamilyFieldInput_use_lines':hits(u138b,'FamilyFieldInput'),'input_entities_lines':hits(u138b,'Entity<FamilyFieldInput>'),'commit_lines':hits(u138b,'fn commit_family'),'editable_control_line':hits(u138b,'let control: gpui::AnyElement')},
 'u138b_appearance':{'grid_lines':hits(u138b,'.grid()'),'grid_cols_lines':hits(u138b,'grid_cols(if'),'single_column_probe_lines':hits(u138b,'single_column ='),'px12_lines':hits(u138b,'.px(px(12.0))'),'oracle_basis_padding':'oracle flex: 1 1 180px; padding: 20px 32px'},
 'u138b_appearance_changed_from_fleet58':{'prev_has_flex_wrap':'.flex_wrap()' in '\n'.join(u138b_prev),'candidate_has_flex_wrap':'.flex_wrap()' in '\n'.join(u138b),'prev_has_px32':'.px(px(32.0))' in '\n'.join(u138b_prev),'candidate_has_px32':'.px(px(32.0))' in '\n'.join(u138b)},
 'transcript_effects':{'fixed_user_text_14_lines':hits(transcript,'.text_size(px(14.0))'),'markdown_none_lines':hits(transcript,'markdown_document(text, None, cx)'),'main_uses_policy': any('ChatPresentationPolicy' in l or 'presentation_policy_for' in l for l in main)},
 'markdown_fonts':{'inline_code_lines':hits(mdview,'MarkdownKind::InlineCode(code)'),'primitive_monospace_lines':hits(pmd,'font_family("monospace"'),'primitive_fixed12_lines':hits(pmd,'text_size(px(12.0))')},
 'settings_writes':{'transcript_rpc_lines':hits(main,'transcript_bridge.spawn_rpc'),'enter_rpc_lines':hits(main,'enter_bridge.spawn_rpc'),'revisioned_helper_lines':hits(main,'fn persist_settings_ops'),'link_cycle_lines':hits(main,'settings-link-opening'),'performance_cycle_lines':hits(main,'settings-performance-usage')},
 'permission':{'picker_lines':hits(main,'self.permission_picker.clone()'),'compact_false_lines':[i+1 for i,l in enumerate(main) if 'compact: false' in l],'settings_error_child_after_picker':18113 < (hits(main,'let mut permission_error') or [999999])[0] < 18150},
 'popover_rows':{'transcript_click_lines':hits(tvr,'.on_click('),'transcript_outside_lines':hits(tvr,'.on_mouse_down_out('),'transcript_key_lines':hits(tvr,'.on_key_down('),'enter_click_lines':hits(enter,'.on_click('),'enter_outside_lines':hits(enter,'.on_mouse_down_out('),'enter_key_lines':hits(enter,'.on_key_down(')},
 'font_fallback':{'configured_family_lines':hits(main,'fn configured_family'),'split_lines':hits(main,".split(',')"),'next_lines':hits(main,'.next()')},
}
(ART/'static/supplementary-probes.json').write_text(json.dumps(probes,indent=1))
# Exact excerpts not covered or wrongly covered by inherited fleet58 generator.
excerpt('rust-u138b-appearance-font.txt','rust/crates/client/ui-theme/src/units/u138b/rows.rs',[(74,198),(214,318),(548,589),(591,678)])
excerpt('oracle-appearance-css.txt','packages/client/ui-theme/src/client/AppearanceRow.module.css',[(1,75)],OC,True)
excerpt('oracle-font-family-row.txt','packages/client/ui-theme/src/client/FontFamilyRow.tsx',[(1,70)],OC,True)
excerpt('oracle-preference-rows.txt','packages/client/ui-chat/src/client/settings/PreferenceRow.tsx',[(1,62)],OC,True)
excerpt('oracle-enter-behavior-row.txt','packages/client/ui-conversation/src/client/settings/EnterBehaviorRow.tsx',[(1,82)],OC,True)
excerpt('oracle-link-performance-rows.txt','packages/client/ui-chat/src/client/settings/LinkOpeningRow.tsx',[(30,55)],OC,True)
# Append performance in separate file because helper writes one path only.
excerpt('oracle-performance-row.txt','packages/client/ui-chat/src/client/settings/PerformanceUsageRow.tsx',[(31,66)],OC,True)
# Appearance diff since fleet58.
diff=subprocess.run(['git','-C',RUST,'diff','--unified=8',PREV,CAND,'--','rust/crates/client/ui-theme/src/units/u138b/rows.rs'],text=True,capture_output=True)
(ART/'static/u138b-fleet58-to-candidate.diff').write_text('$ '+diff.args[-1]+'\n'+diff.stdout+diff.stderr)
print(json.dumps({'status':'ok','probes_file':'static/supplementary-probes.json','row_order':'fail','u138b_family_editable':bool(probes['u138b_family_inputs']['input_entities_lines']),'appearance_new_mismatch':not probes['u138b_appearance_changed_from_fleet58']['candidate_has_px32']}))
