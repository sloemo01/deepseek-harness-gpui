#!/usr/bin/env python3
"""Mechanical exact-candidate integration scan for workspace file search residuals."""
import json,re,hashlib,subprocess
from pathlib import Path
from datetime import datetime,timezone
base=Path('/tmp/dsh58-wsl-src/candidate')
files={
 'main.rs':base/'rust/apps/dsh-gpui/src/main.rs',
 'workspace_files.rs':base/'rust/apps/dsh-gpui/src/workspace_files.rs',
 'view.rs':base/'rust/crates/client/ui-sidebar-files/src/units/u162a/view.rs',
 'model.rs':base/'rust/crates/client/ui-sidebar-files/src/units/u162a/model.rs',
 'controller.rs':base/'rust/crates/client/ui-sidebar-files/src/units/u162a/controller.rs',
 'locales.rs':base/'rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs',
 'api_workspace_files.rs':base/'rust/crates/api/workspace-files/src/units/u008b/mod.rs',
}
texts={k:p.read_text() for k,p in files.items()}
lines={k:v.splitlines() for k,v in texts.items()}
def hits(file, needle):
 return [{'line':i,'text':l.strip()} for i,l in enumerate(lines[file],1) if needle in l]
def sha(path):
 h=hashlib.sha256(); h.update(path.read_bytes()); return h.hexdigest()
scan={
 'candidate_commit':'725e33f29b3c3e336fa9aade145c7de68d95701b',
 'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),
 'source_method':'git show exact candidate into /tmp/dsh58-wsl-src; no mutable checkout inspection',
 'source_sha256':{k:sha(p) for k,p in files.items()},
 'integration_calls':{
  'set_search_omissions':hits('main.rs','set_search_omissions'),
  'set_search_incomplete':hits('main.rs','set_search_incomplete'),
  'set_search_failure':hits('main.rs','set_search_failure'),
  'set_search_pending':hits('main.rs','set_search_pending'),
  'set_directory_state':hits('main.rs','set_directory_state'),
  'retry_search_subscription_or_match':hits('main.rs','RetrySearch'),
  'no_workspace_key_render':hits('main.rs','noWorkspace'),
 },
 'search_input':{
  'byte_len_gate':hits('view.rs','key.len() == 1'),
  'search_uses_key_char':hits('view.rs','key_char')[:5],
  'note':'view.rs search input at 218-250 uses byte-length key gate and never key_char; line 608 key_char is the settings editor, not search'
 },
 'search_backend':{
  'caps':hits('workspace_files.rs','SEARCH_LISTING_CAP')+hits('workspace_files.rs','SEARCH_RESULT_CAP'),
  'manual_recursive_walk':hits('workspace_files.rs','fn recursively_collect')+hits('workspace_files.rs','self.recursively_collect'),
  'ripgrep_spawn':hits('workspace_files.rs','--files')+hits('workspace_files.rs','Command::new("rg")'),
  'gitignore_literal_gap_comment':hits('workspace_files.rs','Nested `.gitignore`'),
  'merged_incomplete':hits('workspace_files.rs','truncated |= result.truncated || result.incomplete'),
  'symlink_leaf':hits('workspace_files.rs','Symlinks are presented as leaves')+hits('workspace_files.rs','FsEntryKind::Symlink'),
 },
 'refresh_model':{
  'root_loading_true':hits('main.rs','set_root_loading(true)'),
  'root_loading_false':hits('main.rs','set_root_loading(false)'),
  'view_root_loading_branch':hits('view.rs','root_loading'),
  'two_second_timer':hits('main.rs','from_secs(2)')+hits('main.rs','start_workspace_polling'),
  'watch_no_polling_comment':hits('main.rs','deliberately no polling'),
 },
 'row_geometry':{
  'flat_left_padding':hits('view.rs','pl(px(10.0 + row.depth as f32 * 22.0))'),
  'rounded_fill':hits('view.rs','.rounded(px(radius::MD))')[:3]+hits('view.rs','alias_interactive_bg_active')[:3],
 },
 'ordering_highlight':{
  'first_lowercase_char_cmp':hits('model.rs','to_lowercase()'),
  'byte_ranges':hits('model.rs','UTF-8 byte offsets')+hits('model.rs','length: query.len()'),
  'slice_use':hits('view.rs','row_name[range.start..end]')+hits('view.rs','row_name[at..range.start]'),
 },
 'locale_runtime':{
  'candidate_fallback_chain':hits('locales.rs','[locale, Locale::En, Locale::Zh]'),
  'sequential_replace':hits('locales.rs','result.replace'),
 },
 'hardcoded_or_unintegrated_copy':{
  'files_tab_literal':hits('main.rs','open_dock_page("files", "Files".into())'),
  'watch_cap_status_literal':hits('main.rs','Automatic workspace refresh is bounded'),
  'raw_workspace_error_render':hits('main.rs','if let Some(error) = self.workspace_error.clone()'),
  'legacy_file_mutation_menu_literals':hits('main.rs','"New file"')+hits('main.rs','"New folder"')+hits('main.rs','"Rename"')+hits('main.rs','"Delete"'),
  'enter_a_file_name':hits('main.rs','"Enter a file name"'),
 },
 'result_count':{
  'file_only_status_count':hits('view.rs','row.kind == EntryKind::File'),
  'search_results_key':hits('view.rs','search.results'),
 },
 'conclusions':{}
}
scan['conclusions']={
 'search_state_host_integration_present':any(scan['integration_calls'][k] for k in ['set_search_omissions','set_search_incomplete','set_search_failure','set_search_pending']),
 'directory_state_wired':bool(scan['integration_calls']['set_directory_state']),
 'retry_search_wired':bool(scan['integration_calls']['retry_search_subscription_or_match']),
 'periodic_two_second_polling_present':bool(scan['refresh_model']['two_second_timer']),
 'hardcoded_files_tab_present':bool(scan['hardcoded_or_unintegrated_copy']['files_tab_literal']),
 'legacy_file_mutation_menu_literals_present':bool(scan['hardcoded_or_unintegrated_copy']['legacy_file_mutation_menu_literals']),
 'manual_walker_not_ripgrep':bool(scan['search_backend']['manual_recursive_walk']) and not bool(scan['search_backend']['ripgrep_spawn']),
}
print(json.dumps(scan,indent=2,sort_keys=True))
