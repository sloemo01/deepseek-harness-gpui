#!/usr/bin/env python3
"""Exact-commit slash/Enter static evidence collector for fleet55. Read-only; no builds."""
import datetime, hashlib, json, pathlib, subprocess

CANDIDATE='973e20525b92dc7cd03d9f693c4dac30531dc9eb'
FLEET53='4e9cc5011a648ce53bcf7f3de5bf58f6454b7057'  # immediate fleet54 baseline
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST='/Users/devin/repos/deepseek-harness-gpui'
TS='/Users/devin/repos/deepseek-harness'
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/slash-enter-execution-residual')
LOGS=OUT/'logs'
LOGS.mkdir(parents=True,exist_ok=True)

RUST_PATHS=[
 'rust/apps/dsh-gpui/src/main.rs',
 'rust/apps/dsh-gpui/src/remote.rs',
 'rust/crates/api/session-controller/src/units/u003/session.rs',
 'rust/crates/api/session-controller/src/units/u003/remote.rs',
 'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs',
 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
 'rust/crates/ui-prelude/src/composer_view.rs',
 'rust/crates/client/ui-core/src/composer/draft_state.rs',
]
ORACLE_PATHS=[
 'packages/client/ui-commands/src/client/service.ts',
 'packages/client/ui-commands/src/client/directory.ts',
 'packages/client/ui-conversation/src/client/input/machine.ts',
 'packages/client/ui-conversation/src/client/input/facade.ts',
 'packages/client/ui-input-trigger/src/client/controller.ts',
 'packages/client/ui-input-trigger/src/core/menu.ts',
 'packages/client/ui-conversation/src/client/input/editor/keymap.ts',
 'packages/client/ui-commands/tests/service.client.spec.ts',
 'packages/client/ui-conversation/tests/input-matrix.client.spec.tsx',
]

def show(repo,commit,path):
    return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)

def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def lines_with(text,needle): return [i for i,l in enumerate(text.splitlines(),1) if needle in l]
def first(text,needle):
    xs=lines_with(text,needle); return xs[0] if xs else None

def excerpt(text, center, radius=8):
    ls=text.splitlines(); a=max(1,center-radius); b=min(len(ls),center+radius)
    return '\n'.join(f'{i}: {ls[i-1]}' for i in range(a,b+1))

texts={p:show(RUST,CANDIDATE,p) for p in RUST_PATHS}
oracle_texts={p:show(TS,ORACLE,p) for p in ORACLE_PATHS}
continuity={}
for p in RUST_PATHS:
    try: old=show(RUST,FLEET53,p)
    except subprocess.CalledProcessError: old=None
    continuity[p]={
      'fleet54_sha256':sha(old) if old is not None else None,
      'candidate_sha256':sha(texts[p]),
      'identical_to_fleet54_candidate':old==texts[p] if old is not None else False,
    }

main=texts['rust/apps/dsh-gpui/src/main.rs']
trigger=texts['rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs']
input_bar=texts['rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs']
draft_state=texts['rust/crates/client/ui-core/src/composer/draft_state.rs']
session=texts['rust/crates/api/session-controller/src/units/u003/session.rs']
remote=texts['rust/apps/dsh-gpui/src/remote.rs']
u003remote=texts['rust/crates/api/session-controller/src/units/u003/remote.rs']

needles={
 'rust/apps/dsh-gpui/src/main.rs':[
  'InputBarEvent::Submit { draft, mode, .. }',
  'this.command_catalog',
  'this.execute_command_line(line, true, cx);',
  'this.submit_composer_admission(draft.clone(), *mode, cx);',
  'fn ensure_command_catalog',
  'if self.command_catalog.contains_key(&key) || self.command_catalog_loading.contains(&key)',
  '"commands/list"',
  'this.command_catalog.insert(key, Vec::new());',
  'fn execute_claimed_command',
  'fn execute_command_line',
  'if clear_draft {',
  'if let Err(error) = session.command(line).await',
  'fn handle_command_menu_key',
  'if candidates.is_empty() {',
  'tier: GuardTier::Plain,',
  'let slash_trigger_open = !command_menu_dismissed',
  'self.command_catalog_loading.contains(key)',
  'command_menu_open: slash_trigger_open || reference_trigger_open,',
  'enter_claimed: slash_trigger_open || reference_trigger_open,',
  '*self.command_menu_candidates.borrow_mut() = rows',
  'self.composer_submitting = true;',
  'command_with_attachments',
 ],
 'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs':['pub fn detect_trigger','if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)'],
 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs':['if !this.props.facts.command_menu_open','"up" | "down" | "home" | "end" | "enter" | "tab" | "escape"','cx.emit(InputBarEvent::CommandMenuKey(key.to_owned()));'],
 'rust/crates/client/ui-core/src/composer/draft_state.rs':['claimed_by_overlay','EnterAction::Consume','self.claimed_by_overlay || self.repeat || !self.can_submit'],
 'rust/crates/api/session-controller/src/units/u003/session.rs':['pub async fn command(&self, line: impl Into<String>) -> RemoteResult<bool>','.map(|value| value.is_some())','self.command_with_attachments(line, Vec::new()).await'],
 'rust/apps/dsh-gpui/src/remote.rs':['.filter(|value| !value.is_null())','commands/execute returned an invalid result'],
 'rust/crates/api/session-controller/src/units/u003/remote.rs':['Ok(Some(_)) is a matched command admission; `Ok(None)` is no match','RemoteResult<Option<Value>>'],
}
locations={p:{n:lines_with(texts[p],n) for n in ns} for p,ns in needles.items()}

