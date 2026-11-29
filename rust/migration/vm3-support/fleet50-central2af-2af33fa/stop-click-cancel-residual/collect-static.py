import json, subprocess, pathlib, datetime, os, hashlib
COMMIT='2af33fae601a4cfcadca2582fa313f4737286564'
RREPO='/Users/devin/repos/deepseek-harness-gpui'
OREPO='/Users/devin/repos/deepseek-harness'
ART=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/stop-click-cancel-residual')
STATIC=ART/'static'; STATIC.mkdir(parents=True,exist_ok=True)
def utc(): return datetime.datetime.now(datetime.UTC).isoformat().replace('+00:00','Z')
def gitshow(path):
    return subprocess.check_output(['git','-C',RREPO,'show',f'{COMMIT}:{path}'],text=True)
def write_excerpt(name,path,rust=True,ranges=[]):
    text=gitshow(path) if rust else pathlib.Path(OREPO,path).read_text()
    lines=text.splitlines()
    out=[]
    for a,b in ranges:
        out.append(f'--- {path}:{a}-{b}')
        for n in range(a,min(b,len(lines))+1): out.append(f'{n:5d}\t{lines[n-1]}')
    (STATIC/name).write_text('\n'.join(out)+'\n')
    return {'path':path,'ranges':ranges,'sha256':hashlib.sha256(text.encode()).hexdigest(),'lines':len(lines)}
files=[]
files.append(write_excerpt('candidate-input-bar.txt','rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs',True,[(35,92),(152,240),(477,496),(635,650),(787,805),(1100,1157)]))
files.append(write_excerpt('candidate-prompt-error.txt','rust/crates/client/ui-conversation/src/units/u119c/prompt_error.rs',True,[(52,74)]))
files.append(write_excerpt('candidate-session-cancel.txt','rust/crates/api/session-controller/src/units/u003/session.rs',True,[(608,633),(1007,1028)]))
files.append(write_excerpt('candidate-backend-cancel.txt','rust/crates/api/session-controller/src/units/u002/commands.rs',True,[(837,860)]))
files.append(write_excerpt('candidate-live-cancel.txt','rust/crates/api/session-controller/src/units/u002/live.rs',True,[(268,272)]))
files.append(write_excerpt('candidate-main-shell.txt','rust/apps/dsh-gpui/src/main.rs',True,[(5048,5069),(13512,13526),(18660,18852),(19745,19750)]))
files.append(write_excerpt('oracle-inputbar.txt','packages/client/ui-conversation/src/client/skeleton/InputBar.tsx',False,[(63,72),(123,141),(366,407),(437,447)]))
files.append(write_excerpt('oracle-apply-service.txt','packages/client/ui-conversation/src/client/apply.ts',False,[(262,266)]))
files.append(write_excerpt('oracle-service-cancel.txt','packages/client/ui-conversation/src/client/service.ts',False,[(553,558)]))
files.append(write_excerpt('oracle-session-cancel.txt','packages/api/session-controller/src/client/sessions/session.ts',False,[(371,388),(1063,1067)]))
files.append(write_excerpt('oracle-backend-cancel.txt','packages/api/session-controller/src/commands.ts',False,[(523,541)]))
# Mechanical greps against exact commit.
def ggrep(pattern,spec):
    r=subprocess.run(['git','-C',RREPO,'grep','-n',pattern,COMMIT,'--',spec],text=True,capture_output=True)
    return {'pattern':pattern,'spec':spec,'returncode':r.returncode,'stdout':r.stdout[:12000],'stderr':r.stderr[:2000]}
greps=[
 ggrep('prompt_error','rust/apps/**'),
 ggrep('prompt_error_toast_text','rust/apps/**'),
 ggrep('toast:','rust/apps/dsh-gpui/src/main.rs'),
 ggrep('runtime.error = Some(error.to_string())','rust/apps/dsh-gpui/src/main.rs'),
]
(STATIC/'exact-grep-results.json').write_text(json.dumps(greps,indent=2))
# Highlighted mechanical facts derived from exact files.
main=gitshow('rust/apps/dsh-gpui/src/main.rs')
inputbar=gitshow('rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs')
session=gitshow('rust/crates/api/session-controller/src/units/u003/session.rs')
analysis={
 'generated_at':utc(),
 'candidate_commit':COMMIT,
 'oracle_head':subprocess.check_output(['git','-C',OREPO,'rev-parse','HEAD'],text=True).strip(),
 'candidate_commit_object':subprocess.check_output(['git','-C',RREPO,'cat-file','-t',COMMIT],text=True).strip(),
 'source_files':files,
 'mechanical_facts':{
  'rust_apps_prompt_error_reference_count':sum(1 for g in greps[:1] for line in g['stdout'].splitlines() if line.strip()),
  'inputbar_facts_toast_hardcoded_none_exact_line':'            toast: None,' in main,
  'stop_failure_routes_runtime_error_exact':'runtime.error = Some(error.to_string());' in main,
  'runtime_error_renders_transcript_row_exact':'transcript_rows.push(Row::Error {' in main,
  'inputbar_can_render_toast_when_fact_present':'if let Some((text, seq)) = &facts.toast {' in inputbar,
  'session_cancel_failure_writes_prompt_error_exact':'self.lock().prompt_error = Some(PromptError {' in session,
  'cancel_doc_preserves_inbox_exact':'Stop the active turn while preserving pending inbox work.' in session,
  'primary_stop_formula_exact':'let primary_stops = facts.running && !facts.subagent && !sending && (empty || facts.blocked);' in inputbar,
  'primary_click_emits_stop_exact':'cx.emit(InputBarEvent::Stop);' in inputbar,
 },
 'oracle_refs':[
  'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:71 reads session.promptError',
  'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:123-141 derives promptError toast copy',
  'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376-407 primaryStops and click behavior',
  'packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:437-447 renders keyed Toast',
  'packages/client/ui-conversation/src/client/apply.ts:262-266 swallows cancellation rejection because promptError publishes it',
  'packages/client/ui-conversation/src/client/service.ts:553-558 documents queue preservation and failure surfacing',
  'packages/api/session-controller/src/client/sessions/session.ts:371-388 stores op stop promptError on failure',
  'packages/api/session-controller/src/commands.ts:523-541 cancel uses keepInbox true',
 ],
}
(ART/'static-analysis.json').write_text(json.dumps(analysis,indent=2,sort_keys=True))
print(json.dumps({'wrote':str(ART/'static-analysis.json'),'facts':analysis['mechanical_facts']},indent=2))
