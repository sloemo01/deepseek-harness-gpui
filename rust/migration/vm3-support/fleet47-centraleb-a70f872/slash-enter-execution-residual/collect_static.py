#!/usr/bin/env python3
"""Exact-commit mechanical slash-enter evidence collector for fleet47. Read-only; no builds."""
import datetime, difflib, hashlib, json, pathlib, subprocess

CANDIDATE='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
FLEET45='94dca89161d346718661593dcac0d0b06be36273'
ORACLE='4b399c39a6d1479cd84ca591b4d7c88e24d38a96'
RUST='/Users/devin/repos/deepseek-harness-gpui'
TS='/Users/devin/repos/deepseek-harness'
OUT=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/slash-enter-execution-residual')

def show(repo, commit, path):
    return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)

def lines(text): return text.splitlines()
def hits(text, needle): return [i for i,l in enumerate(lines(text),1) if needle in l]
def first(text, needle):
    xs=hits(text,needle); return xs[0] if xs else None
def first_after(text, needle, after):
    xs=[x for x in hits(text,needle) if x>after]; return xs[0] if xs else None

def sha(text): return hashlib.sha256(text.encode()).hexdigest()

def extract_fn(text,name):
    ls=text.splitlines(True); start=None
    for i,l in enumerate(ls):
        if f'fn {name}' in l:
            start=i; break
    if start is None: return None
    depth=0; began=False
    for j in range(start,len(ls)):
        depth += ls[j].count('{')-ls[j].count('}')
        if '{' in ls[j]: began=True
        if began and depth==0: return ''.join(ls[start:j+1])
    return ''.join(ls[start:])

def segment(text,startneedle,endneedle):
    a=text.index(startneedle); b=text.index(endneedle,a)
    return text[a:b]

def excerpt_file(path,text,specs):
    ls=lines(text); out=[]
    for label,a,b in specs:
        out.append(f'===== {path}:{a}-{b} — {label} =====')
        for i in range(a,min(b,len(ls))+1): out.append(f'{i}: {ls[i-1]}')
        out.append('')
    return '\n'.join(out)

