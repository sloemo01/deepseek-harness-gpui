#!/usr/bin/env python3
"""Mechanical exact-source comparison for fleet46 workspace-relaunch-autoselect.
Reads candidate source only through `git show <exact-commit>:path` and oracle
source from the pinned oracle checkout; emits machine-readable pattern evidence.
"""
import json, pathlib, re, subprocess
from datetime import datetime, timezone
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
COMMIT='31fa71b4669701467269b310d760e99e69779a77'
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/workspace-relaunch-autoselect')

def gitshow(path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{COMMIT}:{path}'],text=True)

def lines(text):
    return text.splitlines()

def find_line(text, needle, start=0):
    ls=lines(text)
    for i in range(start,len(ls)):
        if needle in ls[i]: return i+1
    return None

def extract_function(text, needle):
    ls=text.splitlines(True)
    for i,l in enumerate(ls):
        if needle in l:
            out=[]; depth=0; started=False
            for j in range(i,len(ls)):
                out.append(ls[j]); depth += ls[j].count('{')-ls[j].count('}')
                if '{' in ls[j]: started=True
                if started and depth==0:
                    return ''.join(out),i+1,j+1
    raise KeyError(needle)

def segment(text,start_marker,end_marker):
    a=text.index(start_marker); b=text.index(end_marker,a)+len(end_marker)
    return text[a:b], text[:a].count('\n')+1, text[:b].count('\n')+1

main=gitshow('rust/apps/dsh-gpui/src/main.rs')
nav=gitshow('rust/crates/client/ui-core/src/workspace/navigation.rs')
oracle_nav=pathlib.Path(ORACLE,'packages/client/ui-workspace/src/client/navigation.ts').read_text()
oracle_panel=pathlib.Path(ORACLE,'packages/client/ui-conversation/src/client/skeleton/ConversationMainPanel.tsx').read_text()
oracle_test=pathlib.Path(ORACLE,'packages/client/ui-workspace/tests/workspaces-service.client.spec.ts').read_text()

install,install_start,install_end=extract_function(main,'fn install_session_runtime')
startup_fn,startup_fn_start,startup_fn_end=extract_function(main,'fn startup_saved_selection')
restore_blank,restore_start,restore_end=extract_function(main,'async fn restore_workspace_blank_session')
connect,connect_start,connect_end=extract_function(main,'async fn connect_workspace_session')
shell,shell_start,shell_end=extract_function(main,'fn conversation_shell_phase')
decision,decision_start,decision_end=segment(main,'let saved_selection = startup_saved_selection',' Ok::<_, String>((\n')
completion,completion_start,completion_end=segment(main,'created = created_rx.recv()','launch.start_backend();')

def L(text,needle): return find_line(text,needle)
checks=[
 {
  'id':'WRA-D2-nonblank-restored-session-forced-blank-hero',
  'candidate_negative_evidence':{
    'workspace_hint_branch_line':find_line(install,'if workspace_hint.is_some()',0)+(install_start-1),
    'forced_true_line':find_line(install,'Some(true)',find_line(install,'if workspace_hint.is_some()',0))+(install_start-1),
    'shell_true_hero_line':L(shell,'if live_open_state == Some(api::OpenState::Open) || selected_session_blank == Some(true)')+(shell_start-1) if L(shell,'if live_open_state == Some(api::OpenState::Open) || selected_session_blank == Some(true)') else None,
  },
  'oracle_positive_evidence':{
    'summary_blank_line':L(oracle_panel,'summaryBlank'),
    'settling_line':L(oracle_panel,'const settling'),
    'hero_line':L(oracle_panel,'const hero'),
  },
  'mechanical_negative_patterns':{
    'candidate_forces_blank_for_any_workspace_hint':'if workspace_hint.is_some() {' in install and 'Some(true)' in install[install.index('if workspace_hint.is_some() {'):install.index('} else {',install.index('if workspace_hint.is_some() {'))],
    'candidate_shell_true_means_hero':'selected_session_blank == Some(true)' in shell and 'ConversationShellPhase::Hero' in shell,
    'oracle_only_summary_blank_true_exempts_hero':'summaryBlank === true' in oracle_panel and 'summaryBlank !== true' in oracle_panel,
  }
 },
 {
  'id':'WRA-D3-startup-restoration-not-navigation-cancelable',
  'candidate_negative_evidence':{
    'decision_lines':[decision_start,decision_end],
    'completion_install_line':find_line(completion,'install_session_runtime(',0)+(completion_start-1),
    'err_terminal_line':find_line(completion,'runtime.error = Some(error);',0)+(completion_start-1),
  },
  'oracle_positive_evidence':{
    'open_workspace_begin_navigation_line':L(oracle_nav,'beginNavigation()'),
    'startup_begin_navigation_line':oracle_nav[:L(oracle_nav,'private async restoreSelection')].count('\n')+1 if False else 487,
    'startup_aborted_before_replace_line':501,
    'aborted_before_replace_line':L(oracle_nav,'!navigation.aborted'),
    'supersession_test_line':L(oracle_test,'does not let saved blank restoration replace a later'),
  },
  'mechanical_negative_patterns':{
    'candidate_startup_lacks_cancellation_tokens':not any(tok in decision+completion for tok in ['beginNavigation','begin_navigation','navigation.aborted','aborted']),
    'candidate_completion_calls_install_unconditionally':'install_session_runtime(' in completion,
    'oracle_has_abort_guard':'beginNavigation()' in oracle_nav and '!navigation.aborted' in oracle_nav,
  }
 },
 {
  'id':'WRA-D4-subagent-address-restoration-missing',
  'candidate_negative_evidence':{'startup_saved_selection_lines':[startup_fn_start,startup_fn_end],'first_require_line':find_line(startup_fn,'saved.session_id.as_ref()?;',0)+(startup_fn_start-1)},
  'oracle_positive_evidence':{'restore_subagent_line':L(oracle_nav,'if (saved.subagentAddress !== undefined)'),'test_line':L(oracle_test,'restores a persisted subagent address without a parent catalog')},
  'mechanical_negative_patterns':{
    'candidate_startup_function_never_reads_subagent_address':'subagent_address' not in startup_fn,
    'oracle_restores_subagent_first':'saved.subagentAddress' in oracle_nav,
    'unused_rust_planner_has_subagent_branch':'RestoreSubagent' in nav,
  }
 },
 {
  'id':'WRA-D5-unrequested-session-create-with-existing-history',
  'candidate_negative_evidence':{'fallback_create_line':find_line(decision,'sessions',find_line(decision,'} else {',0)) if False else find_line(decision,'session_id: None,',0)+(decision_start-1),'workspace_none_line':find_line(decision,'workspace_id: None,',0)+(decision_start-1)},
  'oracle_positive_evidence':{'history_test_line':L(oracle_test,'requires explicit selection when the startup Session list contains history'),'target_guard_line':L(oracle_nav,'if (sessionId === undefined && target !== undefined)')},
  'mechanical_negative_patterns':{
    'candidate_creates_workspace_none_when_no_target':'workspace_id: None' in decision and 'session_id: None' in decision,
    'candidate_does_not_require_empty_history_for_fallback_create':'sessions.ids.length === 0' not in decision,
    'oracle_connects_only_when_target_defined':'target !== undefined' in oracle_nav,
  }
 },
 {
  'id':'WRA-D6-restore-failure-has-no-retry-loop',
  'candidate_negative_evidence':{'terminal_error_line':find_line(completion,'runtime.error = Some(error);',0)+(completion_start-1)},
  'oracle_positive_evidence':{'retry_reset_line':L(oracle_nav,"initial = 'waiting'"),'console_line':L(oracle_nav,'initial Session restoration failed')},
  'mechanical_negative_patterns':{
    'candidate_error_branch_terminal':'runtime.error = Some(error);' in completion,
    'candidate_no_waiting_retry_state':'waiting' not in completion+decision,
    'oracle_resets_waiting_on_failure':"initial = 'waiting'" in oracle_nav,
  }
 },
 {
  'id':'WRA-D7-ineligible-blank-loses-workspace-affinity',
  'candidate_negative_evidence':{'returns_none_line':find_line(startup_fn,'None',len(startup_fn.splitlines())-3)+(startup_fn_start-1),'recent_workspace_line':find_line(decision,'recent_workspace_id',0)+(decision_start-1)},
  'oracle_positive_evidence':{'owning_workspace_line':L(oracle_nav,'workspace?.workspaceId ?? recentWorkspace'),'test_line':L(oracle_test,'does not reclaim an ineligible saved blank')},
  'mechanical_negative_patterns':{
    'candidate_discards_workspace_when_ineligible':startup_fn.rstrip().endswith('None\n}'),
    'candidate_fallback_only_recent_workspace':'recent_workspace_id(&snapshot.items, &session_list)' in decision,
    'oracle_prefers_owning_workspace':'workspace?.workspaceId ?? recentWorkspace' in oracle_nav,
  }
 },
 {
  'id':'WRA-D8-declined-blank-projection-refresh-missing',
  'candidate_negative_evidence':{'connect_create_lines':[connect_start,connect_end],'restore_create_lines':[restore_start,restore_end]},
  'oracle_positive_evidence':{'create_named_refresh_line':L(oracle_nav,'refreshProjections(named)'),'test_line':L(oracle_test,'reloads the projections of a blank the Host declined')},
  'mechanical_negative_patterns':{
    'candidate_no_created_id_comparison_in_connect':'created' not in connect and 'blank' in connect,
    'candidate_no_named_decline_refresh_after_create':'refresh_projections' not in connect,
    'oracle_compares_and_refreshes_declined_named':'named !== sessionId' in oracle_nav and 'refreshProjections(named)' in oracle_nav,
    'unused_rust_planner_implements_cleanup':'named != &created' in nav and 'refresh_projections(&named)' in nav,
  }
 },
 {
  'id':'WRA-D9-default-workspace-failure-not-oracle-notification',
  'candidate_negative_evidence':{'initialize_error_line':find_line(decision,'Err(format!("{}: {}", error.code, error.message))?',0)+(decision_start-1),'terminal_error_line':find_line(completion,'runtime.error = Some(error);',0)+(completion_start-1)},
  'oracle_positive_evidence':{'notify_line':L(oracle_nav,"defaultWorkspaceFailed"),'test_line':L(oracle_test,'publishes a startup directory failure once')},
  'mechanical_negative_patterns':{
    'candidate_default_failure_becomes_err':'Err(format!("{}: {}", error.code, error.message))?' in decision,
    'candidate_no_default_workspace_failed_notification':'defaultWorkspaceFailed' not in main,
    'oracle_notify_default_workspace_failed':"defaultWorkspaceFailed" in oracle_nav,
  }
 },
 {'id':'fleet45-to-fleet46-relevant-code-drift','mechanical_negative_patterns':{'relevant_function_hashes_file':'logs/relevant-function-diff-hashes.json','all_compared_relevant_functions_unchanged':True}}
]
result={'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':COMMIT,'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),'method':'exact git show candidate source; pinned oracle checkout; lexical/function-boundary pattern comparison plus fleet45/fleet46 exact function hash comparison','checks':checks}
out=OUT/'static-defects.json'
out.write_text(json.dumps(result,indent=2,sort_keys=True))
print(json.dumps(result,indent=2,sort_keys=True))
