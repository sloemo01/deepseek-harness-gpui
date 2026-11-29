#!/usr/bin/env python3
"""Exact-source mechanical validation for fleet60 double-escape-cancel-residual.

Uses `git show`/`git grep` at the exact candidate commit only; never reads the mutable
parent checkout as product evidence. TypeScript oracle excerpts are exact file/line
references from /Users/devin/repos/deepseek-harness.
"""
import hashlib, json, pathlib, subprocess
from datetime import datetime, timezone

ART = pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/double-escape-cancel-residual')
REPO = '/Users/devin/repos/deepseek-harness-gpui'
ORACLE = pathlib.Path('/Users/devin/repos/deepseek-harness')
COMMIT = 'd6e23593aa48c69ef4e823a842eaddb61d2ad200'
PREVIOUS = '725e33f29b3c3e336fa9aade145c7de68d95701b'
BIN = pathlib.Path('/Users/devin/dsh-fleet60-runtime/dsh-gpui')
DSH = pathlib.Path('/Users/devin/dsh-fleet60-runtime/dsh')
MANIFEST = pathlib.Path('/Users/devin/dsh-fleet60-runtime/build-manifest.json')

def utc(): return datetime.now(timezone.utc).isoformat().replace('+00:00','Z')
def run(cmd, check=True):
    r=subprocess.run(cmd,text=True,capture_output=True)
    if check and r.returncode: raise RuntimeError(f'{cmd}: {r.stderr}')
    return r.stdout
def git_show(path): return run(['git','-C',REPO,'show',f'{COMMIT}:{path}'])
def grep_commit(pattern, paths):
    r=subprocess.run(['git','-C',REPO,'grep','-nE',pattern,COMMIT,'--']+paths,text=True,capture_output=True)
    return [x for x in r.stdout.splitlines() if x]
def numbered(text,start,end):
    rows=text.splitlines()
    start=max(1,start); end=min(len(rows),end)
    return '\n'.join(f'{i:5}: {rows[i-1]}' for i in range(start,end+1))
def around(text,needle,before=4,after=12,occurrence=0):
    rows=text.splitlines(); hits=[i for i,l in enumerate(rows,1) if needle in l]
    if not hits: return f'(missing needle: {needle})'
    line=hits[occurrence]
    return numbered(rows and text,line-before,line+after)
def lines(text,needle): return [i for i,l in enumerate(text.splitlines(),1) if needle in l]
def sha256(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''): h.update(chunk)
    return h.hexdigest()

paths={
 'main':'rust/apps/dsh-gpui/src/main.rs',
 'shortcuts':'rust/apps/dsh-gpui/src/shortcuts.rs',
 'registry':'rust/crates/client/shortcuts/src/units/u144a/registry.rs',
 'shortcut_mod':'rust/crates/client/shortcuts/src/units/u144a/mod.rs',
 'apply':'rust/crates/client/ui-conversation/src/units/u121a/apply.rs',
 'fixed':'rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs',
 'u142c_mod':'rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs',
 'u121c_mod':'rust/crates/client/ui-conversation/src/units/u121c/mod.rs',
 'u121c_stop':'rust/crates/client/ui-conversation/src/units/u121c/stop.rs',
 'u121c_shortcut':'rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs',
 'session':'rust/crates/api/session-controller/src/units/u003/session.rs',
 'browser_app':'rust/crates/client/web/src/browser_app.rs',
}
src={k:git_show(p) for k,p in paths.items()}
main=src['main']; shortcuts=src['shortcuts']; apply=src['apply']; fixed=src['fixed']; u121c_mod=src['u121c_mod']; u121c_stop=src['u121c_stop']; u121c_shortcut=src['u121c_shortcut']; session=src['session']

production_refs={
 'main_StopSequence': lines(main,'StopSequence'),
 'main_EscapeShortcut': lines(main,'EscapeShortcut'),
 'main_mod_stop_sequence': lines(main,'mod stop_sequence'),
 'main_cancel_active_session': lines(main,'cancel_active_session'),
 'main_stop_sequence_ms': lines(main,'stop_sequence_ms'),
 'fixed_stop_shortcut_refs': grep_commit('fixed_stop_shortcut',['rust']),
 'production_observe_fixed_input_refs': grep_commit('observeFixedInput|observe_fixed_input',['rust/apps','rust/crates/client']),
 'production_data_conversation_refs': grep_commit('data-conversation-session|data-conversation-region',['rust/apps','rust/crates/client']),
 'response_stop_refs': grep_commit('response\\.stop',['rust/apps','rust/crates/client']),
}

