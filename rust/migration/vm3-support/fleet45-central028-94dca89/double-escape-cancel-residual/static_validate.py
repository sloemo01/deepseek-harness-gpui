#!/usr/bin/env python3
import json, pathlib, re, subprocess
ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/double-escape-cancel-residual')
REPO = '/Users/devin/repos/deepseek-harness-gpui'
COMMIT = '94dca89161d346718661593dcac0d0b06be36273'

def show(path):
    return subprocess.check_output(['git','-C',REPO,'show',f'{COMMIT}:{path}'], text=True)

def lines_with(text, needle):
    return [i for i,line in enumerate(text.splitlines(),1) if needle in line]

def block_around(text, startneedle, endneedle):
    start = text.index(startneedle)
    end = text.index(endneedle, start)
    return text[start:end]

main = show('rust/apps/dsh-gpui/src/main.rs')
stop = show('rust/apps/dsh-gpui/src/stop_sequence.rs')
shortcuts = show('rust/apps/dsh-gpui/src/shortcuts.rs')
apply = show('rust/crates/client/ui-conversation/src/units/u121a/apply.rs')
fixed = show('rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs')
input_bar = show('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
session = show('rust/crates/api/session-controller/src/units/u003/session.rs')

mouse_block = block_around(main, '.capture_any_mouse_down', '.on_mouse_down(')
escape_block = block_around(main, 'fn escape_key_down', 'fn begin_settings_open')
constructor_block = block_around(main, 'stop_sequence: stop_sequence::StopSequence::new', '),\n            stop_sequence_ms')
input_escape_block = block_around(input_bar, '.on_key_down(cx.listener(|this, event: &KeyDownEvent', '}));\n\n        if let Some((kind, text, seq))')

checks = []
def check(name, passed, evidence, classification=''):
    checks.append({'check': name, 'status': 'pass' if passed else 'fail', 'evidence': evidence, 'classification': classification})

check('default interval validation mirrors oracle schema', 'filter(|value| (1..=2_147_483_646).contains(value))' in main and '.unwrap_or(500)' in main, {'main_lines': lines_with(main,'stop_sequence_interval_ms')[:1] + lines_with(main,'2_147_483_646')[:1] + lines_with(main,'unwrap_or(500)')[:1]}, 'pass_static')
check('press identity compares session turn generation region', all(s in stop for s in ['target_identity.0 == target.session_id','target_identity.1 == target.turn','target_identity.2 == target.generation','target_identity.3 == target.region']), {'stop_lines': lines_with(stop,'target_identity.0')[:1] + lines_with(stop,'target_identity.3')[:1]}, 'pass_static')
check('inclusive endpoint now <= deadline', 'now <= first.deadline' in stop, {'stop_lines': lines_with(stop,'now <= first.deadline')}, 'pass_static')
check('timer expiry at interval+1 and generation invalidation', 'interval_ms.saturating_add(1)' in stop and 'state.timer_generation == generation' in stop, {'stop_lines': lines_with(stop,'saturating_add')[:1] + lines_with(stop,'timer_generation == generation')[:1]}, 'pass_static')
check('volatile configured interval synchronized and reread', 'sync_stop_sequence_interval' in main and 'stop_sequence_interval.load(Ordering::Acquire)' in main and 'let interval_ms = (self.interval_ms)();' in stop, {'main_lines': lines_with(main,'fn sync_stop_sequence_interval'), 'stop_lines': lines_with(stop,'let interval_ms')}, 'pass_static')
check('release closure owns invalidation observations', 'Arc::new(|| {})' not in constructor_block, {'constructor_block': constructor_block.strip()}, 'fail')
check('pointer capture resets armed sequence', 'stop_sequence.reset' in mouse_block, {'capture_any_mouse_down_block': mouse_block.strip(), 'reset_call_lines': lines_with(main,'stop_sequence.reset()')}, 'fail')
check('focus/blur/composition/modal observer invalidation equivalent exists', any(term in main for term in ['focusin','compositionstart','compositionend','MutationObserver','window blur']) or 'on_window_blur' in main, {'reset_call_lines': lines_with(main,'stop_sequence.reset()'), 'searched_terms': ['focusin','compositionstart','compositionend','MutationObserver','window blur','on_window_blur']}, 'fail')
check('non-Escape keydown resets an armed sequence as oracle fixed input requires', 'stop_sequence.reset' in block_around(main, 'fn shortcut_key_down', 'fn shortcut_key_up'), {'shortcut_key_down_lines': lines_with(main,'fn shortcut_key_down') + lines_with(main,'if identity.code == "Escape"'), 'oracle_requirement': 'stop-shortcut.ts:34 gesture.code !== Escape resets'}, 'fail')
check('Conversation DOM occurrence/region containment equivalent exists', 'data-conversation-session' in main and 'data-conversation-region' in main, {'region_scalar_lines': lines_with(main,'let region = if composer_focused'), 'target_runtime_lines': lines_with(main,'runtime.session.as_ref().and_then')}, 'fail')
check('non-composer region uses unique target identity rather than scalar 2', 'let region = if composer_focused { 1 } else { 2 };' not in main, {'main_lines': lines_with(main,'let region = if composer_focused')}, 'fail')
check('root capture routing permits local/defaultPrevented arbitration first', not ('.capture_key_down(cx.listener(Self::shortcut_key_down))' in main and 'if identity.code == "Escape"' in main and 'cx.stop_propagation();' in escape_block), {'capture_registration_lines': lines_with(main,'capture_key_down(cx.listener(Self::shortcut_key_down))'), 'escape_stop_propagation_lines': [i for i in lines_with(main,'cx.stop_propagation()') if 9311 <= i <= 9465], 'input_bar_child_escape_lines': lines_with(input_bar,'"escape"')}, 'fail')
check('pending interaction eligibility uses uiSession-style approval/question state rather than inbox user queue rows', not ('inbox.next_step.iter().any(HubQueuedMessage::is_user_source)' in main), {'candidate_inbox_lines': lines_with(main,'inbox.next_step.iter().any'), 'oracle_requirement': 'stop-shortcut.ts:50 uiSession.pendingInteractions.get(sessionId) !== undefined'}, 'fail')
check('fixed response.stop is registered in production registry', 'response.stop' in shortcuts or 'fixed_stop_shortcut' in shortcuts, {'shortcuts_registration_lines': lines_with(shortcuts,'fixed_commands'), 'dead_helper_lines': lines_with(apply,'fixed_stop_shortcut'), 'fixed_menu_ids': lines_with(fixed,'fixed.dismiss')}, 'fail')
check('lower layer records promptError op stop on cancellation error', 'PromptOperation::Stop' in session and 'prompt_error = Some' in session, {'session_lines': lines_with(session,'prompt_error = Some') + lines_with(session,'PromptOperation::Stop')}, 'pass_static')
check('composer toast projects cancellation promptError', 'toast: None' not in main and 'prompt_error' in main, {'toast_none_lines': lines_with(main,'toast: None'), 'main_prompt_error_lines': lines_with(main,'prompt_error'), 'runtime_error_line': lines_with(main,'runtime.error = Some(failure)')}, 'fail')

summary = {
    'candidate_commit': COMMIT,
    'method': 'mechanical exact-source string/block validation; no mutable checkout source used',
    'checks': checks,
    'failed_checks': [c['check'] for c in checks if c['status'] == 'fail'],
}
(ART/'static-checks.json').write_text(json.dumps(summary, indent=2, sort_keys=True))
print(json.dumps({'failed': len(summary['failed_checks']), 'total': len(checks)}, sort_keys=True))
