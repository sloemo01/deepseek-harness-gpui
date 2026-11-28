import json,re
from pathlib import Path
central=Path('/Users/devin/dsh-main-f893')
work=Path('/Users/devin/dsh6-lane-composer-execution-endtoend-validation')
oracle=Path('/Users/devin/repos/deepseek-harness')
cmain=(central/'rust/apps/dsh-gpui/src/main.rs').read_text()
wmain=(work/'rust/apps/dsh-gpui/src/main.rs').read_text()
wcomp=(work/'rust/crates/ui-prelude/src/composer_view.rs').read_text()
oracle_policy=(oracle/'packages/client/ui-conversation/src/client/input/submission-policy.ts').read_text()
oracle_machine=(oracle/'packages/client/ui-conversation/src/client/input/machine.ts').read_text()
backend=(central/'rust/apps/web/src/backend.rs').read_text()
launch=(central/'rust/apps/dsh-gpui/src/launch.rs').read_text()

def line(text, needle):
    i=text.find(needle)
    return None if i<0 else text[:i].count('\n')+1
baseline_send=re.search(r'fn send_text\(&mut self, text: String\)(?P<body>.*?\n    \}\n)', cmain, re.S)
baseline_body=baseline_send.group('body') if baseline_send else ''
checks={
 'baseline_registers_echo': 'session.begin_submission' in baseline_body,
 'baseline_never_invokes_prompt_remote': '.prompt(' not in baseline_body,
 'baseline_clears_before_acceptance': 'this.submit_composer(cx);' in cmain and 'input.set_draft(Draft::new(""), cx);' in cmain[cmain.find('let composer_events'):cmain.find('let composer_events')+700],
 'fixed_invokes_session_prompt_with_request_id': '.prompt(' in wmain and 'Some(submission.request_id)' in wmain,
 'fixed_preserves_exact_text': 'text: body.clone()' in wmain and 'draft().text().trim().to_owned()' not in wmain,
 'fixed_read_only_admission': 'input.set_read_only(true, cx)' in wmain and 'if self.read_only' in wcomp,
 'fixed_clears_only_after_ok': 'if result.is_ok()' in wmain and 'input.set_draft(Draft::new(""), cx);' in wmain,
 'fixed_steering_policy_helper': 'resolve_composer_prompt_mode' in wmain and 'busyEnter' in wmain,
 'fixed_cancel_control': 'cancel_active_turn' in wmain and 'session.cancel().await' in wmain and '"stop-fill"' in wmain,
 'fixed_error_surface': 'prompt_error' in wmain and 'open_error' in wmain,
 'oracle_policy_queue_unless_running_steering': "if (!running || !steeringAvailable) return 'queue'" in oracle_policy,
 'oracle_modified_inverts_preference': "return preferred === 'queue' ? 'steer' : 'queue'" in oracle_policy,
 'oracle_readonly_until_accepted': 'read-only editor until the Host accepts it' in oracle_machine,
 'backend_prompt_is_explicitly_unavailable': 'no production agent-loop/model adapter is composed for browser prompt execution yet' in backend,
 'launch_requires_host_or_sibling_dsh': 'DSH_DESKTOP_HOST' in launch and 'with_file_name("dsh")' in launch,
}
lines={
 'baseline_send_text': line(cmain,'fn send_text(&mut self, text: String)'),
 'fixed_submit_composer': line(wmain,'fn submit_composer(&mut self, modified: bool'),
 'fixed_prompt_invocation': line(wmain,'Some(submission.request_id)'),
 'fixed_cancel_active_turn': line(wmain,'fn cancel_active_turn'),
 'fixed_composer_readonly': line(wcomp,'pub fn set_read_only'),
 'oracle_resolve_submit_mode': line(oracle_policy,'export function resolveSubmitMode'),
 'oracle_machine_comment': line(oracle_machine,'read-only editor until the Host accepts it'),
 'backend_session_prompt': line(backend,'async fn session_prompt'),
 'backend_no_agent_comment': line(backend,'no agent runtime activates'),
 'launch_host_discovery': line(launch,'fn host_launch'),
}
result={'schema':'dsh.vm3.wave6.composer-static-validation.v1','checks':checks,'lines':lines,'all_client_fix_checks_pass':all(v for k,v in checks.items() if k.startswith('fixed_')),'baseline_defects_reproduced':all(checks[k] for k in ['baseline_registers_echo','baseline_never_invokes_prompt_remote','baseline_clears_before_acceptance']),'oracle_policy_matched':all(checks[k] for k in ['oracle_policy_queue_unless_running_steering','oracle_modified_inverts_preference','oracle_readonly_until_accepted']),'end_to_end_blockers_confirmed':all(checks[k] for k in ['backend_prompt_is_explicitly_unavailable','launch_requires_host_or_sibling_dsh'])}
print(json.dumps(result,indent=2))
raise SystemExit(0 if all([result['all_client_fix_checks_pass'],result['baseline_defects_reproduced'],result['oracle_policy_matched'],result['end_to_end_blockers_confirmed']]) else 1)
