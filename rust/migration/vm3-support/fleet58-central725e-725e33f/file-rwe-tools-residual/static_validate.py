#!/usr/bin/env python3
import json, subprocess, hashlib
from pathlib import Path
from datetime import datetime, timezone
ART=Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/file-rwe-tools-residual')
REPO='/Users/devin/repos/deepseek-harness-gpui'
ORACLE='/Users/devin/repos/deepseek-harness'
COMMIT='725e33f29b3c3e336fa9aade145c7de68d95701b'
FLEET57='4265dcaee0524760e053106a80a1dab890e3831f'
def show(repo,commit,path):
    return subprocess.check_output(['git','-C',repo,'show',f'{commit}:{path}'],text=True)
def cshow(path): return show(REPO,COMMIT,path)
def oshow(path): return show(ORACLE,'HEAD',path)
def sha(s): return hashlib.sha256(s.encode()).hexdigest()
def line_no(text,needle,start=0):
    for i,line in enumerate(text.splitlines()[start:],start+1):
        if needle in line: return i
    return None
def excerpt(text,center,before=4,after=8):
    lines=text.splitlines()
    if center is None: return ''
    lo=max(1,center-before); hi=min(len(lines),center+after)
    return '\n'.join(f'{i}: {lines[i-1]}' for i in range(lo,hi+1))
files={
 'base_patch':'rust/crates/bundle/base/oracle/cordis.patch.yml',
 'standard_patch':'rust/crates/bundle/web-app/oracle/presets/standard.patch.yml',
 'node_worker':'rust/crates/cordis/src/js_bridge/node_worker.rs',
 'js_bridge':'rust/crates/cordis/src/js_bridge/mod.rs',
 'js_mirror':'rust/crates/core/tools/src/units/u022a/js_mirror.rs',
 'pipeline':'rust/crates/core/tools/src/units/u022b/pipeline.rs',
 'composer':'rust/crates/api/session-controller/src/units/u002/composer.rs',
 'gpui_read_cards':'rust/crates/client/ui-tool/src/units/u127a/cards.rs',
 'gpui_read_cards_browser':'rust/crates/client/ui-tool/src/units/u127b/cards.rs',
 'inventory':'rust/crates/boot/app-boot/src/units/u093a/inventory.rs',
 'desktop_remote':'rust/apps/dsh/src/desktop_remote.rs',
 'desktop_compose':'rust/apps/dsh/src/desktop.rs',
 'web_backend':'rust/apps/web/src/backend.rs',
 'sandbox_factories':'rust/crates/boot/app-boot/src/units/u093a/sandbox_factories.rs',
 'cargo_lock':'rust/Cargo.lock',
}
texts={k:cshow(v) for k,v in files.items()}
oracle_paths={
 'base_patch':'packages/bundle/base/cordis.patch.yml',
 'standard_patch':'packages/bundle/web-app/presets/standard.patch.yml',
 'read':'packages/fs/tool-fs/src/read.ts',
 'write':'packages/fs/tool-fs/src/write.ts',
 'edit':'packages/fs/tool-fs/src/edit.ts',
 'sandbox':'packages/fs/tool-fs/src/sandbox.ts',
 'schema':'packages/core/tools/src/schema.ts',
 'read_render':'packages/fs/tool-fs/src/read-render.ts',
 'escalation':'packages/sandbox/sandbox/src/escalation.ts',
 'oracle_pipeline':'packages/core/tools/src/pipeline.ts',
}
otexts={k:oshow(v) for k,v in oracle_paths.items()}
node=texts['node_worker']; bridge=texts['js_bridge']; mirror=texts['js_mirror']; pipeline=texts['pipeline']; web=texts['web_backend']; desktop=texts['desktop_remote']; comp=texts['composer']
lines={}
for key in ('node_worker','js_bridge','js_mirror','pipeline','web_backend','desktop_remote','composer','standard_patch','base_patch'):
    lines[key]=texts[key].splitlines()