main=show(RUST,CANDIDATE,'rust/apps/dsh-gpui/src/main.rs')
main45=show(RUST,FLEET45,'rust/apps/dsh-gpui/src/main.rs')
trigger=show(RUST,CANDIDATE,'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs')
trigger45=show(RUST,FLEET45,'rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs')
composer_view=show(RUST,CANDIDATE,'rust/crates/ui-prelude/src/composer_view.rs')
composer_view45=show(RUST,FLEET45,'rust/crates/ui-prelude/src/composer_view.rs')
input_bar=show(RUST,CANDIDATE,'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
session=show(RUST,CANDIDATE,'rust/crates/api/session-controller/src/units/u003/session.rs')
o_service=show(TS,ORACLE,'packages/client/ui-commands/src/client/service.ts')
o_directory=show(TS,ORACLE,'packages/client/ui-commands/src/client/directory.ts')
o_menu=show(TS,ORACLE,'packages/client/ui-input-trigger/src/core/menu.ts')
o_controller=show(TS,ORACLE,'packages/client/ui-input-trigger/src/client/controller.ts')
o_keymap=show(TS,ORACLE,'packages/client/ui-conversation/src/client/input/editor/keymap.ts')
o_facade=show(TS,ORACLE,'packages/client/ui-conversation/src/client/input/facade.ts')
o_machine=show(TS,ORACLE,'packages/client/ui-conversation/src/client/input/machine.ts')
o_skill=show(TS,ORACLE,'packages/client/ui-skill/src/client/index.ts')

# Exact function/segment continuity since the complete fleet45 baseline. These
# are the units whose behavior fleet45 already isolated; broad file diffs are
# deliberately not treated as behavior evidence.
fn_checks=[('rust/apps/dsh-gpui/src/main.rs','ensure_command_catalog',main45,main),
 ('rust/apps/dsh-gpui/src/main.rs','sync_composer_claim',main45,main),
 ('rust/apps/dsh-gpui/src/main.rs','execute_claimed_command',main45,main),
 ('rust/apps/dsh-gpui/src/main.rs','execute_command_line',main45,main),
 ('rust/apps/dsh-gpui/src/main.rs','handle_command_menu_key',main45,main),
 ('rust/apps/dsh-gpui/src/main.rs','command_menu_overlay',main45,main),
 ('rust/apps/dsh-gpui/src/main.rs','submit_composer_admission',main45,main),
 ('rust/apps/dsh-gpui/src/main.rs','toggle_composer_command_menu',main45,main),
 ('rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs','detect_trigger',trigger45,trigger),
 ('rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs','menu_reduce',trigger45,trigger),
 ('rust/crates/ui-prelude/src/composer_view.rs','key_down',composer_view45,composer_view)]
continuity=[]
for path,name,oldtext,newtext in fn_checks:
    old=extract_fn(oldtext,name); new=extract_fn(newtext,name)
    continuity.append({'path':path,'function':name,'fleet45_sha256':sha(old or ''),'candidate_sha256':sha(new or ''),'byte_identical':old==new,'old_bytes':len((old or '').encode()),'candidate_bytes':len((new or '').encode())})
for start,end,label in [
 ('let facts = InputBarFacts {','let command_menu = if reference_trigger_open','facts-before-overlay'),
 ('let command_menu = if reference_trigger_open','self.composer.update(cx, |bar, cx|','overlay-before-composer-update')]:
    old=segment(main45,start,end); new=segment(main,start,end)
    continuity.append({'path':'rust/apps/dsh-gpui/src/main.rs','function':label,'fleet45_sha256':sha(old),'candidate_sha256':sha(new),'byte_identical':old==new,'old_bytes':len(old.encode()),'candidate_bytes':len(new.encode())})

def evidence(path,text,needles):
    return {'path':path,'needles':{n:hits(text,n) for n in needles}}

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
  'Some(self.command_menu_overlay(hit, commands, loading, cx.entity(), cx))',
  'self.composer.update(cx, |bar, cx|',
  '*self.command_menu_candidates.borrow_mut() = rows',
 ]),
 'trigger':evidence('rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs',trigger,[
  'pub fn detect_trigger',
  'if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)',
  'fn all_ready_empty',
  'if all_ready_empty(&groups)',
  'pub fn menu_reduce',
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
 'directory':evidence('packages/client/ui-commands/src/client/directory.ts',o_directory,[
  'cold/failed launch a fresh pull',
  "if (entry.state === 'failed')",
  'throw new Error(`command directory warmup failed:',
 ]),
 'service':evidence('packages/client/ui-commands/src/client/service.ts',o_service,[
  'await this.directory.ensureReady(session.sessionId, signal)',
  'if (desc.input !== undefined)',
  'this.runDetached(desc, session, canonical)',
  "if (result.value === undefined) return { kind: 'error', text: `unknown or malformed command: ${line}` }",
  'private runDetached',
  "if (outcome.kind === 'error') this.noticeFor",
 ]),
 'menu':evidence('packages/client/ui-input-trigger/src/core/menu.ts',o_menu,[
  'empty ready groups auto-close',
  'const allReadyEmpty',
  'if (allReadyEmpty(groups)) return closed(state)',
  'if (groups.length === 0 || allReadyEmpty(groups)) return closed(state)',
 ]),
 'controller':evidence('packages/client/ui-input-trigger/src/client/controller.ts',o_controller,[
  "if (!state.open) return 'pass'",
  "if (state.highlight === null) return 'pass'",
  "if (group === undefined || group.status !== 'ready') return 'consumed'",
  'this.pick(state.highlight.source, state.highlight.index)',
 ]),
 'keymap':evidence('packages/client/ui-conversation/src/client/input/editor/keymap.ts',o_keymap,[
  "if (handlers.arbitrate('enter', false) !== 'pass')",
  'handlers.submit(event?.ctrlKey === true || event?.metaKey === true)',
 ]),
 'facade':evidence('packages/client/ui-conversation/src/client/input/facade.ts',o_facade,[
  "case 'claimed': return 'claimed'",
  'this.projection.detectText, caret, { tier: guardOf(this.core.state.phase) }, this.rev',
  'function frozen(phase',
 ]),
 'machine':evidence('packages/client/ui-conversation/src/client/input/machine.ts',o_machine,[
  "if (trimmed.startsWith('/'))",
  "return [{ type: 'adjudicate', attempt, draft }]",
  'private onAdjudicationFailed',
  "return [{ type: 'notice', level: 'error', text: message }]",
  'private onSubmitSettled',
  "if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []",
 ]),
 'skill':evidence('packages/client/ui-skill/src/client/index.ts',o_skill,[
  'return { text: `/${candidate.name} ` }',
  'the prompt ships the same',
 ]),
}
order={
 'facts_line':first(main,'let facts = InputBarFacts {'),
 'enter_claimed_line':first(main,'enter_claimed: (slash_trigger_open'),
 'overlay_construct_line':first(main,'Some(self.command_menu_overlay(hit, commands, loading, cx.entity(), cx))'),
 'composer_update_line':first_after(main,'self.composer.update(cx, |bar, cx|',first(main,'let facts = InputBarFacts {') or 0),
 'candidate_cache_write_line':first(main,'*self.command_menu_candidates.borrow_mut() = rows'),
}
order['facts_precede_overlay_construction']=order['facts_line']<order['overlay_construct_line']
order['overlay_construction_precedes_composer_update']=order['overlay_construct_line']<order['composer_update_line']

ec_start=first(main,'fn execute_claimed_command'); ec_end=first(main,'fn execute_command_line')
ec_body='\n'.join(lines(main)[ec_start-1:ec_end-1])
checks={
 'typed_enter_uses_only_already_cached_catalog': bool(candidate['main_submit']['needles']['this.command_catalog']) and 'ensureReady' not in main,
 'catalog_error_is_cached_empty': bool(candidate['main_submit']['needles']['this.command_catalog.insert(key, Vec::new());']),
 'claimed_input_execute_transaction_present': '"commands/execute"' in ec_body,
 'claimed_execute_lacks_submitting_freeze': 'composer_submitting' not in ec_body and 'composer_submit_gate' not in ec_body,
 'prompt_admission_has_submitting_freeze': bool(candidate['main_submit']['needles']['self.composer_submitting = true;']),
 'detached_ok_false_ignored': bool(candidate['main_submit']['needles']['if let Err(error) = session.command(line).await']) and bool(candidate['session']['needles']['.map(|value| value.is_some())']),
 'slash_detection_hardcoded_plain_in_composer': len(candidate['main_submit']['needles']['tier: GuardTier::Plain,']) >= 2,
 'trigger_suppresses_only_claimed_tier': bool(candidate['trigger']['needles']['if guard.tier != GuardTier::Claimed && boundary_ok(draft, slash_index)']),
 'enter_claimed_depends_on_cache': bool(candidate['main_submit']['needles']['!self.command_menu_candidates.borrow().is_empty()']),
 'menu_empty_key_handler_returns': bool(candidate['main_submit']['needles']['if candidates.is_empty() {']),
 'editor_captures_menu_arrows': bool(candidate['composer_view']['needles']['"up" | "down" | "escape" => Some(key),']),
 'native_menu_core_has_oracle_autoclose_but_shell_bypasses_it': bool(candidate['trigger']['needles']['if all_ready_empty(&groups)']) and 'InputTriggerController' not in main,
 'oracle_enter_strong_waits_catalog': bool(oracle['service']['needles']['await this.directory.ensureReady(session.sessionId, signal)']),
 'oracle_failed_catalog_retries_and_rejects': bool(oracle['directory']['needles']['cold/failed launch a fresh pull']) and bool(oracle['directory']['needles']["if (entry.state === 'failed')"]),
 'oracle_empty_ready_groups_autoclose': bool(oracle['menu']['needles']['if (allReadyEmpty(groups)) return closed(state)']),
 'oracle_claimed_guard_feeds_trigger_tracking': bool(oracle['facade']['needles']["case 'claimed': return 'claimed'"]) and bool(oracle['facade']['needles']['this.projection.detectText, caret, { tier: guardOf(this.core.state.phase) }, this.rev']),
 'oracle_detached_admission_miss_notice': bool(oracle['service']['needles']["if (outcome.kind === 'error') this.noticeFor"]),
 'oracle_busy_enter_is_ignored_while_submitting': bool(oracle['machine']['needles']["if (this.phase === 'adjudicating' || this.phase === 'submitting' || this.phase === 'sending') return []"]),
 'relevant_fleet45_functions_byte_identical': all(x['byte_identical'] for x in continuity),
}
result={
 'generated_at':datetime.datetime.now(datetime.timezone.utc).isoformat().replace('+00:00','Z'),
 'candidate_commit':CANDIDATE,
 'fleet45_baseline_commit':FLEET45,
 'oracle_commit':ORACLE,
 'method':'git show exact commits; substring/line/function-hash mechanical extraction; no mutable parent source used',
 'candidate':candidate,
 'oracle':oracle,
 'ordering':order,
 'checks':checks,
 'fleet45_relevant_continuity':continuity,
}
(OUT/'static-analysis.json').write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
(OUT/'fleet45-relevant-continuity.json').write_text(json.dumps(continuity,indent=2,sort_keys=True)+'\n')

# Focused excerpts; line numbers are exact in the commits named above.
cand_main=[]
for startneedle,endneedle,label in [
 ('InputBarEvent::Submit { draft, mode, .. }','InputBarEvent::SteerQueue','submit dispatch'),
 ('fn ensure_command_catalog','fn ensure_skill_catalog','catalog loading and failure cache'),
 ('fn sync_composer_claim','fn execute_claimed_command','claim synchronization'),
 ('fn execute_claimed_command','fn execute_command_line','claimed execution'),
 ('fn execute_command_line','fn handle_command_menu_key','detached execution'),
 ('fn handle_command_menu_key','fn pick_command_candidate','menu keys'),
 ('fn command_menu_overlay','fn ensure_reference_menu','overlay cache write')]:
    try:
        a=lines(main).index(next(l for l in lines(main) if startneedle in l))+1
        b=lines(main).index(next(l for l in lines(main) if endneedle in l and lines(main).index(l)+1>a))+1
        # For same-line broad fn markers this simple index path is unreliable; use fixed dynamic windows below.
    except Exception:
        pass
# Hand-authored dynamic windows around exact current line anchors.
cand_main_txt=excerpt_file('rust/apps/dsh-gpui/src/main.rs',main,[
 ('Enter dispatch falls through on synchronous catalog miss',5027,5059),
 ('commands/list failure is cached as empty',12402,12439),
 ('claim synchronization uses command catalog only',12527,12557),
 ('claimed command RPC has no submit freeze',12559,12694),
 ('detached command discards Ok(false)',12696,12717),
 ('empty menu key handling returns',12719,12785),
 ('menu pick dispatches bare command',12787,12811),
 ('overlay writes candidates during construction',13314,13410),
 ('ordinary prompt admission owns the only submitting freeze',13633,13755),
 ('trigger detection hard-codes Plain',18946,19013),
 ('facts enter/menu state precede overlay construction',19157,19213),
 ('overlay construction precedes composer update',19236,19320),
])
(OUT/'candidate-main-excerpts.txt').write_text(cand_main_txt)
(OUT/'candidate-crates-excerpts.txt').write_text(
 excerpt_file('rust/crates/client/ui-input-trigger/src/units/u141b/mod.rs',trigger,[
  ('guard tiers',43,60),('slash suppression requires Claimed tier',472,517),('oracle-shaped reducer exists',582,655),('arbitrate API exists but is not shell-wired',1074,1100)])+'\n'+
 excerpt_file('rust/crates/ui-prelude/src/composer_view.rs',composer_view,[
  ('menu captures arrows; Enter depends on owner facts',138,206),('propagation rule',322,328)])+'\n'+
 excerpt_file('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',input_bar,[
  ('facts copied into editor cells',617,723),('parent forwards menu keys while raw menu-open fact is true',843,851)])+'\n'+
 excerpt_file('rust/crates/api/session-controller/src/units/u003/session.rs',session,[
  ('session.command maps missing value to false',650,657)])
)
(OUT/'oracle-typescript-excerpts.txt').write_text(
 excerpt_file('packages/client/ui-commands/src/client/directory.ts',o_directory,[
  ('failed entries are retried and ensureReady rejects warmup failure',90,147)])+'\n'+
 excerpt_file('packages/client/ui-commands/src/client/service.ts',o_service,[
  ('matchEnter strong-waits catalog and resolves command',305,367),('execute admission miss and detached surfacing',410,478)])+'\n'+
 excerpt_file('packages/client/ui-conversation/src/client/input/machine.ts',o_machine,[
  ('single frozen in-flight slot',1,10),('busy Enter ignored; slash adjudication',138,154),('adjudication failure notices',178,203)])+'\n'+
 excerpt_file('packages/client/ui-conversation/src/client/input/facade.ts',o_facade,[
  ('claimed/frozen guard tiers',96,108),('trigger tracking receives phase-derived guard',245,260),('submit freeze dismisses/freezes tracking',480,501)])+'\n'+
 excerpt_file('packages/client/ui-input-trigger/src/client/controller.ts',o_controller,[
  ('menu keyboard arbitration',255,313)])+'\n'+
 excerpt_file('packages/client/ui-input-trigger/src/core/menu.ts',o_menu,[
  ('empty ready groups auto-close',77,128)])+'\n'+
 excerpt_file('packages/client/ui-conversation/src/client/input/editor/keymap.ts',o_keymap,[
  ('arbitrate before submit',318,340)])+'\n'+
 excerpt_file('packages/client/ui-skill/src/client/index.ts',o_skill,[
  ('skill picks intentionally insert plain text; not a command claim',223,232)])
)
print(json.dumps({'checks':checks,'ordering':order,'continuity_all_identical':checks['relevant_fleet45_functions_byte_identical']},indent=2,sort_keys=True))
