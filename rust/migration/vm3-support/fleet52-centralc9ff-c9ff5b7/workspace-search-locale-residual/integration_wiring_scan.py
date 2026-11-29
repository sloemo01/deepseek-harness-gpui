#!/usr/bin/env python3
import json,re,hashlib,datetime
from pathlib import Path
ROOT=Path('/tmp/dsh52-wsl-src')
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/workspace-search-locale-residual')
files={
'view.rs':ROOT/'rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs',
'controller.rs':ROOT/'rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs',
'model.rs':ROOT/'rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs',
'locales.rs':ROOT/'rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs',
'workspace_files.rs':ROOT/'rust/apps/dsh-gpui/src/workspace_files.rs',
'main.rs':ROOT/'rust/apps/dsh-gpui/src/main.rs',
}
texts={k:p.read_text() for k,p in files.items()}
lines={k:t.splitlines() for k,t in texts.items()}
def find(file, needle, production=False):
    out=[]
    ls=lines[file]
    if production:
        # test modules are at end in these files; exclude cfg(test) and following lines where present
        cut=len(ls)
        for i,l in enumerate(ls):
            if '#[cfg(test)]' in l:
                cut=i; break
        ls=ls[:cut]
    for i,l in enumerate(ls,1):
        if needle in l:
            out.append({'file':str(files[file]).replace('/tmp/dsh52-wsl-src/',''),'line':i,'text':l.strip()})
    return out
def find_re(file, pattern, production=False):
    r=re.compile(pattern)
    out=[]
    ls=lines[file]
    if production:
        cut=len(ls)
        for i,l in enumerate(ls):
            if '#[cfg(test)]' in l:
                cut=i; break
        ls=ls[:cut]
    for i,l in enumerate(ls,1):
        if r.search(l): out.append({'file':str(files[file]).replace('/tmp/dsh52-wsl-src/',''),'line':i,'text':l.strip()})
    return out