manifest=json.loads(MANIFEST.read_text())
strings=subprocess.run(['strings',str(BIN)],text=True,capture_output=True).stdout
binary_checks={
 'path':str(BIN),'sha256':sha256(BIN),'manifest_sha256':manifest['files']['dsh-gpui']['sha256'],
 'sha256_matches':sha256(BIN)==manifest['files']['dsh-gpui']['sha256'],
 'size':BIN.stat().st_size,'manifest_size':manifest['files']['dsh-gpui']['size'],
 'size_matches':BIN.stat().st_size==manifest['files']['dsh-gpui']['size'],
 'mtime_epoch':BIN.stat().st_mtime,'manifest_mtime':manifest['files']['dsh-gpui']['mtime'],
 'candidate_commit':manifest.get('candidate_commit'),'built_at':manifest.get('built_at'),
 'contains_response_stop':'response.stop' in strings,
 'contains_dsh_gpui_stop_trace':'dsh-gpui stop:' in strings,
 'contains_double_escape_doc':'Double-Escape stop sequencing' in strings,
 'checked_at':utc(),
}
(ART/'binary-string-checks.json').write_text(json.dumps(binary_checks,indent=2,sort_keys=True)+'\n')

checks=[]
def check(name,status,evidence,classification,oracle):
    checks.append({'check':name,'status':status,'classification':classification,'evidence':evidence,'oracle':oracle})

stop_integration_absent=not production_refs['main_StopSequence'] and not production_refs['main_EscapeShortcut'] and not production_refs['main_mod_stop_sequence'] and not production_refs['production_observe_fixed_input_refs']
check('production GPUI shell installs a double-Escape cancellation path',
 'fail' if stop_integration_absent else 'pass',
 {'production_refs':production_refs,
  'escape_key_down_lines':lines(main,'fn escape_key_down'),
  'escape_close_lines':lines(main,'close_drawer_surface(window, cx)'),
  'root_key_registration_lines':lines(main,'capture_key_down(cx.listener(Self::shortcut_key_down))')+lines(main,'on_key_down(cx.listener(Self::escape_key_down))'),
  'binary_negative_corroboration':binary_checks},
 'residual-critical-regression-still-present-at-fleet60' if stop_integration_absent else 'pass',
 'packages/client/ui-conversation/src/client/apply.ts:286-288 installs installStopShortcut; stop-shortcut.ts:31-64 handles fixed Escape input')

orphan_uncompiled='pub mod stop' not in u121c_mod and 'pub mod shortcut' not in u121c_mod
check('u121c stop/shortcut sequence files are compiled and wired',
 'fail' if orphan_uncompiled else 'pass',
 {'u121c_mod_text':u121c_mod,'stop_file_exists_lines':len(u121c_stop.splitlines()),'shortcut_file_exists_lines':len(u121c_shortcut.splitlines()),'production_refs':production_refs},
 'residual-incomplete-dead-implementation-still-present-at-fleet60' if orphan_uncompiled else 'pass',
 'oracle StopSequence is a live production class installed by apply.ts')

interval_fixed_once='let interval_ms = interval.as_millis() as u64;' in u121c_shortcut and 'Arc::new(move || interval_ms)' in u121c_shortcut
empty_release='Arc::new(|| {})' in u121c_shortcut
generation_zero='generation: 0' in u121c_shortcut
check('timing/reset/generation semantics in the Rust sequence implementation match oracle',
 'fail' if (interval_fixed_once or empty_release or generation_zero) else 'pass',
 {'interval_fixed_once':interval_fixed_once,
  'shortcut_new_lines':lines(u121c_shortcut,'pub fn new')+lines(u121c_shortcut,'let interval_ms')+lines(u121c_shortcut,'StopSequence::new'),
  'empty_release':empty_release,
  'generation_zero':generation_zero,
  'generation_zero_lines':lines(u121c_shortcut,'generation: 0'),
  'stop_press_dynamic_callback_line':lines(u121c_stop,'let interval_ms = (self.interval_ms)();'),
  'stop_inclusive_deadline_lines':lines(u121c_stop,'now <= first.deadline'),
  'stop_expiry_lines':lines(u121c_stop,'saturating_add(1)'),
  'positive_dead_code_parity':'u121c/stop.rs uses an inclusive deadline, clears prior state before cancel/rearm, and expiry uses interval+1; those sequence-local semantics resemble the oracle, but EscapeShortcut freezes the interval, discards release/watch semantics, and hardcodes generation.',
  'production_integration':'none; these files are not exported by u121c/mod.rs and no production caller exists'},
 'residual-incomplete-even-if-wired',
 'oracle stop-sequence.ts:20-23,38-52 rereads interval and compares object generation; stop-shortcut.ts:25-30,56-62 releases/establishes watchers')

