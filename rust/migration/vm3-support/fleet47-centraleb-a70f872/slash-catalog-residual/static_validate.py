#!/usr/bin/env python3
"""Mechanical exact-commit static validation for fleet47 slash-catalog-residual."""
import json, subprocess, hashlib, datetime
from pathlib import Path

REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
OUT=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/slash-catalog-residual')
CANDIDATE='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'

def git_show(commit,path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'], text=True)
def lines(text): return text.splitlines()
def line_no(text, needle, start=0):
    idx=text.index(needle,start)
    return text[:idx].count('\n')+1
def sha(text): return hashlib.sha256(text.encode()).hexdigest()
def extract_fn(src, sig):
    i=src.index(sig); start=src.rfind('\n',0,i)+1; j=src.index('{',i)
    depth=0; k=j; in_str=False; esc=False; in_char=False; lc=False; bc=0
    while k < len(src):
        ch=src[k]; nxt=src[k+1] if k+1<len(src) else ''
        if lc:
            if ch=='\n': lc=False
        elif bc:
            if ch=='/' and nxt=='*': bc+=1; k+=1
            elif ch=='*' and nxt=='/': bc-=1; k+=1
        elif in_str:
            if esc: esc=False
            elif ch=='\\': esc=True
            elif ch=='"': in_str=False
        elif in_char:
            if esc: esc=False
            elif ch=='\\': esc=True
            elif ch=="'": in_char=False
        else:
            if ch=='/' and nxt=='/': lc=True; k+=1
            elif ch=='/' and nxt=='*': bc=1; k+=1
            elif ch=='"': in_str=True
            elif ch=="'": in_char=True
            elif ch=='{': depth+=1
            elif ch=='}':
                depth-=1
                if depth==0: return src[start:k+1]
        k+=1
    raise ValueError(sig)

main=git_show(CANDIDATE,'rust/apps/dsh-gpui/src/main.rs')
main45=git_show(FLEET45,'rust/apps/dsh-gpui/src/main.rs')
u141=git_show(CANDIDATE,'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs')
u144mod=git_show(CANDIDATE,'rust/crates/client/ui-commands/src/units/u144b/mod.rs')
u144surf=git_show(CANDIDATE,'rust/crates/client/ui-commands/src/units/u144b/surface.rs')
u144cat=git_show(CANDIDATE,'rust/crates/client/ui-commands/src/units/u144b/catalog.rs')
u144dir=git_show(CANDIDATE,'rust/crates/client/ui-commands/src/units/u144b/directory.rs')
u142=git_show(CANDIDATE,'rust/crates/client/ui-model-selection/src/units/u142b/mod.rs')
input_bar=git_show(CANDIDATE,'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
textsearch=git_show(CANDIDATE,'rust/crates/util/text-search/src/units/u078a/mod.rs')
textsearch45=git_show(FLEET45,'rust/crates/util/text-search/src/units/u078a/mod.rs')

continuity=json.loads((OUT/'function-continuity.json').read_text())
textcmp=json.loads((OUT/'textsearch-comparison.json').read_text())
oracle_head=subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip()

facts={
 'hardcoded_file_row': 'name: "file".to_owned(),\n                    description: String::new(),\n                    input: None,' in main,
 'file_definition_absent': 'definition_id: None,\n                    name: "file".to_owned()' in main,
 'model_row_synthesis_absent_in_main': 'name: "model"' not in main,
 'model_only_ordering_literal': '"model" => 12,' in main,
 'popup_controller_not_in_apps': 'PopupSelectController' not in main,
 'menu_pick_file_hardcoded': 'if command.name == "file"' in main,
 'menu_pick_exact_builtin_names': 'command.name.as_str(),\n                "goal" | "plan" | "feedback" | "compact" | "permission" | "export"' in main,
 'commands_cache_returns_existing': 'if self.command_catalog.contains_key(&key) || self.command_catalog_loading.contains(&key)' in main,
 'commands_error_inserts_empty': 'this.command_catalog.insert(key, Vec::new());' in main,
 'skills_cache_returns_existing': 'if self.skill_catalog.contains_key(&key) || self.skill_catalog_loading.contains(&key)' in main,
 'skills_error_defaulted': 'result.map(|catalog| catalog.skills).unwrap_or_default()' in main,
 'no_catalog_invalidation_events_in_main': all(x not in main for x in ['commands/change','agent-preset/selected','connection/reset']),
 'no_catalog_remove_or_clear_in_main': all(x not in main for x in ['command_catalog.remove','command_catalog.clear','skill_catalog.remove','skill_catalog.clear']),
 'skills_merged_into_command_vector': 'commands.push(NativeCommandDescriptor {' in main and 'command.name == skill.name' in main,
 'same_name_skill_skipped': 'if commands.iter().any(|command| command.name == skill.name) {\n                                continue;' in main,
 'fuzzy_textsearch_production': 'dsh_util_text_search::units::u078a::TextSearchIndex::new' in main,
 'u078a_byte_identical_to_fleet45': sha(textsearch)==sha(textsearch45),
 'icons_exact_name_match': 'let glyph = match command.name.as_str()' in main,
 'permission_shield_outline': '"permission" => Some("shield-outline")' in main,
 'no_file_or_model_icon_branch_in_main_glyph': '"file" => Some' not in main[main.index('let glyph = match command.name.as_str()'):main.index('list = list.child(', main.index('let glyph = match command.name.as_str()'))] and '"model" => Some' not in main[main.index('let glyph = match command.name.as_str()'):main.index('list = list.child(', main.index('let glyph = match command.name.as_str()'))],
 'trigger_plain_at_composer': 'let trigger_hit = detect_trigger(\n            &draft,\n            caret,\n            TriggerGuard {\n                tier: GuardTier::Plain,' in main,
 'toggle_plain': 'detect_trigger(\n            &draft,\n            draft.len(),\n            TriggerGuard {\n                tier: GuardTier::Plain,' in main,
 'blocked_hardcoded_false': 'blocked: false,' in main,
 'machine_busy_separate_from_locked': 'let machine_busy = matches!(' in input_bar and 'let locked = disabled;' in input_bar,
 'overlay_gated_by_locked_only': 'self.render_slot(InputBarSlot::Overlay, decision.locked, popover_viewport, cx)' in input_bar,
 'plus_mutates_draft': 'next.push(\'/\');' in main and 'input.set_draft(Draft::new(&next), cx);' in main,
 'aggregate_loading_or': 'self.command_catalog_loading.contains(key)\n                        || self.skill_catalog_loading.contains(key)' in main,
 'aggregate_skeleton_when_rows_empty': 'if loading && rows.is_empty()' in main,
 'u141_frozen_support_exists': 'GuardTier::Frozen' in u141 and 'if guard.tier == GuardTier::Frozen' in u141,
 'u141_independent_generation_core_exists': 'pub fn menu_reduce' in u141 and 'SourceSettled' in u141 and 'generation != state.generation' in u141,
 'u144_canonical_support_exists': 'pub fn builtin_command_name' in u144surf and 'pub fn candidates_detailed' in u144surf,
 'u144_icon_support_includes_file_model_permission': all(x in u144cat for x in ['PermissionFullAccess','PaperclipOutline','DataOutline']),
 'u144_popup_controller_exists': 'pub struct PopupSelectController' in u144mod and 'pub async fn retry(&mut self)' in u144mod,
 'u144_directory_invalidation_exists': 'pub fn invalidate_all(&mut self)' in u144dir,
 'u142_model_popup_behavior_exists': 'pub struct ModelPopupBehavior' in u142 and 'impl PopupSelectBehavior for ModelPopupBehavior' in u142,
}

ln={
 'main_cache_commands': line_no(main,'fn ensure_command_catalog'),
 'main_cache_commands_error_insert': line_no(main,'this.command_catalog.insert(key, Vec::new());'),
 'main_cache_skills': line_no(main,'fn ensure_skill_catalog'),
 'main_cache_skills_default': line_no(main,'result.map(|catalog| catalog.skills).unwrap_or_default()'),
 'main_menu_pick': line_no(main,'fn pick_command_candidate'),
 'main_menu_overlay': line_no(main,'fn command_menu_overlay'),
 'main_file_row': line_no(main,'name: "file".to_owned()'),
 'main_exact_face_match': line_no(main,'let localized = matches!('),
 'main_textsearch': line_no(main,'dsh_util_text_search::units::u078a::TextSearchIndex::new'),
 'main_ordering': line_no(main,'rows.sort_by_key'),
 'main_icons': line_no(main,'let glyph = match command.name.as_str()'),
 'main_plus': line_no(main,'fn toggle_composer_command_menu'),
 'main_trigger_plain': line_no(main,'let trigger_hit = detect_trigger'),
 'main_slash_open_cache_gate': line_no(main,'let slash_trigger_open'),
 'main_blocked_false': line_no(main,'blocked: false,'),
 'main_skill_merge': line_no(main,'if let Some(skills) = self.skill_catalog.get(key)'),
 'main_render_slot': line_no(main,'render_slot: Some(Box::new'),
 'u141_guardtier': line_no(u141,'pub enum GuardTier'),
 'u141_detect': line_no(u141,'pub fn detect_trigger'),
 'u141_menu_reduce': line_no(u141,'pub fn menu_reduce'),
 'u144_surface_canonical': line_no(u144surf,'pub fn builtin_command_name'),
 'u144_surface_candidates': line_no(u144surf,'pub fn candidates_detailed'),
 'u144_catalog_icons': line_no(u144cat,'pub enum SlashCommandIcon'),
 'u144_directory_invalidate': line_no(u144dir,'pub fn invalidate_all'),
 'u144_popup_filter': line_no(u144mod,'pub fn filter_options'),
 'u144_popup_controller': line_no(u144mod,'pub struct PopupSelectController'),
 'u142_model_popup': line_no(u142,'pub struct ModelPopupBehavior'),
 'u119c_busy': line_no(input_bar,'let machine_busy = matches!'),
 'u119c_overlay': line_no(input_bar,'self.render_slot(InputBarSlot::Overlay'),
 'u078a_alignment': line_no(textsearch,'fn alignment_score'),
}

checks=[
 ('exact candidate authority', True, 'all Rust facts read through git show at exact a70f8725f89a66a9ba425bb05e98adaf4003fe28'),
 ('slash catalog product functions byte-identical to fleet45', all(x['identical_bytes'] for x in continuity['functions']), 'ensure_command_catalog, ensure_skill_catalog, pick_command_candidate, command_menu_overlay, toggle_composer_command_menu'),
 ('client contribution production semantics absent', facts['hardcoded_file_row'] and facts['model_row_synthesis_absent_in_main'] and facts['model_only_ordering_literal'], 'hard-coded file row; no model row synthesis'),
 ('popupSelect production wiring absent', facts['popup_controller_not_in_apps'], 'PopupSelectController is absent from apps; see exact-source-grep.txt'),
 ('canonical presentation exact-name residual', facts['menu_pick_exact_builtin_names'] and facts['icons_exact_name_match'], 'definitionId resolver exists but menu face/icons/claims key exact names'),
 ('stale failure cache semantics residual', facts['commands_cache_returns_existing'] and facts['commands_error_inserts_empty'] and facts['skills_cache_returns_existing'] and facts['skills_error_defaulted'] and facts['no_catalog_invalidation_events_in_main'] and facts['no_catalog_remove_or_clear_in_main'], 'fetch-once plus permanent empty-on-error'),
 ('skill grouping/duplicates residual', facts['skills_merged_into_command_vector'] and facts['same_name_skill_skipped'], 'skills appended into command vector and duplicate names skipped'),
 ('fuzzy mismatch residual', facts['fuzzy_textsearch_production'] and facts['u078a_byte_identical_to_fleet45'] and textcmp['mismatchCount']>0, f"u078a unchanged; mdl mismatch oracle={textcmp['mismatches'][0]['oracle']} rust={textcmp['mismatches'][0]['rust']}"),
 ('icon mismatch residual', facts['permission_shield_outline'] and facts['no_file_or_model_icon_branch_in_main_glyph'], 'permission shield, no file/model glyph in production renderer'),
 ('frozen/blocked handling residual', facts['trigger_plain_at_composer'] and facts['toggle_plain'] and facts['blocked_hardcoded_false'] and facts['machine_busy_separate_from_locked'] and facts['overlay_gated_by_locked_only'], 'Plain guard, blocked false, machine-busy does not suppress overlay'),
 ('plus launcher mutation residual', facts['plus_mutates_draft'], 'launcher appends slash into draft'),
 ('independent loading residual', facts['aggregate_loading_or'] and facts['aggregate_skeleton_when_rows_empty'], 'aggregate OR loading and merged rows'),
 ('support cores exist but are unwired', facts['u141_frozen_support_exists'] and facts['u141_independent_generation_core_exists'] and facts['u144_canonical_support_exists'] and facts['u144_popup_controller_exists'] and facts['u142_model_popup_behavior_exists'], 'wave26 support units exist; exact grep finds no production app wiring'),
]

result={
 'lane':'slash-catalog-residual',
 'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':CANDIDATE,
 'fleet45_baseline_commit':FLEET45,
 'oracle_repo_head':oracle_head,
 'facts':facts,
 'line_references':ln,
 'function_continuity':continuity['functions'],
 'textsearch_comparison':{'mismatchCount':textcmp['mismatchCount'],'first':textcmp['mismatches'][0] if textcmp['mismatches'] else None},
 'checks':[{'check':a,'pass':b,'evidence':c} for a,b,c in checks],
 'source_sha256':{
  'rust/apps/dsh-gpui/src/main.rs':sha(main),
  'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs':sha(u141),
  'rust/crates/client/ui-commands/src/units/u144b/mod.rs':sha(u144mod),
  'rust/crates/client/ui-commands/src/units/u144b/surface.rs':sha(u144surf),
  'rust/crates/util/text-search/src/units/u078a/mod.rs':sha(textsearch),
 }
}
result['all_mechanical_checks_pass']=all(c['pass'] for c in result['checks'])
(OUT/'static-analysis.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({'all_mechanical_checks_pass':result['all_mechanical_checks_pass'],'facts_failed':[k for k,v in facts.items() if not v]},indent=2))