oracle_needles={
 'packages/client/ui-commands/src/client/service.ts':['await this.directory.ensureReady(session.sessionId, signal)','this.runDetached(desc, session, canonical)',"if (result.value === undefined) return { kind: 'error', text: `unknown or malformed command: ${line}` }",'private runDetached',"if (outcome.kind === 'error') this.noticeFor",'submit: (args, _actx, attachments) => this.execute(session, line + args, attachments)'],
 'packages/client/ui-commands/src/client/directory.ts':['async ensureReady','void this.refresh(sessionId)',"throw new Error(`command directory warmup failed"],
 'packages/client/ui-conversation/src/client/input/machine.ts':["if (trimmed.startsWith('/'))","return [{ type: 'adjudicate', attempt, draft }]",'private onAdjudicationFailed',"return [{ type: 'notice', level: 'error', text: message }]",'private onSubmitSettled',"if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []","this.phase = 'submitting'"],
 'packages/client/ui-conversation/src/client/input/facade.ts':["case 'claimed': return 'claimed'",'this.projection.detectText, caret, { tier: guardOf(this.core.state.phase) }, this.rev'],
 'packages/client/ui-input-trigger/src/client/controller.ts':["if (!state.open) return 'pass'","if (state.highlight === null) return 'pass'","if (group === undefined || group.status !== 'ready') return 'consumed'",'this.pick(state.highlight.source, state.highlight.index)'],
 'packages/client/ui-input-trigger/src/core/menu.ts':['const allReadyEmpty','if (allReadyEmpty(groups)) return closed(state)','if (groups.length === 0 || allReadyEmpty(groups)) return closed(state)'],
 'packages/client/ui-conversation/src/client/input/editor/keymap.ts':["if (handlers.arbitrate('enter', false) !== 'pass')",'handlers.submit(event?.ctrlKey === true || event?.metaKey === true)'],
}
oracle_locations={p:{n:lines_with(oracle_texts[p],n) for n in ns} for p,ns in oracle_needles.items() if p in oracle_texts}

