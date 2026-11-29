#!/usr/bin/env python3
import difflib, hashlib, json, pathlib, subprocess
ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/double-escape-cancel-residual')
REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = '95f4830e7a686e3877023d3e25579d64674e42f2'
FLEET45 = '94dca89161d346718661593dcac0d0b06be36273'

def show(path, commit=COMMIT):
    return subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'], text=True)

def lines_with(text, needle):
    return [i for i,line in enumerate(text.splitlines(),1) if needle in line]

def block_around(text, startneedle, endneedle):
    start = text.index(startneedle)
    end = text.index(endneedle, start)
    return text[start:end]

def numbered(text, a, b, title):
    lines=text.splitlines()
    return f'## {title}\n'+'\n'.join(f'{i}: {lines[i-1]}' for i in range(a,min(b,len(lines))+1))+'\n'

main = show('rust/apps/dsh-gpui/src/main.rs')
stop = show('rust/apps/dsh-gpui/src/stop_sequence.rs')
shortcuts = show('rust/apps/dsh-gpui/src/shortcuts.rs')
apply = show('rust/crates/client/ui-conversation/src/units/u121a/apply.rs')
fixed = show('rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs')
input_bar = show('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
session = show('rust/crates/api/session-controller/src/units/u003/session.rs')
hub = show('rust/crates/client/ui-conversation/src/units/u121b/hub.rs')

mouse_block = block_around(main, '.capture_any_mouse_down', '.on_mouse_down(')
escape_block = block_around(main, 'fn escape_key_down', 'fn begin_settings_open')
shortcut_block = block_around(main, 'fn shortcut_key_down', 'fn shortcut_key_up')
constructor_block = block_around(main, 'stop_sequence: stop_sequence::StopSequence::new', '),\n            stop_sequence_ms')
input_escape_block = block_around(input_bar, '.on_key_down(cx.listener(|this, event: &KeyDownEvent', '}));\n\n        if let Some((kind, text, seq))')
stats_escape_block = block_around(main, 'if self.composer_stats_open != ComposerStatsOpen::default()', 'let target = {')

checks=[]
def check(name, passed, evidence, classification=''):
    checks.append({'check':name,'status':'pass' if passed else 'fail','evidence':evidence,'classification':classification})

check('default interval validation mirrors oracle schema', 'filter(|value| (1..=2_147_483_646).contains(value))' in main and '.unwrap_or(500)' in main, {'main_lines': lines_with(main,'fn stop_sequence_interval_ms')+lines_with(main,'2_147_483_646')[:1]+lines_with(main,'unwrap_or(500)')[:1]}, 'pass_static')
check('press identity compares session turn generation region', all(s in stop for s in ['target_identity.0 == target.session_id','target_identity.1 == target.turn','target_identity.2 == target.generation','target_identity.3 == target.region']), {'stop_lines': lines_with(stop,'target_identity.0')[:1]+lines_with(stop,'target_identity.3')[:1]}, 'pass_static')
check('inclusive endpoint now <= deadline', 'now <= first.deadline' in stop, {'stop_lines': lines_with(stop,'now <= first.deadline')}, 'pass_static')
check('timer expiry at interval+1 and generation invalidation', 'interval_ms.saturating_add(1)' in stop and 'state.timer_generation == generation' in stop, {'stop_lines': lines_with(stop,'saturating_add')[:1]+lines_with(stop,'timer_generation == generation')[:1]}, 'pass_static')
check('volatile configured interval synchronized and reread', 'sync_stop_sequence_interval' in main and 'stop_sequence_interval.load(Ordering::Acquire)' in main and 'let interval_ms = (self.interval_ms)();' in stop, {'main_lines': lines_with(main,'fn sync_stop_sequence_interval'), 'stop_lines': lines_with(stop,'let interval_ms')[:1]}, 'pass_static')
check('release closure owns invalidation observations', 'Arc::new(|| {})' not in constructor_block, {'constructor_block': constructor_block.strip()}, 'residual_defect_R1')
check('pointer capture resets armed sequence', 'stop_sequence.reset' in mouse_block, {'capture_any_mouse_down_block': mouse_block.strip(), 'reset_call_lines': lines_with(main,'stop_sequence.reset()')}, 'residual_defect_R1')
check('focus/blur/composition/modal observer invalidation equivalent exists', any(term in main for term in ['focusin','compositionstart','compositionend','MutationObserver','window blur','on_window_blur']), {'reset_call_lines': lines_with(main,'stop_sequence.reset()'), 'searched_terms':['focusin','compositionstart','compositionend','MutationObserver','window blur','on_window_blur']}, 'residual_defect_R1')
check('non-Escape keydown resets an armed sequence as oracle fixed input requires', 'stop_sequence.reset' in shortcut_block, {'shortcut_key_down_lines': lines_with(main,'fn shortcut_key_down')+lines_with(main,'if identity.code == "Escape"')[:1], 'oracle_requirement':'stop-shortcut.ts:34 gesture.code !== Escape resets'}, 'residual_defect_R1')
check('stats/usage popover Escape close resets the armed sequence', 'stop_sequence.reset' in stats_escape_block, {'stats_escape_block': stats_escape_block.strip(), 'main_lines': lines_with(main,'close_stats_popover_on_escape(event, cx)')[:1]}, 'residual_defect_R1')
check('Conversation DOM occurrence/region containment equivalent exists', 'data-conversation-session' in main and 'data-conversation-region' in main, {'region_scalar_lines': lines_with(main,'let region = if composer_focused'), 'target_runtime_lines': lines_with(main,'runtime.session.as_ref().and_then')}, 'residual_defect_R2')
check('non-composer region uses unique target identity rather than scalar 2', 'let region = if composer_focused { 1 } else { 2 };' not in main, {'main_lines': lines_with(main,'let region = if composer_focused')}, 'residual_defect_R2')
check('root capture routing permits local/defaultPrevented arbitration first', not ('.capture_key_down(cx.listener(Self::shortcut_key_down))' in main and 'if identity.code == "Escape"' in shortcut_block and 'cx.stop_propagation();' in escape_block), {'capture_registration_lines': lines_with(main,'capture_key_down(cx.listener(Self::shortcut_key_down))'), 'escape_stop_propagation_lines': lines_with(main,'cx.stop_propagation()'), 'input_bar_child_escape_lines': lines_with(input_bar,'"escape"')}, 'residual_defect_R3')
check('pending interaction eligibility uses uiSession-style approval/question state rather than inbox user queue rows', not ('inbox.next_step.iter().any(HubQueuedMessage::is_user_source)' in main), {'candidate_inbox_lines': lines_with(main,'inbox.next_step.iter().any'), 'oracle_requirement':'stop-shortcut.ts:50 uiSession.pendingInteractions.get(sessionId) !== undefined'}, 'residual_defect_R6')
check('fixed response.stop is registered in production registry', 'response.stop' in shortcuts or 'fixed_stop_shortcut' in shortcuts, {'shortcuts_registration_lines': lines_with(shortcuts,'fixed_commands'), 'dead_helper_lines': lines_with(apply,'fixed_stop_shortcut'), 'fixed_menu_ids': lines_with(fixed,'fixed.dismiss')}, 'residual_defect_R4')
check('lower layer records promptError op stop on cancellation error', 'PromptOperation::Stop' in session and 'prompt_error = Some' in session, {'session_lines': lines_with(session,'prompt_error = Some')+lines_with(session,'PromptOperation::Stop')}, 'pass_static')
check('composer toast projects cancellation promptError', 'toast: None' not in main and 'prompt_error' in main, {'toast_none_lines': lines_with(main,'toast: None'), 'main_prompt_error_lines': lines_with(main,'prompt_error'), 'runtime_error_line': lines_with(main,'runtime.error = Some(failure)')}, 'residual_defect_R5')

# Fleet45 comparison: whole files and lane-relevant main.rs blocks.
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
files=['rust/apps/dsh-gpui/src/stop_sequence.rs','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/shortcuts.rs','rust/crates/client/ui-conversation/src/units/u121a/apply.rs','rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/client/ui-conversation/src/units/u121b/hub.rs']
comp={'fleet45_commit':FLEET45,'candidate_commit':COMMIT,'files':{},'main_relevant_blocks':{}}
for p in files:
    old=show(p,FLEET45); new=show(p,COMMIT)
    comp['files'][p]={'fleet45_sha256':sha(old),'candidate_sha256':sha(new),'identical':old==new}
blocks={
 'shortcut_key_down':('fn shortcut_key_down','fn shortcut_key_up'),
 'escape_key_down':('fn escape_key_down','fn begin_settings_open'),
 'cancel_active_session':('fn cancel_active_session','fn stop_composer'),
 'root_capture_registration':('.capture_key_down(cx.listener(Self::shortcut_key_down))','.on_mouse_down('),
 'constructor':('stop_sequence: stop_sequence::StopSequence::new','),\n            stop_sequence_ms'),
}
oldmain=show('rust/apps/dsh-gpui/src/main.rs',FLEET45)
for name,(s,e) in blocks.items():
    bo=block_around(oldmain,s,e); bn=block_around(main,s,e)
    comp['main_relevant_blocks'][name]={'fleet45_sha256':sha(bo),'candidate_sha256':sha(bn),'identical':bo==bn}
(ART/'fleet45-comparison.json').write_text(json.dumps(comp,indent=2,sort_keys=True))

summary={'candidate_commit':COMMIT,'oracle_head':subprocess.check_output(['git','-C',str(ORACLE),'rev-parse','HEAD'],text=True).strip(),'method':'mechanical exact-source string/block validation using git show at candidate; no mutable Rust checkout source used','checks':checks,'failed_checks':[c['check'] for c in checks if c['status']=='fail']}
(ART/'static-checks.json').write_text(json.dumps(summary,indent=2,sort_keys=True))

# Candidate exact excerpts, numbered at the candidate commit.
ex=[]
ex.append(numbered(main,1829,1836,'main.rs interval validation'))
ex.append(numbered(main,5969,5974,'main.rs stop interval atomic initialization'))
ex.append(numbered(main,6130,6139,'main.rs StopSequence constructor'))
ex.append(numbered(main,9289,9300,'main.rs shortcut_region'))
ex.append(numbered(main,9316,9378,'main.rs shortcut_key_down'))
ex.append(numbered(main,9511,9664,'main.rs escape_key_down and shell-surface guard'))
ex.append(numbered(main,13773,13812,'main.rs cancel_active_session'))
ex.append(numbered(main,19198,19208,'main.rs InputBarFacts toast None'))
ex.append(numbered(main,20796,20850,'main.rs root capture/mouse registration'))
ex.append(numbered(stop,1,129,'stop_sequence.rs complete implementation'))
ex.append(numbered(shortcuts,238,266,'shortcuts.rs create_registry'))
ex.append(numbered(apply,394,406,'u121a apply.rs dead fixed_stop_shortcut helper'))
ex.append(numbered(fixed,27,52,'u142c fixed_commands'))
ex.append(numbered(input_bar,843,852,'u119c input_bar child Escape handling'))
ex.append(numbered(session,615,633,'u003 session.rs cancellation prompt_error'))
ex.append(numbered(hub,143,152,'u121b HubQueuedMessage::is_user_source'))
(ART/'candidate-excerpts.txt').write_text('\n'.join(ex))

# Oracle excerpts from clean oracle checkout at its exact HEAD.
def oracle_numbered(path,a,b):
    lines=(ORACLE/path).read_text().splitlines()
    return f'## {path}:{a}-{b}\n'+'\n'.join(f'{i}: {lines[i-1]}' for i in range(a,min(b,len(lines))+1))+'\n'
o=[]
for path,a,b in [
 ('packages/client/ui-conversation/src/client/stop-sequence.ts',14,52),
 ('packages/client/ui-conversation/src/client/stop-shortcut.ts',25,64),
 ('packages/client/shortcuts/src/client/dom.ts',31,115),
 ('packages/client/shortcuts/src/client/native.ts',15,31),
 ('packages/client/ui-conversation/src/client/apply.ts',283,296),
 ('packages/api/session-controller/src/client/sessions/session.ts',371,388),
 ('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',123,141),
 ('packages/client/ui-conversation/src/client/input/editor/keymap.ts',299,308),
 ('packages/client/ui-session/src/client/index.ts',284,294),
 ('packages/client/ui-session/src/client/index.ts',398,417),
 ('packages/client/ui-conversation/tests/stop-shortcut.client.spec.ts',124,139),
]: o.append(oracle_numbered(pathlib.Path(path),a,b))
(ART/'oracle-excerpts.txt').write_text('\n'.join(o))
print(json.dumps({'failed':len(summary['failed_checks']),'total':len(checks)},sort_keys=True))