refs={}
refs['capture']=line_no(node,'activation.toolCaptures.push')
refs['capture_has_meta']=line_no(node,'hasPresentationMeta: typeof definition.output?.presentationMeta')
refs['project_meta_rust']=line_no(node,'async fn project_tool_meta')
refs['project_meta_js']=line_no(node,"kind === 'presentationMeta'")
refs['json_stringify_response']=line_no(node,'writeRaw(JSON.stringify({ id, ok: true, result })')
refs['error_wire']=line_no(node,'kind: error?.__bridgeKind ?? method')
refs['invoke_error_wrap']=line_no(node,'tool invocation failed: {}", err.message')
refs['serde_parse']=line_no(node,'serde_json::from_str::<Value>(trimmed).ok()')
refs['capture_struct']=line_no(bridge,'pub struct JsToolCapture')
refs['struct_has_meta']=line_no(bridge,'pub has_presentation_meta: bool')
refs['mirror_meta']=line_no(mirror,'let presentation_meta = capture.has_presentation_meta.then')
refs['mirror_none']=line_no(mirror,'is_concurrency_safe: None')
refs['pipeline_meta']=line_no(pipeline,'let meta = match &tool.output.presentation_meta')
refs['open_none']=line_no(web,'Self::open_with_profile(state_root, options, None).await')
refs['profile_attaches']=line_no(web,'turn_composition = turn_composition.with_system_prompt(system_prompt)')
refs['profile_bridge']=line_no(web,'turn_composition = turn_composition.with_js_bridge')
refs['desktop_open']=line_no(desktop,'BrowserBackend::open_with_options')
refs['desktop_compose_profile']=line_no(texts['desktop_compose'],'Some(crate::desktop_remote::DesktopProfileRuntime')
refs['desktop_profile_tooling']=line_no(desktop,'profile_tooling,')
refs['composer_empty']=line_no(comp,'system_prompt: Arc::new(SystemPrompt::new())')
refs['composer_worker_merge']=line_no(comp,'self.session.merge_worker_prompt(outcome.prompt_sections)?')
refs['cargo_serde']=line_no(texts['cargo_lock'],'name = "serde_json"')
oracle_refs={
 'read_prompt':line_no(otexts['read'],'Use the read tool'),
 'write_prompt':line_no(otexts['write'],'Read an existing file before overwriting'),
 'edit_prompt':line_no(otexts['edit'],'Read a file before editing'),
 'read_meta':line_no(otexts['read'],'presentationMeta'),
 'write_meta':line_no(otexts['write'],'presentationMeta'),
 'edit_meta':line_no(otexts['edit'],'presentationMeta'),
 'read_concurrency':line_no(otexts['read'],'isConcurrencySafe'),
 'read_present_result':line_no(otexts['read'],'presentResult'),
 'read_present_call':line_no(otexts['read'],'presentCall'),
 'write_present_result':line_no(otexts['write'],'presentResult'),
 'write_present_call':line_no(otexts['write'],'presentCall'),
 'edit_present_result':line_no(otexts['edit'],'presentResult'),
 'edit_present_call':line_no(otexts['edit'],'presentCall'),
 'schema_define':line_no(otexts['schema'],'export function defineTool'),
 'schema_meta':line_no(otexts['schema'],'presentationMeta'),
 'schema_concurrency':line_no(otexts['schema'],'isConcurrencySafe'),
 'read_substring':line_no(otexts['read_render'],'line.substring(0, maxLineLength)'),
 'read_utf16':line_no(otexts['read_render'],'utf16le'),
 'escalation_invalid':line_no(otexts['escalation'],'SANDBOX_ESCALATION_INVALID_ARGUMENT'),
 'oracle_pipeline_error':line_no(otexts['oracle_pipeline'],'error instanceof HarnessError'),
 'oracle_standard_applypatch':line_no(otexts['standard_patch'],'applyPatch:'),
 'candidate_standard_applypatch':line_no(texts['standard_patch'],'applyPatch:'),
}
checks=[]
def add(check,result,evidence,defect=None):
    row={'check':check,'result':result,'evidence':evidence}
    if defect: row['defect']=defect
    checks.append(row)