ml=locations['rust/apps/dsh-gpui/src/main.rs']
checks={
 'typed_enter_resolves_only_synchronous_command_catalog_cache': bool(ml['this.command_catalog']) and not lines_with(main,'ensureReady'),
 'cache_miss_falls_through_to_prompt_admission': bool(ml['this.submit_composer_admission(draft.clone(), *mode, cx);']),
 'catalog_error_is_cached_empty': bool(ml['this.command_catalog.insert(key, Vec::new());']),
 'catalog_present_or_loading_blocks_retry': bool(ml['if self.command_catalog.contains_key(&key) || self.command_catalog_loading.contains(&key)']),
 'dedicated_execute_claimed_command_present': bool(ml['fn execute_claimed_command']),
 'all_typed_commands_use_detached_execute_line': bool(ml['this.execute_command_line(line, true, cx);']),
 'execute_line_clears_draft_before_rpc': bool(ml['if clear_draft {']),
 'detached_command_handles_only_err': bool(ml['if let Err(error) = session.command(line).await']),
 'session_command_maps_absent_admission_to_false': bool(locations['rust/crates/api/session-controller/src/units/u003/session.rs']['.map(|value| value.is_some())']),
 'session_command_convenience_sends_empty_attachments': bool(locations['rust/crates/api/session-controller/src/units/u003/session.rs']['self.command_with_attachments(line, Vec::new()).await']),
 'main_has_no_command_with_attachments_call': not lines_with(main,'command_with_attachments'),
 'slash_detection_hardcoded_plain_count': len(ml['tier: GuardTier::Plain,']),
 'trigger_suppresses_slash_only_for_claimed_tier': bool(locations['rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs']['if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)']),
 'menu_open_is_raw_loading_or_nonempty_catalog_state': bool(ml['self.command_catalog_loading.contains(key)']),
 'enter_claimed_is_raw_trigger_open': bool(ml['enter_claimed: slash_trigger_open || reference_trigger_open,']),
 'menu_empty_key_handler_returns': bool(ml['if candidates.is_empty() {']),
 'input_bar_captures_menu_keyboard_when_raw_open': bool(locations['rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs']['"up" | "down" | "home" | "end" | "enter" | "tab" | "escape"']),
 'draft_enter_consumed_when_overlay_claimed': bool(locations['rust/crates/client/ui-core/src/composer/draft_state.rs']['self.claimed_by_overlay || self.repeat || !self.can_submit']) and bool(locations['rust/crates/client/ui-core/src/composer/draft_state.rs']['EnterAction::Consume']),
 'ordinary_prompt_path_has_submitting_flag': bool(ml['self.composer_submitting = true;']),
 'oracle_enter_strong_waits_catalog': bool(oracle_locations['packages/client/ui-commands/src/client/service.ts']['await this.directory.ensureReady(session.sessionId, signal)']),
 'oracle_empty_ready_groups_autoclose': bool(oracle_locations['packages/client/ui-input-trigger/src/core/menu.ts']['if (allReadyEmpty(groups)) return closed(state)']),
 'oracle_no_highlight_enter_passes': bool(oracle_locations['packages/client/ui-input-trigger/src/client/controller.ts']["if (state.highlight === null) return 'pass'"]),
 'oracle_claimed_guard_feeds_trigger_tracking': bool(oracle_locations['packages/client/ui-conversation/src/client/input/facade.ts']["case 'claimed': return 'claimed'"]),
 'oracle_busy_enter_is_ignored_while_submitting': bool(oracle_locations['packages/client/ui-conversation/src/client/input/machine.ts']["if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []"]),
 'oracle_detached_admission_miss_notice': bool(oracle_locations['packages/client/ui-commands/src/client/service.ts']["if (outcome.kind === 'error') this.noticeFor"]),
 'oracle_claim_submit_forwards_attachments': bool(oracle_locations['packages/client/ui-commands/src/client/service.ts']['submit: (args, _actx, attachments) => this.execute(session, line + args, attachments)']),
}

excerpt_specs=[
 ('rust/apps/dsh-gpui/src/main.rs','InputBarEvent::Submit { draft, mode, .. }',10),
 ('rust/apps/dsh-gpui/src/main.rs','fn ensure_command_catalog',8),
 ('rust/apps/dsh-gpui/src/main.rs','fn execute_command_line',10),
 ('rust/apps/dsh-gpui/src/main.rs','fn handle_command_menu_key',8),
 ('rust/apps/dsh-gpui/src/main.rs','let slash_trigger_open = !command_menu_dismissed',8),
 ('rust/apps/dsh-gpui/src/main.rs','let facts = InputBarFacts {',8),
 ('rust/apps/dsh-gpui/src/main.rs','*self.command_menu_candidates.borrow_mut() = rows',8),
 ('rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs','pub fn detect_trigger',8),
 ('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','cx.emit(InputBarEvent::CommandMenuKey(key.to_owned()));',10),
 ('rust/crates/client/ui-core/src/composer/draft_state.rs','pub fn resolve(self) -> EnterAction',8),
 ('rust/crates/api/session-controller/src/units/u003/session.rs','pub async fn command(&self, line: impl Into<String>) -> RemoteResult<bool>',8),
 ('rust/apps/dsh-gpui/src/remote.rs','.filter(|value| !value.is_null())',8),
 ('rust/crates/api/session-controller/src/units/u003/remote.rs','RemoteResult<Option<Value>>',8),
]
with (OUT/'candidate-excerpts.txt').open('w') as f:
    for path,needle,radius in excerpt_specs:
        txt=texts[path]; line=first(txt,needle)
        f.write(f'## {path} around {needle!r} (line {line})\n')
        if line: f.write(excerpt(txt,line,radius)+'\n')
        f.write('\n')
with (OUT/'oracle-excerpts.txt').open('w') as f:
    for path,ns in oracle_needles.items():
        txt=oracle_texts[path]
        for needle in ns:
            line=first(txt,needle)
            f.write(f'## {path} around {needle!r} (line {line})\n')
            if line: f.write(excerpt(txt,line,7)+'\n')
            f.write('\n')

result={
 'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':CANDIDATE,
 'oracle_commit':ORACLE,
 'fleet54_comparison_commit':FLEET53,
 'method':'git show exact commits only; substring/line mechanical extraction; sha256 continuity comparison; no mutable parent source used',
 'candidate_locations':locations,
 'oracle_locations':oracle_locations,
 'checks':checks,
 'fleet54_file_continuity':continuity,
}
(OUT/'static-analysis.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':checks,'continuity_same_vs_fleet54':{p:v['identical_to_fleet54_candidate'] for p,v in continuity.items()}},indent=2,sort_keys=True))