scan={
 'generated_at':datetime.datetime.now(datetime.UTC).isoformat(),
 'candidate_commit':'c9ff5b7565c004d124b2c523119c712b01256938',
 'input_gate':{
   'byte_length_gate':find('view.rs','key.len() == 1'),
   'native_input_or_ime_handling':[],
   'oracle':'native input onChange accepts Unicode/IME at oracle FileNavigator.tsx:363-374'
 },
 'empty_results':{
   'empty_hint_branch':find('view.rs','search_omissions.hint_key()'),
   'empty_branch':find('view.rs','"search.empty"'),
   'omissions_state_default':find('controller.rs','search_omissions: SearchOmissions::default()'),
   'capability':find('controller.rs','pub fn set_search_omissions'),
   'host_calls':find('main.rs','set_search_omissions'),
 },
 'incomplete':{
   'merged_incomplete':find('workspace_files.rs','truncated |= result.truncated || result.incomplete'),
   'capability':find('controller.rs','pub fn set_search_incomplete'),
   'host_calls':find('main.rs','set_search_incomplete'),
   'view_branch':find('view.rs','search.incomplete'),
 },
 'failure_pending':{
   'failure_capability':find('controller.rs','pub fn set_search_failure'),
   'pending_capability':find('controller.rs','pub fn set_search_pending'),
   'failure_host_calls':find('main.rs','set_search_failure'),
   'pending_host_calls':find('main.rs','set_search_pending'),
   'retry_emit_in_view':find('view.rs','RetrySearch'),
   'retry_host_handling':find('main.rs','RetrySearch'),
   'raw_workspace_error_on_search_error':[x for x in find('main.rs','Err(error) => this.workspace_error = Some(error)') if 10170<=x['line']<=10210],
   'raw_workspace_error_render':[x for x in find('main.rs','.child(error)') if 16260<=x['line']<=16290],
   'pending_visual_branch':find('view.rs','search_pending'),
 },
 'hardcoded_or_unintegrated_copy':{
   'files_tab_literal':find('main.rs','"Files".into()'),
   'enter_a_file_name':find('main.rs','Enter a file name'),
   'select_a_file_first':find('main.rs','Select a file first'),
   'importing_dropped_files':find('main.rs','Importing dropped files'),
   'legacy_file_mutation_menu_literals':[x for pat in ['"New file"','"New folder"','"Rename"','"Delete"'] for x in find('main.rs',pat)],
 },
 'directory_states':{
   'capability':find('controller.rs','pub fn set_directory_state'),
   'host_calls':find('main.rs','set_directory_state'),
   'view_failure_branch':find('view.rs','DirectoryListingState'),
   'backend_aggregate_note':find('workspace_files.rs','Nested `.gitignore`'),
 },
 'workspace_target':{
   'no_workspace_key_render_in_main':find('main.rs','noWorkspace'),
   'no_workspace_key_render_in_view':find('view.rs','noWorkspace'),
   'none_binding':[x for x in find('main.rs','None => {') if 11290<=x['line']<=11330],
   'workspace_none_assignment':[x for x in find('main.rs','self.workspace = None') if 11290<=x['line']<=11330],
   'navigator_render':[x for x in find('main.rs','files_navigator.clone()') if 16250<=x['line']<=16300],
 },
 'result_count':{
   'file_only_count_status':[x for x in find('view.rs','filter(|row| row.kind == EntryKind::File)') if 680<=x['line']<=700],
   'file_only_count_truncation':[x for x in find('view.rs','filter(|row| row.kind == EntryKind::File)') if 985<=x['line']<=1005],
 },
 'locale_fallback':{
   'fallback_loop':find('locales.rs','for candidate in [locale, Locale::En, Locale::Zh]'),
   'sequential_replace':find('locales.rs','result.replace'),
   'raw_key_fallback':find('locales.rs','unwrap_or(key)'),
 },
 'row_geometry':{
   'flat_left_padding':find('view.rs','pl(px(10.0 + row.depth as f32 * 22.0))'),
   'rounded_fill_same_row':[x for x in find('view.rs','rounded(px(radius::MD))') if 830<=x['line']<=870],
 },
 'ordering_highlight':{
   'first_lowercase_char_cmp':[x for x in find('model.rs','to_lowercase') if x['line']<=130],
   'byte_ranges':[x for pat in ['lower[cursor..].find','length: query.len()','cursor = start + query.len()'] for x in find('model.rs',pat)],
   'slice_use':[x for pat in ['row_name[at..range.start]','row_name[range.start..end]','row_name[at..]'] for x in find('view.rs',pat)],
 },
 'backend_search':{
   'hardcoded_listing_cap':find('workspace_files.rs','SEARCH_LISTING_CAP'),
   'hardcoded_result_cap':find('workspace_files.rs','SEARCH_RESULT_CAP'),
   'symlink_as_file':find('workspace_files.rs','FsEntryKind::Symlink'),
   'root_gitignore_only':find('workspace_files.rs','self.root.join(".gitignore")'),
   'nested_negation_glob_acknowledged_missing':find('workspace_files.rs','Nested `.gitignore`'),
   'ripgrep_spawn':find_re('workspace_files.rs',r'Command::new\((?:"rg"|[^)]*[/\\]rg)'),
   'timeout_or_cancellation_production':[x for x in find_re('workspace_files.rs',r'timeout|cancel',production=True)],
 },
 'refresh_model':{
   'root_loading_true':find('main.rs','set_root_loading(true)'),
   'root_loading_false':find('main.rs','set_root_loading(false)'),
   'two_second_timer':find('main.rs','from_secs(2)'),
   'polling_start':find('main.rs','start_workspace_polling'),
   'watch_no_polling_comment':find('main.rs','deliberately no polling'),
 },
}
scan['conclusions']={
 'search_state_host_integration_present': bool(scan['empty_results']['host_calls'] or scan['incomplete']['host_calls'] or scan['failure_pending']['failure_host_calls'] or scan['failure_pending']['pending_host_calls']),
 'retry_search_wired': bool(scan['failure_pending']['retry_host_handling']),
 'directory_state_wired': bool(scan['directory_states']['host_calls']),
 'no_workspace_key_rendered': bool(scan['workspace_target']['no_workspace_key_render_in_main'] or scan['workspace_target']['no_workspace_key_render_in_view']),
 'hardcoded_files_tab_present': bool(scan['hardcoded_or_unintegrated_copy']['files_tab_literal']),
 'legacy_file_mutation_menu_literals_present': bool(scan['hardcoded_or_unintegrated_copy']['legacy_file_mutation_menu_literals']),
 'other_hardcoded_file_operation_copy_present': bool(scan['hardcoded_or_unintegrated_copy']['enter_a_file_name'] or scan['hardcoded_or_unintegrated_copy']['select_a_file_first'] or scan['hardcoded_or_unintegrated_copy']['importing_dropped_files']),
 'ripgrep_backend_present': bool(scan['backend_search']['ripgrep_spawn']),
 'periodic_two_second_polling_present': bool(scan['refresh_model']['two_second_timer'] or scan['refresh_model']['polling_start']),
}
(ART/'integration-wiring-scan.json').write_text(json.dumps(scan,ensure_ascii=False,indent=2,sort_keys=True))
print(json.dumps(scan['conclusions'],indent=2))