add('exact candidate/oracle source readable through git show','pass','candidate '+COMMIT+'; oracle '+subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip())
add('base tool-fs composition matches oracle byte-for-byte','pass' if texts['base_patch']==otexts['base_patch'] else 'fail',{'candidate_sha256':sha(texts['base_patch']),'oracle_sha256':sha(otexts['base_patch'])})
capblock='\n'.join(node.splitlines()[refs['capture']-1:refs['capture']+18])
missing_capture=[x for x in ['presentCall','presentResult','isConcurrencySafe'] if x not in capblock]
add('JS capture now records presentationMeta presence but still omits presenters/concurrency','fail-static-mechanical' if missing_capture else 'pass',{'capture_line':refs['capture'],'has_presentation_meta_line':refs['capture_has_meta'],'omitted_in_capture_block':missing_capture,'candidate_ref':files['node_worker']+f':{refs["capture"]}-{refs["capture"]+18}','oracle_ref':oracle_paths['schema']+':568-630'},'RWE-NEW-02/RWE-03-presenters')
struct=bridge[bridge.find('pub struct JsToolCapture'):bridge.find('pub struct JsCommandCapture')]
missing_struct=[x for x in ['present_call','present_result','is_concurrency_safe'] if x not in struct]
add('Rust JsToolCapture carries has_presentation_meta but no presenter/concurrency fields','fail-static-mechanical' if missing_struct else 'pass',{'struct_line':refs['capture_struct'],'has_presentation_meta_line':refs['struct_has_meta'],'omitted':missing_struct,'candidate_ref':files['js_bridge']+f':{refs["capture_struct"]}-{refs["struct_has_meta"]+2}'},'RWE-NEW-02/RWE-03-presenters')
add('native mirror projects presentationMeta through worker callback','pass-changed' if refs['mirror_meta'] and refs['project_meta_rust'] and refs['project_meta_js'] else 'fail-static-mechanical',{'mirror_line':refs['mirror_meta'],'rust_projection_line':refs['project_meta_rust'],'worker_kind_line':refs['project_meta_js'],'candidate_refs':[files['js_mirror']+f':{refs["mirror_meta"]}-{refs["mirror_meta"]+9}',files['node_worker']+f':{refs["project_meta_js"]}-{refs["project_meta_js"]+2}']},'RWE-03-meta')
add('native mirror still hardcodes presenters and concurrency absent','fail-static-mechanical' if refs['mirror_none'] else 'pass',{'candidate_ref':files['js_mirror']+f':{refs["mirror_none"]}-{refs["mirror_none"]+2}','oracle_ref':oracle_paths['read']+':'+str(oracle_refs['read_concurrency'])},'RWE-NEW-02/RWE-03-presenters')
add('durable pipeline writes result.meta whenever presentation_meta projector exists','pass' if refs['pipeline_meta'] and 'result.meta = meta' in pipeline else 'fail',{'candidate_ref':files['pipeline']+f':{refs["pipeline_meta"]}-{refs["pipeline_meta"]+8}'})
add('worker stdout drops serde_json-unparsable frames silently','fail-static-mechanical' if refs['serde_parse'] else 'pass',{'candidate_ref':files['node_worker']+f':{refs["serde_parse"]-6}-{refs["serde_parse"]+6}'},'RWE-NEW-03')
add('worker serializes bridge responses with JavaScript JSON.stringify and no surrogate-safe framing','fail-static-mechanical' if refs['json_stringify_response'] else 'pass',{'candidate_ref':files['node_worker']+f':{refs["json_stringify_response"]}-{refs["json_stringify_response"]+1}','serde_json_version':'1.0.154 at '+files['cargo_lock']+f':{refs["cargo_serde"]+1}'},'RWE-NEW-03')
add('oracle read truncation intentionally UTF-16 substring preserving lone surrogates','pass' if 'line.substring(0, maxLineLength)' in otexts['read_render'] and 'utf16le' in otexts['read_render'] else 'fail',{'oracle_refs':[oracle_paths['read_render']+':'+str(oracle_refs['read_substring']),oracle_paths['read_render']+':'+str(oracle_refs['read_utf16'])]},'RWE-NEW-03')
errblock='\n'.join(node.splitlines()[refs['error_wire']-1:refs['error_wire']+8])
add('worker error wire omits oracle HarnessError name/code and host wraps execution failure as transport','fail-static-mechanical' if refs['invoke_error_wrap'] and 'name' not in errblock and 'code' not in errblock else 'pass',{'invoke_wrap_line':refs['invoke_error_wrap'],'error_wire_line':refs['error_wire'],'candidate_refs':[files['node_worker']+f':{refs["invoke_error_wrap"]-7}-{refs["invoke_error_wrap"]+1}',files['node_worker']+f':{refs["error_wire"]-3}-{refs["error_wire"]+8}'],'oracle_refs':[oracle_paths['escalation']+':'+str(oracle_refs['escalation_invalid']),oracle_paths['oracle_pipeline']+':'+str(oracle_refs['oracle_pipeline_error'])]},'RWE-NEW-05')
open_none='Self::open_with_profile(state_root, options, None).await' in web
profile_branch='turn_composition = turn_composition.with_system_prompt(system_prompt)' in web and 'turn_composition = turn_composition.with_js_bridge' in web
desktop_uses_open='BrowserBackend::open_with_options' in desktop and 'profile_tooling,' in desktop
add('desktop host composition supplies profile_tooling but no full profile systemPrompt/js_bridge','fail-static-mechanical' if (open_none and profile_branch and desktop_uses_open) else 'pass',{'open_with_options_none_line':refs['open_none'],'profile_attach_lines':[refs['profile_attaches'],refs['profile_bridge']],'desktop_open_line':refs['desktop_open'],'desktop_profile_tooling_line':refs['desktop_profile_tooling'],'candidate_refs':[files['desktop_remote']+f':{refs["desktop_open"]-15}-{refs["desktop_open"]+18}',files['web_backend']+f':{refs["open_none"]-4}-{refs["open_none"]+3}',files['web_backend']+f':{refs["profile_attaches"]-3}-{refs["profile_bridge"]+2}',files['composer']+f':{refs["composer_empty"]-3}-{refs["composer_empty"]+4}',files['desktop_compose']+f':{refs["desktop_compose_profile"]-28}-{refs["desktop_compose_profile"]+8}']},'RWE-04')
add('new worker pre-step prompt merge exists but is unreachable without composition js_bridge','pass-context' if refs['composer_worker_merge'] else 'fail',{'candidate_ref':files['composer']+f':{refs["composer_worker_merge"]-8}-{refs["composer_worker_merge"]+3}','note':'post-fleet57 mechanism; does not alter open_with_options composition by itself'},'RWE-04')
add('oracle read/write/edit prompt guidance and metadata exist','pass',{'oracle_refs':[oracle_paths['read']+':'+str(oracle_refs['read_prompt'])+','+str(oracle_refs['read_meta'])+','+str(oracle_refs['read_concurrency']),oracle_paths['write']+':'+str(oracle_refs['write_prompt'])+','+str(oracle_refs['write_meta']),oracle_paths['edit']+':'+str(oracle_refs['edit_prompt'])+','+str(oracle_refs['edit_meta'])]})
add('standard preset apply_patch exposure matches oracle','fail-adjacent-not-counted' if texts['standard_patch']!=otexts['standard_patch'] and 'applyPatch: true' in texts['standard_patch'] and 'applyPatch: false' in otexts['standard_patch'] else 'pass',{'candidate_sha256':sha(texts['standard_patch']),'oracle_sha256':sha(otexts['standard_patch']),'candidate_line':oracle_refs['candidate_standard_applypatch'],'oracle_line':oracle_refs['oracle_standard_applypatch']},'RWE-ADJ-01')
# Hash comparison against immediate fleet57 candidate.
def hash_at(commit,path):
    try: return hashlib.sha256(subprocess.check_output(['git','-C',REPO,'show',f'{commit}:{path}'])).hexdigest()
    except subprocess.CalledProcessError: return None
