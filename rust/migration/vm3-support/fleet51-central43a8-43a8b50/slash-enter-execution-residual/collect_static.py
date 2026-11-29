#!/usr/bin/env python3
"""Exact-commit mechanical slash-enter evidence collector. Read-only; no builds."""
import json, pathlib, subprocess, datetime
CANDIDATE='43a8b500b647d1f89bd4100fd6a8a2da04bec9a0'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST='/Users/devin/repos/deepseek-harness-gpui'
TS='/Users/devin/repos/deepseek-harness'
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/slash-enter-execution-residual')

def show(repo, commit, path):
    return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)

def lines_with(text, needle):
    return [i for i,l in enumerate(text.splitlines(),1) if needle in l]

def first(text, needle):
    xs=lines_with(text,needle)
    return xs[0] if xs else None

def first_after(text, needle, after):
    xs=lines_with(text,needle)
    xs=[x for x in xs if x > after]
    return xs[0] if xs else None

def window_lines(text, start_needle, end_needle=None, span=80):
    start=first(text,start_needle)
    if start is None: return []
    lines=text.splitlines()
    end=min(len(lines),start+span)
    if end_needle:
        for i in range(start,end+1):
            if end_needle in lines[i-1]:
                end=i; break
    return list(range(start,end+1))

main=show(RUST,CANDIDATE,'rust/apps/dsh-gpui/src/main.rs')
trigger=show(RUST,CANDIDATE,'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs')
composer_view=show(RUST,CANDIDATE,'rust/crates/ui-prelude/src/composer_view.rs')
input_bar=show(RUST,CANDIDATE,'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
session=show(RUST,CANDIDATE,'rust/crates/api/session-controller/src/units/u003/session.rs')
o_service=show(TS,ORACLE,'packages/client/ui-commands/src/client/service.ts')
o_menu=show(TS,ORACLE,'packages/client/ui-input-trigger/src/core/menu.ts')
o_controller=show(TS,ORACLE,'packages/client/ui-input-trigger/src/client/controller.ts')
o_keymap=show(TS,ORACLE,'packages/client/ui-conversation/src/client/input/editor/keymap.ts')
o_facade=show(TS,ORACLE,'packages/client/ui-conversation/src/client/input/facade.ts')
o_machine=show(TS,ORACLE,'packages/client/ui-conversation/src/client/input/machine.ts')

def evidence(path,text,needles):
    return {'path':path,'needles':{n:lines_with(text,n) for n in needles}}

candidate={
 'main_submit':evidence('rust/apps/dsh-gpui/src/main.rs',main,[
  'InputBarEvent::Submit { draft, mode, .. }',
  'if this.execute_claimed_command(trimmed.to_owned(), cx)',
  'this.command_catalog',
  'this.execute_command_line(format!("/{}", command.name), true, cx);',
  'this.submit_composer_admission(draft.clone(), *mode, cx);',
  'fn ensure_command_catalog',
  '"commands/list"',
  'this.command_catalog.insert(key, Vec::new());',
  'fn execute_claimed_command',
  '"commands/execute"',
  'return Err(format!("unknown or malformed command: {line}"));',
  'fn execute_command_line',
  'fn submit_composer_admission',
  'self.composer_submitting = true;',
  'if let Err(error) = session.command(line).await',
  'fn handle_command_menu_key',
  'if candidates.is_empty() {',
  'fn sync_composer_claim',
  'tier: GuardTier::Plain,',
  'let facts = InputBarFacts {',
  'command_menu_open: slash_trigger_open || reference_trigger_open,',
  'enter_claimed: (slash_trigger_open',
  '!self.command_menu_candidates.borrow().is_empty()',
  'let command_menu = if reference_trigger_open',
  'Some(self.command_menu_overlay(hit, commands, loading, cx.entity(), cx))',
  'self.composer.update(cx, |bar, cx|',
  '*self.command_menu_candidates.borrow_mut() = rows',
 ]),
 'trigger':evidence('rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs',trigger,[
  'pub fn detect_trigger',
  'if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)',
 ]),
 'composer_view':evidence('rust/crates/ui-prelude/src/composer_view.rs',composer_view,[
  'let menu_open = (self.menu_open)(&self.draft) && !self.draft.composition_guard();',
  '"up" | "down" | "escape" => Some(key),',
  'gesture.claimed_by_overlay = !gesture.composing && (self.claim_enter)(&self.draft);',
  'cx.emit(ComposerInputEvent::CommandKey("enter".to_owned()));',
  'if !overlay_claimed_enter {',
 ]),
 'input_bar':evidence('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',input_bar,[
  'let enter_claimed = Rc::new(Cell::new(props.facts.enter_claimed));',
  'self.enter_claimed.set(props.facts.enter_claimed);',
  'self.menu_open.set(props.facts.command_menu_open);',
  'if !this.props.facts.command_menu_open {',
  'cx.emit(InputBarEvent::CommandMenuKey(key.to_owned()));',
 ]),
 'session':evidence('rust/crates/api/session-controller/src/units/u003/session.rs',session,[
  'pub async fn command(&self, line: impl Into<String>) -> RemoteResult<bool>',
  '.map(|value| value.is_some())',
 ]),
}
oracle={
 'service':evidence('packages/client/ui-commands/src/client/service.ts',o_service,[
  'await this.directory.ensureReady(session.sessionId, signal)',
  'if (desc.input !== undefined)',
  'this.runDetached(desc, session, canonical)',
  'if (result.value === undefined) return { kind: \'error\', text: `unknown or malformed command: ${line}` }',
  'private runDetached',
  'if (outcome.kind === \'error\') this.noticeFor',
 ]),
 'menu':evidence('packages/client/ui-input-trigger/src/core/menu.ts',o_menu,[
  'empty ready groups auto-close',
  'const allReadyEmpty',
  'if (allReadyEmpty(groups)) return closed(state)',
  'if (groups.length === 0 || allReadyEmpty(groups)) return closed(state)',
 ]),
 'controller':evidence('packages/client/ui-input-trigger/src/client/controller.ts',o_controller,[
  'if (!state.open) return \'pass\'',
  'if (state.highlight === null) return \'pass\'',
  'if (group === undefined || group.status !== \'ready\') return \'consumed\'',
  'this.pick(state.highlight.source, state.highlight.index)',
 ]),
 'keymap':evidence('packages/client/ui-conversation/src/client/input/editor/keymap.ts',o_keymap,[
  'if (handlers.arbitrate(\'enter\', false) !== \'pass\')',
  'handlers.submit(event?.ctrlKey === true || event?.metaKey === true)',
 ]),
 'facade':evidence('packages/client/ui-conversation/src/client/input/facade.ts',o_facade,[
  "case 'claimed': return 'claimed'",
  'this.projection.detectText, caret, { tier: guardOf(this.core.state.phase) }, this.rev',
 ]),
 'machine':evidence('packages/client/ui-conversation/src/client/input/machine.ts',o_machine,[
  "if (trimmed.startsWith('/'))",
  "return [{ type: 'adjudicate', attempt, draft }]",
  'private onAdjudicationFailed',
  "return [{ type: 'notice', level: 'error', text: message }]",
  'private onSubmitSettled',
  "if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []",
 ]),
}
# Order-sensitive facts from main.rs.
order={
 'facts_line':first(main,'let facts = InputBarFacts {'),
 'enter_claimed_line':first(main,'enter_claimed: (slash_trigger_open'),
 'overlay_construct_line':first(main,'Some(self.command_menu_overlay(hit, commands, loading, cx.entity(), cx))'),
 'composer_update_line':first_after(main,'self.composer.update(cx, |bar, cx|',first(main,'let facts = InputBarFacts {') or 0),
 'candidate_cache_write_line':first(main,'*self.command_menu_candidates.borrow_mut() = rows'),
}
order['facts_precede_overlay_construction']=all(order[k] is not None for k in ('facts_line','overlay_construct_line')) and order['facts_line']<order['overlay_construct_line']
order['overlay_construction_precedes_composer_update']=all(order[k] is not None for k in ('overlay_construct_line','composer_update_line')) and order['overlay_construct_line']<order['composer_update_line']
# The cache write is in command_menu_overlay; line order across functions is not execution order, so this records the side effect separately.
checks={
 'typed_enter_uses_only_already_cached_catalog': bool(candidate['main_submit']['needles']['this.command_catalog']) and not lines_with(main,'ensureReady'),
 'catalog_error_is_cached_empty': bool(candidate['main_submit']['needles']['this.command_catalog.insert(key, Vec::new());']),
 'claimed_input_execute_transaction_present': bool(candidate['main_submit']['needles']['"commands/execute"']),
 'detached_ok_false_ignored': bool(candidate['main_submit']['needles']['if let Err(error) = session.command(line).await']) and bool(candidate['session']['needles']['.map(|value| value.is_some())']),
 'slash_detection_hardcoded_plain_in_composer': len(candidate['main_submit']['needles']['tier: GuardTier::Plain,']) >= 2,
 'trigger_suppresses_only_claimed_tier': bool(candidate['trigger']['needles']['if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)']),
 'enter_claimed_depends_on_cache': bool(candidate['main_submit']['needles']['!self.command_menu_candidates.borrow().is_empty()']),
 'menu_empty_key_handler_returns': bool(candidate['main_submit']['needles']['if candidates.is_empty() {']),
 'editor_captures_menu_arrows': bool(candidate['composer_view']['needles']['"up" | "down" | "escape" => Some(key),']),
 'oracle_enter_strong_waits_catalog': bool(oracle['service']['needles']['await this.directory.ensureReady(session.sessionId, signal)']),
 'oracle_empty_ready_groups_autoclose': bool(oracle['menu']['needles']['if (allReadyEmpty(groups)) return closed(state)']),
 'oracle_claimed_guard_feeds_trigger_tracking': bool(oracle['facade']['needles']["case 'claimed': return 'claimed'"]) and bool(oracle['facade']['needles']['this.projection.detectText, caret, { tier: guardOf(this.core.state.phase) }, this.rev']),
 'oracle_detached_admission_miss_notice': bool(oracle['service']['needles']["if (outcome.kind === 'error') this.noticeFor"]),
}
# Transaction-freeze check is scoped to the execute_claimed_command body, not a global absence claim.
_ec_start=first(main,'fn execute_claimed_command')
_ec_end=first(main,'fn execute_command_line')
_ec_body='\n'.join(main.splitlines()[_ec_start-1:_ec_end-1]) if _ec_start and _ec_end else ''
checks['claimed_execute_uses_commands_execute']= '"commands/execute"' in _ec_body
checks['claimed_execute_lacks_submitting_freeze']= bool(_ec_body) and 'composer_submitting' not in _ec_body and 'composer_submit_gate' not in _ec_body
checks['prompt_admission_has_submitting_freeze']= bool(candidate['main_submit']['needles']['self.composer_submitting = true;'])
checks['oracle_busy_enter_is_ignored_while_submitting']= bool(oracle['machine']['needles']["if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []"])

result={
 'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':CANDIDATE,
 'oracle_commit':ORACLE,
 'method':'git show exact commits; substring/line mechanical extraction; no mutable parent source used',
 'candidate':candidate,
 'oracle':oracle,
 'ordering':order,
 'checks':checks,
}
(OUT/'static-analysis.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
print(json.dumps({'checks':checks,'ordering':order},indent=2,sort_keys=True))
