#!/usr/bin/env python3
"""Exact-commit slash/Enter static evidence collector for fleet60. Read-only; no builds."""
import datetime, hashlib, json, pathlib, subprocess

CANDIDATE='d6e23593aa48c69ef4e823a842eaddb61d2ad200'
BASELINE='725e33f29b3c3e336fa9aade145c7de68d95701b'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST='/Users/devin/repos/deepseek-harness-gpui'
TS='/Users/devin/repos/deepseek-harness'
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/slash-enter-execution-residual')
LOGS=OUT/'logs'; LOGS.mkdir(parents=True,exist_ok=True)

RUST_PATHS=[
 'rust/apps/dsh-gpui/src/main.rs',
 'rust/apps/dsh-gpui/src/remote.rs',
 'rust/crates/api/session-controller/src/units/u003/session.rs',
 'rust/crates/api/session-controller/src/units/u003/remote.rs',
 'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs',
 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',
 'rust/crates/ui-prelude/src/composer_view.rs',
 'rust/crates/client/ui-core/src/composer/draft_state.rs',
 'rust/apps/web/src/backend.rs',
 'rust/apps/dsh/src/desktop.rs',
 'rust/apps/dsh/src/desktop_remote.rs',
 'rust/crates/boot/app-boot/src/units/u093a/factories.rs',
 'rust/crates/interaction/commands/src/units/u007c/runtime.rs',
 'rust/migration/validation/gpui-desktop-backend-contract.md',
]
ORACLE_PATHS=[
 'packages/client/ui-commands/src/client/service.ts',
 'packages/client/ui-commands/src/client/directory.ts',
 'packages/client/ui-conversation/src/client/input/machine.ts',
 'packages/client/ui-conversation/src/client/input/facade.ts',
 'packages/client/ui-input-trigger/src/client/controller.ts',
 'packages/client/ui-input-trigger/src/core/menu.ts',
 'packages/client/ui-conversation/src/client/input/editor/keymap.ts',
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
def block(text,start,end):
    a=text.index(start); b=text.index(end,a+len(start)); return text[a:b]

texts={p:show(RUST,CANDIDATE,p) for p in RUST_PATHS}
baseline_texts={p:show(RUST,BASELINE,p) for p in RUST_PATHS}
oracle_texts={p:show(TS,ORACLE,p) for p in ORACLE_PATHS}

needles={
 'rust/apps/dsh-gpui/src/main.rs':[
  'InputBarEvent::Submit { draft, mode, .. }','this.command_catalog','this.execute_command_line(line, true, cx);',
  'this.submit_composer_admission(draft.clone(), *mode, cx);','fn ensure_command_catalog',
  'if self.command_catalog.contains_key(&key) || self.command_catalog_loading.contains(&key)','"commands/list"',
  'this.command_catalog.insert(key, Vec::new());','fn execute_command_line','if clear_draft {',
  'if let Err(error) = session.command(line).await','fn handle_command_menu_key','if candidates.is_empty() {',
  'tier: GuardTier::Plain,','let slash_trigger_open = !command_menu_dismissed','self.command_catalog_loading.contains(key)',
  'command_menu_open: slash_trigger_open || reference_trigger_open,','enter_claimed: slash_trigger_open || reference_trigger_open,',
  '*self.command_menu_candidates.borrow_mut() = rows','self.composer_submitting = true;','command_with_attachments',
 ],
 'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs':['pub fn detect_trigger','if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)'],
 'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs':['if !this.props.facts.command_menu_open','"up" | "down" | "home" | "end" | "enter" | "tab" | "escape"','cx.emit(InputBarEvent::CommandMenuKey(key.to_owned()));','debug_selector(|| "composer-card".into())'],
 'rust/crates/ui-prelude/src/composer_view.rs':['pub enum ComposerInputEvent','if key == "enter"','gesture.claimed_by_overlay = (self.claim_enter)(&self.draft);','window.prevent_default();','cx.stop_propagation();','.on_key_down(cx.listener(Self::key_down))'],
 'rust/crates/client/ui-core/src/composer/draft_state.rs':['claimed_by_overlay','EnterAction::Consume','self.claimed_by_overlay || self.repeat || !self.can_submit'],
 'rust/crates/api/session-controller/src/units/u003/session.rs':['pub async fn command(&self, line: impl Into<String>) -> RemoteResult<bool>','.map(|value| value.is_some())','self.command_with_attachments(line, Vec::new()).await'],
 'rust/apps/dsh-gpui/src/remote.rs':['.filter(|value| !value.is_null())','commands/execute returned an invalid result'],
 'rust/crates/api/session-controller/src/units/u003/remote.rs':['Ok(Some(_)) is a matched command admission; `Ok(None)` is no match','RemoteResult<Option<Value>>'],
 'rust/apps/web/src/backend.rs':['"execute",','LiveSlashCommandAgent','backend.execute_slash_command(&id, &line, &attachments, &invocation).await','command_runtime: options','install_command_serving'],
 'rust/apps/dsh/src/desktop.rs':['get::<dsh_interaction_commands::units::u007c::CommandRuntime>("commands")','commands,'],
 'rust/apps/dsh/src/desktop_remote.rs':['command_runtime: profile.as_ref().map(|profile| profile.commands.clone())'],
 'rust/crates/boot/app-boot/src/units/u093a/factories.rs':['CommandRuntime::new()','ctx.provide("commands", self.runtime.clone())?'],
 'rust/crates/interaction/commands/src/units/u007c/runtime.rs':['Returns `Ok(None)` when syntax or name does not resolve','return Ok(None);'],
 'rust/migration/validation/gpui-desktop-backend-contract.md':['`commands/execute` `{agentId,line,submittedAttachments}` is consumed by the shell but is **not composed**','GPUI-BC-004'],
}
locations={p:{n:lines_with(texts[p],n) for n in ns} for p,ns in needles.items()}

oracle_needles={
 'packages/client/ui-commands/src/client/service.ts':['await this.directory.ensureReady(session.sessionId, signal)','this.runDetached(desc, session, canonical)',"if (result.value === undefined) return { kind: 'error', text: `unknown or malformed command: ${line}` }",'private runDetached',"if (outcome.kind === 'error') this.noticeFor",'submit: (args, _actx, attachments) => this.execute(session, line + args, attachments)'],
 'packages/client/ui-commands/src/client/directory.ts':['async ensureReady','void this.refresh(sessionId)','throw new Error(`command directory warmup failed'],
 'packages/client/ui-conversation/src/client/input/machine.ts':["if (trimmed.startsWith('/'))","return [{ type: 'adjudicate', attempt, draft }]",'private onAdjudicationFailed',"return [{ type: 'notice', level: 'error', text: message }]",'private onSubmitSettled',"if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []","this.phase = 'submitting'"],
 'packages/client/ui-conversation/src/client/input/facade.ts':["case 'claimed': return 'claimed'",'this.projection.detectText, caret, { tier: guardOf(this.core.state.phase) }, this.rev'],
 'packages/client/ui-input-trigger/src/client/controller.ts':["if (!state.open) return 'pass'","if (state.highlight === null) return 'pass'","if (group === undefined || group.status !== 'ready') return 'consumed'",'this.pick(state.highlight.source, state.highlight.index)'],
 'packages/client/ui-input-trigger/src/core/menu.ts':['const allReadyEmpty','if (allReadyEmpty(groups)) return closed(state)','if (groups.length === 0 || allReadyEmpty(groups)) return closed(state)'],
 'packages/client/ui-conversation/src/client/input/editor/keymap.ts':["if (handlers.arbitrate('enter', false) !== 'pass')",'handlers.submit(event?.ctrlKey === true || event?.metaKey === true)'],
}
oracle_locations={p:{n:lines_with(oracle_texts[p],n) for n in ns} for p,ns in oracle_needles.items()}

ml=locations['rust/apps/dsh-gpui/src/main.rs']
checks={
 'typed_enter_resolves_only_synchronous_command_catalog_cache': bool(ml['this.command_catalog']) and not lines_with(texts['rust/apps/dsh-gpui/src/main.rs'],'ensureReady'),
 'cache_miss_falls_through_to_prompt_admission': bool(ml['this.submit_composer_admission(draft.clone(), *mode, cx);']),
 'catalog_error_is_cached_empty': bool(ml['this.command_catalog.insert(key, Vec::new());']),
 'catalog_present_or_loading_blocks_retry': bool(ml['if self.command_catalog.contains_key(&key) || self.command_catalog_loading.contains(&key)']),
 'all_typed_commands_use_detached_execute_line': bool(ml['this.execute_command_line(line, true, cx);']),
 'execute_line_clears_draft_before_rpc': bool(ml['if clear_draft {']),
 'detached_command_handles_only_err': bool(ml['if let Err(error) = session.command(line).await']),
 'session_command_maps_absent_admission_to_false': bool(locations['rust/crates/api/session-controller/src/units/u003/session.rs']['.map(|value| value.is_some())']),
 'session_command_convenience_sends_empty_attachments': bool(locations['rust/crates/api/session-controller/src/units/u003/session.rs']['self.command_with_attachments(line, Vec::new()).await']),
 'main_has_no_command_with_attachments_call': not lines_with(texts['rust/apps/dsh-gpui/src/main.rs'],'command_with_attachments'),
 'slash_detection_hardcoded_plain_count': len(ml['tier: GuardTier::Plain,']),
 'trigger_suppresses_slash_only_for_claimed_tier': bool(locations['rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs']['if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)']),
 'menu_open_is_raw_loading_or_nonempty_catalog_state': bool(ml['self.command_catalog_loading.contains(key)']),
 'enter_claimed_is_raw_trigger_open': bool(ml['enter_claimed: slash_trigger_open || reference_trigger_open,']),
 'menu_empty_key_handler_returns': bool(ml['if candidates.is_empty() {']),
 'input_bar_captures_menu_keyboard_when_raw_open': bool(locations['rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs']['"up" | "down" | "home" | "end" | "enter" | "tab" | "escape"']),
 'composer_input_event_has_no_command_key_variant': not lines_with(texts['rust/crates/ui-prelude/src/composer_view.rs'],'CommandKey'),
 'composer_input_consumes_and_stops_enter_after_overlay_claim': bool(locations['rust/crates/ui-prelude/src/composer_view.rs']['cx.stop_propagation();']) and bool(locations['rust/crates/client/ui-core/src/composer/draft_state.rs']['EnterAction::Consume']),
 'ordinary_prompt_path_has_submitting_flag': bool(ml['self.composer_submitting = true;']),
 'backend_commands_execute_route_registered': bool(locations['rust/apps/web/src/backend.rs']['"execute",']),
 'backend_live_slash_command_agent_used': bool(locations['rust/apps/web/src/backend.rs']['LiveSlashCommandAgent']),
 'desktop_command_runtime_injected': bool(locations['rust/apps/dsh/src/desktop.rs']['get::<dsh_interaction_commands::units::u007c::CommandRuntime>("commands")']) and bool(locations['rust/apps/dsh/src/desktop_remote.rs']['command_runtime: profile.as_ref().map(|profile| profile.commands.clone())']),
 'validation_contract_still_claims_execute_not_composed': bool(locations['rust/migration/validation/gpui-desktop-backend-contract.md']['`commands/execute` `{agentId,line,submittedAttachments}` is consumed by the shell but is **not composed**']),
 'oracle_enter_strong_waits_catalog': bool(oracle_locations['packages/client/ui-commands/src/client/service.ts']['await this.directory.ensureReady(session.sessionId, signal)']),
 'oracle_empty_ready_groups_autoclose': bool(oracle_locations['packages/client/ui-input-trigger/src/core/menu.ts']['if (allReadyEmpty(groups)) return closed(state)']),
 'oracle_no_highlight_enter_passes': bool(oracle_locations['packages/client/ui-input-trigger/src/client/controller.ts']["if (state.highlight === null) return 'pass'"]),
 'oracle_claimed_guard_feeds_trigger_tracking': bool(oracle_locations['packages/client/ui-conversation/src/client/input/facade.ts']["case 'claimed': return 'claimed'"]),
 'oracle_busy_enter_is_ignored_while_submitting': bool(oracle_locations['packages/client/ui-conversation/src/client/input/machine.ts']["if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []"]),
 'oracle_detached_admission_miss_notice': bool(oracle_locations['packages/client/ui-commands/src/client/service.ts']["if (outcome.kind === 'error') this.noticeFor"]),
 'oracle_claim_submit_forwards_attachments': bool(oracle_locations['packages/client/ui-commands/src/client/service.ts']['submit: (args, _actx, attachments) => this.execute(session, line + args, attachments)']),
}

block_specs={
 'typed_submit_slash_admission':('rust/apps/dsh-gpui/src/main.rs','InputBarEvent::Submit { draft, mode, .. } => {','InputBarEvent::SteerQueue =>'),
 'ensure_command_catalog':('rust/apps/dsh-gpui/src/main.rs','fn ensure_command_catalog','fn ensure_skill_catalog'),
 'execute_command_line':('rust/apps/dsh-gpui/src/main.rs','fn execute_command_line','fn handle_command_menu_key'),
 'command_menu_key_and_pick':('rust/apps/dsh-gpui/src/main.rs','fn handle_command_menu_key','fn ensure_reference_menu'),
 'toggle_command_menu_plain_guard':('rust/apps/dsh-gpui/src/main.rs','fn toggle_composer_command_menu','fn toggle_terminal'),
 'render_trigger_state':('rust/apps/dsh-gpui/src/main.rs','let trigger_hit = detect_trigger','let continuable_subagent ='),
 'inputbar_facts_and_menu_overlay':('rust/apps/dsh-gpui/src/main.rs','let command_claim = if draft.starts_with','let command_menu = Rc::new'),
 'inputbar_parent_key_listener':('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','.on_key_down(cx.listener(|this, event: &KeyDownEvent','}));'),
 'composer_input_key_handling':('rust/crates/ui-prelude/src/composer_view.rs','fn key_down(&mut self, event: &KeyDownEvent','fn mouse_down'),
}
blocks={}
for name,(path,start,end) in block_specs.items():
    try:
        cur=block(texts[path],start,end); old=block(baseline_texts[path],start,end)
        blocks[name]={'path':path,'start_marker':start,'end_marker':end,'candidate_sha256':sha(cur),'fleet58_sha256':sha(old),'identical_to_fleet58':cur==old,'candidate_line':first(texts[path],start),'fleet58_line':first(baseline_texts[path],start)}
    except ValueError as e:
        blocks[name]={'path':path,'error':str(e)}
file_continuity={p:{'candidate_sha256':sha(texts[p]),'fleet58_sha256':sha(baseline_texts[p]),'identical_to_fleet58':texts[p]==baseline_texts[p]} for p in RUST_PATHS}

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
 ('rust/crates/ui-prelude/src/composer_view.rs','pub enum ComposerInputEvent',8),
 ('rust/crates/ui-prelude/src/composer_view.rs','window.prevent_default();',8),
 ('rust/crates/api/session-controller/src/units/u003/session.rs','pub async fn command(&self, line: impl Into<String>) -> RemoteResult<bool>',8),
 ('rust/apps/dsh-gpui/src/remote.rs','.filter(|value| !value.is_null())',8),
 ('rust/crates/api/session-controller/src/units/u003/remote.rs','RemoteResult<Option<Value>>',8),
 ('rust/apps/web/src/backend.rs','fn execute_slash_command',10),
 ('rust/apps/web/src/backend.rs','"execute",',10),
 ('rust/apps/dsh/src/desktop_remote.rs','command_runtime: profile.as_ref().map(|profile| profile.commands.clone())',8),
 ('rust/migration/validation/gpui-desktop-backend-contract.md','`commands/execute` `{agentId,line,submittedAttachments}` is consumed by the shell but is **not composed**',3),
]
with (OUT/'candidate-excerpts.txt').open('w') as f:
    for path,needle,radius in excerpt_specs:
        txt=texts[path]; line=first(txt,needle)
        f.write(f'## {path} around {needle!r} (line {line})\n')
        if line: f.write(excerpt(txt,line,radius)+'\n')
        f.write('\n')

result={
 'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':CANDIDATE,
 'oracle_commit':ORACLE,
 'fleet58_comparison_commit':BASELINE,
 'method':'git show exact commits only; substring/line mechanical extraction; sha256 continuity comparison; focused behavior blocks compared byte-for-byte; no mutable parent source used',
 'candidate_locations':locations,
 'oracle_locations':oracle_locations,
 'checks':checks,
 'fleet58_file_continuity':file_continuity,
 'fleet58_focused_block_continuity':blocks,
 'behavioral_file_changes_since_fleet58':'Whole files main.rs, backend.rs, and desktop_remote.rs changed for unrelated streaming/browser/backend work, but every focused slash/menu/execution/trigger behavior block extracted by marker is byte-identical to fleet58 candidate 4265dcae. input_bar.rs, composer_view.rs, draft_state.rs, ui-input-trigger, remote/session command facade, command runtime, desktop.rs, factories.rs, and the validation contract are whole-file identical. See git diff artifact.',
}
(OUT/'static-analysis.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':checks,'block_continuity':{k:v.get('identical_to_fleet58') for k,v in blocks.items()},'file_continuity':{p:v['identical_to_fleet58'] for p,v in file_continuity.items()}},indent=2,sort_keys=True))