hashrows=[]
for key,path in files.items():
    new=hashlib.sha256(texts[key].encode()).hexdigest()
    old=hash_at(FLEET57,path)
    hashrows.append({'path':path,'fleet57_sha256':old,'candidate_sha256':new,'same_as_fleet57':old==new})
(ART/'candidate-vs-fleet57-file-hashes.json').write_text(json.dumps({'candidate':COMMIT,'fleet57':FLEET57,'files':hashrows},indent=2)+'\n')
# Focused line-numbered excerpts.
ce=[]
for label,text,ranges in [
 ('node_worker',node,[(refs['capture']-3,refs['capture']+16),(refs['project_meta_js']-3,refs['project_meta_js']+3),(refs['serde_parse']-6,refs['serde_parse']+7),(refs['invoke_error_wrap']-8,refs['invoke_error_wrap']+2),(refs['error_wire']-4,refs['error_wire']+9)]),
 ('js_bridge',bridge,[(refs['capture_struct']-3,refs['struct_has_meta']+3)]),
 ('js_mirror',mirror,[(refs['mirror_meta']-4,refs['mirror_meta']+10),(refs['mirror_none']-5,refs['mirror_none']+4)]),
 ('pipeline',pipeline,[(refs['pipeline_meta']-4,refs['pipeline_meta']+9)]),
 ('web_backend',web,[(refs['open_none']-4,refs['open_none']+4),(refs['profile_attaches']-4,refs['profile_bridge']+3)]),
 ('desktop_remote',desktop,[(refs['desktop_open']-15,refs['desktop_open']+18)]),
 ('composer',comp,[(refs['composer_worker_merge']-8,refs['composer_worker_merge']+4),(refs['composer_empty']-4,refs['composer_empty']+5)]),
]:
    ls=text.splitlines(); ce.append(f'## {label} ({files[label]})')
    for a,b in ranges:
        if a:
            ce.append(f'### lines {a}-{b}')
            ce.extend(f'{i}: {ls[i-1]}' for i in range(max(1,a),min(len(ls),b)+1))
