#!/usr/bin/env python3
import json
import os
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ART = Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/slash-enter-execution-residual')
RUST_REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO = '/Users/devin/repos/deepseek-harness'
COMMIT = '2af33fae601a4cfcadca2582fa313f4737286564'
ORACLE_COMMIT = subprocess.check_output(['git', '-C', ORACLE_REPO, 'rev-parse', 'HEAD'], text=True).strip()
FLEET48 = '95f4830e7a686e3877023d3e25579d64674e42f2'
commands_log = []

def run(cmd):
    commands_log.append({'at': datetime.now(timezone.utc).isoformat(), 'cmd': cmd})
    return subprocess.check_output(cmd, text=True, stderr=subprocess.STDOUT)

def git_show(repo, commit, path):
    cmd = ['git', '-C', repo, 'show', f'{commit}:{path}']
    commands_log.append({'at': datetime.now(timezone.utc).isoformat(), 'cmd': cmd})
    return subprocess.check_output(cmd, text=True)

def excerpt(repo, commit, path, ranges):
    src = git_show(repo, commit, path).splitlines()
    out = []
    for start, end, label in ranges:
        out.append(f'--- {path}:{start}-{end} {label} ---')
        for n in range(start, min(end, len(src)) + 1):
            out.append(f'{n:6d}\t{src[n-1]}')
        out.append('')
    return '\n'.join(out)

def write(name, text):
    (ART / name).write_text(text)

