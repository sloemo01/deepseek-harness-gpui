#!/usr/bin/env python3
import json, pathlib, subprocess, datetime, hashlib
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/composer-submit-draft-paste')
RUST=pathlib.Path('/Users/devin/repos/deepseek-harness-gpui')
TS=pathlib.Path('/Users/devin/repos/deepseek-harness')
C='a70f8725f89a66a9ba425bb05e98adaf4003fe28'
OLD='94dca89161d346718661593dcac0d0b06be36273'
(ART/'excerpts').mkdir(exist_ok=True)
(ART/'logs').mkdir(exist_ok=True)
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def sh(cmd,cwd=RUST):
    r=subprocess.run(cmd,cwd=cwd,text=True,capture_output=True)
    if r.returncode: raise RuntimeError((cmd,r.stderr))
    return r.stdout
def blob(path): return sh(['git','show',f'{C}:{path}'])
def write_excerpt(name,path,ranges,repo='rust'):
    text=blob(path) if repo=='rust' else (TS/path).read_text()
    lines=text.splitlines()
    out=[]
    for a,b in ranges:
        out.append(f'--- {path}:{a}-{b} @ {C if repo=="rust" else "oracle-4b399c39"} ---')
        out += [f'{i}: {lines[i-1]}' for i in range(a,min(b,len(lines))+1)]
        out.append('')
    (ART/'excerpts'/name).write_text('\n'.join(out),encoding='utf-8')
# exact candidate excerpts
write_excerpt('rust-composer-view.txt','rust/crates/ui-prelude/src/composer_view.rs',[(45,125),(175,205),(231,329),(419,445)])
write_excerpt('rust-input-bar.txt','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',[(156,235),(617,665)])
write_excerpt('rust-draft-state.txt','rust/crates/client/ui-core/src/composer/draft_state.rs',[(25,40),(161,178),(196,294),(332,350)])
write_excerpt('rust-main-submit.txt','rust/apps/dsh-gpui/src/main.rs',[(1885,1922),(2060,2074),(12580,12694),(13633,13771),(19157,19172)])
write_excerpt('rust-input-facade.txt','rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs',[(764,790),(1552,1566)])
# oracle excerpts
write_excerpt('oracle-machine.txt','packages/client/ui-conversation/src/client/input/machine.ts',[(1,10),(205,216)],repo='ts')
write_excerpt('oracle-facade-commit.txt','packages/client/ui-conversation/src/client/input/facade.ts',[(790,814)],repo='ts')
write_excerpt('oracle-inputbar-editable.txt','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',[(155,174)],repo='ts')
write_excerpt('oracle-contenteditable.txt','packages/client/ui-conversation/src/client/input/editor/ComposerContentEditable.tsx',[(26,48)],repo='ts')
write_excerpt('oracle-view-binding.txt','packages/client/ui-conversation/src/client/input/editor/view-binding.ts',[(157,168)],repo='ts')
write_excerpt('oracle-paste.txt','packages/client/ui-conversation/src/client/input/editor/runtime.ts',[(41,47),(235,267)],repo='ts')
# relevant exact diffs / grep evidence
files=['rust/crates/ui-prelude/src/composer_view.rs','rust/crates/client/ui-core/src/composer/draft_state.rs','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs','rust/crates/client/ui-conversation/src/units/u119b/input_facade.rs','rust/crates/client/ui-conversation/src/units/u117a/input_machine.rs','rust/apps/dsh-gpui/src/main.rs']
diff=sh(['git','diff','--name-status',OLD,C,'--']+files)
(ART/'logs/fleet45-to-candidate-relevant-name-status.txt').write_text(diff)
maindiff=sh(['git','diff','--unified=2',OLD,C,'--','rust/apps/dsh-gpui/src/main.rs'])
# extract hunks touching lane-critical lines/patterns if any
pats=['composer_submitting','composer_draft_text','submit_composer_admission','commands/execute','begin_text_submission']
relevant=[]; cur=[]; keep=False
for line in maindiff.splitlines():
    if line.startswith('@@'):
        if cur and keep: relevant.extend(cur)
        cur=[line]; keep=False
    elif cur:
        cur.append(line)
        if any(p in line for p in pats): keep=True
if cur and keep: relevant.extend(cur)
(ART/'logs/fleet45-to-candidate-main-relevant-hunks.diff').write_text('\n'.join(relevant)+'\n')
cv=blob('rust/crates/ui-prelude/src/composer_view.rs').splitlines()
ib=blob('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs').splitlines()
dr=blob('rust/crates/client/ui-core/src/composer/draft_state.rs').splitlines()
ma=blob('rust/apps/dsh-gpui/src/main.rs').splitlines()
def lines_containing(lines, needles):
    return {n:[i+1 for i,l in enumerate(lines) if n in l] for n in needles}
analysis={
 'generated_utc':utc(), 'candidate_commit':C, 'fleet45_baseline':OLD,
 'oracle_commit':sh(['git','rev-parse','HEAD'],cwd=TS).strip(),
 'relevant_fleet45_to_candidate_name_status':diff.strip().splitlines(),
 'composer_input_has_editable_or_readonly_gate': any(('editable' in l or 'read_only' in l or 'readonly' in l) for l in cv),
 'composer_input_mutation_lines':lines_containing(cv,['self.draft.insert','self.draft.delete','self.draft.undo','self.draft.redo','self.draft.commit_text','self.draft.mark_text']),
 'inputbar_editable_derivation':lines_containing(ib,['let editable = live && !locked && !machine_busy','input.set_can_submit']),
 'draft_normalization_lines':lines_containing(dr,['replace("\\r\\n", "\\n")']),
 'exact_equality_clear_lines':lines_containing(ma,['composer_draft_text(cx) == draft_text','composer_draft_text(cx).trim() == submitted_draft']),
 'submitting_flag_lines':lines_containing(ma,['composer_submitting = true','composer_submitting = false','if self.composer_submitting']),
 'facade_session_input_shell_refs_in_main':[i+1 for i,l in enumerate(ma) if 'SessionInputShell' in l],
 'integrated_placeholder_regex_present': any('E100' in l or 'FFFC' in l or 'u{fffc}' in l.lower() for l in cv+dr),
 'paste_insert_lines':lines_containing(cv,['item.text()','changed = self.draft.insert(&text)']),
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True)+'\n')
print(json.dumps(analysis,indent=2,sort_keys=True))