# Desktop composition strips the booted profile down to tools/agents/commands before backend composition.
ls=texts['desktop_compose'].splitlines(); center=refs['desktop_compose_profile']
ce.append('## desktop_compose (rust/apps/dsh/src/desktop.rs)')
ce.append(f'### lines {center-28}-{center+8}')
ce.extend(f'{i}: {ls[i-1]}' for i in range(max(1,center-28),min(len(ls),center+8)+1))
(ART/'candidate-rwe-excerpts.txt').write_text('\n'.join(ce)+'\n')
oe=[]
for key,path,centers in [
 ('read',oracle_paths['read'],[oracle_refs['read_prompt'],oracle_refs['read_meta'],oracle_refs['read_concurrency'],oracle_refs['read_present_result'],oracle_refs['read_present_call']]),
 ('write',oracle_paths['write'],[oracle_refs['write_prompt'],oracle_refs['write_meta'],oracle_refs['write_present_call'],oracle_refs['write_present_result']]),
 ('edit',oracle_paths['edit'],[oracle_refs['edit_prompt'],oracle_refs['edit_meta'],oracle_refs['edit_present_call'],oracle_refs['edit_present_result']]),
 ('schema',oracle_paths['schema'],[oracle_refs['schema_define'],oracle_refs['schema_meta'],oracle_refs['schema_concurrency']]),
 ('read_render',oracle_paths['read_render'],[oracle_refs['read_substring'],oracle_refs['read_utf16']]),
 ('escalation',oracle_paths['escalation'],[oracle_refs['escalation_invalid']]),
 ('oracle_pipeline',oracle_paths['oracle_pipeline'],[oracle_refs['oracle_pipeline_error']]),
 ('standard_patch',oracle_paths['standard_patch'],[oracle_refs['oracle_standard_applypatch']]),
]:
    text=otexts[key]; ls=text.splitlines(); oe.append(f'## {key} ({path})')
    seen=set()
    for center in centers:
        if not center: continue
        a=max(1,center-4); b=min(len(ls),center+8)
        if (a,b) in seen: continue
        seen.add((a,b)); oe.append(f'### lines {a}-{b}')
        oe.extend(f'{i}: {ls[i-1]}' for i in range(a,b+1))
(ART/'oracle-rwe-excerpts.txt').write_text('\n'.join(oe)+'\n')
summary={'generated_at':datetime.now(timezone.utc).isoformat().replace('+00:00','Z'),'candidate_commit':COMMIT,'fleet57_commit':FLEET57,'oracle_commit':subprocess.check_output(['git','-C',ORACLE,'rev-parse','HEAD'],text=True).strip(),'method':'git show exact candidate and oracle HEAD; no mutable candidate branch inspection','files':{k:{'path':v,'sha256':sha(texts[k]),'lines':len(texts[k].splitlines())} for k,v in files.items()},'oracle_files':{k:{'path':v,'sha256':sha(otexts[k]),'lines':len(otexts[k].splitlines())} for k,v in oracle_paths.items()},'line_refs':refs,'oracle_line_refs':oracle_refs,'checks':checks,'mechanical_conclusions':[
 {'id':'RWE-03-metadata','status':'statically_changed_likely_fixed_runtime_confirmation_required','reason':'capture carries hasPresentationMeta, mirror projects it through invoke kind presentationMeta, and pipeline writes result.meta when projection succeeds'},
 {'id':'RWE-03-presenters','status':'statically_residual','reason':'presentCall/presentResult still cannot cross capture/mirror and are hardcoded None'},
 {'id':'RWE-NEW-02','status':'statically_residual','reason':'read isConcurrencySafe cannot cross capture/mirror and is hardcoded None'},
 {'id':'RWE-NEW-03','status':'statically_residual_transport_defect','reason':'oracle can emit a lone UTF-16 surrogate at the 2000-unit boundary; JSON.stringify emits escaped surrogate, serde_json rejects it, and the worker reader drops the frame'},
 {'id':'RWE-NEW-05','status':'statically_residual','reason':'worker error wire omits name/code and host wraps execution failures as RuntimeTransport/JS_TOOL_INVOCATION_FAILED rather than preserving oracle error identity'},
 {'id':'RWE-04','status':'statically_residual','reason':'desktop uses open_with_options/profile_tooling; open_with_options passes profile None, so full-profile systemPrompt/js_bridge attach branch is not executed'},
 {'id':'RWE-ADJ-01','status':'statically_residual','reason':'candidate standard preset exposes applyPatch true unlike oracle false'}]}
(ART/'static-analysis.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps({'checks':checks,'hash_rows':hashrows,'line_refs':refs,'oracle_line_refs':oracle_refs},indent=2))
