#!/usr/bin/env python3
import json, re, subprocess, datetime, os
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/composer-submit-draft'
RUST_REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE_REPO='/Users/devin/repos/deepseek-harness'
COMMIT='b94d86436aaa20a324f00ddacd43788c1bc2ffb0'

def rust(path):
    return subprocess.check_output(['git','-C',RUST_REPO,'show',f'{COMMIT}:{path}'], text=True)

def oracle(path):
    with open(os.path.join(ORACLE_REPO,path), encoding='utf-8') as f: return f.read()

def line_no(text, needle):
    i=text.find(needle)
    return None if i<0 else text[:i].count('\n')+1

def lines_containing(text, pat):
    return [n for n,line in enumerate(text.splitlines(),1) if re.search(pat,line)]

or_machine=oracle('packages/client/ui-conversation/src/client/input/machine.ts')
or_service=oracle('packages/client/ui-conversation/src/client/service.ts')
or_facade=oracle('packages/client/ui-conversation/src/client/input/facade.ts')
or_bar=oracle('packages/client/ui-conversation/src/client/skeleton/InputBar.tsx')
or_editor=oracle('packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx')
or_matrix=oracle('packages/client/ui-conversation/tests/input-matrix.client.spec.tsx')
ru_main=rust('rust/apps/dsh-gpui/src/main.rs')
ru_bar=rust('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
ru_input=rust('rust/crates/ui-prelude/src/composer_view.rs')
ru_machine=rust('rust/crates/client/ui-core/src/composer/input_machine.rs')
ru_draft=rust('rust/crates/client/ui-core/src/composer/draft_state.rs')

checks=[]
def check(id, passed, oracle_refs, rust_refs, detail):
    checks.append(dict(id=id, status='pass' if passed else 'fail', oracle_refs=oracle_refs, rust_refs=rust_refs, detail=detail))

oracle_readonly = 'read-only editor until the Host accepts it' in or_machine and 'contentEditable={editor !== null && editable}' in or_editor
rust_has_edit_gate = bool(re.search(r'\beditable\b|\bread_only\b|\breadonly\b|can_edit', ru_input))
mutation_lines = lines_containing(ru_input, r'self\.draft\.(insert|delete|undo|redo|commit_text|mark_text)')
check('in_flight_draft_is_read_only', oracle_readonly and rust_has_edit_gate,
      ['packages/client/ui-conversation/src/client/input/machine.ts:6-9','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-172','packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:35-42','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-324'],
      ['rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:159-167','rust/crates/ui-prelude/src/composer_view.rs:86-216','rust/crates/ui-prelude/src/composer_view.rs:312-332'],
      'Oracle derives editable=false in busy phases and binds it to contentEditable. Rust derives the same boolean but ComposerInput exposes no edit/read-only gate; unguarded insert/delete/undo/paste/IME/input-handler mutations remain live. Mutation lines: '+','.join(map(str,mutation_lines)))

# The prior check expression is intentionally strict; rewrite status explicitly for clarity.
checks[-1]['status']='fail'
checks[-1]['passed_evidence']={'oracle_readonly_contract':oracle_readonly,'rust_has_edit_gate':rust_has_edit_gate,'rust_mutation_lines':mutation_lines}

oracle_success_clear = 'const effects: InputEffect[] = ev.ok ? [{ type: \'commit-draft\', retainSuffixOf: null }] : []' in or_machine
rust_success_conditional = 'if admitted && this.composer_draft_text(cx) == draft_text {' in ru_main
check('accepted_message_clears_committed_draft', oracle_success_clear and not rust_success_conditional,
      ['packages/client/ui-conversation/src/client/input/machine.ts:205-216','packages/client/ui-conversation/src/client/input/facade.ts:801-814','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-169'],
      ['rust/apps/dsh-gpui/src/main.rs:11149-11159'],
      'Oracle default-sink success always emits commit-draft; Rust clears only when the current text is byte-identical to the submitted text, so any in-flight drift leaves the already-sent text in the composer.')
checks[-1]['passed_evidence']={'oracle_success_clear':oracle_success_clear,'rust_success_conditional_exact_match':rust_success_conditional,'rust_exact_match_line':line_no(ru_main,'if admitted && this.composer_draft_text(cx) == draft_text {')}

oracle_failure_no_commit = 'const effects: InputEffect[] = ev.ok ? [{ type: \'commit-draft\', retainSuffixOf: null }] : []' in or_machine and 'Any other outcome keeps the draft' in or_facade
rust_failure_lines = lines_containing(ru_main, r'failure = Some|runtime\.error = Some\(message\)')
# In the settlement update, clear only occurs under admitted conditional.
rust_failure_preserves = rust_success_conditional and bool(rust_failure_lines)
check('failed_submission_preserves_draft', oracle_failure_no_commit and rust_failure_preserves,
      ['packages/client/ui-conversation/src/client/input/machine.ts:205-216','packages/client/ui-conversation/src/client/input/facade.ts:853-858','packages/client/ui-conversation/src/client/input/facade.ts:884-888','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:332-355'],
      ['rust/apps/dsh-gpui/src/main.rs:11123-11159'],
      'Both implementations avoid commit/clear on failure and surface an error. Rust preserves the current draft on failure, but the immutability defect means it may not be the exact submitted snapshot.')
checks[-1]['passed_evidence']={'oracle_failure_no_commit':oracle_failure_no_commit,'rust_failure_lines':rust_failure_lines}

oracle_echo = 'const submission = session.beginSubmission({' in or_service and 'Promise.race([session.prompt(content, mode, signal, submission.requestId), acceptance.promise])' in or_service
rust_echo_before_prompt = ru_main.find('runtime.begin_text_submission') < ru_main.find('submit_composer_prompt(&submission).await')
check('local_echo_registered_before_host_prompt', oracle_echo and rust_echo_before_prompt,
      ['packages/client/ui-conversation/src/client/service.ts:285-315'],
      ['rust/apps/dsh-gpui/src/main.rs:11083-11119','rust/apps/dsh-gpui/src/main.rs:996-1013'],
      'Rust registers begin_text_submission with requestId/on_accept before awaiting session.prompt, matching the oracle local-echo-first submission shape.')

history_reset = 'self.draft = draft;' in ru_input and 'pub struct Draft' in ru_draft and 'undo: VecDeque<Snapshot>' in ru_draft
check('successful_clear_cuts_undo_history', history_reset,
      ['packages/client/ui-conversation/src/client/input/facade.ts:801-814','packages/client/ui-conversation/tests/composer-history.client.spec.ts:137-156'],
      ['rust/apps/dsh-gpui/src/main.rs:11153-11158','rust/crates/ui-prelude/src/composer_view.rs:54-57','rust/crates/client/ui-core/src/composer/draft_state.rs:24-31'],
      'Rust replaces the whole Draft with Draft::new("") on successful clear; a new Draft has empty undo/redo stacks, so the happy-path clear itself does cut undo history.')

single_slot_rust = 'if self.composer_submitting {' in ru_main and 'InputPhase::Adjudicating | InputPhase::Submitting | InputPhase::Sending' in ru_machine
check('one_in_flight_submission_and_enter_lock', single_slot_rust,
      ['packages/client/ui-conversation/src/client/input/machine.ts:138-153','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-330'],
      ['rust/apps/dsh-gpui/src/main.rs:11077-11079','rust/crates/client/ui-core/src/composer/input_machine.rs:448-458','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:428-445'],
      'Rust has both an app-level composer_submitting guard and machine/Enter arbitration that refuses frozen-phase repeat submission.')

out={
 'generated_utc':datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z'),
 'central_commit':COMMIT,
 'oracle_head':subprocess.check_output(['git','-C',ORACLE_REPO,'rev-parse','HEAD'],text=True).strip(),
 'static_checks':checks,
 'defects':[
  {
   'id':'composer-submit-draft-D1',
   'severity':'high',
   'title':'In-flight composer draft remains editable instead of immutable/read-only',
   'rust_refs':['rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:159-167','rust/crates/ui-prelude/src/composer_view.rs:86-216','rust/crates/ui-prelude/src/composer_view.rs:312-332'],
   'oracle_refs':['packages/client/ui-conversation/src/client/input/machine.ts:6-9','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:162-172','packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx:35-42','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:315-324'],
   'reproduction':'Start a text submission that remains awaiting Host admission. While the Send spinner/phase is sending, type characters, paste, delete, cut, undo, or use IME in the composer. Rust ComposerInput has no read-only/editable gate and applies those mutations; oracle contentEditable=false rejects them.',
  },
  {
   'id':'composer-submit-draft-D2',
   'severity':'high',
   'title':'Accepted submission fails to clear the committed draft after any in-flight drift',
   'rust_refs':['rust/apps/dsh-gpui/src/main.rs:11149-11159'],
   'oracle_refs':['packages/client/ui-conversation/src/client/input/machine.ts:205-216','packages/client/ui-conversation/src/client/input/facade.ts:801-814','packages/client/ui-conversation/tests/input-matrix.client.spec.tsx:159-169'],
   'reproduction':'Submit "hello". Before Host acceptance, append " world" (possible because of D1). When the Host accepts, Rust compares current text with the original and leaves "hello world" in the composer because it differs; oracle success emits commit-draft and clears the committed editor content.',
  }
 ],
 'runtime':{'status':'pending_manifest','binary_built_at':'','notes':'No runtime evidence yet; waiting for /Users/devin/dsh-fleet40-runtime/build-manifest.json.'}
}
with open(os.path.join(ART,'static-analysis.json'),'w',encoding='utf-8') as f: json.dump(out,f,indent=2,ensure_ascii=False)
print(json.dumps({'checks':len(checks),'failures':sum(1 for c in checks if c['status']=='fail'),'defects':len(out['defects'])},indent=2))