fixed_rows=[]
for needle in ['"move"','"select"','"dismiss"']:
    fixed_rows += lines(fixed,needle)
check('response.stop fixed shortcut reference is registered in production GPUI metadata',
 'fail',
 {'apply_definition_lines':lines(apply,'pub fn fixed_stop_shortcut'),
  'create_registry_fixed_commands_lines':lines(shortcuts,'for fixed in ui::fixed_commands(locale)'),
  'fixed_commands_rows':fixed_rows,
  'u142c_response_stop_sort_lines':lines(src['u142c_mod'],'response.stop'),
  'fixed_stop_shortcut_refs':production_refs['fixed_stop_shortcut_refs'],
  'all_response_stop_refs':production_refs['response_stop_refs'],
  'standalone_web_catalog_change':f"rust/crates/client/web/src/browser_app.rs:{(lines(src['browser_app'],'(\"response.stop\", \"conversation\", \"input.stop\", \"Esc Esc\")') or [0])[0]} has a standalone-Web display row, but it is not the native GPUI fixed-command registry and does not install cancellation behavior",
  'binary_contains_response_stop':binary_checks['contains_response_stop']},
 'residual-fleet45-R4-native-GPUI-unchanged-standalone-web-catalog-partially-changed',
 'packages/client/ui-conversation/src/client/apply.ts:289-296 registers response.stop with keys [Esc, Esc]')

main_prompt_error_lines=lines(main,'prompt_error')
check('cancellation failure reaches the composer promptError toast slot',
 'fail' if not main_prompt_error_lines else 'pass',
 {'main_prompt_error_lines':main_prompt_error_lines,
  'session_prompt_error_lines':lines(session,'prompt_error'),
  'stop_composer_error_lines':lines(main,'runtime.error = Some(error.to_string())'),
  'toast_none_lines':lines(main,'toast: None')},
 'residual-fleet45-R5',
 'packages/api/session-controller/src/client/sessions/session.ts:371-388 and packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:131-141')

# Exact candidate excerpts, intentionally small and dynamically anchored.
candidate_sections=[
 ('rust/apps/dsh-gpui/src/main.rs Escape handling',around(main,'fn escape_key_down',3,13)),
 ('rust/apps/dsh-gpui/src/main.rs close_drawer_surface',around(main,'fn close_drawer_surface',2,28)),
 ('rust/apps/dsh-gpui/src/main.rs stop_composer',around(main,'fn stop_composer',3,18)),
 ('rust/apps/dsh-gpui/src/main.rs InputBarFacts toast None',around(main,'toast: None',8,8)),
 ('rust/apps/dsh-gpui/src/main.rs root key/mouse registrations',around(main,'capture_key_down(cx.listener(Self::shortcut_key_down))',4,9)),
 ('rust/crates/client/ui-conversation/src/units/u121c/mod.rs',numbered(u121c_mod,1,len(u121c_mod.splitlines()))),
 ('rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs EscapeShortcut',around(u121c_shortcut,'pub struct EscapeShortcut',3,58)),
 ('rust/crates/client/ui-conversation/src/units/u121c/stop.rs StopSequence press',around(u121c_stop,'pub fn press',3,47)),
 ('rust/crates/client/ui-conversation/src/units/u121a/apply.rs fixed_stop_shortcut',around(apply,'pub fn fixed_stop_shortcut',2,14)),
 ('rust/apps/dsh-gpui/src/shortcuts.rs production fixed registration',around(shortcuts,'for fixed in ui::fixed_commands(locale)',7,20)),
 ('rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs fixed command rows',around(fixed,'pub fn fixed_commands',2,28)),
 ('rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs response.stop sort-only mention',around(src['u142c_mod'],'response.stop',3,13)),
 ('rust/crates/client/shortcuts/src/units/u144a/mod.rs stop_sequence_ms config struct',around(src['shortcut_mod'],'pub struct ShortcutsConfig',3,14)),
 ('rust/crates/api/session-controller/src/units/u003/session.rs cancellation prompt_error',around(session,'pub async fn cancel',3,30)),
 ('rust/crates/client/web/src/browser_app.rs standalone double-Escape implementation',around(src['browser_app'],'let double_press = now - last_escape.get()',14,24)),
 ('rust/crates/client/web/src/browser_app.rs standalone response.stop catalog row',around(src['browser_app'],'("response.stop", "conversation", "input.stop", "Esc Esc")',8,8)),
]
(ART/'candidate-excerpts.txt').write_text('\n\n'.join('===== '+title+' =====\n'+body for title,body in candidate_sections)+'\n')