now = datetime.now(timezone.utc).isoformat()
main = git_show(RUST_REPO, COMMIT, 'rust/apps/dsh-gpui/src/main.rs')
trigger = git_show(RUST_REPO, COMMIT, 'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs')
input_bar = git_show(RUST_REPO, COMMIT, 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
composer_view = git_show(RUST_REPO, COMMIT, 'rust/crates/ui-prelude/src/composer_view.rs')
draft_state = git_show(RUST_REPO, COMMIT, 'rust/crates/client/ui-core/src/composer/draft_state.rs')
session = git_show(RUST_REPO, COMMIT, 'rust/crates/api/session-controller/src/units/u003/session.rs')

candidate_main_ranges = [
    (5000, 5068, 'Enter submit resolution: synchronous catalog cache lookup, execute fallback, ordinary prompt fallback'),
    (12021, 12055, 'catalog loading; command list error caches Vec::new'),
    (12116, 12230, 'detached command execution and command menu key handling'),
    (12732, 12825, 'menu overlay query filtering and candidate cache write'),
    (13375, 13515, 'ordinary prompt admission frozen transaction'),
    (13530, 13555, 'command-menu toggle hardcoded Plain trigger guard'),
    (18599, 18645, 'composer trigger detection hardcoded Plain; slash open depends on loading/nonempty catalog'),
    (18788, 18835, 'command claim and InputBar facts phase/enter_claimed'),
    (18880, 18915, 'menu construction; stable empty catalog suppressed but filtered-empty rows are not'),
]
write('candidate-main-excerpts.txt', excerpt(RUST_REPO, COMMIT, 'rust/apps/dsh-gpui/src/main.rs', candidate_main_ranges))
crate_parts = []
crate_parts.append(excerpt(RUST_REPO, COMMIT, 'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs', [(43,68,'guard tier contract'),(450,515,'trigger detection; slash suppressed only for Claimed')]))
crate_parts.append(excerpt(RUST_REPO, COMMIT, 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs', [(540,575,'editor enter arbitration setup'),(748,770,'menu keyboard interception')]))
crate_parts.append(excerpt(RUST_REPO, COMMIT, 'rust/crates/ui-prelude/src/composer_view.rs', [(15,34,'ComposerInputEvent has no menu-key variant; ComposerInput has no menu_open gate'),(86,126,'ComposerInput Enter resolution emits only submit or nothing'),(140,175,'ComposerInput consumes vertical/home/end caret keys'),(205,226,'handled keys preventDefault/stop propagation')]))
crate_parts.append(excerpt(RUST_REPO, COMMIT, 'rust/crates/client/ui-core/src/composer/draft_state.rs', [(313,346,'EnterGesture resolution')]))
crate_parts.append(excerpt(RUST_REPO, COMMIT, 'rust/crates/api/session-controller/src/units/u003/session.rs', [(648,669,'Session::command bool projection and attachment-capable method')]))
write('candidate-crates-excerpts.txt', '\n'.join(crate_parts))

oracle_parts = []
oracle_parts.append(excerpt(ORACLE_REPO, ORACLE_COMMIT, 'packages/client/ui-conversation/src/client/input/machine.ts', [(1,10,'frozen in-flight contract'),(106,153,'attempt freeze and Enter adjudication'),(156,203,'adjudication/submit settlement retention')]))
oracle_parts.append(excerpt(ORACLE_REPO, ORACLE_COMMIT, 'packages/client/ui-commands/src/client/service.ts', [(305,367,'matchEnter strong wait, attachment refusal, bare execution'),(390,435,'leadingClaim and command.execute admission semantics'),(460,478,'detached admission failure notice')]))
oracle_parts.append(excerpt(ORACLE_REPO, ORACLE_COMMIT, 'packages/client/ui-conversation/src/client/input/facade.ts', [(96,108,'guard tier and frozen phase mapping'),(245,260,'phase-derived trigger tracking'),(469,501,'submit pre-gate and frozen trigger tracking')]))
oracle_parts.append(excerpt(ORACLE_REPO, ORACLE_COMMIT, 'packages/client/ui-input-trigger/src/client/controller.ts', [(126,145,'track closes trigger when guard suppresses it'),(275,310,'keyboard arbitration including Enter')]))
oracle_parts.append(excerpt(ORACLE_REPO, ORACLE_COMMIT, 'packages/client/ui-input-trigger/src/core/menu.ts', [(1,15,'empty ready groups auto-close contract'),(77,120,'allReadyEmpty and reducer auto-close')]))
oracle_parts.append(excerpt(ORACLE_REPO, ORACLE_COMMIT, 'packages/client/ui-conversation/src/client/input/editor/keymap.ts', [(318,340,'Enter menu arbitration before submit')]))
write('oracle-typescript-excerpts.txt', '\n'.join(oracle_parts))

# Mechanical needles. These are intentionally small exact-control-flow probes, not similarity scoring.
def has(haystack, needle):
    return needle in haystack
checks = {
  'submit_lookup_uses_command_catalog_cache': has(main, 'this.command_catalog\n                                .get(session_id.as_str())'),
  'submit_fallback_sends ordinary_prompt': has(main, 'this.submit_composer_admission(draft.clone(), *mode, cx);'),
  'catalog_error_cached_as_empty': has(main, 'Err(error) => {\n                        this.command_catalog.insert(key, Vec::new());'),
  'catalog_loading_tracked': has(main, 'self.command_catalog_loading.insert(key.clone());'),
  'execute_command_line_calls_attachmentless_session_command': has(main, 'session.command(line).await'),
  'execute_command_line_ignores_ok_false': has(main, 'if let Err(error) = session.command(line).await'),
  'execute_command_line_clears_before_settlement': has(main, 'input.set_draft(Draft::new(""), cx);'),
  'execute_command_line_has_no_submit_freeze': 'composer_submitting' not in main[main.index('    fn execute_command_line('):main.index('    fn handle_command_menu_key(')],
  'ordinary_prompt_sets_composer_submitting': has(main, 'self.composer_submitting = true;\n        self.composer_submit_gate.set(false);'),
  'ordinary_prompt_releases_composer_submitting': has(main, 'this.composer_submitting = false;\n                this.composer_submit_gate.set(true);'),
  'composer_detection_guard_hardcoded_plain': has(main, 'TriggerGuard {\n                tier: GuardTier::Plain,\n            },'),
  'claimed_phase_is_computed_for_facts': has(main, 'InputPhase::Claimed'),
  'trigger_slash_suppressed_only_for_claimed': has(trigger, 'if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)'),
  'enter_claimed_is_trigger_open_not_row_valid': has(main, 'enter_claimed: slash_trigger_open || reference_trigger_open,'),
  'slash_open_depends_on_catalog_nonempty_or_loading_not_filtered_rows': has(main, 'self.command_catalog_loading.contains(key)\n                        || self.skill_catalog_loading.contains(key)\n                        || self'),
  'empty_candidates_handler_returns_without_close_or_pass_state': has(main, 'if candidates.is_empty() {\n            return;\n        }'),
  'filtered_rows_written_to_menu_candidate_cache': has(main, '*self.command_menu_candidates.borrow_mut() = rows'),
  'stable_empty_catalog_menu_suppressed': has(main, 'if !loading && commands.is_empty() {\n                        return None;\n                    }'),
  'inputbar_menu_keys_intercepted_whenever_menu_open': has(input_bar, 'if !this.props.facts.command_menu_open'),
  'composer_input_event_lacks_menu_key_variant': 'CommandKey' not in composer_view and 'CommandMenuKey' not in composer_view,
  'composer_input_lacks_menu_open_gate': 'menu_open' not in composer_view,
  'composer_input_enter_consume_emits_no_menu_key': has(composer_view, 'EnterAction::Consume => {}'),
  'composer_input_handles_vertical_keys_then_stops_propagation': has(composer_view, '"up" | "down" if plain =>') and has(composer_view, 'cx.stop_propagation();'),
  'composer_enter_overlay_claim_consumes': has(draft_state, 'self.claimed_by_overlay || self.repeat || !self.can_submit'),
  'session_command_maps_some_to_bool_and_discards_result': has(session, '.map(|value| value.is_some())'),
  'session_has_attachment_capable_command_method': has(session, 'pub async fn command_with_attachments'),
}

static_analysis = {
  'created_at': now,
  'candidate_commit': COMMIT,
  'oracle_commit': ORACLE_COMMIT,
  'method': 'exact-commit git show plus mechanical needle checks; oracle compared line-by-line from exact TypeScript commit',
  'checks': checks,
  'key_oracle_refs': {
    'strong_wait': 'packages/client/ui-commands/src/client/service.ts:305-367',
    'frozen_enter': 'packages/client/ui-conversation/src/client/input/machine.ts:106-153',
    'settlement_retention': 'packages/client/ui-conversation/src/client/input/machine.ts:185-203',
    'guard_mapping': 'packages/client/ui-conversation/src/client/input/facade.ts:96-108,245-260',
    'menu_autoclose': 'packages/client/ui-input-trigger/src/core/menu.ts:1-15,77-120',
    'enter_arbitration': 'packages/client/ui-input-trigger/src/client/controller.ts:287-295; packages/client/ui-conversation/src/client/input/editor/keymap.ts:318-340',
    'detached_admission_notice': 'packages/client/ui-commands/src/client/service.ts:460-478',
  },
  'key_candidate_refs': {
    'submit_resolution': 'rust/apps/dsh-gpui/src/main.rs:5006-5058',
    'catalog_loader': 'rust/apps/dsh-gpui/src/main.rs:12021-12055',
    'execute_command_line': 'rust/apps/dsh-gpui/src/main.rs:12116-12136',
    'menu_keys': 'rust/apps/dsh-gpui/src/main.rs:12139-12230',
    'menu_overlay': 'rust/apps/dsh-gpui/src/main.rs:12732-12825',
    'ordinary_prompt_freeze': 'rust/apps/dsh-gpui/src/main.rs:13375-13515',
    'plain_trigger_guard': 'rust/apps/dsh-gpui/src/main.rs:13530-13555,18612-18618',
    'slash_open_and_facts': 'rust/apps/dsh-gpui/src/main.rs:18638-18645,18788-18835',
    'session_command_bool': 'rust/crates/api/session-controller/src/units/u003/session.rs:648-669',
    'trigger_claimed_gate': 'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs:472-515',
    'composer_menu_key_forwarding_absent': 'rust/crates/ui-prelude/src/composer_view.rs:15-34,86-126,140-175,205-217; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:748-770',
  }
}
write('static-analysis.json', json.dumps(static_analysis, indent=2) + '\n')

matrix_rows = [
 {'id':'P1','behavior':'warm typed input command with whitespace-separated args dispatches canonical command rather than literal','oracle':'pass','candidate':'pass-shaped statically','status':'pass','notes':'the trigger scanner stops at the argument whitespace, so Enter can reach submit; cache hit reaches execute_command_line at main.rs:5033-5055'},
 {'id':'F0','behavior':'warm typed bare command or exact input token dispatches/picks on first Enter','oracle':'required','candidate':'slash menu remains trigger-open; editor consumes Enter without forwarding it, so no submit/pick occurs','status':'fail','defect':'D6'},
 {'id':'P2','behavior':'unknown slash may be ordinary prompt text when no menu trigger is open (for example a genuinely empty ready catalog)','oracle':'pass','candidate':'narrow pass-shaped statically only in that no-menu case','status':'pass','notes':'with a nonempty catalog, filtered-empty menu capture is a D3/D6 failure rather than correct ordinary submission'},
 {'id':'F1','behavior':'typed slash Enter strong-waits catalog readiness and reports adjudication failure','oracle':'required','candidate':'cache-only synchronous lookup','status':'fail','defect':'D1'},
 {'id':'F2','behavior':'commands/list failure must reject adjudication, not cache empty forever','oracle':'required','candidate':'Err inserts Vec::new permanently','status':'fail','defect':'D1'},
 {'id':'F3','behavior':'claimed input-command mode suppresses slash trigger in arguments','oracle':'guard tier claimed','candidate':'detection guard hardcoded Plain','status':'fail','defect':'D2'},
 {'id':'F3b','behavior':'ready slash menu Enter reaches owner and picks highlighted row','oracle':'required','candidate':'ComposerInput consumes Enter with no CommandKey/menu-key event; parent bubble handler is stopped behind it','status':'fail','defect':'D6'},
 {'id':'F3c','behavior':'ready slash menu up/down/home/end reach owner highlight navigation','oracle':'required','candidate':'ComposerInput handles those as caret keys and stops propagation; no menu-key event exists','status':'fail','defect':'D6'},
 {'id':'F4','behavior':'ready filtered-empty menu auto-closes or Enter passes according to arbitration','oracle':'required','candidate':'menu remains open because catalog nonempty; even if a key reaches owner, empty handler drops it','status':'fail','defect':'D3'},
 {'id':'F5','behavior':'Escape/navigation on empty menu are not swallowed forever','oracle':'auto-close/pass semantics','candidate':'empty candidates return before escape handling','status':'fail','defect':'D3'},
 {'id':'P4','behavior':'ordinary prompt admission freezes one in-flight transaction and surfaces non-admission','oracle':'required','candidate':'pass-shaped statically','status':'pass','notes':'main.rs:13381-13515'},
 {'id':'F6','behavior':'claimed commands occupy same frozen in-flight slot; repeat Enter/edit cannot overlap','oracle':'required','candidate':'execute_command_line detaches with no composer_submitting/gate/attempt','status':'fail','defect':'D4'},
 {'id':'F7','behavior':'command failure or admission miss retains draft/attachments and produces notice','oracle':'required','candidate':'draft is cleared before execution; Ok(false) and handler result discarded','status':'fail','defect':'D4'},
 {'id':'F8','behavior':'input command attachments are validated and submitted in order, or refused before execution','oracle':'required','candidate':'execute path always calls attachmentless session.command(line)','status':'fail','defect':'D5'},
]
write('pass-fail-matrix.json', json.dumps({'created_at':now,'rows':matrix_rows,'overall':'fail'}, indent=2) + '\n')

# Small relevant-path diff stat versus fleet48 candidate; no large source copies.
try:
    diffstat = run(['git','-C',RUST_REPO,'diff','--stat',FLEET48,COMMIT,'--','rust/apps/dsh-gpui/src/main.rs','rust/crates/api/session-controller/src/units/u003/session.rs','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','rust/crates/ui-prelude/src/composer_view.rs','rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs'])
except subprocess.CalledProcessError as e:
    diffstat = e.output
write('logs/fleet48-to-candidate-relevant-diffstat.txt', diffstat)

manifest_path = '/Users/devin/dsh-fleet50-runtime/build-manifest.json'
runtime_polls = []
for p in [
    {'at':'2026-11-29T08:42:31Z','result':'absent'},
    {'at':'2026-11-29T08:43:48Z','result':'absent'},
    {'at':'2026-11-29T08:45:30Z','result':'absent'},
    {'at':'2026-11-29T08:46:45Z','result':'absent'},
    {'at':datetime.now(timezone.utc).isoformat(),'result':'present' if os.path.exists(manifest_path) else 'absent'},
]:
    runtime_polls.append({'manifest':manifest_path, **p})
runtime = {
 'created_at': datetime.now(timezone.utc).isoformat(),
 'manifest': manifest_path,
 'polls': runtime_polls,
 'lock': '/tmp/dsh50-runtime-lock',
 'lock_state_at_2026_11_29T08_43_48Z': 'unlocked',
 'launch_attempted': False,
 'reason': 'required fleet50 build manifest was absent; no old fleet binary was substituted and no process was launched',
 'binary_built_at': '',
 'launch_time': '',
 'screenshot_time': '',
}
write('runtime-status.json', json.dumps(runtime, indent=2) + '\n')
write('logs/exact-commands.log', '\n'.join(f"{c['at']} $ {' '.join(c['cmd'])}" for c in commands_log) + '\n')
print(json.dumps({'ok': True, 'artifact': str(ART), 'checks_failed': [k for k,v in checks.items() if not v], 'oracle_commit': ORACLE_COMMIT}, indent=2))