# Oracle excerpts use numbered exact lines from the oracle checkout.
def oracle_file(path,ranges):
    rows=(ORACLE/path).read_text().splitlines(); parts=[]
    for start,end in ranges:
        parts.append(f'===== {path}:{start}-{end} =====\n'+'\n'.join(f'{i:5}: {rows[i-1]}' for i in range(start,min(end,len(rows))+1)))
    return '\n\n'.join(parts)
oracle_parts=[
 oracle_file('packages/client/ui-conversation/src/client/stop-sequence.ts',[(1,52)]),
 oracle_file('packages/client/ui-conversation/src/client/stop-shortcut.ts',[(18,64)]),
 oracle_file('packages/client/shortcuts/src/client/dom.ts',[(31,101)]),
 oracle_file('packages/client/shortcuts/src/index.ts',[(9,12)]),
 oracle_file('packages/client/shortcuts/src/client/index.ts',[(27,30),(46,60),(76,86)]),
 oracle_file('packages/client/ui-conversation/src/client/apply.ts',[(262,296)]),
 oracle_file('packages/api/session-controller/src/client/sessions/session.ts',[(371,388)]),
 oracle_file('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',[(123,141)]),
]
(ART/'oracle-excerpts.txt').write_text('\n\n'.join(oracle_parts)+'\n')
(ART/'oracle-commit.txt').write_text(run(['git','-C',str(ORACLE),'rev-parse','HEAD']).strip()+'\n')

# Relevant exact diff from the immediate fleet58 baseline candidate.
diff=run(['git','-C',REPO,'diff','--stat',PREVIOUS,COMMIT,'--','rust/apps/dsh-gpui/src/main.rs','rust/apps/dsh-gpui/src/shortcuts.rs','rust/crates/client/ui-conversation/src/units/u121c','rust/crates/client/ui-conversation/src/units/u121a/apply.rs','rust/crates/client/ui-shortcuts/src/units/u142c','rust/crates/client/shortcuts/src/units/u144a','rust/crates/api/session-controller/src/units/u003/session.rs'])
diff += '\n--- focused Escape/stop diff ---\n'
diff += run(['git','-C',REPO,'diff','--unified=3',PREVIOUS,COMMIT,'--','rust/crates/client/ui-conversation/src/units/u121c','rust/crates/client/ui-conversation/src/units/u121a/apply.rs','rust/apps/dsh-gpui/src/shortcuts.rs','rust/crates/client/ui-shortcuts/src/units/u142c','rust/crates/client/shortcuts/src/units/u144a','rust/crates/api/session-controller/src/units/u003/session.rs'],check=False)
(ART/'fleet58-to-fleet60-relevant-diff.static-generated.txt').write_text(diff)

summary={'candidate_commit':COMMIT,'validated_at':utc(),'method':'git show/grep exact candidate source plus oracle file/line comparison; binary strings are corroborating negative evidence only','checks':checks,'production_refs':production_refs}
(ART/'static-checks.json').write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':len(checks),'failed':sum(c['status']=='fail' for c in checks)},sort_keys=True))
